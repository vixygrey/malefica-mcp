//! The verify gate [the Ordeal]: Malefica runs every verify command itself and records
//! what it observed (the evidence-record decision, the project-trust decision, the
//! many-agents decision, the gates-configuration decision).
//!
//! A run:
//!
//! 1. checks that the base's command set is trusted, and records a refusal when it is
//!    not, so an untrusted command never runs and never counts as a skip;
//! 2. waits for its turn in the worktree's gate queue, up to `queue.max_wait`;
//! 3. records the tested content, then runs each `verify.command` in order through
//!    [`gate_runner::run`](crate::gate_runner::run), every one of them, even after one
//!    fails, so a reviewer sees which checks ran;
//! 4. records the tested content again, and every path whose content changed while the
//!    commands ran, including paths a commit or checkout changed by moving `HEAD`;
//! 5. appends one `verify_gate` entry with a receipt for each command.
//!
//! The gate passes only when every command exits 0 and nothing changed during the run.
//! A command Malefica could not start or observe to its end is an error, and nothing is
//! recorded for the run, because nothing was observed.

use std::ffi::OsString;
use std::process::Command;

use thiserror::Error;

use crate::base_config::{Pending, Settings};
use crate::command_set::CommandSet;
use crate::gate_diagnostics::{DiagnosticExcerpt, diagnostic_excerpt};
use crate::gate_queue::{QueueError, wait_turn};
use crate::gate_run::{WatchError, Watched, watch};
use crate::gate_runner::{self, GateCommand, RunError};
use crate::progress::Stage;
use crate::record_entry::{Body, GateExpectation, GateReceipt, GateStatus};
use crate::record_hash::Link;
use crate::record_store::RecordError;
use crate::trust::{self, TrustError, Trusted};

pub use crate::gate_run::Worktree;

/// A command that did not pass, with what it wrote to standard error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The command's name.
    pub name: String,
    /// The end of its standard error, with the actionable part kept.
    pub diagnostic: DiagnosticExcerpt,
    /// Whether the standard error Malefica kept is less than the command wrote.
    pub truncated: bool,
}

/// What a verify run observed and recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// The `verify_gate` entry's link.
    pub link: Link,
    /// One receipt per command, in order.
    pub receipts: Vec<GateReceipt>,
    /// The commands that did not pass.
    pub failures: Vec<Failure>,
    /// Paths whose content changed while the commands ran.
    pub changed: Vec<String>,
    /// Whether `HEAD` holds settings that were not applied.
    pub pending: Pending,
}

impl Verified {
    /// Whether every command passed and nothing changed during the run.
    pub fn passed(&self) -> bool {
        self.changed.is_empty()
            && self
                .receipts
                .iter()
                .all(|receipt| receipt.status == GateStatus::Pass)
    }

    /// The result in plain lines, each saying what to do next where there is anything.
    pub fn summary(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let verdict = if self.passed() { "passed" } else { "failed" };
        lines.push(format!(
            "verify gate {verdict}: entry {}, {} command(s)",
            self.link.seq,
            self.receipts.len()
        ));
        for receipt in &self.receipts {
            let how = match (receipt.status, receipt.exit_code) {
                (GateStatus::Timeout, _) => "timed out and was stopped".to_string(),
                (_, Some(code)) => format!("exited {code}"),
                (_, None) => "was ended by a signal".to_string(),
            };
            lines.push(format!(
                "  {}: {} ({how}, {} ms)",
                receipt.name,
                match receipt.status {
                    GateStatus::Pass => "pass",
                    GateStatus::Failure => "failure",
                    GateStatus::Timeout => "timeout",
                },
                receipt.duration_ms
            ));
        }
        if !self.changed.is_empty() {
            lines.push(format!(
                "files changed while the commands ran, so this run does not count as passing: {}; run the gate again when no other edit is in progress",
                self.changed.join(", ")
            ));
        }
        for failure in &self.failures {
            lines.push(format!("{} wrote:", failure.name));
            lines.push(failure.diagnostic.text.trim_end().to_string());
            if failure.truncated && !failure.diagnostic.truncated {
                lines.push(
                    "[output truncated; run the command yourself for the full output]".to_string(),
                );
            }
        }
        if self.pending != Pending::None {
            lines.push(
                "HEAD has settings changes that are not applied until they are merged into the base and fetched".to_string(),
            );
        }
        lines
    }
}

