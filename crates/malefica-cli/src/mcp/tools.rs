//! What each tool does, as plain functions over a worktree. They block on git, the
//! gate commands, and file locks, so the server calls them off its async threads.
//!
//! No tool grants trust, changes settings, or writes outside the record (the
//! verification-and-provenance-layer decision). Reading the base may accept a base
//! branch that moved forward, as every check does (the settings-from-the-base
//! decision).

use std::path::PathBuf;
use std::process::Command;

use malefica::base_config::{Pending, Settings, load};
use malefica::base_ref::current_base;
use malefica::cancel::Cancel;
use malefica::fs_boundary::RepositoryFs;
use malefica::gate_queue::QueueError;
use malefica::gate_runner::RunError;
use malefica::hook_status::{HookStatus, hook_status};
use malefica::progress::Progress;
use malefica::record_store::Record;
use malefica::record_view::{self, Query};
use malefica::repository_state::RepositoryStore;
use malefica::state_dir::StateDir;
use malefica::status::status as read_status;
use malefica::task_record::{
    BugInput, TaskInput, entry_context, record_bug as append_bug, record_task as append_task,
};
use malefica::tdd::TddStep;
use malefica::tdd_step::{Request, StepError, tdd_step};
use malefica::verify_gate::{VerifyError, Worktree, verify};

use super::reply::Reply;
use super::schema::{
    BaseKind, CommandFailure, Diagnostic, Entry, EntryKind, PendingSettings, ReadRecordInput,
    ReadRecordOutput, RecordBugInput, RecordBugOutput, RecordTaskInput, RecordTaskOutput, Run,
    SettingsState, StatusOutput, TddCycleInput, TddCycleOutput, TestFileCheck, VerifyGateOutput,
    Written,
};

/// The worktree the server serves.
#[derive(Debug)]
pub struct Place {
    pub root: PathBuf,
    pub fs: RepositoryFs,
    pub state: StateDir,
}

/// Who is calling: the server's session and the client the host reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub session: String,
    pub client: Option<String>,
}

fn git() -> Command {
    Command::new("git")
}

impl Place {
    fn store(&self) -> Result<RepositoryStore<'_>, String> {
        RepositoryStore::open(&self.root, &self.state, git).map_err(|error| error.to_string())
    }

    fn record(&self) -> Record<'_, fn() -> Command> {
        Record::new(&self.root, &self.fs, &self.state, git)
    }

    /// The settings at the base, as every run reads them.
    fn settings(&self, store: &RepositoryStore<'_>) -> Result<Settings, String> {
        let resolved = current_base(&self.root, store, git).map_err(|error| error.to_string())?;
        load(&self.root, resolved.as_base(), git).map_err(|error| error.to_string())
    }
}

/// `malefica_tdd_cycle`: runs one TDD step.
pub fn tdd_cycle(
    place: &Place,
    caller: &Caller,
    input: &TddCycleInput,
    cancel: &Cancel,
    progress: &Progress,
) -> Reply {
    let store = match place.store() {
        Ok(store) => store,
        Err(message) => return Reply::Refusal(message),
    };
    let settings = match place.settings(&store) {
        Ok(settings) => settings,
        Err(message) => return Reply::Refusal(message),
    };
    let hooks = match hook_status(&place.root, git) {
        Ok(hooks) => hooks,
        Err(error) => return Reply::Refusal(error.to_string()),
    };
    let record = place.record();
    let worktree = Worktree {
        root: &place.root,
        fs: &place.fs,
        store: &store,
        record: &record,
        git,
        session: Some(caller.session.clone()),
        client: caller.client.clone(),
        cancel,
        progress,
    };
    let request = Request {
        step: input.step.into(),
        key: &input.key,
        files: input.files.as_deref(),
        test_file: &input.test_file,
        test_name: input.test_name.as_deref(),
    };
    match tdd_step(&worktree, &settings, &request, |name| {
        std::env::var_os(name)
    }) {
        Ok(stepped) => {
            let passed = stepped.passed();
            let output = TddCycleOutput {
                entry: Written::from(&stepped.link),
                step: stepped.step.into(),
                key: input.key.clone(),
                passed,
                run: Run::from(&stepped.receipt),
                changed: stepped.changed.clone(),
                test_file: stepped.test_file.as_ref().map(TestFileCheck::from),
                overlapping: stepped.overlapping.clone(),
                settings_pending: stepped.pending != Pending::None,
                hooks_not_running: not_running(&hooks),
                diagnostic: stepped
                    .diagnostic
                    .as_ref()
                    .map(|excerpt| Diagnostic::of(excerpt, false)),
            };
            let summary = with_hook_warnings(stepped.summary(), &hooks);
            Reply::answer(&output, summary, !passed)
        }
        Err(StepError::Untrusted { message, link }) => Reply::Refusal(format!(
            "{message} The refusal is recorded as entry {}.",
            link.seq
        )),
        Err(
            error @ (StepError::Run(RunError::Cancelled) | StepError::Queue(QueueError::Cancelled)),
        ) => Reply::Cancelled(error.to_string()),
        Err(error) => Reply::Refusal(error.to_string()),
    }
}

