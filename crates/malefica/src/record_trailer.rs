//! The `Malefica-Record` commit trailer: a chain head kept in shared history.
//!
//! When the commit check passes, the `commit-msg` hook (#12) adds
//! `Malefica-Record: <chain> <seq> <hash>` to the commit (the evidence-record decision). Once the commit
//! is pushed, rewriting the record afterwards is detectable by anyone who runs
//! `malefica record verify` against the record and that history.

use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

use crate::record_entry::{ChainId, ObjectId};
use crate::record_hash::Sha256Digest;
use crate::record_store::Head;

/// The trailer's key.
pub const TRAILER_KEY: &str = "Malefica-Record";

/// A failure to read trailers from history.
#[derive(Debug, Error)]
pub enum TrailerError {
    /// git could not be run.
    #[error(
        "cannot run git in {}: {source}; Malefica needs git, so check that it is installed and on PATH",
        dir.display()
    )]
    Spawn {
        dir: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// git failed or printed something that is not a commit listing.
    #[error(
        "cannot read commit trailers in {}: {detail}; check that the repository is not damaged with `git fsck`",
        dir.display()
    )]
    Git { dir: PathBuf, detail: String },
}

/// A `Malefica-Record` trailer found in a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrailerHead {
    /// The commit whose message holds the trailer.
    pub commit: ObjectId,
    /// The head it names, or the text that is not a head.
    pub head: Result<Head, String>,
}

impl Head {
    /// The head as a trailer and `record anchor` write it: `<chain> <seq> <hash>`.
    pub fn to_value(&self) -> String {
        format!("{} {} {}", self.chain, self.seq, self.hash)
    }

    /// Reads a head written as `<chain> <seq> <hash>`, with single spaces and a `seq`
    /// without leading zeros, or returns `None`.
    pub fn from_value(text: &str) -> Option<Self> {
        let mut parts = text.split(' ');
        let (Some(chain), Some(seq), Some(hash), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let canonical_seq = seq == "0"
            || (!seq.starts_with('0')
                && !seq.is_empty()
                && seq.bytes().all(|b| b.is_ascii_digit()));
        Some(Self {
            chain: ChainId::parse(chain)?,
            seq: canonical_seq.then(|| seq.parse().ok()).flatten()?,
            hash: Sha256Digest::parse(hash).ok()?,
        })
    }

    /// The trailer line for this head, without a newline.
    pub fn trailer(&self) -> String {
        format!("{TRAILER_KEY}: {}", self.to_value())
    }
}

/// Every `Malefica-Record` trailer in commits reachable from `HEAD`, newest first,
/// or none when the repository has no commits yet.
///
/// # Errors
///
/// Returns [`TrailerError`] when git cannot be run or fails.
pub fn heads_in_history(
    repo_root: &Path,
    git: impl Fn() -> Command,
) -> Result<Vec<TrailerHead>, TrailerError> {
    let run = |args: &[&str]| {
        git()
            .args(args)
            .current_dir(repo_root)
            .output()
            .map_err(|source| TrailerError::Spawn {
                dir: repo_root.to_path_buf(),
                source,
            })
    };
    let failed = |detail: String| TrailerError::Git {
        dir: repo_root.to_path_buf(),
        detail,
    };
    let head = run(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
    if !head.status.success() {
        // `--quiet` makes a missing HEAD exit 1 with no output. Anything else is an error.
        return if head.status.code() == Some(1) && head.stderr.is_empty() {
            Ok(Vec::new())
        } else {
            Err(failed(
                String::from_utf8_lossy(&head.stderr).trim().to_string(),
            ))
        };
    }
    trailers_in(repo_root, "HEAD", git)
}

/// Every `Malefica-Record` trailer in the commits `revisions` names, such as
/// `<base>..<head>`, newest first.
///
/// # Errors
///
/// Returns [`TrailerError`] when git cannot be run or fails.
pub fn trailers_in(
    repo_root: &Path,
    revisions: &str,
    git: impl Fn() -> Command,
) -> Result<Vec<TrailerHead>, TrailerError> {
    let failed = |detail: String| TrailerError::Git {
        dir: repo_root.to_path_buf(),
        detail,
    };
    let format = format!("--format=%H%x00%(trailers:key={TRAILER_KEY},valueonly,unfold)");
    let log = git()
        .args(["log", "-z", format.as_str(), revisions, "--"])
        .current_dir(repo_root)
        .output()
        .map_err(|source| TrailerError::Spawn {
            dir: repo_root.to_path_buf(),
            source,
        })?;
    if !log.status.success() {
        return Err(failed(
            String::from_utf8_lossy(&log.stderr).trim().to_string(),
        ));
    }
    let text = String::from_utf8_lossy(&log.stdout);
    let mut fields = text.split('\0');
    let mut found = Vec::new();
    while let Some(commit) = fields.next() {
        // `-z` ends the output with a separator, which leaves one empty field.
        let commit = commit.trim_start_matches('\n');
        if commit.is_empty() {
            continue;
        }
        let commit = ObjectId::parse(commit)
            .ok_or_else(|| failed(format!("printed {commit:?}, not a commit ID")))?;
        let values = fields.next().unwrap_or_default();
        for value in values.lines().filter(|value| !value.is_empty()) {
            found.push(TrailerHead {
                commit: commit.clone(),
                head: Head::from_value(value).ok_or_else(|| value.to_string()),
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
#[path = "record_trailer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "record_trailer_prop_tests.rs"]
mod prop_tests;
