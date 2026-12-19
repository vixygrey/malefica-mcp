//! Classifies repository files as implementation, test, build, or other (the
//! file-classes decision).
//!
//! The edit, commit, and pull request checks decide by what a file is, not by what the
//! agent calls the change. A path takes the first class that matches:
//!
//! 1. Anything under `.malefica/` is other, whatever the lists say. Malefica owns that
//!    directory, and committed slices must never count as implementation (the
//!    evidence-slices decision).
//! 2. Test, from `files.test`.
//! 3. Build, from `files.build`.
//! 4. Other, from `files.other`.
//! 5. Everything else is implementation, so source code in any language is judged.
//!
//! Each list a project sets in `gates.toml` replaces that class's defaults (the
//! gates-configuration decision), and a list it leaves out keeps them. The patterns
//! follow [`crate::file_pattern`].
//!
//! Paths are matched as git lists them, case-sensitively. A caller holding a path from
//! somewhere else, such as an edit hook on a file system that ignores case, must pass
//! the spelling git records, or a path could be classified by a spelling that names
//! the same file differently.

use thiserror::Error;

use crate::file_pattern::{FilePattern, PathError, PatternError, path_segments};

/// The most patterns one class may list.
pub const MAX_PATTERNS: usize = 200;

/// The directory Malefica owns, always classified as other.
const MALEFICA_DIR: &str = ".malefica";

/// The default `files.test` patterns: the conventions test runners use, kept narrow,
/// because a test file skips the edit check.
pub const DEFAULT_TEST: &[&str] = &[
    "**/test/**",
    "**/tests/**",
    "**/__tests__/**",
    "**/__mocks__/**",
    "**/e2e/**",
    "**/benches/**",
    "**/testdata/**",
    "**/spec/**",
    "**/src/androidTest/**",
    "**/Tests/**",
    "**/*.Tests/**",
    "tests.rs",
    "*_test.go",
    "test_*.py",
    "*_test.py",
    "conftest.py",
    "tests.py",
    "*Test.java",
    "*Test.kt",
    "*Tests.kt",
    "*_spec.rb",
    "*_test.rb",
    "*Tests.cs",
    "*Test.cs",
    "*Tests.swift",
    "*Test.php",
    "*Spec.scala",
    "*Test.scala",
    "*_test.cc",
    "*_test.cpp",
    "*_unittest.cc",
    "*.test.js",
    "*.test.jsx",
    "*.test.ts",
    "*.test.tsx",
    "*.test.mjs",
    "*.test.cjs",
    "*.test.mts",
    "*.test.cts",
    "*.spec.js",
    "*.spec.jsx",
    "*.spec.ts",
    "*.spec.tsx",
    "*.spec.mjs",
    "*.spec.cjs",
    "*.spec.mts",
    "*.spec.cts",
];

/// The default `files.build` patterns: manifests, lockfiles, build scripts, and
/// common configuration formats. A build file needs no failing test before an edit,
/// but a passing run must observe it before a commit.
pub const DEFAULT_BUILD: &[&str] = &[
    "*.toml",
    "*.json",
    "*.jsonc",
    "*.yaml",
    "*.yml",
    "*.ini",
    "*.cfg",
    ".*rc",
    "*.lock",
    ".gitattributes",
    "build.rs",
    "bun.lockb",
    "go.mod",
    "go.sum",
    "requirements*.txt",
    "Pipfile",
    "setup.py",
    "Gemfile",
    "pom.xml",
    "*.gradle",
    "*.gradle.kts",
    "build.sbt",
    "Package.swift",
    "*.csproj",
    "*.sln",
    "Directory.Build.props",
    "CMakeLists.txt",
    "*.cmake",
    "meson.build",
    "Makefile",
];

/// The default `files.other` patterns: documentation, assets, licenses, and
/// repository metadata. Other files are judged by no check, so every pattern names a
/// file type that cannot carry program logic, and none names a directory.
pub const DEFAULT_OTHER: &[&str] = &[
    "*.md",
    "*.markdown",
    "*.rst",
    "*.adoc",
    "*.txt",
    "*.png",
    "*.jpg",
    "*.jpeg",
    "*.gif",
    "*.webp",
    "*.avif",
    "*.bmp",
    "*.ico",
    "*.woff",
    "*.woff2",
    "*.ttf",
    "*.otf",
    "*.eot",
    "*.pdf",
    "LICENSE",
    "LICENSE-*",
    "COPYING",
    "NOTICE",
    "AUTHORS",
    "CODEOWNERS",
    ".gitignore",
    ".editorconfig",
    ".mailmap",
    ".git-blame-ignore-revs",
];

