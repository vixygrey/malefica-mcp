//! The trusted command set and its `commands` digest (the project-trust decision).
//!
//! Trust covers everything in `gates.toml` that decides what runs: each verify command
//! with its name, in order, the test template, and every environment variable name a
//! gate inherits. Timeouts, the queue limit, and file classes run nothing, so they are
//! left out, and changing them never asks for trust again.
//!
//! The digest is the SHA-256 of the set's RFC 8785 canonical JSON, which
//! `docs/formats/record-v1.md` specifies, so a reviewer holding the base's `gates.toml`
//! can recompute it without Malefica. It is not salted: the commands are already public
//! in the committed file.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::gates_config::GatesConfig;
use crate::record_hash::Sha256Digest;

/// The set's `kind`, which keeps another kind of object from sharing its digest.
pub const KIND: &str = "malefica.commands";

/// The set's format version.
pub const VERSION: u64 = 1;

/// One verify command as trust sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedCommand {
    /// The command's name in `gates.toml`.
    pub name: String,
    /// The exact command.
    pub run: String,
}

/// Every command `gates.toml` can run, as trust covers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, try_from = "Unchecked")]
pub struct CommandSet {
    /// Every name a gate inherits, sorted by byte value, without duplicates.
    environment: Vec<String>,
    kind: String,
    /// The test template.
    test: String,
    /// The verify commands, in the order the verify gate runs them.
    verify: Vec<NamedCommand>,
    version: u64,
}

/// A command set as read from storage, before its kind, version, and order are
/// checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unchecked {
    environment: Vec<String>,
    kind: String,
    test: String,
    verify: Vec<NamedCommand>,
    version: u64,
}

/// A stored command set Malefica will not read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommandSetError {
    #[error(
        "a stored command set has kind `{kind}` and version {version}, not `{KIND}` version {VERSION}; it was written by another Malefica, so trust the commands again with `malefica trust`"
    )]
    Format { kind: String, version: u64 },
    #[error(
        "a stored command set lists its environment names out of order or twice; it was not written by Malefica, so trust the commands again with `malefica trust`"
    )]
    Environment,
    #[error(
        "cannot encode the command set as canonical JSON: {detail}; report this as a Malefica bug"
    )]
    Canonical { detail: String },
}

impl TryFrom<Unchecked> for CommandSet {
    type Error = CommandSetError;

    fn try_from(raw: Unchecked) -> Result<Self, Self::Error> {
        if raw.kind != KIND || raw.version != VERSION {
            return Err(CommandSetError::Format {
                kind: raw.kind,
                version: raw.version,
            });
        }
        if !raw.environment.windows(2).all(|pair| pair[0] < pair[1]) {
            return Err(CommandSetError::Environment);
        }
        Ok(Self {
            environment: raw.environment,
            kind: raw.kind,
            test: raw.test,
            verify: raw.verify,
            version: raw.version,
        })
    }
}

impl CommandSet {
    /// The set `gates` runs.
    pub fn of(gates: &GatesConfig) -> Self {
        let mut environment = gates.environment().names().to_vec();
        environment.sort();
        environment.dedup();
        Self {
            environment,
            kind: KIND.to_string(),
            test: gates.test().template().to_string(),
            verify: gates
                .verify()
                .iter()
                .map(|command| NamedCommand {
                    name: command.name().to_string(),
                    run: command.run().to_string(),
                })
                .collect(),
            version: VERSION,
        }
    }

    /// The verify commands, in order.
    pub fn verify(&self) -> &[NamedCommand] {
        &self.verify
    }

    /// The test template.
    pub fn test(&self) -> &str {
        &self.test
    }

    /// Every environment variable name a gate inherits, sorted.
    pub fn environment(&self) -> &[String] {
        &self.environment
    }

    /// Every command in the set, in full, one indented line each, as the trust prompt
    /// and the refusal for untrusted commands show them.
    pub fn describe(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .verify
            .iter()
            .map(|command| format!("  verify {}: {}", command.name, command.run))
            .collect();
        lines.push(format!("  test template: {}", self.test));
        lines.push(format!(
            "  inherited environment: {}",
            self.environment.join(", ")
        ));
        lines
    }

    /// The set's canonical JSON, which its digest is taken over.
    ///
    /// # Errors
    ///
    /// Returns [`CommandSetError::Canonical`] when the encoder fails.
    pub fn canonical(&self) -> Result<String, CommandSetError> {
        serde_json_canonicalizer::to_string(self).map_err(|error| CommandSetError::Canonical {
            detail: error.to_string(),
        })
    }

    /// The `commands` digest: the SHA-256 of [`Self::canonical`].
    ///
    /// # Errors
    ///
    /// Returns [`CommandSetError::Canonical`] when the encoder fails.
    pub fn digest(&self) -> Result<Sha256Digest, CommandSetError> {
        self.canonical()
            .map(|canonical| Sha256Digest::of(canonical.as_bytes()))
    }
}

#[cfg(test)]
#[path = "command_set_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "command_set_prop_tests.rs"]
mod prop_tests;