/// `malefica_verify_gate`: runs every verify command.
pub fn verify_gate(place: &Place, caller: &Caller, cancel: &Cancel, progress: &Progress) -> Reply {
    let store = match place.store() {
        Ok(store) => store,
        Err(message) => return Reply::Refusal(message),
    };
    let settings = match place.settings(&store) {
        Ok(settings) => settings,
        Err(message) => return Reply::Refusal(message),
    };
    let hooks = match hook_status(&place.root, git) {
        Ok(hooks) => hooks,
        Err(error) => return Reply::Refusal(error.to_string()),
    };
    let record = place.record();
    let worktree = Worktree {
        root: &place.root,
        fs: &place.fs,
        store: &store,
        record: &record,
        git,
        session: Some(caller.session.clone()),
        client: caller.client.clone(),
        cancel,
        progress,
    };
    match verify(&worktree, &settings, |name| std::env::var_os(name)) {
        Ok(verified) => {
            let passed = verified.passed();
            let output = VerifyGateOutput {
                entry: Written::from(&verified.link),
                passed,
                runs: verified.receipts.iter().map(Run::from).collect(),
                changed: verified.changed.clone(),
                failures: verified
                    .failures
                    .iter()
                    .map(|failure| CommandFailure {
                        name: failure.name.clone(),
                        diagnostic: Diagnostic::of(&failure.diagnostic, failure.truncated),
                    })
                    .collect(),
                settings_pending: verified.pending != Pending::None,
                hooks_not_running: not_running(&hooks),
            };
            let summary = with_hook_warnings(verified.summary(), &hooks);
            Reply::answer(&output, summary, !passed)
        }
        Err(VerifyError::Untrusted { message, link }) => Reply::Refusal(format!(
            "{message} The refusal is recorded as entry {}.",
            link.seq
        )),
        Err(
            error @ (VerifyError::Run {
                source: RunError::Cancelled,
                ..
            }
            | VerifyError::Queue(QueueError::Cancelled)),
        ) => Reply::Cancelled(error.to_string()),
        Err(error) => Reply::Refusal(error.to_string()),
    }
}

/// `malefica_record_task`: records a task.
pub fn record_task(place: &Place, caller: &Caller, input: &RecordTaskInput) -> Reply {
    let store = match place.store() {
        Ok(store) => store,
        Err(message) => return Reply::Refusal(message),
    };
    let context = match entry_context(
        &place.root,
        &store,
        git,
        Some(caller.session.clone()),
        caller.client.clone(),
    ) {
        Ok(context) => context,
        Err(error) => return Reply::Refusal(error.to_string()),
    };
    let task = TaskInput {
        name: &input.name,
        key: input.key.as_deref(),
        tracker: input.tracker.as_deref(),
        requirements: &input.requirements,
    };
    match append_task(&place.record(), &context, &task) {
        Ok(link) => {
            let key = input.key.clone().unwrap_or_else(|| input.name.clone());
            let summary = format!(
                "task recorded: entry {}; use the key `{key}` for its TDD cycles",
                link.seq
            );
            let output = RecordTaskOutput {
                entry: Written::from(&link),
                key,
            };
            Reply::answer(&output, summary, false)
        }
        Err(error) => Reply::Refusal(error.to_string()),
    }
}

/// `malefica_record_bug`: records a bug against the red step of its regression test.
pub fn record_bug(place: &Place, caller: &Caller, input: &RecordBugInput) -> Reply {
    let store = match place.store() {
        Ok(store) => store,
        Err(message) => return Reply::Refusal(message),
    };
    let context = match entry_context(
        &place.root,
        &store,
        git,
        Some(caller.session.clone()),
        caller.client.clone(),
    ) {
        Ok(context) => context,
        Err(error) => return Reply::Refusal(error.to_string()),
    };
    let bug = BugInput {
        bug: &input.bug,
        link: input.link.as_deref(),
        red: input.red,
    };
    match append_bug(&place.record(), &context, &bug) {
        Ok(link) => {
            let summary = format!(
                "bug recorded: entry {}, linked to the red step at entry {}",
                link.seq, input.red
            );
            let output = RecordBugOutput {
                entry: Written::from(&link),
                red: input.red,
            };
            Reply::answer(&output, summary, false)
        }
        Err(error) => Reply::Refusal(error.to_string()),
    }
}

/// The advice when a page of the record is over the size cap.
pub const READ_RECORD_ADVICE: &str =
    "ask for fewer entries with `limit`, and read the rest a page at a time with `from_seq`";

