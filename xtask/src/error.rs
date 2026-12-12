//! Errors that stop a check from running at all, as opposed to findings it reports.

use std::path::PathBuf;

/// A failure to run a check. Each variant says what happened, why, and what to do.
#[derive(Debug, thiserror::Error)]
pub enum XtaskError {
    #[error("unknown arguments `{got}`; {usage}")]
    Usage { got: String, usage: &'static str },

    #[error(
        "cannot find the workspace root above {manifest_dir:?}; \
         run xtask through `cargo xtask` from inside the repository"
    )]
    NoWorkspaceRoot { manifest_dir: PathBuf },

    #[error("cannot read {path:?}: {source}; check that the file exists and is readable")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("invalid tool pins in {path:?}: {reason}; fix xtask/tools.toml")]
    ToolPins { path: PathBuf, reason: String },

    #[error("cannot run `{command}`: {source}; check that it is installed and on PATH")]
    Spawn {
        command: String,
        source: std::io::Error,
    },

    #[error("`{command}` failed ({status}); read its output above, then run the command again")]
    CommandFailed { command: String, status: String },

    #[error("invalid built-in pattern `{pattern}`: {source}; this is a bug in xtask")]
    Pattern {
        pattern: &'static str,
        source: regex::Error,
    },
}

/// Compiles one of xtask's own patterns, reporting a typed error instead of panicking.
pub fn pattern(pattern: &'static str) -> Result<regex::Regex, XtaskError> {
    regex::Regex::new(pattern).map_err(|source| XtaskError::Pattern { pattern, source })
}

/// Reads a file to a string, reporting which file failed.
pub fn read(path: &std::path::Path) -> Result<String, XtaskError> {
    std::fs::read_to_string(path).map_err(|source| XtaskError::Read {
        path: path.to_path_buf(),
        source,
    })
}
