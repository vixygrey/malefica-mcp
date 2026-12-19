//! The trust check and trust grants (the project-trust decision).
//!
//! No command from `gates.toml` runs until a person has trusted that exact command set.
//! [`check`] is the only way to get a [`Trusted`], and every function that runs a gate
//! command takes one, so a gate cannot run before the check.
//!
//! [`grant`] records trust. It is called only by commands a person runs in a terminal
//! (`malefica trust` and `malefica init`), never by an MCP tool: an agent that
//! wants trust has to run a shell command, which the host's approval shows the
//! developer.

use std::process::Command;

use thiserror::Error;

use crate::base_config::Settings;
use crate::command_set::{CommandSet, CommandSetError};
use crate::record_entry::{Body, Check, Context, EntryError, TrustSource, config_digest};
use crate::record_hash::{Link, Sha256Digest};
use crate::record_store::{Record, RecordError};
use crate::repository_state::{Granted, RepositoryStore, StateError};

/// The reason code of a `refused` entry for commands no one trusted.
pub const UNTRUSTED_REASON: &str = "commands_not_trusted";

/// Proof that the command set of some settings is trusted. Only [`check`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trusted {
    commands: CommandSet,
    digest: Sha256Digest,
}

impl Trusted {
    /// The trusted commands.
    pub fn commands(&self) -> &CommandSet {
        &self.commands
    }

    /// Their `commands` digest, which every entry made under them records.
    pub fn digest(&self) -> &Sha256Digest {
        &self.digest
    }
}

/// Why a gate may not run, or trust could not be read or recorded.
#[derive(Debug, Error)]
pub enum TrustError {
    #[error("{}", untrusted_message(commands))]
    Untrusted {
        /// Boxed, because a command set is large and this error is returned often.
        commands: Box<CommandSet>,
        digest: Sha256Digest,
    },
    #[error("{0}")]
    Commands(#[from] CommandSetError),
    #[error("{0}")]
    State(#[from] StateError),
    #[error("{0}")]
    Record(#[from] RecordError),
    #[error("{0}")]
    Entry(#[from] EntryError),
}

/// The refusal for untrusted commands: every command in full, and how to trust them.
fn untrusted_message(commands: &CommandSet) -> String {
    let mut message = String::from(
        "Malefica runs no command from .malefica/config/gates.toml until a person trusts the exact set, and these are not trusted yet:\n",
    );
    for line in commands.describe() {
        message.push_str(&line);
        message.push('\n');
    }
    message.push_str(
        "Ask the developer to review them and run `malefica trust` in a terminal; no tool call can trust them.",
    );
    message
}

/// Checks that the command set of `settings` is trusted for the repository `store`
/// belongs to.
///
/// # Errors
///
/// Returns [`TrustError::Untrusted`] when it is not, with every command in full, and
/// another [`TrustError`] when trust cannot be read.
pub fn check(store: &RepositoryStore<'_>, settings: &Settings) -> Result<Trusted, TrustError> {
    let commands = CommandSet::of(&settings.gates);
    let digest = commands.digest()?;
    if store.read()?.trust_for(&digest).is_some() {
        Ok(Trusted { commands, digest })
    } else {
        Err(TrustError::Untrusted {
            commands: Box::new(commands),
            digest,
        })
    }
}

/// The context an entry made under `settings` records, with `commands` when a command
/// set is in force.
///
/// # Errors
///
/// Returns [`TrustError::Entry`] when the settings digest cannot be encoded.
pub fn context(
    settings: &Settings,
    commands: Option<&Sha256Digest>,
    session: Option<String>,
    client: Option<String>,
) -> Result<Context, TrustError> {
    Ok(Context {
        config: config_digest(Some(&settings.config))?,
        commands: commands.cloned(),
        base: settings.base.clone(),
        session,
        client,
    })
}

/// Records a refusal for untrusted commands, as the project-trust decision requires of the TDD tool and
/// the verify gate.
///
/// # Errors
///
/// Returns [`TrustError`] when the entry cannot be appended.
pub fn record_refusal<G: Fn() -> Command>(
    record: &Record<'_, G>,
    context: &Context,
) -> Result<Link, TrustError> {
    Ok(record.append(
        context,
        &Body::Refused {
            check: Check::Trust,
            paths: Vec::new(),
            reason: UNTRUSTED_REASON.to_string(),
        },
    )?)
}

/// Trusts the command set of `settings`, granted by a person through `source`.
///
/// The `trusted` entry is appended to the record first, and trust is kept after it, so
/// a failure in between leaves a record that claims more than was granted, never a
/// grant the record does not show.
///
/// # Errors
///
/// Returns [`TrustError`] when the entry cannot be appended or trust cannot be kept.
pub fn grant<G: Fn() -> Command>(
    store: &RepositoryStore<'_>,
    record: &Record<'_, G>,
    settings: &Settings,
    source: TrustSource,
    at: jiff::Timestamp,
) -> Result<Granted, TrustError> {
    let commands = CommandSet::of(&settings.gates);
    let digest = commands.digest()?;
    let context = context(settings, Some(&digest), None, None)?;
    grant_commands(store, record, commands, &context, source, at)
}

/// Trusts `commands`, recording the grant under `context`, as [`grant`] does. Only
/// `malefica init` calls it directly, for the commands it just wrote while the base has
/// no settings yet, so they run once the adoption merges unchanged (decided on #144).
///
/// # Errors
///
/// Returns [`TrustError`] when the entry cannot be appended or trust cannot be kept.
pub fn grant_commands<G: Fn() -> Command>(
    store: &RepositoryStore<'_>,
    record: &Record<'_, G>,
    commands: CommandSet,
    context: &Context,
    source: TrustSource,
    at: jiff::Timestamp,
) -> Result<Granted, TrustError> {
    let digest = commands.digest()?;
    if store.read()?.trust_for(&digest).is_some() {
        return Ok(Granted::Already);
    }
    record.append(
        context,
        &Body::Trusted {
            granted: digest,
            source,
        },
    )?;
    Ok(store.update(|state| state.grant(commands, source, at))??)
}

/// Stops trusting the command set of `settings`, returning whether it was trusted.
/// Revoking only stops commands from running, so it needs no terminal.
///
/// # Errors
///
/// Returns [`TrustError`] when trust cannot be read or kept.
pub fn revoke(store: &RepositoryStore<'_>, settings: &Settings) -> Result<bool, TrustError> {
    let digest = CommandSet::of(&settings.gates).digest()?;
    Ok(store.update(|state| state.revoke(&digest).is_some())?)
}

#[cfg(test)]
#[path = "trust_tests.rs"]
mod tests;
