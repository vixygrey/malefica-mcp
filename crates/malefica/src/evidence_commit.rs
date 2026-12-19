//! `malefica evidence commit`: puts the record's new entries into a commit of their own
//! (the git-only decision; #12 decision 7).
//!
//! It slices every entry no staged slice holds yet, under the same rules as the
//! `pre-commit` hook (the slice-disclosure decision), and commits only `.malefica/evidence/` with
//! `git commit`, with the `Malefica-Record` trailer when the base asks for one. Other
//! staged changes stay staged and out of the commit, no file outside
//! `.malefica/evidence/` is touched, and no existing commit is rewritten. It is the evidence-slices decision's
//! "one more commit after a rebase", and the commit that follows committing first and
//! verifying after (the slice-disclosure decision).

use std::process::Command;

use thiserror::Error;

use crate::commit_hooks::{self, HookError, Repository};
use crate::committed_config::head_commit;
use crate::rules_config::Share;
use crate::slice::EVIDENCE_DIR;

/// The message an evidence commit gets when none is given.
pub const DEFAULT_MESSAGE: &str = "chore: add Malefica evidence slices";

/// What `evidence commit` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceCommit {
    /// It made this commit, holding these new slices.
    Committed { commit: String, slices: Vec<String> },
    /// It made no commit, for this reason.
    Nothing { reason: String },
}

/// An evidence commit that could not be made.
#[derive(Debug, Error)]
pub enum EvidenceError {
    #[error(
        "the repository has no commits yet, so there is no evidence to commit on top of; make the first commit, then run `malefica evidence commit`"
    )]
    NoCommits,
    #[error("{0}")]
    Hook(#[from] HookError),
    #[error(
        "`git commit` did not make the evidence commit: {detail}; fix what it says, then run `malefica evidence commit` again"
    )]
    Commit { detail: String },
}

/// Slices the record's new entries and commits only `.malefica/evidence/`, with
/// `message`, or [`DEFAULT_MESSAGE`].
///
/// # Errors
///
/// Returns [`EvidenceError`] before the first commit, when the settings, the record, or
/// git fails, or when `git commit` refuses.
pub fn evidence_commit<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
    message: Option<&str>,
) -> Result<EvidenceCommit, EvidenceError> {
    let Some(store) = repo.store else {
        return Err(EvidenceError::NoCommits);
    };
    if head_commit(repo.root, repo.git)
        .map_err(HookError::from)?
        .is_none()
    {
        return Err(EvidenceError::NoCommits);
    }
    let Some(settings) = commit_hooks::settings(repo, store)? else {
        return Ok(EvidenceCommit::Nothing {
            reason: "the base has no `.malefica/config/` yet, so there is no evidence to commit; merge the settings first".to_string(),
        });
    };
    let evidence = settings.rules.evidence();
    if evidence.share != Share::Commit {
        return Ok(EvidenceCommit::Nothing {
            reason: "the base's rules share no slices (`evidence.share = \"none\"`), so there is no evidence to commit".to_string(),
        });
    }
    let slices = commit_hooks::stage_slices(repo, &settings)?;
    let prefix = format!("{EVIDENCE_DIR}/");
    let pending = commit_hooks::git_bytes(
        repo,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "HEAD",
            "--",
            &prefix,
        ],
    )?;
    if commit_hooks::paths(&pending).next().is_none() {
        return Ok(EvidenceCommit::Nothing {
            reason: "every entry of this worktree's record is already in a committed slice"
                .to_string(),
        });
    }
    let entries = repo.record.read_entries().map_err(HookError::from)?;
    let trailer = if evidence.commit_trailer {
        commit_hooks::trailer_head(repo, &entries, Share::Commit)?.map(|head| head.trailer())
    } else {
        None
    };
    let message = message.unwrap_or(DEFAULT_MESSAGE);
    let mut args = vec!["commit", "-q", "-m", message];
    if let Some(trailer) = &trailer {
        args.extend(["--trailer", trailer.as_str()]);
    }
    // A pathspec makes this a partial commit of `.malefica/evidence/` alone, so other
    // staged changes stay staged and out of it.
    args.extend(["--", prefix.as_str()]);
    let output = (repo.git)()
        .args(&args)
        .current_dir(repo.root)
        .output()
        .map_err(|error| EvidenceError::Commit {
            detail: error.to_string(),
        })?;
    if !output.status.success() {
        return Err(EvidenceError::Commit {
            detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    let commit = head_commit(repo.root, repo.git)
        .map_err(HookError::from)?
        .ok_or(EvidenceError::NoCommits)?;
    Ok(EvidenceCommit::Committed { commit, slices })
}

#[cfg(test)]
#[path = "evidence_commit_tests.rs"]
pub(crate) mod tests;