/// A verify run that was refused or could not be observed.
#[derive(Debug, Error)]
pub enum VerifyError {
    #[error("{message}")]
    Untrusted {
        /// The refusal, with every command in full and how to trust them.
        message: String,
        /// The `refused` entry's link.
        link: Link,
    },
    #[error(
        "the trust check passed for other commands than the base's; this is a bug in Malefica, so report it"
    )]
    Mismatch,
    #[error("{0}")]
    Trust(#[from] TrustError),
    #[error("{0}")]
    Queue(#[from] QueueError),
    #[error("{0}")]
    Watch(#[from] WatchError),
    #[error("verify command `{name}`: {source}")]
    Run {
        name: String,
        #[source]
        source: RunError,
    },
    #[error("{0}")]
    Record(#[from] RecordError),
}

/// Runs the verify gate under `settings`, with each command's environment values from
/// `lookup`, which is [`std::env::var_os`] outside tests.
///
/// # Errors
///
/// Returns [`VerifyError::Untrusted`] after recording a refusal when the commands are not
/// trusted, and another [`VerifyError`] when the run cannot be observed or recorded.
pub fn verify<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    settings: &Settings,
    lookup: impl Fn(&str) -> Option<OsString>,
) -> Result<Verified, VerifyError> {
    let trusted = match trust::check(worktree.store, settings) {
        Ok(trusted) => trusted,
        Err(error @ TrustError::Untrusted { .. }) => {
            let context = trust::context(
                settings,
                None,
                worktree.session.clone(),
                worktree.client.clone(),
            )?;
            let link = trust::record_refusal(worktree.record, &context)?;
            return Err(VerifyError::Untrusted {
                message: error.to_string(),
                link,
            });
        }
        Err(error) => return Err(error.into()),
    };
    run_trusted(worktree, settings, &trusted, lookup)
}

/// Runs the verify gate's commands, which `trusted` proves were trusted.
fn run_trusted<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    settings: &Settings,
    trusted: &Trusted,
    lookup: impl Fn(&str) -> Option<OsString>,
) -> Result<Verified, VerifyError> {
    if trusted.commands() != &CommandSet::of(&settings.gates) {
        return Err(VerifyError::Mismatch);
    }
    let gates = &settings.gates;
    let environment = gates.environment().select(lookup);
    let turn = wait_turn(
        worktree.fs,
        gates.max_wait(),
        worktree.cancel,
        worktree.progress,
    )?;

    let ((receipts, failures), watched) = watch(worktree.root, worktree.git, || {
        let mut receipts = Vec::new();
        let mut failures = Vec::new();
        let total = gates.verify().len();
        for (index, command) in gates.verify().iter().enumerate() {
            worktree.progress.report(&Stage::Verify {
                name: command.name(),
                number: index + 1,
                total,
            });
            let observation = gate_runner::run(&GateCommand {
                command: command.run(),
                working_dir: worktree.root,
                timeout: command.timeout(),
                environment: &environment,
                cancel: worktree.cancel,
            })
            .map_err(|source| VerifyError::Run {
                name: command.name().to_string(),
                source,
            })?;
            // The run waited once, before its first command; the rest did not wait.
            let waited = if index == 0 { turn.waited_ms() } else { 0 };
            let receipt = GateReceipt::observed(
                command.name(),
                GateExpectation::Zero,
                command.run(),
                &observation,
                waited,
            );
            if receipt.status != GateStatus::Pass {
                failures.push(Failure {
                    name: command.name().to_string(),
                    diagnostic: diagnostic_excerpt(&observation.stderr.tail),
                    truncated: observation.stderr.truncated(),
                });
            }
            receipts.push(receipt);
        }
        Ok::<_, VerifyError>((receipts, failures))
    })?;
    let Watched {
        head,
        tested_start,
        tested_end,
        changed,
    } = watched;

    let context = trust::context(
        settings,
        Some(trusted.digest()),
        worktree.session.clone(),
        worktree.client.clone(),
    )?;
    let link = worktree.record.append(
        &context,
        &Body::VerifyGate {
            receipts: receipts.clone(),
            head,
            tested_start,
            tested_end,
            changed: changed.clone(),
        },
    )?;
    drop(turn);
    Ok(Verified {
        link,
        receipts,
        failures,
        changed,
        pending: settings.pending.clone(),
    })
}

#[cfg(test)]
#[path = "verify_gate_tests.rs"]
mod tests;
