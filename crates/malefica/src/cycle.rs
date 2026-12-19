//! A TDD cycle's grouping key and declared files, and which open cycles cover a file
//! (the many-agents decision, decided on #10).
//!
//! A red step names its grouping key and the implementation files its cycle is for.
//! Both are fixed at red: green and refactor keep red's files, so a cycle cannot widen
//! after its test was seen failing. The edit check allows an implementation edit only
//! when an open cycle, of any key, covers the file.
//!
//! Declared files are plain paths or patterns in the version 1 syntax of
//! `docs/formats/gates.md`, the same rules as `gates.toml`'s file classes, except that
//! every entry is anchored at the repository root: `main.go` is the root's `main.go`,
//! not every `main.go`, because an agent names a cycle's files as paths. A pattern with
//! no literal text, such as `**` or `*`, is refused, because one red would then make
//! every file editable. A broad pattern such as `src/**` is still accepted, and it
//! stays visible in the record.

use thiserror::Error;

use crate::file_pattern::{FilePattern, PathError, PatternError, path_segments};
use crate::record_query::CycleState;

/// The longest grouping key, in characters.
pub const MAX_KEY_CHARS: usize = 200;

/// The most files one cycle may declare.
pub const MAX_FILES: usize = 100;

/// A checked grouping key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleKey(String);

impl CycleKey {
    /// Checks a grouping key.
    ///
    /// # Errors
    ///
    /// Returns [`CycleError::Key`] when it is empty, too long, or holds a control
    /// character.
    pub fn parse(key: &str) -> Result<Self, CycleError> {
        let length = key.chars().count();
        if length == 0 || length > MAX_KEY_CHARS || key.chars().any(char::is_control) {
            return Err(CycleError::Key);
        }
        Ok(Self(key.to_string()))
    }

    /// The key as given.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The files a cycle declared, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleFiles {
    patterns: Vec<FilePattern>,
}

/// A grouping key or declared file Malefica will not use.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CycleError {
    #[error(
        "`key` must be 1 to {MAX_KEY_CHARS} characters with no control characters; pass the grouping key of the task this cycle is for"
    )]
    Key,
    #[error(
        "`files` lists {count} entries; a red step must name 1 to {MAX_FILES} implementation files this cycle is for, as paths or patterns"
    )]
    Count { count: usize },
    #[error("`files` entry {}, `{pattern}`, {reason}", index + 1)]
    Pattern {
        index: usize,
        pattern: String,
        reason: PatternError,
    },
    #[error(
        "`files` entry {}, `{pattern}`, has no literal text, so it would let this cycle cover every file; name the files this cycle is for, such as `src/billing/invoice.rs` or `src/billing/**`",
        index + 1
    )]
    TooBroad { index: usize, pattern: String },
}

impl CycleFiles {
    /// Checks the files a red step declares.
    ///
    /// # Errors
    ///
    /// Returns [`CycleError`] for the first problem: the list's length, a pattern the
    /// syntax rejects, or a pattern with no literal text.
    pub fn parse(files: &[String]) -> Result<Self, CycleError> {
        if files.is_empty() || files.len() > MAX_FILES {
            return Err(CycleError::Count { count: files.len() });
        }
        let patterns = files
            .iter()
            .enumerate()
            .map(|(index, pattern)| {
                let parsed =
                    FilePattern::parse_anchored(pattern).map_err(|reason| CycleError::Pattern {
                        index,
                        pattern: pattern.clone(),
                        reason,
                    })?;
                if !pattern.chars().any(|c| !matches!(c, '*' | '?' | '/')) {
                    return Err(CycleError::TooBroad {
                        index,
                        pattern: pattern.clone(),
                    });
                }
                Ok(parsed)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { patterns })
    }

    /// The declared files as written, for the record.
    pub fn as_strings(&self) -> Vec<String> {
        self.patterns
            .iter()
            .map(|pattern| pattern.as_str().to_string())
            .collect()
    }

    /// Whether any declared file covers `path`, a repository-relative path as git
    /// lists it.
    ///
    /// # Errors
    ///
    /// Returns [`PathError`] when `path` is not a normalized repository-relative path.
    pub fn covers(&self, path: &str) -> Result<bool, PathError> {
        let segments = path_segments(path)?;
        Ok(self
            .patterns
            .iter()
            .any(|pattern| pattern.matches_segments(&segments)))
    }
}

/// The open cycles whose files cover `path`.
///
/// # Errors
///
/// Returns [`PathError`] when `path` is not a normalized repository-relative path, and
/// [`CoverError::Stored`] when a cycle's recorded files are not valid declared files,
/// which only a record Malefica did not write could hold.
pub fn covering<'a>(open: &'a [CycleState], path: &str) -> Result<Vec<&'a CycleState>, CoverError> {
    let mut covering = Vec::new();
    for cycle in open {
        let files = CycleFiles::parse(&cycle.files).map_err(|reason| CoverError::Stored {
            key: cycle.key.clone(),
            seq: cycle.seq,
            reason,
        })?;
        if files.covers(path)? {
            covering.push(cycle);
        }
    }
    Ok(covering)
}

/// A coverage question Malefica cannot answer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CoverError {
    #[error("{0}")]
    Path(#[from] PathError),
    #[error(
        "the evidence record's cycle `{key}` at entry {seq} declares files Malefica would not accept ({reason}); the record may have been edited, so run `malefica record verify`"
    )]
    Stored {
        key: String,
        seq: u64,
        reason: CycleError,
    },
}

#[cfg(test)]
#[path = "cycle_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "cycle_prop_tests.rs"]
mod prop_tests;
