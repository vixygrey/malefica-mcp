//! What `malefica init` detects: the verify commands and the test template of the
//! languages a project uses (#12 decision 8, decided on #144).
//!
//! Each language is found by a file at the repository root, read through
//! [`RepositoryFs`], so a link is never followed:
//!
//! | Language | Found by | Verify commands | Test template |
//! | :--- | :--- | :--- | :--- |
//! | Rust | `Cargo.toml` | `rust-test`, `rust-lint` | `cargo test --locked {name}` |
//! | Go | `go.mod` | `go-test` | `go test ./... -run {name}` |
//! | Python | a pytest configuration | `python-test` | `python3 -m pytest {file}::{name}` |
//! | JavaScript | `package.json` with a test script | `javascript-test` | `npm test -- {file}` |
//!
//! A pytest configuration is one of pytest's own files: `pytest.ini`, `pyproject.toml`
//! with a `[tool.pytest.ini_options]` table, `setup.cfg` with a `[tool:pytest]` section,
//! `tox.ini` with a `[pytest]` section, or `conftest.py`. The test script `npm init`
//! writes, which only fails, counts as none.
//!
//! Every language found adds its verify commands, in the order above, and the first
//! one found gives the template. Detection only reads files; it never runs a command,
//! so a malicious project cannot make it run anything (the project-trust decision).

use std::path::Path;

use crate::fs_boundary::{FsError, RepositoryFs};

/// The test script `npm init` writes. It fails without running a test.
pub const NPM_PLACEHOLDER: &str = "echo \"Error: no test specified\" && exit 1";

/// A language `init` can detect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Rust,
    Go,
    Python,
    JavaScript,
}

impl Language {
    /// Every language, in the order their commands are written.
    pub const ALL: [Self; 4] = [Self::Rust, Self::Go, Self::Python, Self::JavaScript];

    /// The language's name, which prefixes its commands' names.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Go => "go",
            Self::Python => "python",
            Self::JavaScript => "javascript",
        }
    }

    /// The language's name for people.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Go => "Go",
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
        }
    }

    /// The verify commands, each a name and the command to run.
    pub const fn verify(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Rust => &[
                ("rust-test", "cargo test --locked"),
                ("rust-lint", "cargo clippy --locked -- -D warnings"),
            ],
            Self::Go => &[("go-test", "go test ./...")],
            Self::Python => &[("python-test", "python3 -m pytest")],
            Self::JavaScript => &[("javascript-test", "npm test")],
        }
    }

    /// The test template.
    pub const fn template(self) -> &'static str {
        match self {
            Self::Rust => "cargo test --locked {name}",
            Self::Go => "go test ./... -run {name}",
            Self::Python => "python3 -m pytest {file}::{name}",
            Self::JavaScript => "npm test -- {file}",
        }
    }
}

/// One language found, and the file that showed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub language: Language,
    /// The file at the repository root that showed the language.
    pub file: &'static str,
}

/// What detection found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detected {
    /// Each language found, in the order of [`Language::ALL`].
    pub found: Vec<Found>,
    /// Each file that could not be read or understood, with why. Detection goes on
    /// without it, and `init` shows each one.
    pub notes: Vec<String>,
}

impl Detected {
    /// The verify commands to write, each a name and the command.
    pub fn verify(&self) -> Vec<(&'static str, &'static str)> {
        self.found
            .iter()
            .flat_map(|found| found.language.verify().iter().copied())
            .collect()
    }

    /// The test template to write, from the first language found, or `None` when none
    /// was found.
    pub fn template(&self) -> Option<&'static str> {
        self.found.first().map(|found| found.language.template())
    }
}

/// Detects the languages of the worktree `fs` is open on.
pub fn detect(fs: &RepositoryFs) -> Detected {
    let mut detected = Detected::default();
    for language in Language::ALL {
        if let Some(file) = shown_by(fs, language, &mut detected.notes) {
            detected.found.push(Found { language, file });
        }
    }
    detected
}

/// The root file that shows `language` is used, noting each file that could not be read.
fn shown_by(
    fs: &RepositoryFs,
    language: Language,
    notes: &mut Vec<String>,
) -> Option<&'static str> {
    match language {
        Language::Rust => ["Cargo.toml"]
            .into_iter()
            .find(|file| read(fs, file, notes).is_some()),
        Language::Go => ["go.mod"]
            .into_iter()
            .find(|file| read(fs, file, notes).is_some()),
        Language::Python => pytest_configuration(fs, notes),
        Language::JavaScript => {
            let file = "package.json";
            let bytes = read(fs, file, notes)?;
            match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(package) => package
                    .get("scripts")
                    .and_then(|scripts| scripts.get("test"))
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|script| {
                        !script.trim().is_empty() && script.trim() != NPM_PLACEHOLDER
                    })
                    .then_some(file),
                Err(error) => {
                    notes.push(format!(
                        "`{file}` is not valid JSON ({error}), so it was not read for a test script"
                    ));
                    None
                }
            }
        }
    }
}

/// The first of pytest's own configuration files the root holds.
fn pytest_configuration(fs: &RepositoryFs, notes: &mut Vec<String>) -> Option<&'static str> {
    if read(fs, "pytest.ini", notes).is_some() {
        return Some("pytest.ini");
    }
    if let Some(bytes) = read(fs, "pyproject.toml", notes) {
        let parsed = std::str::from_utf8(&bytes)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                text.parse::<toml::Table>()
                    .map_err(|error| error.message().to_string())
            });
        match parsed {
            Ok(table) => {
                let configured = table
                    .get("tool")
                    .and_then(|tool| tool.get("pytest"))
                    .and_then(|pytest| pytest.get("ini_options"))
                    .is_some();
                if configured {
                    return Some("pyproject.toml");
                }
            }
            Err(error) => notes.push(format!(
                "`pyproject.toml` is not valid TOML ({}), so it was not read for a pytest configuration",
                error.trim_end()
            )),
        }
    }
    for (file, section) in [("setup.cfg", "[tool:pytest]"), ("tox.ini", "[pytest]")] {
        if let Some(bytes) = read(fs, file, notes)
            && String::from_utf8_lossy(&bytes)
                .lines()
                .any(|line| line.trim() == section)
        {
            return Some(file);
        }
    }
    read(fs, "conftest.py", notes).map(|_| "conftest.py")
}

/// The bytes of `file` at the root, or `None` when it is not there. A file that is
/// there but cannot be read, such as a link, is noted and counts as not there.
fn read(fs: &RepositoryFs, file: &str, notes: &mut Vec<String>) -> Option<Vec<u8>> {
    match fs.read(Path::new(file)) {
        Ok(bytes) => Some(bytes),
        Err(FsError::NotFound { .. }) => None,
        Err(error) => {
            notes.push(format!("`{file}` was not read: {error}"));
            None
        }
    }
}

#[cfg(test)]
#[path = "detect_tests.rs"]
mod tests;
