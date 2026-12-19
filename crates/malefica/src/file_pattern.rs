//! The file patterns in `gates.toml`'s `files` lists, version 1 syntax.
//!
//! A pattern in `files.other` exempts a file from every check (the file-classes
//! decision), so these rules decide what Malefica judges. They are Malefica's own,
//! written down in `docs/formats/gates.md` so a tool without Malefica can apply them,
//! and fixed for a `gates.toml` version: a dependency update can never change which
//! files are judged.
//!
//! The syntax is deliberately small. A pattern is a `/`-separated list of segments:
//!
//! - `*` matches any run of characters within one segment, including none.
//! - `?` matches exactly one character within one segment.
//! - `**` is allowed only as a whole segment. It matches zero or more directories, and
//!   as the last segment it matches one or more segments, so `docs/**` matches what is
//!   inside `docs/` and never a file named `docs`.
//! - Any other character matches itself, case-sensitively.
//! - A pattern with no `/` matches a file name at any depth, as if it began with `**/`.
//!   A pattern with a `/` is anchored at the repository root.
//!
//! Syntax that other pattern dialects give a meaning to is rejected rather than read
//! literally, so a pattern written with gitignore or shell habits fails loudly instead
//! of silently matching something else: `!`, `[`, `]`, `{`, `}`, and `\` anywhere, a
//! `**` that is not a whole segment, a leading or trailing `/`, empty, `.`, and `..`
//! segments, leading or trailing whitespace, and control characters.
//!
//! Matching compares segments directly, without building a regex, in time bounded by
//! the product of the pattern's and the path's lengths.

use std::fmt;

use thiserror::Error;

/// The longest pattern, in characters.
pub const MAX_PATTERN_CHARS: usize = 256;

/// Characters other dialects give a meaning to, which version 1 rejects.
const RESERVED: [char; 6] = ['!', '[', ']', '{', '}', '\\'];

/// A pattern version 1 does not accept, and why.
///
/// The reason is written to follow a pattern and its `gates.toml` key, which the
/// caller names, so it says what is wrong and how to write the pattern instead.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PatternError {
    #[error("is empty; write a path pattern such as `*.md` or `docs/**`")]
    Empty,
    #[error(
        "is longer than {MAX_PATTERN_CHARS} characters; shorten it or split it into several patterns"
    )]
    TooLong,
    #[error("contains a control character; write the pattern as plain text")]
    Control,
    #[error("starts or ends with whitespace; remove the surrounding spaces")]
    Whitespace,
    #[error(
        "contains `{0}`, which file patterns do not support; list each alternative as its own pattern, and match a literal `{0}` with `?`"
    )]
    Reserved(char),
    #[error(
        "starts with `/`; patterns are already relative to the repository root, so remove the leading `/`"
    )]
    Absolute,
    #[error(
        "ends with `/`; patterns match files, so write `dir/**` to match everything inside a directory"
    )]
    TrailingSlash,
    #[error("contains an empty segment (`//`); separate segments with a single `/`")]
    EmptySegment,
    #[error("contains a `.` or `..` segment; write the path from the repository root without them")]
    DotSegment,
    #[error(
        "uses `**` inside a segment; `**` must be a whole segment, as in `**/name` or `dir/**`, and `*` matches within one segment"
    )]
    PartialRecursive,
}

/// A path a pattern cannot be matched against, because it is not a normalized
/// repository-relative path.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error(
    "`{path}` is not a normalized path relative to the repository root; pass the path as git lists it, with `/` separators and no empty, `.`, or `..` segments"
)]
pub struct PathError {
    /// The path as given.
    pub path: String,
}

/// One piece of a segment.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// Characters that match themselves.
    Literal(Vec<char>),
    /// `*`: any run of characters, including none.
    Star,
    /// `?`: exactly one character.
    One,
}

/// One `/`-separated segment of a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    /// `**`.
    AnyDirs,
    /// A segment matched against exactly one path segment.
    Name(Vec<Token>),
}

/// A checked file pattern.
#[derive(Clone, PartialEq, Eq)]
pub struct FilePattern {
    source: String,
    /// The segments matched against the whole path, with `**` already prefixed to a
    /// pattern that has no `/`.
    segments: Vec<Segment>,
}

impl fmt::Debug for FilePattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FilePattern").field(&self.source).finish()
    }
}

impl FilePattern {
    /// Checks `source` against the version 1 syntax.
    ///
    /// # Errors
    ///
    /// Returns a [`PatternError`] naming the first rule the pattern breaks.
    pub fn parse(source: &str) -> Result<Self, PatternError> {
        Self::parse_with(source, true)
    }

    /// Checks `source` like [`Self::parse`], but anchors it at the repository root even
    /// when it has no `/`, so `main.go` matches only the root's `main.go`. A TDD cycle's
    /// declared files use this form, because they are paths from the root.
    ///
    /// # Errors
    ///
    /// Returns a [`PatternError`] naming the first rule the pattern breaks.
    pub fn parse_anchored(source: &str) -> Result<Self, PatternError> {
        Self::parse_with(source, false)
    }

