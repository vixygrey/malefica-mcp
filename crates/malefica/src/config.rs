//! Where the governed repository is, and which paths count as secrets.
//!
//! The repository root comes from git, never from an environment variable or a marker
//! directory: git already knows the worktree a command runs in, and an override would be
//! a setting an agent could change (the evidence-slices decision, rule 2).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use regex::Regex;
use thiserror::Error;

use crate::regex_util::compile_static;

/// A failure to find the repository Malefica governs.
#[derive(Debug, Error)]
pub enum RootError {
    /// Git could not be started.
    #[error(
        "cannot run `git rev-parse --show-toplevel` in {}: {source}; Malefica needs git, so check that it is installed and on PATH",
        dir.display()
    )]
    GitSpawn {
        dir: PathBuf,
        #[source]
        source: io::Error,
    },
    /// The directory is not inside a git worktree.
    #[error(
        "{} is not inside a git worktree ({detail}); run Malefica from the project's directory, in a git repository with a working tree",
        dir.display()
    )]
    NotAWorktree { dir: PathBuf, detail: String },
}

/// The root of the git worktree that contains `dir`.
///
/// # Errors
///
/// Returns [`RootError`] when git cannot run, or `dir` is not inside a worktree, such
/// as outside any repository or inside a bare one.
pub fn repo_root(dir: &Path, git: impl Fn() -> Command) -> Result<PathBuf, RootError> {
    let output = git()
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(dir)
        .output()
        .map_err(|source| RootError::GitSpawn {
            dir: dir.to_path_buf(),
            source,
        })?;
    let toplevel = String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\n')
        .to_string();
    if !output.status.success() || toplevel.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(RootError::NotAWorktree {
            dir: dir.to_path_buf(),
            detail: if stderr.is_empty() {
                "git printed no worktree root".to_string()
            } else {
                stderr
            },
        });
    }
    Ok(PathBuf::from(toplevel))
}

/// The patterns that mark a path as a secret: environment files (`.env` and `.env.*`),
/// PEM files, and any path containing `secret` or `credentials`, in any case.
///
/// A secret path is never read into a tool result, a receipt, or the evidence record,
/// and an agent cannot select one as a test file.
pub fn secret_denylist() -> &'static [Regex] {
    static DENYLIST: OnceLock<Vec<Regex>> = OnceLock::new();
    DENYLIST.get_or_init(|| {
        [
            // `.env` and dotted variants such as `.env.local`, as a whole path segment.
            r"(?i)(^|/)\.env(\.[^/]+)?$",
            // PEM files by extension.
            r"(?i)\.pem$",
            // Any path containing a `secret` marker.
            r"(?i)secret",
            // Any path containing a `credentials` marker.
            r"(?i)credentials",
        ]
        .into_iter()
        .map(compile_static)
        .collect()
    })
}

/// Whether `path` matches the secret denylist.
pub fn is_secret_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    secret_denylist()
        .iter()
        .any(|pattern| pattern.is_match(&text))
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "config_prop_tests.rs"]
mod prop_tests;
