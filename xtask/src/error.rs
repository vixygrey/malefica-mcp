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

    #[error(
        "CARGO_MANIFEST_DIR is not set, so the repository root is unknown; \
         run xtask through `cargo xtask` from inside the repository"
    )]
    NotRunByCargo,

    #[error("cannot read {path:?}: {source}; check that the file exists and is readable")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error(
        "cannot create the directory {path:?}: {source}; check that the repository is writable"
    )]
    CreateDir {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot write {path:?}: {source}; check that the repository is writable")]
    Write {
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

    #[error(
        "{tool} {installed} is installed, but xtask/tools.toml pins {pinned}; \
         run `cargo xtask install-tools`"
    )]
    ToolVersion {
        tool: String,
        installed: String,
        pinned: String,
    },

    #[error(
        "{tool} is not installed, and xtask/tools.toml pins {pinned}; run `cargo xtask install-tools`"
    )]
    ToolMissing { tool: String, pinned: String },

    #[error(
        "the {tool} release file at {url} has SHA-256 {found}, but xtask/tools.toml pins {pinned}; \
         nothing was kept. If the release really changed, find out why before pinning the new digest"
    )]
    DownloadDigest {
        tool: String,
        url: String,
        pinned: String,
        found: String,
    },

    #[error(
        "`{command}` reported problems in a form xtask cannot read: {output}; \
         run the command yourself to see them"
    )]
    UnreadableOutput { command: String, output: String },

    #[error(
        "cannot find where this change starts: `git merge-base {base} HEAD` failed ({detail}); \
         run `git fetch origin main`, and in a shallow clone `git fetch --unshallow`, then run the check again"
    )]
    NoBase { base: &'static str, detail: String },

    #[error(
        "cannot read the dependency cooldown from {path:?}: {reason}; set `registry.global-min-publish-age = \"7 days\"` there"
    )]
    Cooldown { path: PathBuf, reason: String },

    #[error(
        "cannot read the published releases of `{tool}`: {reason}; check the network and run the command again"
    )]
    Registry { tool: String, reason: String },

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
