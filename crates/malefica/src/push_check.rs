//! The push check, `malefica hook pre-push`: the pull request check's rules, applied
//! to the commits being pushed before they leave the machine (ADR-0013 section 2, kept
//! by ADR-0020; #12 decision 6).
//!
//! git gives the hook one line per ref being pushed, `<local ref> <local commit>
//! <remote ref> <remote commit>`. Each branch's pushed commit is judged by
//! [`pr_check::check`] against the chosen base, as the evidence workflow will judge the
//! pull request: its final code must be observed by a passing run that a slice in the
//! pushed commits discloses. That catches what `--no-verify`, a tool that skips git
//! hooks, or a rebase let through at commit time.
//!
//! Deleting a ref pushes no code, and a tag names code a branch already carries, so
//! neither is judged. With no base chosen, a branch is judged against the commit the
//! remote has for it; a new branch then has nothing to be judged against, and the hook
//! says so.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::base_ref::{BaseError, ResolvedBase, current_base};
use crate::pr_check::{self, CheckError, Verdict};
use crate::repository_state::RepositoryStore;

/// One ref git is about to push.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Push {
    /// The local ref, such as `refs/heads/work`, or `(delete)`.
    pub local_ref: String,
    /// The commit pushed, or all zeros for a deletion.
    pub local: String,
    /// The ref it updates on the remote.
    pub remote_ref: String,
    /// The commit the remote has, or all zeros for a new ref.
    pub remote: String,
}

/// What the push check decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushVerdict {
    /// The push may go ahead. Each note says what was not judged, and why.
    Allowed { notes: Vec<String> },
    /// The push is refused. Each report says what failed for one pushed commit.
    Refused { reports: Vec<String> },
}

/// A push the check cannot judge, so the hook must refuse it.
#[derive(Debug, Error)]
pub enum PushError {
    #[error(
        "git gave `malefica hook pre-push` a line it cannot read, `{line}`; run the hook only from git, which writes `<local ref> <local commit> <remote ref> <remote commit>` lines"
    )]
    Input { line: String },
    #[error("{0}")]
    Base(#[from] BaseError),
    #[error("{0}")]
    Check(#[from] CheckError),
    #[error("cannot write the report: {0}")]
    Report(#[from] std::fmt::Error),
}

/// Reads the lines git writes to the `pre-push` hook.
///
/// # Errors
///
/// Returns [`PushError::Input`] for a line that is not four fields, or names a commit
/// that is not an object ID.
pub fn parse_pushes(input: &str) -> Result<Vec<Push>, PushError> {
    input
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.split(' ').collect();
            match fields.as_slice() {
                [local_ref, local, remote_ref, remote]
                    if is_object_id(local) && is_object_id(remote) =>
                {
                    Ok(Push {
                        local_ref: (*local_ref).to_string(),
                        local: (*local).to_string(),
                        remote_ref: (*remote_ref).to_string(),
                        remote: (*remote).to_string(),
                    })
                }
                _ => Err(PushError::Input {
                    line: line.to_string(),
                }),
            }
        })
        .collect()
}

/// Whether `text` is a full SHA-1 or SHA-256 object ID in lowercase hexadecimal.
fn is_object_id(text: &str) -> bool {
    (text.len() == 40 || text.len() == 64)
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether `id` is git's all-zeros ID, for a ref that does not exist on one side.
fn is_zero(id: &str) -> bool {
    id.bytes().all(|byte| byte == b'0')
}

/// One commit to judge, and the base to judge it against.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Target {
    base: String,
    head: String,
}

/// Judges each pushed branch against the chosen base, or, with no base chosen, against
/// the commit the remote has for it. `store` is `None` before the first commit, when
/// nothing can be pushed.
///
/// # Errors
///
/// Returns [`PushError`] when the base cannot be resolved or a commit cannot be judged.
pub fn check_pushes<G: Fn() -> Command + Copy>(
    root: &Path,
    store: Option<&RepositoryStore<'_>>,
    pushes: &[Push],
    git: G,
) -> Result<PushVerdict, PushError> {
    let Some(store) = store else {
        return Ok(PushVerdict::Allowed { notes: Vec::new() });
    };
    let resolved = current_base(root, store, git)?;
    let mut notes = Vec::new();
    let mut targets = BTreeSet::new();
    for push in pushes {
        if is_zero(&push.local) || !push.local_ref.starts_with("refs/heads/") {
            continue;
        }
        let base = match &resolved {
            ResolvedBase::Ref { commit, .. } => commit.as_str().to_string(),
            ResolvedBase::NoBase if !is_zero(&push.remote) => push.remote.clone(),
            ResolvedBase::NoBase => {
                notes.push(format!(
                    "{} is a new branch on the remote and no base is chosen, so there is nothing to judge it against; choose a base with `malefica trust --base` to have pushes checked",
                    push.remote_ref
                ));
                continue;
            }
        };
        targets.insert(Target {
            base,
            head: push.local.clone(),
        });
    }
    let mut reports = Vec::new();
    for target in targets {
        judge(root, &target, git, &mut reports)?;
    }
    if reports.is_empty() {
        Ok(PushVerdict::Allowed { notes })
    } else {
        Ok(PushVerdict::Refused { reports })
    }
}

/// Judges one commit, as `pr_check::check`, and adds a report when it fails.
fn judge<G: Fn() -> Command + Copy>(
    root: &Path,
    target: &Target,
    git: G,
    reports: &mut Vec<String>,
) -> Result<(), PushError> {
    match pr_check::check(root, &target.base, &target.head, git)? {
        Verdict::NotInUse { .. } => {}
        Verdict::Adoption(adoption) if adoption.passed() => {}
        Verdict::Adoption(adoption) => reports.push(adoption.report()?),
        Verdict::Judged(judgement) if judgement.passed() => {}
        Verdict::Judged(judgement) => reports.push(judgement.report()?),
    }
    Ok(())
}

/// What to do when the push check refuses, after its reports.
pub const NEXT_STEP: &str = "The push is refused, because the pull request check would fail it. Run the verify gate on the code being pushed, then `malefica evidence commit`, then push again.";

#[cfg(test)]
#[path = "push_check_tests.rs"]
mod tests;
