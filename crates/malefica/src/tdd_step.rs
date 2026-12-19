//! The TDD step [the Inquisition]: one red, green, or refactor step, observed and
//! recorded (the evidence-record decision, the many-agents decision, the red-records
//! decision, decided on #10).
//!
//! - **Red** names its grouping key, the files its cycle is for, and a test. It runs the
//!   test template with that test and passes only when the test ran and failed. It
//!   records the test it selected and the skip markers it saw, so green can be checked
//!   from the record alone.
//! - **Green** must be given red's test again, runs it, and passes on exit 0.
//! - **Refactor** does the same as green, and closes the cycle. The full suite is the
//!   verify gate's job.
//!
//! Before green and refactor run anything, the tamper checks compare against red: a
//! test file that is gone, or a file with more skip markers than red saw, refuses the
//! step and records a `tamper` refusal. A test file that changed or shrank is reported
//! in the receipt for a reviewer, not refused.
//!
//! Every step checks trust first, takes its turn in the gate queue, and records the
//! content before and after. A step that passed but saw its content change does not
//! move the cycle (the many-agents decision).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::process::Command;

use thiserror::Error;

use crate::base_config::{Pending, Settings};
use crate::command_set::CommandSet;
use crate::cycle::{CoverError, CycleError, CycleFiles, CycleKey, covering};
use crate::gate_diagnostics::{DiagnosticExcerpt, diagnostic_excerpt};
use crate::gate_queue::{QueueError, wait_turn};
use crate::gate_run::{WatchError, Watched, Worktree, watch};
use crate::gate_runner::{self, GateCommand, RunError};
use crate::progress::Stage;
use crate::record_entry::{
    Body, Check, GateExpectation, GateReceipt, GateStatus, MarkerCount, RecordEntry, RedSelector,
};
use crate::record_hash::Link;
use crate::record_query::{CycleState, cycle_state, open_cycles};
use crate::record_store::RecordError;
use crate::tdd::{InvalidTransition, TddStep, next_step};
use crate::test_integrity::{
    AddedMarkers, IntegrityError, TestFileEvidence, added_markers, snapshot,
};
use crate::test_selector::{SelectorError, TestSelector};
use crate::tested_content::{ContentError, identify};
use crate::trust::{self, TrustError, Trusted};

/// The reason code of a refusal because red's test file is gone.
pub const TEST_FILE_GONE: &str = "test_file_gone";

/// The reason code of a refusal because a file has more skip markers than red saw.
pub const MARKERS_ADDED: &str = "skip_markers_added";

/// One requested step.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// The step to run.
    pub step: TddStep,
    /// The cycle's grouping key.
    pub key: &'a str,
    /// The files the cycle is for: required at red, and not given at green or refactor,
    /// which keep red's.
    pub files: Option<&'a [String]>,
    /// The test file, relative to the repository root.
    pub test_file: &'a str,
    /// The test name, when the template uses one.
    pub test_name: Option<&'a str>,
}

/// What a step observed and recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stepped {
    /// The `tdd_step` entry's link.
    pub link: Link,
    /// The step that ran.
    pub step: TddStep,
    /// The command's receipt.
    pub receipt: GateReceipt,
    /// The end of the command's error output, when the step did not pass.
    pub diagnostic: Option<DiagnosticExcerpt>,
    /// Paths whose content changed while the command ran.
    pub changed: Vec<String>,
    /// At green and refactor, what the tamper check saw of red's test file.
    pub test_file: Option<TestFileEvidence>,
    /// At red, the keys of other open cycles that already cover a declared file.
    pub overlapping: Vec<String>,
    /// Whether `HEAD` holds settings that were not applied.
    pub pending: Pending,
}

impl Stepped {
    /// Whether the step passed and moved the cycle forward.
    pub fn passed(&self) -> bool {
        self.receipt.status == GateStatus::Pass && self.changed.is_empty()
    }

