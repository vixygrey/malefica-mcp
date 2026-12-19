//! Resolving the base the developer chose, and checking that it only moved forward
//! (the settings-from-the-base decision).
//!
//! The base is a remote-tracking ref, read as it was last fetched; Malefica never
//! fetches. Each time it is used, it must still exist, and its commit must be the last
//! one accepted or descend from it, as a protected branch only ever moves forward. A
//! base that moved forward is accepted at once. One that does not descend from the last
//! accepted commit, as a rewritten ref would not, is refused until a person confirms it
//! with `malefica trust --base`.
//!
//! The check that every settings commit on the way is signed, when `rules.toml` sets
//! `settings.signed_by`, belongs with the `rules.toml` schema (#12).

use std::path::Path;
use std::process::{Command, Output};

use thiserror::Error;

use crate::base_config::Base;
use crate::record_entry::ObjectId;
use crate::repository_state::{BaseChoice, REMOTE_REF_PREFIX, RepositoryStore, StateError};
use crate::settings_history::{HistoryError, unsigned_settings_commits};

/// The base to read settings from, resolved to a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedBase {
    /// A remote-tracking ref at a commit.
    Ref {
        /// The full ref name.
        name: String,
        /// The commit it points to now.
        commit: ObjectId,
    },
    /// No base: settings come from `HEAD`.
    NoBase,
}

impl ResolvedBase {
    /// The base in the form [`crate::base_config::load`] takes.
    pub fn as_base(&self) -> Base<'_> {
        match self {
            Self::Ref { name, commit } => Base::Ref {
                name: short_name(name),
                commit: commit.as_str(),
            },
            Self::NoBase => Base::NoBase,
        }
    }
}

/// The name people know a remote-tracking ref by: `origin/main` for
/// `refs/remotes/origin/main`.
pub fn short_name(name: &str) -> &str {
    name.strip_prefix(REMOTE_REF_PREFIX).unwrap_or(name)
}

/// A base Malefica will not use, so nothing may run or be judged (the
/// settings-from-the-base decision: the checks fail closed).
#[derive(Debug, Error)]
pub enum BaseError {
    #[error(
        "no base branch is chosen for this repository, and Malefica reads its settings from it; run `malefica trust` in a terminal to choose one"
    )]
    NotChosen,
    #[error(
        "the base `{}` no longer exists; run `git fetch` to bring it back, or choose another base with `malefica trust --base`",
        short_name(name)
    )]
    Missing { name: String },
    #[error(
        "the base `{}` moved from {accepted} to {commit}, which does not descend from it, as a rewritten branch would not; if the change is expected, confirm the new base with `malefica trust --base`",
        short_name(name)
    )]
    NotDescendant {
        name: String,
        accepted: ObjectId,
        commit: ObjectId,
    },
    #[error(
        "the last accepted commit of the base `{}`, {accepted}, is no longer in this repository, so Malefica cannot check that the base only moved forward; confirm the base with `malefica trust --base`",
        short_name(name)
    )]
    AcceptedMissing { name: String, accepted: ObjectId },
    #[error(
        "the base `{}` moved from {accepted} to {commit}, and its settings history does not hold: {}. The base stays at {accepted}, and nothing runs or is judged until this is settled: if a person made these settings changes, confirm the new base with `malefica trust --base` in a terminal",
        short_name(name),
        problems.join("; ")
    )]
    UnsignedSettings {
        name: String,
        accepted: ObjectId,
        commit: ObjectId,
        problems: Vec<String>,
    },
    #[error("{0}")]
    History(#[from] HistoryError),
    #[error(
        "`{name}` is not a remote-tracking ref; choose a ref under refs/remotes/, such as `origin/main`, because a branch the agent can commit or push to cannot be the base"
    )]
    NotRemote { name: String },
    #[error(
        "`git {args}` failed in {}: {detail}; check that git works in this repository",
        dir.display()
    )]
    Git {
        args: String,
        dir: std::path::PathBuf,
        detail: String,
    },
    #[error("{0}")]
    State(#[from] StateError),
}

