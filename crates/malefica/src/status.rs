//! One call's orientation for an agent: trust, the base, pending settings, open cycles,
//! the gate queue, and whether Malefica's git hooks run (the verification-and-provenance-layer decision and the evidence-slices decision rule 4,
//! decided on #13 and #12).
//!
//! Status only reads. It does not accept a base that moved forward, as a run would, and
//! it does not clear abandoned queue tickets.

use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::base_config::{Base, Pending, SettingsError, load};
use crate::base_ref::{BaseError, Standing, short_name, standing};
use crate::command_set::{CommandSet, CommandSetError};
use crate::fs_boundary::RepositoryFs;
use crate::gate_queue::{QueueError, held};
use crate::hook_status::{HookStatus, HookStatusError, hook_status};
use crate::record_entry::ObjectId;
use crate::record_hash::Sha256Digest;
use crate::record_query::{CycleState, open_cycles};
use crate::record_store::{Record, RecordError};
use crate::repository_state::{BaseChoice, RepositoryStore, StateError};

/// Where the settings come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseStatus {
    /// No base is chosen yet, so nothing can run.
    NotChosen,
    /// No base: settings come from `HEAD`.
    NoBase,
    /// A remote-tracking ref.
    Ref {
        /// Its short name, such as `origin/main`.
        name: String,
        /// The last commit accepted for it.
        accepted: ObjectId,
        /// How it stands against that commit, or `None` when the ref is gone.
        standing: Option<Standing>,
    },
}

/// What the settings at the base allow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsStatus {
    /// The base has settings.
    Configured {
        /// Whether a person trusted the base's command set.
        trusted: bool,
        /// That set's `commands` digest.
        commands: Sha256Digest,
        /// Whether `HEAD` holds settings that are not applied.
        pending: Pending,
    },
    /// The base has no `.malefica/config/` yet.
    NotConfigured,
    /// The settings cannot be used, and why, with what to do next.
    Unusable { reason: String },
}

/// The state of Malefica in one worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub base: BaseStatus,
    pub settings: SettingsStatus,
    /// Every cycle at red or green, whatever its key.
    pub open_cycles: Vec<CycleState>,
    /// How many runs hold a gate queue ticket.
    pub queued: usize,
    /// The record's last `seq`, or `None` before its first entry.
    pub head_seq: Option<u64>,
    /// Each of Malefica's git hooks, and whether git runs it.
    pub hooks: Vec<HookStatus>,
}

/// A status Malefica cannot read.
#[derive(Debug, Error)]
pub enum StatusError {
    #[error("{0}")]
    State(#[from] StateError),
    #[error("{0}")]
    Base(#[from] BaseError),
    #[error("{0}")]
    Record(#[from] RecordError),
    #[error("{0}")]
    Queue(#[from] QueueError),
    #[error("{0}")]
    Commands(#[from] CommandSetError),
    #[error("{0}")]
    Hooks(#[from] HookStatusError),
}

/// Reads the status of the worktree at `root`.
///
/// # Errors
///
/// Returns [`StatusError`] when the trust file, the record, the queue, or git cannot be
/// read. Unusable settings are part of the status, not an error.
pub fn status<G: Fn() -> Command + Copy>(
    root: &Path,
    fs: &RepositoryFs,
    store: &RepositoryStore<'_>,
    record: &Record<'_, G>,
    git: G,
) -> Result<Status, StatusError> {
    let state = store.read()?;
    let (base, commit) = match state.base {
        None => (BaseStatus::NotChosen, None),
        Some(BaseChoice::NoBase) => (BaseStatus::NoBase, None),
        Some(BaseChoice::Ref { name, accepted }) => {
            let standing = match standing(root, &name, &accepted, &git) {
                Ok(standing) => Some(standing),
                Err(BaseError::Missing { .. }) => None,
                Err(error) => return Err(error.into()),
            };
            let commit = match &standing {
                Some(Standing::Current) => Some(accepted.clone()),
                Some(Standing::MovedForward(commit)) => Some(commit.clone()),
                _ => None,
            };
            let base = BaseStatus::Ref {
                name: short_name(&name).to_string(),
                accepted,
                standing,
            };
            (base, commit)
        }
    };
    let settings = match (&base, &commit) {
        (BaseStatus::NotChosen, _) => SettingsStatus::Unusable {
            reason: BaseError::NotChosen.to_string(),
        },
        (BaseStatus::Ref { .. }, None) => SettingsStatus::Unusable {
            reason: "the base is gone or was rewritten, so its settings cannot be read; run `malefica trust --base` in a terminal to choose it again".to_string(),
        },
        (BaseStatus::NoBase, _) => settings_at(root, Base::NoBase, store, git)?,
        (BaseStatus::Ref { name, .. }, Some(commit)) => settings_at(
            root,
            Base::Ref {
                name,
                commit: commit.as_str(),
            },
            store,
            git,
        )?,
    };
    let entries = record.read()?;
    Ok(Status {
        base,
        settings,
        open_cycles: open_cycles(&entries),
        queued: held(fs)?,
        head_seq: entries.last().map(|entry| entry.seq),
        hooks: hook_status(root, git)?,
    })
}

fn settings_at<G: Fn() -> Command + Copy>(
    root: &Path,
    base: Base<'_>,
    store: &RepositoryStore<'_>,
    git: G,
) -> Result<SettingsStatus, StatusError> {
    match load(root, base, git) {
        Ok(settings) => {
            let commands = CommandSet::of(&settings.gates).digest()?;
            let trusted = store.read()?.trust_for(&commands).is_some();
            Ok(SettingsStatus::Configured {
                trusted,
                commands,
                pending: settings.pending,
            })
        }
        Err(SettingsError::NotConfigured { .. } | SettingsError::NoCommits) => {
            Ok(SettingsStatus::NotConfigured)
        }
        Err(error) => Ok(SettingsStatus::Unusable {
            reason: error.to_string(),
        }),
    }
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