    /// The result in plain lines, each saying what to do next where there is anything.
    pub fn summary(&self) -> Vec<String> {
        let step = self.step.as_str();
        let mut lines = Vec::new();
        let code = match self.receipt.exit_code {
            Some(code) => format!("exited {code}"),
            None if self.receipt.status == GateStatus::Timeout => {
                "timed out and was stopped".to_string()
            }
            None => "was ended by a signal".to_string(),
        };
        if self.passed() {
            lines.push(format!(
                "{step} passed: entry {}, the test {code}",
                self.link.seq
            ));
            lines.push(match self.step {
                TddStep::Red => "next: write the code that makes this test pass, then run green with the same test".to_string(),
                TddStep::Green => "next: clean up, then run refactor with the same test".to_string(),
                TddStep::Refactor => "the cycle is closed; run the verify gate before committing".to_string(),
            });
        } else if !self.changed.is_empty() {
            lines.push(format!(
                "{step} did not count: files changed while the test ran ({}); run {step} again when no other edit is in progress",
                self.changed.join(", ")
            ));
        } else {
            let needed = match self.step {
                TddStep::Red => "red needs the test to run and fail",
                _ => "this step needs the test to pass",
            };
            lines.push(format!(
                "{step} failed: entry {}, the test {code}, and {needed}; the cycle is unchanged",
                self.link.seq
            ));
            if let Some(diagnostic) = &self.diagnostic {
                lines.push(diagnostic.text.trim_end().to_string());
            }
        }
        if let Some(evidence) = &self.test_file
            && evidence.changed
        {
            lines.push(format!(
                "the test file {} changed since red{}; a reviewer will see this",
                evidence.path,
                if evidence.shrank { " and shrank" } else { "" }
            ));
        }
        if !self.overlapping.is_empty() {
            lines.push(format!(
                "other open cycles already cover some of these files: {}",
                self.overlapping.join(", ")
            ));
        }
        if self.pending != Pending::None {
            lines.push(
                "HEAD has settings changes that are not applied until they are merged into the base and fetched".to_string(),
            );
        }
        lines
    }
}