/// Resolves the base `store` keeps, accepting it when it moved forward.
///
/// # Errors
///
/// Returns [`BaseError`] when no base is chosen, the ref is gone, its commit does not
/// descend from the last accepted one, or git or the state file fails.
pub fn current_base(
    repo_root: &Path,
    store: &RepositoryStore<'_>,
    git: impl Fn() -> Command,
) -> Result<ResolvedBase, BaseError> {
    let (name, accepted) = match store.read()?.base {
        None => return Err(BaseError::NotChosen),
        Some(BaseChoice::NoBase) => return Ok(ResolvedBase::NoBase),
        Some(BaseChoice::Ref { name, accepted }) => (name, accepted),
    };
    let commit = check_forward(repo_root, &name, &accepted, &git)?;
    if commit != accepted {
        // Signed settings protect the base locally too (the settings-from-the-base
        // decision).
        let problems = unsigned_settings_commits(repo_root, &accepted, &commit, &git)?;
        if !problems.is_empty() {
            return Err(BaseError::UnsignedSettings {
                name,
                accepted,
                commit,
                problems,
            });
        }
        // Accept the new commit, unless another command changed the base meanwhile:
        // then check again from what it accepted.
        let changed = store.update(|state| match &state.base {
            Some(BaseChoice::Ref {
                name: stored,
                accepted: stored_accepted,
            }) if stored == &name && stored_accepted == &accepted => {
                state.base = Some(BaseChoice::Ref {
                    name: name.clone(),
                    accepted: commit.clone(),
                });
                false
            }
            _ => true,
        })?;
        if changed {
            return current_base(repo_root, store, git);
        }
    }
    Ok(ResolvedBase::Ref { name, commit })
}

/// How a base ref stands against the last commit accepted for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// It still points to the accepted commit.
    Current,
    /// It moved to a commit that descends from the accepted one.
    MovedForward(ObjectId),
    /// It moved to a commit that does not descend from the accepted one.
    Rewritten(ObjectId),
    /// The accepted commit is no longer in the repository.
    AcceptedMissing(ObjectId),
}

/// How the ref `name` stands against `accepted`, reading only.
///
/// # Errors
///
/// Returns [`BaseError`] when the ref is not a remote-tracking ref, is missing, or git
/// fails.
pub fn standing(
    repo_root: &Path,
    name: &str,
    accepted: &ObjectId,
    git: &impl Fn() -> Command,
) -> Result<Standing, BaseError> {
    let commit = resolve_ref(repo_root, name, git)?;
    if &commit == accepted {
        return Ok(Standing::Current);
    }
    let accepted_spec = format!("{accepted}^{{commit}}");
    let exists = run(repo_root, git, &["cat-file", "-e", accepted_spec.as_str()])?;
    if !exists.status.success() {
        return Ok(Standing::AcceptedMissing(commit));
    }
    let args = [
        "merge-base",
        "--is-ancestor",
        accepted.as_str(),
        commit.as_str(),
    ];
    let output = run(repo_root, git, &args)?;
    match output.status.code() {
        Some(0) => Ok(Standing::MovedForward(commit)),
        Some(1) => Ok(Standing::Rewritten(commit)),
        _ => Err(git_failed(repo_root, &args, &output)),
    }
}

/// The commit `name` points to, when it is `accepted` or descends from it.
fn check_forward(
    repo_root: &Path,
    name: &str,
    accepted: &ObjectId,
    git: &impl Fn() -> Command,
) -> Result<ObjectId, BaseError> {
    match standing(repo_root, name, accepted, git)? {
        Standing::Current => Ok(accepted.clone()),
        Standing::MovedForward(commit) => Ok(commit),
        Standing::Rewritten(commit) => Err(BaseError::NotDescendant {
            name: name.to_string(),
            accepted: accepted.clone(),
            commit,
        }),
        Standing::AcceptedMissing(_) => Err(BaseError::AcceptedMissing {
            name: name.to_string(),
            accepted: accepted.clone(),
        }),
    }
}

