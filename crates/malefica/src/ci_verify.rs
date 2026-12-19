//! The test workflow's command, `malefica ci verify`: runs the base's verify commands on
//! the checked-out pull request in CI (the evidence-slices decision, #109 decision 5).
//!
//! A run:
//!
//! 1. reads `.malefica/config/` at the base commit, which decides the commands, as it
//!    decides every setting (the settings-from-the-base decision);
//! 2. runs each `verify.command` in order through [`gate_runner::run`], with the base's
//!    timeouts and environment allowlist, every one of them, even after one fails;
//! 3. reports each result.
//!
//! It asks for no trust: in CI the base's commands were reviewed and merged, and
//! running a project's tests is what CI is for (the project-trust decision, "Where
//! trust does not apply"). It writes no evidence record and reads no state directory,
//! because the runner is discarded and the test job's result is only as strong as the
//! review of its workflow (the evidence-slices decision). A base with no settings is an
//! adoption, so nothing runs.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

use crate::cancel::Cancel;
use crate::committed_config::{CONFIG_DIR, ConfigReadError, read_at};
use crate::gate_diagnostics::diagnostic_excerpt;
use crate::gate_runner::{self, GateCommand, RunError};
use crate::record_entry::{GateExpectation, GateReceipt, GateStatus, ObjectId};
use crate::verify_gate::Failure;

/// What a CI verify run found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CiVerdict {
    /// The base has no settings, so there are no commands to run.
    Adoption {
        /// The base commit.
        base: ObjectId,
    },
    /// The base's verify commands ran.
    Ran {
        /// The base commit whose commands ran.
        base: ObjectId,
        /// One receipt per command, in order.
        receipts: Vec<GateReceipt>,
        /// The commands that did not pass.
        failures: Vec<Failure>,
    },
}

impl CiVerdict {
    /// Whether nothing failed: every command passed, or there were none to run.
    pub fn passed(&self) -> bool {
        match self {
            Self::Adoption { .. } => true,
            Self::Ran { receipts, .. } => receipts
                .iter()
                .all(|receipt| receipt.status == GateStatus::Pass),
        }
    }

    /// The result as Markdown, for a CI log or a job summary.
    ///
    /// # Errors
    ///
    /// Returns [`std::fmt::Error`] only if writing to the string fails.
    pub fn report(&self) -> Result<String, std::fmt::Error> {
        let mut out = String::new();
        match self {
            Self::Adoption { base } => writeln!(
                out,
                "# Malefica verify commands: none at the base\n\nThe base commit {base} has no `{CONFIG_DIR}/`, so it names no verify commands and nothing ran.\nA pull request that adds Malefica is judged by `malefica check-pr`, which reports every setting it adds.",
            )?,
            Self::Ran {
                base,
                receipts,
                failures,
            } => {
                let verdict = if self.passed() { "passed" } else { "failed" };
                writeln!(
                    out,
                    "# Malefica verify commands {verdict}\n\nThe verify commands at base {base} ran on this checkout, with no trust step and no evidence record.\nThis result is only as strong as the review of the workflow that ran it.\n",
                )?;
                for receipt in receipts {
                    writeln!(out, "- {}", receipt_line(receipt))?;
                }
                for failure in failures {
                    let text = failure.diagnostic.text.trim_end();
                    let fence = fence_for(text);
                    writeln!(
                        out,
                        "\n## `{}` wrote to standard error\n\n{fence}text\n{text}\n{fence}",
                        failure.name
                    )?;
                    if failure.truncated && !failure.diagnostic.truncated {
                        writeln!(
                            out,
                            "\nThe output was cut; run the command yourself for all of it."
                        )?;
                    }
                }
            }
        }
        Ok(out)
    }
}