/// A step that was refused or could not be observed.
#[derive(Debug, Error)]
pub enum StepError {
    #[error("{message}")]
    Untrusted { message: String, link: Link },
    #[error("{0}")]
    Key(CycleError),
    #[error("{0}")]
    Transition(#[from] InvalidTransition),
    #[error("{0}")]
    Files(CycleError),
    #[error(
        "`files` is fixed at red, so {step} takes none; leave it out, and the cycle keeps red's files"
    )]
    FilesAfterRed { step: &'static str },
    #[error(
        "the cycle `{key}` has no red step in the record to compare with; run red to start a new cycle"
    )]
    NoRed { key: String },
    #[error(
        "{step} must run the test red selected, `{file}`{}; pass red's test file and test name",
        if *named { " with the test name red was given" } else { " with no test name" }
    )]
    NotRedsTest {
        step: &'static str,
        file: String,
        named: bool,
    },
    #[error(
        "the test file `{path}` that red selected no longer exists, so {step} cannot check that test; restore it, or run red again to start a new cycle (entry {})",
        link.seq
    )]
    TestFileGone {
        step: &'static str,
        path: String,
        link: Link,
    },
    #[error(
        "files have more skip markers than red saw ({}), so {step} could pass without the test running; remove the markers, then run {step} again (entry {})",
        describe_markers(added),
        link.seq
    )]
    MarkersAdded {
        step: &'static str,
        added: Vec<AddedMarkers>,
        link: Link,
    },
    #[error("{0}")]
    Selector(#[from] SelectorError),
    #[error(
        "the trust check passed for other commands than the base's; this is a bug in Malefica, so report it"
    )]
    Mismatch,
    #[error("{0}")]
    Trust(#[from] TrustError),
    #[error("{0}")]
    Cover(#[from] CoverError),
    #[error("{0}")]
    Integrity(#[from] IntegrityError),
    #[error("{0}")]
    Content(#[from] ContentError),
    #[error("{0}")]
    Queue(#[from] QueueError),
    #[error("{0}")]
    Watch(#[from] WatchError),
    #[error("the test command: {0}")]
    Run(#[from] RunError),
    #[error("{0}")]
    Record(#[from] RecordError),
}

fn describe_markers(added: &[AddedMarkers]) -> String {
    added
        .iter()
        .map(|marker| format!("{}: {} to {}", marker.path, marker.before, marker.after))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What red left for green and refactor to check against.
struct RedEvidence {
    files: Vec<String>,
    selector: RedSelector,
    markers: BTreeMap<String, usize>,
}

/// Runs one TDD step under `settings`, with the command's environment values from
/// `lookup`, which is [`std::env::var_os`] outside tests.
///
/// # Errors
///
/// Returns [`StepError`] when the step is refused, out of order, or cannot be observed
/// or recorded. A refusal for untrusted commands or a tamper check is recorded before
/// it is returned; nothing else that fails before the command runs is recorded.
pub fn tdd_step<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    settings: &Settings,
    request: &Request<'_>,
    lookup: impl Fn(&str) -> Option<OsString>,
) -> Result<Stepped, StepError> {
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
            return Err(StepError::Untrusted {
                message: error.to_string(),
                link,
            });
        }
        Err(error) => return Err(error.into()),
    };
    if trusted.commands() != &CommandSet::of(&settings.gates) {
        return Err(StepError::Mismatch);
    }
    let key = CycleKey::parse(request.key).map_err(StepError::Key)?;
    let entries = worktree.record.read()?;
    let state = cycle_state(&entries, key.as_str());
    let step = next_step(state.as_ref().map(|state| state.step), request.step)?;
    let (files, red, overlapping) = match step {
        TddStep::Red => {
            let files =
                CycleFiles::parse(request.files.unwrap_or(&[])).map_err(StepError::Files)?;
            let overlapping = overlapping(&entries, key.as_str(), &files)?;
            (files.as_strings(), None, overlapping)
        }
        TddStep::Green | TddStep::Refactor => {
            if request.files.is_some() {
                return Err(StepError::FilesAfterRed {
                    step: step.as_str(),
                });
            }
            let red = red_evidence(&entries, key.as_str(), state.as_ref())?;
            if !red.selector.matches(request.test_file, request.test_name) {
                return Err(StepError::NotRedsTest {
                    step: step.as_str(),
                    file: red.selector.file.clone(),
                    named: red.selector.name.is_some(),
                });
            }
            (red.files.clone(), Some(red), Vec::new())
        }
    };

    // Green and refactor compare with red before anything else, so a deleted or
    // skipped test is refused as tampering, not as a bad selector.
    let test_file = match &red {
        Some(red) => Some(tamper_check(worktree, settings, &trusted, step, red)?),
        None => None,
    };
    let selector = TestSelector::validate(worktree.root, request.test_file, request.test_name)?;
    let command = selector.render(settings.gates.test().template())?;
    let turn = wait_turn(
        worktree.fs,
        settings.gates.max_wait(),
        worktree.cancel,
        worktree.progress,
    )?;
    let context = trust::context(
        settings,
        Some(trusted.digest()),
        worktree.session.clone(),
        worktree.client.clone(),
    )?;
    // Red records what green will check against: the test file as it is now, and the
    // skip markers of every file it can see change, plus the test file.
    let (red_selector, markers) = if step == TddStep::Red {
        let extra = [request.test_file.to_string()];
        let counts = snapshot(worktree.root, &extra, worktree.git)?;
        let current = identify(worktree.root, &extra, worktree.git)?;
        let blob = current
            .first()
            .and_then(|file| file.blob.clone())
            .ok_or_else(|| SelectorError::FileMissing {
                file: request.test_file.to_string(),
            })?;
        let bytes = std::fs::metadata(worktree.root.join(request.test_file))
            .map_err(|source| SelectorError::Read {
                file: request.test_file.to_string(),
                source,
            })?
            .len();
        (
            Some(Box::new(RedSelector::of(
                request.test_file,
                request.test_name,
                blob,
                bytes,
            ))),
            counts
                .into_iter()
                .map(|(path, count)| MarkerCount {
                    path,
                    count: count as u64,
                })
                .collect(),
        )
    } else {
        (None, Vec::new())
    };

    let environment = settings.gates.environment().select(lookup);
    let (observation, watched) = watch(worktree.root, worktree.git, || {
        worktree.progress.report(&Stage::Test);
        gate_runner::run(&GateCommand {
            command: &command,
            working_dir: worktree.root,
            timeout: settings.gates.test().timeout(),
            environment: &environment,
            cancel: worktree.cancel,
        })
        .map_err(StepError::from)
    })?;
    let expectation = if step == TddStep::Red {
        GateExpectation::Nonzero
    } else {
        GateExpectation::Zero
    };
    let receipt = GateReceipt::observed(
        "test",
        expectation,
        &command,
        &observation,
        turn.waited_ms(),
    );
    let diagnostic =
        (receipt.status != GateStatus::Pass).then(|| diagnostic_excerpt(&observation.stderr.tail));
    let Watched {
        head,
        tested_start,
        tested_end,
        changed,
    } = watched;
    let link = worktree.record.append(
        &context,
        &Body::TddStep {
            step,
            key: key.as_str().to_string(),
            files,
            receipt: receipt.clone(),
            test_file: test_file.clone().map(Box::new),
            selector: red_selector,
            markers,
            head,
            tested_start,
            tested_end,
            changed: changed.clone(),
        },
    )?;
    drop(turn);
    Ok(Stepped {
        link,
        step,
        receipt,
        diagnostic,
        changed,
        test_file,
        overlapping,
        pending: settings.pending.clone(),
    })
}

/// The red entry that opened `key`'s current cycle, and what it recorded.
fn red_evidence(
    entries: &[RecordEntry],
    key: &str,
    state: Option<&CycleState>,
) -> Result<RedEvidence, StepError> {
    let missing = || StepError::NoRed {
        key: key.to_string(),
    };
    let red = state.and_then(|state| state.red).ok_or_else(missing)?;
    let entry = entries
        .iter()
        .find(|entry| entry.seq == red)
        .ok_or_else(missing)?;
    let Body::TddStep {
        files,
        selector: Some(selector),
        markers,
        ..
    } = &entry.body
    else {
        return Err(missing());
    };
    Ok(RedEvidence {
        files: files.clone(),
        selector: (**selector).clone(),
        markers: markers
            .iter()
            .map(|marker| {
                (
                    marker.path.clone(),
                    usize::try_from(marker.count).unwrap_or(usize::MAX),
                )
            })
            .collect(),
    })
}

/// Compares the worktree with red, refusing and recording a `tamper` refusal when red's
/// test file is gone or skip markers were added.
fn tamper_check<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    settings: &Settings,
    trusted: &Trusted,
    step: TddStep,
    red: &RedEvidence,
) -> Result<TestFileEvidence, StepError> {
    let path = red.selector.file.clone();
    let current = identify(worktree.root, std::slice::from_ref(&path), worktree.git)?;
    let blob = current.first().and_then(|file| file.blob.clone());
    let refuse = |reason: &str, paths: Vec<String>| -> Result<Link, StepError> {
        let context = trust::context(
            settings,
            Some(trusted.digest()),
            worktree.session.clone(),
            worktree.client.clone(),
        )?;
        Ok(worktree.record.append(
            &context,
            &Body::Refused {
                check: Check::Tamper,
                paths,
                reason: reason.to_string(),
            },
        )?)
    };
    let Some(blob) = blob else {
        let link = refuse(TEST_FILE_GONE, vec![path.clone()])?;
        return Err(StepError::TestFileGone {
            step: step.as_str(),
            path,
            link,
        });
    };
    let added = added_markers(
        worktree.root,
        &red.markers,
        std::slice::from_ref(&path),
        worktree.git,
    )?;
    if !added.is_empty() {
        let paths = added.iter().map(|marker| marker.path.clone()).collect();
        let link = refuse(MARKERS_ADDED, paths)?;
        return Err(StepError::MarkersAdded {
            step: step.as_str(),
            added,
            link,
        });
    }
    let bytes = std::fs::metadata(worktree.root.join(&path))
        .map_err(|source| SelectorError::Read {
            file: path.clone(),
            source,
        })?
        .len();
    Ok(TestFileEvidence {
        changed: blob != red.selector.blob,
        shrank: bytes < red.selector.bytes,
        red_bytes: Some(red.selector.bytes),
        current_bytes: Some(bytes),
        exists: true,
        path,
    })
}

/// The keys of other open cycles that already cover a file red declares: a declared
/// path another cycle covers, or another cycle's declared path these files cover. Two
/// patterns that overlap without naming a common path are not detected.
fn overlapping(
    entries: &[RecordEntry],
    key: &str,
    files: &CycleFiles,
) -> Result<Vec<String>, StepError> {
    let open: Vec<CycleState> = open_cycles(entries)
        .into_iter()
        .filter(|cycle| cycle.key != key)
        .collect();
    let plain = |path: &String| !path.contains(['*', '?']);
    let mut keys = Vec::new();
    for path in files.as_strings().iter().filter(|path| plain(path)) {
        for cycle in covering(&open, path)? {
            keys.push(cycle.key.clone());
        }
    }
    for cycle in &open {
        for path in cycle.files.iter().filter(|path| plain(path)) {
            if files.covers(path).map_err(CoverError::from)? {
                keys.push(cycle.key.clone());
            }
        }
    }
    keys.sort();
    keys.dedup();
    Ok(keys)
}

#[cfg(test)]
#[path = "tdd_step_tests.rs"]
mod tests;