/// The commit a remote-tracking ref points to.
///
/// # Errors
///
/// Returns [`BaseError::NotRemote`] for a name outside `refs/remotes/`,
/// [`BaseError::Missing`] when the ref does not exist, and [`BaseError::Git`] when git
/// fails.
pub fn resolve_ref(
    repo_root: &Path,
    name: &str,
    git: &impl Fn() -> Command,
) -> Result<ObjectId, BaseError> {
    if !name.starts_with(REMOTE_REF_PREFIX) || short_name(name).is_empty() {
        return Err(BaseError::NotRemote {
            name: name.to_string(),
        });
    }
    // The full name, which starts with `refs/`, can never be read as an option.
    let spec = format!("{name}^{{commit}}");
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        spec.as_str(),
    ];
    let output = run(repo_root, git, &args)?;
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return Err(BaseError::Missing {
            name: name.to_string(),
        });
    }
    if !output.status.success() {
        return Err(git_failed(repo_root, &args, &output));
    }
    let printed = String::from_utf8_lossy(&output.stdout).trim().to_string();
    ObjectId::parse(&printed).ok_or_else(|| BaseError::Git {
        args: args.join(" "),
        dir: repo_root.to_path_buf(),
        detail: format!("printed {printed:?}, not a commit ID"),
    })
}

/// The base to propose: the ref `refs/remotes/origin/HEAD` points to, if it is set.
///
/// # Errors
///
/// Returns [`BaseError::Git`] when git fails.
pub fn proposed_base(
    repo_root: &Path,
    git: impl Fn() -> Command,
) -> Result<Option<String>, BaseError> {
    let args = ["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"];
    let output = run(repo_root, &git, &args)?;
    match output.status.code() {
        Some(0) => {
            let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
            Ok(name.starts_with(REMOTE_REF_PREFIX).then_some(name))
        }
        // Not a symbolic ref, or not there.
        Some(1) => Ok(None),
        _ => Err(git_failed(repo_root, &args, &output)),
    }
}

/// Every remote-tracking ref a person could choose as the base, sorted, without the
/// symbolic `HEAD` refs.
///
/// # Errors
///
/// Returns [`BaseError::Git`] when git fails.
pub fn remote_refs(repo_root: &Path, git: impl Fn() -> Command) -> Result<Vec<String>, BaseError> {
    let args = [
        "for-each-ref",
        "--format=%(refname)%00%(symref)",
        REMOTE_REF_PREFIX,
    ];
    let output = run(repo_root, &git, &args)?;
    if !output.status.success() {
        return Err(git_failed(repo_root, &args, &output));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut refs: Vec<String> = text
        .lines()
        .filter_map(|line| line.split_once('\0'))
        .filter(|(_, symref)| symref.is_empty())
        .map(|(name, _)| name.to_string())
        .collect();
    refs.sort();
    Ok(refs)
}

fn run(repo_root: &Path, git: &impl Fn() -> Command, args: &[&str]) -> Result<Output, BaseError> {
    git()
        .args(args)
        .current_dir(repo_root)
        .output()
        .map_err(|error| BaseError::Git {
            args: args.join(" "),
            dir: repo_root.to_path_buf(),
            detail: format!(
                "{error}; Malefica needs git, so check that it is installed and on PATH"
            ),
        })
}

fn git_failed(repo_root: &Path, args: &[&str], output: &Output) -> BaseError {
    BaseError::Git {
        args: args.join(" "),
        dir: repo_root.to_path_buf(),
        detail: format!(
            "{}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ),
    }
}

#[cfg(test)]
#[path = "base_ref_tests.rs"]
mod tests;
