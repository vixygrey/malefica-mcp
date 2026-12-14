//! The verify gate [the Ordeal]: Malefica runs every verify command itself and records
//! what it observed (ADR-0002, ADR-0004, ADR-0006, ADR-0007).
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
use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::base_config::{Pending, Settings};
use crate::command_set::CommandSet;
use crate::committed_config::{ConfigReadError, head_commit};
use crate::fs_boundary::RepositoryFs;
use crate::gate_diagnostics::{DiagnosticExcerpt, diagnostic_excerpt};
use crate::gate_queue::{QueueError, wait_turn};
use crate::gate_runner::{self, GateCommand, RunError};
use crate::record_entry::{Body, GateExpectation, GateReceipt, GateStatus, ObjectId};
use crate::record_hash::Link;
use crate::record_store::{Record, RecordError};
use crate::repository_state::RepositoryStore;
use crate::tested_content::{ContentError, changed_paths, tested_content};
use crate::trust::{self, TrustError, Trusted};

/// What a verify run needs from the worktree it runs in.
pub struct Worktree<'a, G: Fn() -> Command> {
    /// The worktree root, where every command runs.
    pub root: &'a Path,
    /// The worktree, opened, for the gate queue.
    pub fs: &'a RepositoryFs,
    /// The repository's trust and base file.
    pub store: &'a RepositoryStore<'a>,
    /// The worktree's evidence record.
    pub record: &'a Record<'a, G>,
    /// How to run git.
    pub git: G,
    /// The writing server's session ID, when there is one (ADR-0006).
    pub session: Option<String>,
    /// The client name the host reports, when there is one.
    pub client: Option<String>,
}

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
    Content(#[from] ContentError),
    #[error("{0}")]
    Head(#[from] ConfigReadError),
    #[error("verify command `{name}`: {source}")]
    Run {
        name: String,
        #[source]
        source: RunError,
    },
    #[error(
        "`git {args}` failed in {}: {detail}; check that git works in this repository, then run the gate again",
        dir.display()
    )]
    Git {
        args: String,
        dir: std::path::PathBuf,
        detail: String,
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
    let turn = wait_turn(worktree.fs, gates.max_wait())?;

    let head = head(worktree)?;
    let tested_start = tested_content(worktree.root, worktree.git)?;
    let mut receipts = Vec::new();
    let mut failures = Vec::new();
    for (index, command) in gates.verify().iter().enumerate() {
        let observation = gate_runner::run(&GateCommand {
            command: command.run(),
            working_dir: worktree.root,
            timeout: command.timeout(),
            environment: &environment,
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
    let tested_end = tested_content(worktree.root, worktree.git)?;
    let head_after = self::head(worktree)?;
    let mut changed = changed_paths(&tested_start, &tested_end);
    if head != head_after {
        changed.extend(moved_paths(worktree, head.as_ref(), head_after.as_ref())?);
        changed.sort();
        changed.dedup();
    }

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

fn head<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
) -> Result<Option<ObjectId>, VerifyError> {
    let head = head_commit(worktree.root, worktree.git)?;
    Ok(head.as_deref().and_then(ObjectId::parse))
}

/// The paths whose content differs between two `HEAD`s, because a commit or checkout
/// during the run changed what the commands read.
fn moved_paths<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    before: Option<&ObjectId>,
    after: Option<&ObjectId>,
) -> Result<Vec<String>, VerifyError> {
    // An unborn HEAD compares as the empty tree, in the repository's object format.
    let empty = || -> Result<String, VerifyError> {
        let args = ["hash-object", "-t", "tree", "/dev/null"];
        git_text(worktree, &args)
    };
    let before = match before {
        Some(commit) => commit.as_str().to_string(),
        None => empty()?,
    };
    let after = match after {
        Some(commit) => commit.as_str().to_string(),
        None => empty()?,
    };
    let args = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        before.as_str(),
        after.as_str(),
        "--",
    ];
    let output = git_output(worktree, &args)?;
    Ok(output
        .split(|byte| *byte == 0)
        .filter(|raw| !raw.is_empty())
        .map(|raw| String::from_utf8_lossy(raw).into_owned())
        .filter(|path| !path.starts_with(".malefica/"))
        .collect())
}

fn git_output<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    args: &[&str],
) -> Result<Vec<u8>, VerifyError> {
    let failed = |detail: String| VerifyError::Git {
        args: args.join(" "),
        dir: worktree.root.to_path_buf(),
        detail,
    };
    let output = (worktree.git)()
        .args(args)
        .current_dir(worktree.root)
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ))
    }
}

fn git_text<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    args: &[&str],
) -> Result<String, VerifyError> {
    git_output(worktree, args).map(|stdout| String::from_utf8_lossy(&stdout).trim().to_string())
}

#[cfg(test)]
#[path = "verify_gate_tests.rs"]
mod tests;