    fn parse_with(source: &str, any_depth: bool) -> Result<Self, PatternError> {
        if source.is_empty() {
            return Err(PatternError::Empty);
        }
        if source.chars().count() > MAX_PATTERN_CHARS {
            return Err(PatternError::TooLong);
        }
        if source.chars().any(char::is_control) {
            return Err(PatternError::Control);
        }
        if source.trim() != source {
            return Err(PatternError::Whitespace);
        }
        if let Some(reserved) = source.chars().find(|c| RESERVED.contains(c)) {
            return Err(PatternError::Reserved(reserved));
        }
        if source.starts_with('/') {
            return Err(PatternError::Absolute);
        }
        if source.ends_with('/') {
            return Err(PatternError::TrailingSlash);
        }
        let mut segments = Vec::new();
        if any_depth && !source.contains('/') {
            segments.push(Segment::AnyDirs);
        }
        for part in source.split('/') {
            segments.push(parse_segment(part)?);
        }
        Ok(Self {
            source: source.to_string(),
            segments,
        })
    }

    /// The pattern as written.
    pub fn as_str(&self) -> &str {
        &self.source
    }

    /// Whether the pattern matches `path`, a repository-relative path as git lists it.
    ///
    /// # Errors
    ///
    /// Returns [`PathError`] when `path` is empty, absolute, ends with `/`, or has an
    /// empty, `.`, or `..` segment. Such a path names no file the pattern could judge,
    /// and guessing what it means could exempt a file it should not.
    pub fn matches(&self, path: &str) -> Result<bool, PathError> {
        let path = path_segments(path)?;
        Ok(self.matches_segments(&path))
    }

    /// Matches already split and checked path segments.
    pub(crate) fn matches_segments(&self, path: &[Vec<char>]) -> bool {
        // `reach[j]` is whether the pattern segments seen so far can consume exactly the
        // first `j` path segments.
        let mut reach = vec![false; path.len() + 1];
        reach[0] = true;
        let last = self.segments.len().saturating_sub(1);
        for (index, segment) in self.segments.iter().enumerate() {
            let mut next = vec![false; path.len() + 1];
            match segment {
                Segment::AnyDirs => {
                    // Zero or more segments, or one or more as the last segment.
                    let minimum = usize::from(index == last);
                    if let Some(start) = reach.iter().position(|reached| *reached) {
                        for slot in next.iter_mut().skip(start + minimum) {
                            *slot = true;
                        }
                    }
                }
                Segment::Name(tokens) => {
                    for j in 0..path.len() {
                        if reach[j] && name_matches(tokens, &path[j]) {
                            next[j + 1] = true;
                        }
                    }
                }
            }
            reach = next;
        }
        reach[path.len()]
    }
}

/// Splits and checks a repository-relative path.
pub(crate) fn path_segments(path: &str) -> Result<Vec<Vec<char>>, PathError> {
    let invalid = || PathError {
        path: path.to_string(),
    };
    if path.is_empty() {
        return Err(invalid());
    }
    path.split('/')
        .map(|part| {
            if part.is_empty() || part == "." || part == ".." {
                Err(invalid())
            } else {
                Ok(part.chars().collect())
            }
        })
        .collect()
}

fn parse_segment(part: &str) -> Result<Segment, PatternError> {
    if part.is_empty() {
        return Err(PatternError::EmptySegment);
    }
    if part == "." || part == ".." {
        return Err(PatternError::DotSegment);
    }
    if part == "**" {
        return Ok(Segment::AnyDirs);
    }
    if part.contains("**") {
        return Err(PatternError::PartialRecursive);
    }
    let mut tokens = Vec::new();
    for c in part.chars() {
        match c {
            '*' => tokens.push(Token::Star),
            '?' => tokens.push(Token::One),
            c => match tokens.last_mut() {
                Some(Token::Literal(literal)) => literal.push(c),
                _ => tokens.push(Token::Literal(vec![c])),
            },
        }
    }
    Ok(Segment::Name(tokens))
}

/// Whether one pattern segment matches one path segment.
fn name_matches(tokens: &[Token], name: &[char]) -> bool {
    // `reach[i]` is whether the tokens seen so far can consume exactly the first `i`
    // characters of the name.
    let mut reach = vec![false; name.len() + 1];
    reach[0] = true;
    for token in tokens {
        let mut next = vec![false; name.len() + 1];
        match token {
            Token::Star => {
                if let Some(start) = reach.iter().position(|reached| *reached) {
                    for slot in next.iter_mut().skip(start) {
                        *slot = true;
                    }
                }
            }
            Token::One => {
                for i in 0..name.len() {
                    if reach[i] {
                        next[i + 1] = true;
                    }
                }
            }
            Token::Literal(literal) => {
                for i in 0..name.len() {
                    if reach[i] && name[i..].starts_with(literal) {
                        next[i + literal.len()] = true;
                    }
                }
            }
        }
        reach = next;
    }
    reach[name.len()]
}

#[cfg(test)]
#[path = "file_pattern_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "file_pattern_prop_tests.rs"]
mod prop_tests;