/// One command's result in plain words, such as `test: pass (exited 0, 840 ms)`.
fn receipt_line(receipt: &GateReceipt) -> String {
    let how = match (receipt.status, receipt.exit_code) {
        (GateStatus::Timeout, _) => "timed out and was stopped".to_string(),
        (_, Some(code)) => format!("exited {code}"),
        (_, None) => "was ended by a signal".to_string(),
    };
    let status = match receipt.status {
        GateStatus::Pass => "pass",
        GateStatus::Failure => "failure",
        GateStatus::Timeout => "timeout",
    };
    format!(
        "`{}`: {status} ({how}, {} ms)",
        receipt.name, receipt.duration_ms
    )
}

/// A code fence longer than any run of backticks in `text`, so `text` cannot end it.
fn fence_for(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for byte in text.bytes() {
        if byte == b'`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

/// A CI verify run that could not check, so it neither passes nor fails.
#[derive(Debug, Error)]
pub enum CiVerifyError {
    #[error(
        "`{spec}` is not a commit in this repository; fetch the base branch, then pass the base's commit ID"
    )]
    UnknownCommit { spec: String },
    #[error(
        "cannot run `git rev-parse` in {}: {source}; check that git is installed and on PATH",
        root.display()
    )]
    Git {
        root: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{0}")]
    Config(#[from] ConfigReadError),
    #[error(
        "the base's settings cannot be used: {reason}; the base branch must hold valid settings, so fix them there"
    )]
    BaseSettings { reason: String },
    #[error("verify command `{name}`: {source}")]
    Run {
        name: String,
        #[source]
        source: RunError,
    },
}

/// Runs the verify commands at `base` in the worktree at `root`, with each command's
/// environment values from `lookup`, which is [`std::env::var_os`] outside tests.
///
/// # Errors
///
/// Returns [`CiVerifyError`] when `base` is not a commit, git fails, the base's settings
/// cannot be read or used, or a command cannot be started or observed to its end.
pub fn verify<G: Fn() -> Command>(
    root: &Path,
    base: &str,
    git: G,
    lookup: impl Fn(&str) -> Option<OsString>,
    cancel: &Cancel,
) -> Result<CiVerdict, CiVerifyError> {
    let base = resolve(root, base, &git)?;
    let Some(config) = read_at(root, base.as_str(), &git)? else {
        return Ok(CiVerdict::Adoption { base });
    };
    let (gates, _) = config
        .settings()
        .map_err(|reason| CiVerifyError::BaseSettings { reason })?;
    let environment = gates.environment().select(lookup);
    let mut receipts = Vec::new();
    let mut failures = Vec::new();
    for command in gates.verify() {
        let observation = gate_runner::run(&GateCommand {
            command: command.run(),
            working_dir: root,
            timeout: command.timeout(),
            environment: &environment,
            cancel,
        })
        .map_err(|source| CiVerifyError::Run {
            name: command.name().to_string(),
            source,
        })?;
        let receipt = GateReceipt::observed(
            command.name(),
            GateExpectation::Zero,
            command.run(),
            &observation,
            0,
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
    Ok(CiVerdict::Ran {
        base,
        receipts,
        failures,
    })
}

/// The full ID of the commit `spec` names. A spec git could read as an option is
/// refused before git sees it.
fn resolve<G: Fn() -> Command>(
    root: &Path,
    spec: &str,
    git: &G,
) -> Result<ObjectId, CiVerifyError> {
    let unknown = || CiVerifyError::UnknownCommit {
        spec: spec.to_string(),
    };
    if spec.is_empty() || spec.starts_with('-') {
        return Err(unknown());
    }
    let peeled = format!("{spec}^{{commit}}");
    let output = git()
        .args(["rev-parse", "--verify", "--quiet", &peeled])
        .current_dir(root)
        .output()
        .map_err(|source| CiVerifyError::Git {
            root: root.to_path_buf(),
            source,
        })?;
    if !output.status.success() {
        return Err(unknown());
    }
    ObjectId::parse(String::from_utf8_lossy(&output.stdout).trim()).ok_or_else(unknown)
}

#[cfg(test)]
#[path = "ci_verify_tests.rs"]
mod tests;