/// `malefica_read_record`: reads a page of the record.
pub fn read_record(place: &Place, input: &ReadRecordInput) -> Reply {
    let entries = match place.record().read() {
        Ok(entries) => entries,
        Err(error) => return Reply::Refusal(error.to_string()),
    };
    let query = Query {
        kind: input.kind.map(|kind| kind.as_str().to_string()),
        key: input.key.clone(),
        from_seq: input.from_seq,
        to_seq: input.to_seq,
        limit: input.limit,
    };
    let page = match record_view::page(&entries, &query) {
        Ok(page) => page,
        Err(error) => return Reply::Refusal(error.to_string()),
    };
    let mut shown = Vec::with_capacity(page.entries.len());
    let mut lines = Vec::with_capacity(page.entries.len() + 1);
    for entry in &page.entries {
        let Some(kind) = kind_of(entry.body.kind()) else {
            return Reply::Refusal(format!(
                "entry {} has the kind `{}`, which this version of Malefica cannot show; this is a bug in Malefica, so report it",
                entry.seq,
                entry.body.kind()
            ));
        };
        match Entry::of(entry, kind) {
            Ok(view) => {
                lines.push(format!(
                    "{} {} {} {}",
                    entry.seq,
                    entry.stamp.date,
                    entry.stamp.time,
                    kind.as_str()
                ));
                shown.push(view);
            }
            Err(error) => {
                return Reply::Refusal(format!(
                    "cannot show entry {}: {error}; this is a bug in Malefica, so report it",
                    entry.seq
                ));
            }
        }
    }
    let heading = match (shown.len(), page.next_seq) {
        (0, _) => "no entries match".to_string(),
        (count, Some(next)) => {
            format!("{count} entries; read the next page with `from_seq` {next}")
        }
        (count, None) => format!("{count} entries; this is the last page"),
    };
    lines.insert(0, heading);
    let output = ReadRecordOutput {
        entries: shown,
        next_seq: page.next_seq,
    };
    Reply::answer(&output, lines.join("\n"), false)
}

fn kind_of(name: &str) -> Option<EntryKind> {
    [
        EntryKind::Opened,
        EntryKind::TddStep,
        EntryKind::VerifyGate,
        EntryKind::Refused,
        EntryKind::Task,
        EntryKind::Bug,
        EntryKind::Trusted,
        EntryKind::Detected,
    ]
    .into_iter()
    .find(|kind| kind.as_str() == name)
}

/// `malefica_status`: reports trust, the base, settings, open cycles, and the queue.
pub fn status(place: &Place, caller: &Caller) -> Reply {
    let store = match place.store() {
        Ok(store) => store,
        Err(message) => return Reply::Refusal(message),
    };
    match read_status(&place.root, &place.fs, &store, &place.record(), git) {
        Ok(status) => {
            let output = StatusOutput::of(&status, &caller.session);
            Reply::answer(&output, status_summary(&output), false)
        }
        Err(error) => Reply::Refusal(error.to_string()),
    }
}

/// The names of the hooks git does not run.
fn not_running(hooks: &[HookStatus]) -> Vec<String> {
    hooks
        .iter()
        .filter(|hook| !hook.runs())
        .map(|hook| hook.name.to_string())
        .collect()
}

/// `lines`, then a warning for each hook git does not run, joined into a summary.
fn with_hook_warnings(mut lines: Vec<String>, hooks: &[HookStatus]) -> String {
    lines.extend(hooks.iter().filter_map(HookStatus::warning));
    lines.join("\n")
}

fn status_summary(status: &StatusOutput) -> String {
    let mut lines = Vec::new();
    lines.push(match status.base.kind {
        BaseKind::NotChosen => {
            "base: not chosen; a person runs `malefica trust` in a terminal to choose it"
                .to_string()
        }
        BaseKind::NoBase => "base: none; settings come from HEAD".to_string(),
        BaseKind::Branch => format!("base: {}", status.base.name.as_deref().unwrap_or_default()),
    });
    lines.push(match status.settings.state {
        SettingsState::Configured if status.settings.trusted => {
            "settings: configured, commands trusted".to_string()
        }
        SettingsState::Configured => "settings: configured, commands not trusted; a person runs `malefica trust` in a terminal to trust them".to_string(),
        SettingsState::NotConfigured => "settings: not configured on the base; commit `.malefica/config/gates.toml` and merge it".to_string(),
        SettingsState::Unusable => "settings: cannot be used".to_string(),
    });
    if let Some(problem) = &status.settings.problem {
        lines.push(problem.clone());
    }
    match status.settings.pending {
        PendingSettings::None => {}
        PendingSettings::Differs | PendingSettings::Unreadable => lines.push(
            "HEAD has settings changes that apply only after they are merged into the base and fetched".to_string(),
        ),
    }
    if status.open_cycles.is_empty() {
        lines.push("open cycles: none".to_string());
    }
    for cycle in &status.open_cycles {
        lines.push(format!(
            "open cycle `{}`: at {}, entry {}",
            cycle.key,
            TddStep::from(cycle.step).as_str(),
            cycle.seq
        ));
    }
    if status.hooks.iter().all(|hook| hook.warning.is_none()) {
        lines.push("hooks: all of Malefica's git hooks run".to_string());
    }
    lines.extend(status.hooks.iter().filter_map(|hook| hook.warning.clone()));
    lines.push(format!("runs in the gate queue: {}", status.queued));
    lines.push(match status.head_seq {
        Some(seq) => format!("record: last entry {seq}"),
        None => "record: no entries yet".to_string(),
    });
    lines.push(format!("session: {}", status.session));
    lines.join("\n")
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
