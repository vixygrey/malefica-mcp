//! The TDD test selector, and filling the committed test template with it.
//!
//! The project commits a test template such as `cargo test --locked {name}` in
//! `.malefica/config/gates.toml` (the gates-configuration decision). The agent supplies
//! only a selector: a test file in the repository and an optional test name. The
//! selector is checked against the repository, and each value is single-quoted before
//! it goes into the template, so the agent cannot inject shell syntax into the command
//! Malefica runs.

use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::is_secret_path;
use crate::digest::sha256;

/// The longest test file path, in characters.
pub const MAX_TEST_FILE: usize = 1000;

/// The longest test name, in characters.
pub const MAX_TEST_NAME: usize = 500;

/// A checked test selector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestSelector {
    /// The test file, relative to the repository root.
    pub file: String,
    /// The test name, when the call gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A selector or template Malefica will not run.
#[derive(Debug, Error)]
pub enum SelectorError {
    #[error("`test_file` must be 1 to {MAX_TEST_FILE} characters; pass the path of the test file")]
    FileLength,
    #[error(
        "`test_file` must not contain control characters; pass the test file's path as plain text"
    )]
    FileControl,
    #[error(
        "`test_file` must be a path inside the repository, but it was `{file}`; pass a path relative to the repository root"
    )]
    FileOutside { file: String },
    #[error("`test_file` names a secret path, `{file}`; select the test file, not a secret")]
    FileSecret { file: String },
    #[error("cannot resolve the repository root {}: {source}; run Malefica inside the repository", root.display())]
    Root {
        root: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "`test_file` does not exist: `{file}`; create the test first, or pass the path of an existing test file"
    )]
    FileMissing { file: String },
    #[error(
        "`test_file` resolves outside the repository: `{file}`; select a test file inside the repository, not a link out of it"
    )]
    FileResolvesOutside { file: String },
    #[error("`test_file` is not a file: `{file}`; pass a test file, not a directory")]
    NotAFile { file: String },
    #[error(
        "`test_name` must be 1 to {MAX_TEST_NAME} characters; pass the test's name, or leave it out"
    )]
    NameLength,
    #[error("`test_name` must not contain control characters; pass the test's name as plain text")]
    NameControl,
    #[error(
        "the `test.template` in .malefica/config/gates.toml contains neither `{{file}}` nor `{{name}}`, so it would not run only the selected test; ask the maintainer to fix the template"
    )]
    TemplateNoPlaceholder,
    #[error(
        "the `test.template` uses `{{name}}`, so the call must give `test_name`; pass the name of the test to run"
    )]
    TemplateNeedsName,
    #[error("cannot read `{file}`: {source}; check that the test file is readable")]
    Read {
        file: String,
        #[source]
        source: io::Error,
    },
}

impl TestSelector {
    /// Checks a selector against the repository at `repo_root`.
    ///
    /// The file must be a path relative to the repository root, to an existing regular
    /// file that is inside the root after symbolic links resolve, and neither the path
    /// nor what it resolves to may be a secret. The name, when given, must be 1 to
    /// [`MAX_TEST_NAME`] characters. Neither value may hold control characters.
    ///
    /// # Errors
    ///
    /// Returns [`SelectorError`] naming the rejected value.
    pub fn validate(
        repo_root: &Path,
        file: &str,
        name: Option<&str>,
    ) -> Result<Self, SelectorError> {
        if !(1..=MAX_TEST_FILE).contains(&file.chars().count()) {
            return Err(SelectorError::FileLength);
        }
        if file.chars().any(char::is_control) {
            return Err(SelectorError::FileControl);
        }
        let relative = Path::new(file);
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
        {
            return Err(SelectorError::FileOutside {
                file: file.to_string(),
            });
        }
        if is_secret_path(relative) {
            return Err(SelectorError::FileSecret {
                file: file.to_string(),
            });
        }
        let root = std::fs::canonicalize(repo_root).map_err(|source| SelectorError::Root {
            root: repo_root.to_path_buf(),
            source,
        })?;
        let resolved = std::fs::canonicalize(repo_root.join(relative)).map_err(|_| {
            SelectorError::FileMissing {
                file: file.to_string(),
            }
        })?;
        let Ok(inside) = resolved.strip_prefix(&root) else {
            return Err(SelectorError::FileResolvesOutside {
                file: file.to_string(),
            });
        };
        if is_secret_path(inside) {
            return Err(SelectorError::FileSecret {
                file: file.to_string(),
            });
        }
        if !resolved.is_file() {
            return Err(SelectorError::NotAFile {
                file: file.to_string(),
            });
        }
        if let Some(name) = name {
            if !(1..=MAX_TEST_NAME).contains(&name.chars().count()) {
                return Err(SelectorError::NameLength);
            }
            if name.chars().any(char::is_control) {
                return Err(SelectorError::NameControl);
            }
        }
        Ok(Self {
            file: file.to_string(),
            name: name.map(str::to_string),
        })
    }

    /// Fills `template`, replacing `{file}` and `{name}` with shell-quoted values.
    ///
    /// # Errors
    ///
    /// Returns [`SelectorError`] when the template has neither placeholder, or uses
    /// `{name}` when the selector has no test name.
    pub fn render(&self, template: &str) -> Result<String, SelectorError> {
        let uses_file = template.contains("{file}");
        let uses_name = template.contains("{name}");
        if !uses_file && !uses_name {
            return Err(SelectorError::TemplateNoPlaceholder);
        }
        let mut rendered = template.replace("{file}", &shell_quote(&self.file));
        if uses_name {
            let Some(name) = &self.name else {
                return Err(SelectorError::TemplateNeedsName);
            };
            rendered = rendered.replace("{name}", &shell_quote(name));
        }
        Ok(rendered)
    }

    /// The SHA-256 of the test file's current bytes.
    ///
    /// # Errors
    ///
    /// Returns [`SelectorError::Read`] when the file cannot be read.
    pub fn file_sha256(&self, repo_root: &Path) -> Result<String, SelectorError> {
        std::fs::read(repo_root.join(&self.file))
            .map(|bytes| sha256(&bytes))
            .map_err(|source| SelectorError::Read {
                file: self.file.clone(),
                source,
            })
    }
}

/// Quotes `value` for `/bin/sh` so it is one literal word.
pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
#[path = "test_selector_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "test_selector_prop_tests.rs"]
mod prop_tests;