/// A file's class, which decides the checks that judge it (the file-classes decision).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileClass {
    /// Judged by the edit, commit, and pull request checks.
    Implementation,
    /// Judged by the commit and pull request checks.
    Test,
    /// Judged by the commit and pull request checks.
    Build,
    /// Judged by no check.
    Other,
}

/// The three configurable classes, named by their `gates.toml` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassKey {
    Test,
    Build,
    Other,
}

impl ClassKey {
    /// The key in `gates.toml`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Test => "files.test",
            Self::Build => "files.build",
            Self::Other => "files.other",
        }
    }
}

/// A `files` list Malefica will not use.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ClassesError {
    #[error(
        "`{}` lists {count} patterns, more than {MAX_PATTERNS}; combine patterns with `*` or `**`",
        key.key()
    )]
    TooMany { key: ClassKey, count: usize },
    #[error(
        "`{}` entry {}, `{pattern}`, {reason}",
        key.key(),
        index + 1
    )]
    Pattern {
        key: ClassKey,
        /// The entry's position in the list, from zero.
        index: usize,
        pattern: String,
        reason: PatternError,
    },
}

/// The file classes one `gates.toml` defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClasses {
    test: Vec<FilePattern>,
    build: Vec<FilePattern>,
    other: Vec<FilePattern>,
}

impl FileClasses {
    /// The built-in defaults, for a `gates.toml` that sets no `files` list.
    pub fn defaults() -> Self {
        Self {
            test: parse_static(DEFAULT_TEST),
            build: parse_static(DEFAULT_BUILD),
            other: parse_static(DEFAULT_OTHER),
        }
    }

    /// The classes from `gates.toml`'s `files` table. A list that is `None` keeps
    /// that class's defaults, and a list that is present replaces them, even when it
    /// is empty.
    ///
    /// # Errors
    ///
    /// Returns [`ClassesError`] for the first list that is too long or holds a pattern
    /// the syntax rejects. Nothing is partially applied.
    pub fn new(
        test: Option<&[String]>,
        build: Option<&[String]>,
        other: Option<&[String]>,
    ) -> Result<Self, ClassesError> {
        Ok(Self {
            test: resolve(ClassKey::Test, test, DEFAULT_TEST)?,
            build: resolve(ClassKey::Build, build, DEFAULT_BUILD)?,
            other: resolve(ClassKey::Other, other, DEFAULT_OTHER)?,
        })
    }

    /// The patterns for one class.
    pub fn patterns(&self, key: ClassKey) -> &[FilePattern] {
        match key {
            ClassKey::Test => &self.test,
            ClassKey::Build => &self.build,
            ClassKey::Other => &self.other,
        }
    }

    /// The class of `path`, a repository-relative path as git lists it.
    ///
    /// # Errors
    ///
    /// Returns [`PathError`] when `path` is not a normalized repository-relative path.
    pub fn classify(&self, path: &str) -> Result<FileClass, PathError> {
        let segments = path_segments(path)?;
        if segments.len() > 1 && segments[0].iter().copied().eq(MALEFICA_DIR.chars()) {
            return Ok(FileClass::Other);
        }
        let matches = |patterns: &[FilePattern]| {
            patterns
                .iter()
                .any(|pattern| pattern.matches_segments(&segments))
        };
        Ok(if matches(&self.test) {
            FileClass::Test
        } else if matches(&self.build) {
            FileClass::Build
        } else if matches(&self.other) {
            FileClass::Other
        } else {
            FileClass::Implementation
        })
    }
}

/// Parses a list of patterns fixed at build time.
///
/// # Panics
///
/// Panics when a pattern is rejected. This is a documented invariant, which
/// `AGENTS.md` allows in place of `expect`, as in [`crate::regex_util::compile_static`]:
/// the lists are `&'static str` constants, so a rejected one is a programming error that
/// the first test run catches, never a run-time input. Dropping it instead would
/// silently move files between classes.
fn parse_static(list: &'static [&'static str]) -> Vec<FilePattern> {
    list.iter()
        .map(|source| {
            FilePattern::parse(source)
                .unwrap_or_else(|reason| panic!("invalid default file pattern `{source}` {reason}"))
        })
        .collect()
}

fn resolve(
    key: ClassKey,
    list: Option<&[String]>,
    default: &'static [&'static str],
) -> Result<Vec<FilePattern>, ClassesError> {
    let Some(list) = list else {
        return Ok(parse_static(default));
    };
    if list.len() > MAX_PATTERNS {
        return Err(ClassesError::TooMany {
            key,
            count: list.len(),
        });
    }
    list.iter()
        .enumerate()
        .map(|(index, pattern)| {
            FilePattern::parse(pattern).map_err(|reason| ClassesError::Pattern {
                key,
                index,
                pattern: pattern.clone(),
                reason,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "file_class_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "file_class_prop_tests.rs"]
mod prop_tests;
