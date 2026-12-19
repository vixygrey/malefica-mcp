//! Signed settings on the way to a new base (the settings-from-the-base decision, #12
//! decision 12).
//!
//! When the base moves forward, every commit between the last accepted base and the new
//! one that changes `.malefica/config/` must carry a signature git verifies against the
//! allowed-signers file its parent's settings name, whenever its parent's settings set
//! `settings.signed_by`. Checking against the parent means a commit cannot add the key
//! that signs it, and that a commit which turns `signed_by` off must still be signed,
//! while one that turns it on need not be.
//!
//! A merge commit changes the settings only where it differs from every parent, as
//! `git diff-tree -c` shows, so a merge that brings in a signed settings commit from a
//! side branch needs no signature of its own, as in the pull request check. A merge
//! that resolves a conflict in the settings is judged by its first parent's.

use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::committed_config::{CONFIG_DIR, ConfigReadError, read_at};
use crate::record_entry::ObjectId;
use crate::settings_signature::{self, Signature, SignatureError};

/// A history Malefica could not check, so the base must not be accepted.
#[derive(Debug, Error)]
pub enum HistoryError {
    #[error("{0}")]
    Config(#[from] ConfigReadError),
    #[error("{0}")]
    Signature(#[from] SignatureError),
    #[error("`git {args}` failed: {detail}; check that git works in this repository")]
    Git { args: String, detail: String },
}

/// Every problem with the settings commits after `accepted` up to `commit`, each
/// naming the commit and what to do. None when every settings commit that needs a
/// signature has one git verifies.
///
/// # Errors
///
/// Returns [`HistoryError`] when git fails, or a commit's settings or signature cannot
/// be read.
pub fn unsigned_settings_commits<G: Fn() -> Command>(
    repo_root: &Path,
    accepted: &ObjectId,
    commit: &ObjectId,
    git: &G,
) -> Result<Vec<String>, HistoryError> {
    let range = format!("{accepted}..{commit}");
    let listing = run(
        repo_root,
        git,
        &["rev-list", "--reverse", "--topo-order", "--parents", &range],
    )?;
    let mut problems = Vec::new();
    for line in String::from_utf8_lossy(&listing).lines() {
        let ids: Vec<ObjectId> = line
            .split_whitespace()
            .map(|id| {
                ObjectId::parse(id).ok_or_else(|| HistoryError::Git {
                    args: format!("rev-list {range}"),
                    detail: format!("printed {id:?}, not a commit ID"),
                })
            })
            .collect::<Result<_, _>>()?;
        let Some((changed, parents)) = ids.split_first() else {
            continue;
        };
        if !changes_settings(repo_root, git, changed, parents.len())? {
            continue;
        }
        // A root commit has no parent whose settings could ask for a signature.
        let Some(parent) = parents.first() else {
            continue;
        };
        if let Some(problem) = problem(repo_root, git, changed, parent)? {
            problems.push(problem);
        }
    }
    Ok(problems)
}

/// Whether `commit` changes `.malefica/config/`: against its parent, against nothing
/// for a root commit, and against every parent for a merge.
fn changes_settings<G: Fn() -> Command>(
    repo_root: &Path,
    git: &G,
    commit: &ObjectId,
    parents: usize,
) -> Result<bool, HistoryError> {
    let prefix = format!("{CONFIG_DIR}/");
    let mut args = vec!["diff-tree", "--no-commit-id", "--name-only", "-r", "-z"];
    match parents {
        0 => args.push("--root"),
        1 => {}
        _ => args.push("-c"),
    }
    args.extend([commit.as_str(), "--", prefix.as_str()]);
    let output = run(repo_root, git, &args)?;
    Ok(output.iter().any(|byte| *byte != 0))
}

/// What is wrong with the settings commit `commit`, judged by `parent`'s settings, or
/// `None` when it needs no signature or has one git verifies.
fn problem<G: Fn() -> Command>(
    repo_root: &Path,
    git: &G,
    commit: &ObjectId,
    parent: &ObjectId,
) -> Result<Option<String>, HistoryError> {
    let Some(config) = read_at(repo_root, parent.as_str(), git)? else {
        // Before the settings exist, nothing asks for a signature.
        return Ok(None);
    };
    let rules = match config.settings() {
        Ok((_, rules)) => rules,
        Err(reason) => {
            return Ok(Some(format!(
                "settings commit {commit} follows settings that cannot be read ({reason}), so whether it must be signed cannot be decided"
            )));
        }
    };
    let Some(signers_path) = rules.signed_by() else {
        return Ok(None);
    };
    let below = signers_path
        .strip_prefix(&format!("{CONFIG_DIR}/"))
        .unwrap_or(signers_path);
    let signers = config.files.get(below).cloned().unwrap_or_default();
    let detail = match settings_signature::verify(repo_root, commit, &signers, git)? {
        Signature::Verified => return Ok(None),
        Signature::Unsigned => "is not signed".to_string(),
        Signature::NotSsh => {
            "is signed, but not with SSH, so the allowed-signers file cannot decide".to_string()
        }
        Signature::Rejected { detail } => {
            format!("has a signature git did not verify against {signers_path} ({detail})")
        }
    };
    Ok(Some(format!(
        "settings commit {commit} {detail}, and its parent's settings require a key {signers_path} lists"
    )))
}

fn run<G: Fn() -> Command>(
    repo_root: &Path,
    git: &G,
    args: &[&str],
) -> Result<Vec<u8>, HistoryError> {
    let failed = |detail: String| HistoryError::Git {
        args: args.join(" "),
        detail,
    };
    let output = git()
        .args(args)
        .current_dir(repo_root)
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        return Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(output.stdout)
}

#[cfg(test)]
#[path = "settings_history_tests.rs"]
mod tests;
