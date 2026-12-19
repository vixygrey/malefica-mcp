//! The tools' inputs and outputs, whose JSON Schemas the server publishes. Every doc
//! comment here is a schema description a model reads, so all of it stays plain
//! (the identity decision).

use malefica::base_config::Pending;
use malefica::base_ref::Standing;
use malefica::gate_diagnostics::DiagnosticExcerpt;
use malefica::hook_status::{HookState, HookStatus};
use malefica::record_entry::{GateExpectation, GateReceipt, GateStatus, RecordEntry};
use malefica::record_hash::Link;
use malefica::record_query::CycleState;
use malefica::status::{BaseStatus, SettingsStatus, Status};
use malefica::tdd::TddStep;
use malefica::test_integrity::TestFileEvidence;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A TDD step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Run a new test that must fail, and open a cycle.
    Red,
    /// Run red's test, which must now pass.
    Green,
    /// Run red's test again after cleaning up; it must still pass.
    Refactor,
}

impl From<Step> for TddStep {
    fn from(step: Step) -> Self {
        match step {
            Step::Red => Self::Red,
            Step::Green => Self::Green,
            Step::Refactor => Self::Refactor,
        }
    }
}

impl From<TddStep> for Step {
    fn from(step: TddStep) -> Self {
        match step {
            TddStep::Red => Self::Red,
            TddStep::Green => Self::Green,
            TddStep::Refactor => Self::Refactor,
        }
    }
}

/// One TDD step to run.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TddCycleInput {
    /// `red` after writing a failing test, `green` once it passes, and `refactor` after
    /// cleaning up.
    pub step: Step,
    /// The grouping key of the task this cycle is for, 1 to 200 characters. Use the
    /// same key for every step of the cycle.
    pub key: String,
    /// At red only: the implementation files the cycle is for, 1 to 100 paths or
    /// patterns relative to the repository root, such as `src/parse.rs` or `src/parse/**`.
    /// Leave it out at green and refactor, which keep red's files.
    #[serde(default)]
    pub files: Option<Vec<String>>,
    /// The test file, relative to the repository root. Green and refactor take red's.
    pub test_file: String,
    /// The test name, when the project's test command takes one. Green and refactor take
    /// red's.
    #[serde(default)]
    pub test_name: Option<String>,
}

/// A task to record.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordTaskInput {
    /// The task's name, 1 to 200 characters.
    pub name: String,
    /// The grouping key the task's TDD cycles use, 1 to 200 characters. Defaults to the
    /// name.
    #[serde(default)]
    pub key: Option<String>,
    /// The tracker reference, such as an issue number, up to 200 characters.
    #[serde(default)]
    pub tracker: Option<String>,
    /// The requirement IDs the task traces to, at most 50, each 1 to 64 characters with
    /// no whitespace, such as `REQ-12`.
    #[serde(default)]
    pub requirements: Vec<String>,
}

/// A bug to record.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordBugInput {
    /// The bug's ID, such as its issue number, 1 to 200 characters.
    pub bug: String,
    /// The tracker link, up to 500 characters.
    #[serde(default)]
    pub link: Option<String>,
    /// The `seq` of the red step that ran the bug's regression test. It must be a red
    /// step that passed with no file changing during the run.
    pub red: u64,
}

/// An entry kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// The record was created.
    Opened,
    /// A TDD step ran.
    TddStep,
    /// The verify gate ran.
    VerifyGate,
    /// A check refused.
    Refused,
    /// A task was recorded.
    Task,
    /// A bug was recorded.
    Bug,
    /// A person trusted a set of commands.
    Trusted,
    /// `malefica init` detected the project's commands.
    Detected,
}

impl EntryKind {
    /// The kind's name, as entries write it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Opened => "opened",
            Self::TddStep => "tdd_step",
            Self::VerifyGate => "verify_gate",
            Self::Refused => "refused",
            Self::Task => "task",
            Self::Bug => "bug",
            Self::Trusted => "trusted",
            Self::Detected => "detected",
        }
    }
}

/// Which entries to read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadRecordInput {
    /// Only entries of this kind.
    #[serde(default)]
    pub kind: Option<EntryKind>,
    /// Only TDD steps and tasks with this grouping key.
    #[serde(default)]
    pub key: Option<String>,
    /// Only entries at or after this `seq`. Pass a result's `next_seq` here to read the
    /// next page.
    #[serde(default)]
    pub from_seq: Option<u64>,
    /// Only entries at or before this `seq`.
    #[serde(default)]
    pub to_seq: Option<u64>,
    /// The most entries to return, 1 to 200. Defaults to 50.
    #[serde(default)]
    #[schemars(range(min = 1, max = 200))]
    pub limit: Option<usize>,
}

/// An entry Malefica wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Written {
    /// The entry's place in the record.
    pub seq: u64,
    /// The entry's SHA-256 hash, which chains it to the entry before.
    pub hash: String,
}

impl From<&Link> for Written {
    fn from(link: &Link) -> Self {
        Self {
            seq: link.seq,
            hash: link.hash.as_str().to_string(),
        }
    }
}

/// How a command's run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// It exited as the step requires.
    Pass,
    /// It exited otherwise.
    Failure,
    /// It ran past its time limit and was stopped.
    Timeout,
}

/// The exit a step requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Expected {
    /// Exit code 0.
    Zero,
    /// A nonzero exit code from a test that ran.
    Nonzero,
}

/// What Malefica observed of one command's run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Run {
    /// The command's name in the project's settings.
    pub name: String,
    /// How the run ended.
    pub status: RunStatus,
    /// The exit the step requires.
    pub expected: Expected,
    /// The exit code, or null when the command was stopped by a signal.
    pub exit_code: Option<i32>,
    /// How long the command ran, in milliseconds.
    pub duration_ms: u64,
    /// How long the run waited for other runs in this worktree first, in milliseconds.
    pub waited_ms: u64,
}

impl From<&GateReceipt> for Run {
    fn from(receipt: &GateReceipt) -> Self {
        Self {
            name: receipt.name.clone(),
            status: match receipt.status {
                GateStatus::Pass => RunStatus::Pass,
                GateStatus::Failure => RunStatus::Failure,
                GateStatus::Timeout => RunStatus::Timeout,
            },
            expected: match receipt.expectation {
                GateExpectation::Zero => Expected::Zero,
                GateExpectation::Nonzero => Expected::Nonzero,
            },
            exit_code: receipt.exit_code,
            duration_ms: receipt.duration_ms,
            waited_ms: receipt.waited_ms,
        }
    }
}

/// The end of what a command wrote to standard error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Diagnostic {
    /// The text, with secrets removed.
    pub text: String,
    /// Whether the command wrote more than this.
    pub truncated: bool,
}

impl Diagnostic {
    pub fn of(excerpt: &DiagnosticExcerpt, kept_less: bool) -> Self {
        Self {
            text: excerpt.text.clone(),
            truncated: excerpt.truncated || kept_less,
        }
    }
}

/// What green or refactor saw of red's test file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TestFileCheck {
    /// The test file red ran.
    pub path: String,
    /// Whether its content differs from what red ran.
    pub changed: bool,
    /// Whether it is smaller than what red ran.
    pub shrank: bool,
}

impl From<&TestFileEvidence> for TestFileCheck {
    fn from(evidence: &TestFileEvidence) -> Self {
        Self {
            path: evidence.path.clone(),
            changed: evidence.changed,
            shrank: evidence.shrank,
        }
    }
}

/// The result of a TDD step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TddCycleOutput {
    /// The `tdd_step` entry recorded.
    pub entry: Written,
    /// The step that ran.
    pub step: Step,
    /// The cycle's grouping key.
    pub key: String,
    /// Whether the step passed with no file changing during the run, so the cycle moved
    /// forward.
    pub passed: bool,
    /// The test command's run.
    pub run: Run,
    /// Files whose content changed while the test ran. Any change means the step does
    /// not count; run it again.
    pub changed: Vec<String>,
    /// At green and refactor, what was seen of red's test file.
    pub test_file: Option<TestFileCheck>,
    /// At red, the keys of other open cycles that already cover some of these files.
    pub overlapping: Vec<String>,
    /// Whether HEAD has settings changes that apply only after they are merged into the
    /// base and fetched.
    pub settings_pending: bool,
    /// Malefica's git hooks that do not run in this repository, so its commits or
    /// pushes go unchecked; the summary says what each one loses and what to do.
    pub hooks_not_running: Vec<String>,
    /// When the step did not pass, the end of the test command's standard error.
    pub diagnostic: Option<Diagnostic>,
}

/// A verify command that did not pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CommandFailure {
    /// The command's name.
    pub name: String,
    /// The end of what it wrote to standard error.
    pub diagnostic: Diagnostic,
}

/// The result of a verify gate run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct VerifyGateOutput {
    /// The `verify_gate` entry recorded.
    pub entry: Written,
    /// Whether every command passed with no file changing during the run.
    pub passed: bool,
    /// Each command's run, in order.
    pub runs: Vec<Run>,
    /// Files whose content changed while the commands ran. Any change means the run
    /// does not count as passing; run it again.
    pub changed: Vec<String>,
    /// The commands that did not pass.
    pub failures: Vec<CommandFailure>,
    /// Whether HEAD has settings changes that apply only after they are merged into the
    /// base and fetched.
    pub settings_pending: bool,
    /// Malefica's git hooks that do not run in this repository, so its commits or
    /// pushes go unchecked; the summary says what each one loses and what to do.
    pub hooks_not_running: Vec<String>,
}

/// The result of recording a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RecordTaskOutput {
    /// The `task` entry recorded.
    pub entry: Written,
    /// The grouping key to use for the task's TDD cycles.
    pub key: String,
}

/// The result of recording a bug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RecordBugOutput {
    /// The `bug` entry recorded.
    pub entry: Written,
    /// The `seq` of the bug's red step.
    pub red: u64,
}

/// One record entry, with the fields described in Malefica's record format.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Entry {
    /// The entry's place in the record.
    pub seq: u64,
    /// The entry's SHA-256 hash.
    pub hash: String,
    /// The entry's kind.
    pub kind: EntryKind,
    /// The UTC date it was written, as `YYYY-MM-DD`.
    pub date: String,
    /// The UTC time it was written, as `HH:MM:SSZ`.
    pub time: String,
    /// The SHA-256 of the settings it was written under, or null when there were none.
    pub config: Option<String>,
    /// The SHA-256 of the trusted command set in force, or null when none was.
    pub commands: Option<String>,
    /// The base commit the settings came from, or null when no base was chosen.
    pub base: Option<String>,
    /// The session ID of the server or hook that wrote it, or null.
    pub session: Option<String>,
    /// The client name the host reported, or null.
    pub client: Option<String>,
    /// The fields of the entry's kind.
    #[serde(flatten)]
    pub fields: Map<String, Value>,
}

impl Entry {
    /// The entry as a tool shows it, or why it cannot be shown.
    pub fn of(entry: &RecordEntry, kind: EntryKind) -> Result<Self, serde_json::Error> {
        let mut fields = match serde_json::to_value(&entry.body)? {
            Value::Object(fields) => fields,
            other => {
                return Err(serde::ser::Error::custom(format!(
                    "entry {} has a body that is not an object: {other}",
                    entry.seq
                )));
            }
        };
        fields.remove("kind");
        let context = &entry.context;
        Ok(Self {
            seq: entry.seq,
            hash: entry.hash.as_str().to_string(),
            kind,
            date: entry.stamp.date.clone(),
            time: entry.stamp.time.clone(),
            config: context
                .config
                .as_ref()
                .map(|digest| digest.as_str().to_string()),
            commands: context
                .commands
                .as_ref()
                .map(|digest| digest.as_str().to_string()),
            base: context.base.as_ref().map(|id| id.as_str().to_string()),
            session: context.session.clone(),
            client: context.client.clone(),
            fields,
        })
    }
}

/// A page of the record.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ReadRecordOutput {
    /// The matching entries, oldest first.
    pub entries: Vec<Entry>,
    /// The `from_seq` that reads the next page, or null when this is the last.
    pub next_seq: Option<u64>,
}

/// Where the settings come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BaseKind {
    /// No base is chosen yet, so nothing can run; a person runs `malefica trust` in a
    /// terminal to choose one.
    NotChosen,
    /// No base was chosen: settings come from HEAD.
    NoBase,
    /// A remote-tracking branch.
    Branch,
}

/// How the base branch stands against the commit last accepted for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BaseStanding {
    /// It still points to the accepted commit.
    Current,
    /// It moved forward from the accepted commit; the next run accepts it.
    MovedForward,
    /// It moved to a commit that does not descend from the accepted one; a person must
    /// choose the base again with `malefica trust --base` in a terminal.
    Rewritten,
    /// The accepted commit is gone; a person must choose the base again.
    AcceptedMissing,
    /// The branch is gone; fetch it, or a person chooses the base again.
    Gone,
}

/// The base the settings come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BaseView {
    /// Which kind of base.
    pub kind: BaseKind,
    /// The branch, such as `origin/main`, when the base is one.
    pub name: Option<String>,
    /// The commit last accepted for the branch.
    pub accepted: Option<String>,
    /// How the branch stands against that commit.
    pub standing: Option<BaseStanding>,
    /// The commit the branch points to now, when it moved.
    pub current: Option<String>,
}

impl From<&BaseStatus> for BaseView {
    fn from(base: &BaseStatus) -> Self {
        match base {
            BaseStatus::NotChosen => Self::plain(BaseKind::NotChosen),
            BaseStatus::NoBase => Self::plain(BaseKind::NoBase),
            BaseStatus::Ref {
                name,
                accepted,
                standing,
            } => {
                let (standing, current) = match standing {
                    None => (BaseStanding::Gone, None),
                    Some(Standing::Current) => (BaseStanding::Current, None),
                    Some(Standing::MovedForward(commit)) => {
                        (BaseStanding::MovedForward, Some(commit))
                    }
                    Some(Standing::Rewritten(commit)) => (BaseStanding::Rewritten, Some(commit)),
                    Some(Standing::AcceptedMissing(commit)) => {
                        (BaseStanding::AcceptedMissing, Some(commit))
                    }
                };
                Self {
                    kind: BaseKind::Branch,
                    name: Some(name.clone()),
                    accepted: Some(accepted.as_str().to_string()),
                    standing: Some(standing),
                    current: current.map(|commit| commit.as_str().to_string()),
                }
            }
        }
    }
}

impl BaseView {
    const fn plain(kind: BaseKind) -> Self {
        Self {
            kind,
            name: None,
            accepted: None,
            standing: None,
            current: None,
        }
    }
}

/// Whether the base's settings can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SettingsState {
    /// The base has settings.
    Configured,
    /// The base has no `.malefica/config/` yet.
    NotConfigured,
    /// The settings cannot be used; `problem` says why and what to do.
    Unusable,
}

/// Whether HEAD holds settings changes that are not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PendingSettings {
    /// None.
    None,
    /// HEAD's settings differ from the base's; they apply after a merge and a fetch.
    Differs,
    /// HEAD's settings cannot be read; they would be refused after a merge too.
    Unreadable,
}

/// The base's settings and whether their commands are trusted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SettingsView {
    /// Whether the settings can be used.
    pub state: SettingsState,
    /// Whether a person trusted the settings' commands. Only `malefica trust` in a
    /// terminal can trust them.
    pub trusted: bool,
    /// The SHA-256 of the settings' command set.
    pub commands: Option<String>,
    /// Whether HEAD holds settings changes that are not applied.
    pub pending: PendingSettings,
    /// Why the settings, or HEAD's pending settings, cannot be used, with what to do.
    pub problem: Option<String>,
}

impl From<&SettingsStatus> for SettingsView {
    fn from(settings: &SettingsStatus) -> Self {
        match settings {
            SettingsStatus::Configured {
                trusted,
                commands,
                pending,
            } => {
                let (pending, problem) = match pending {
                    Pending::None => (PendingSettings::None, None),
                    Pending::Differs => (PendingSettings::Differs, None),
                    Pending::Unreadable { reason } => {
                        (PendingSettings::Unreadable, Some(reason.clone()))
                    }
                };
                Self {
                    state: SettingsState::Configured,
                    trusted: *trusted,
                    commands: Some(commands.as_str().to_string()),
                    pending,
                    problem,
                }
            }
            SettingsStatus::NotConfigured => Self {
                state: SettingsState::NotConfigured,
                trusted: false,
                commands: None,
                pending: PendingSettings::None,
                problem: None,
            },
            SettingsStatus::Unusable { reason } => Self {
                state: SettingsState::Unusable,
                trusted: false,
                commands: None,
                pending: PendingSettings::None,
                problem: Some(reason.clone()),
            },
        }
    }
}

/// A TDD cycle at red or green.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OpenCycle {
    /// The grouping key.
    pub key: String,
    /// The cycle's latest step that passed.
    pub step: Step,
    /// That step's `seq`.
    pub seq: u64,
    /// The files the cycle covers, as red declared them.
    pub files: Vec<String>,
    /// The `seq` of the red step that opened the cycle.
    pub red: Option<u64>,
}

impl From<&CycleState> for OpenCycle {
    fn from(cycle: &CycleState) -> Self {
        Self {
            key: cycle.key.clone(),
            step: cycle.step.into(),
            seq: cycle.seq,
            files: cycle.files.clone(),
            red: cycle.red,
        }
    }
}

/// Whether git runs one of Malefica's hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HookRun {
    /// The hook git runs calls Malefica itself.
    Active,
    /// The hook git runs starts a hook manager whose configuration calls Malefica.
    ThroughManager,
    /// The hook is installed or configured, but git does not run it.
    Inactive,
    /// Nothing calls it.
    Missing,
}

/// One of Malefica's git hooks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct HookView {
    /// The hook: `pre-commit`, `commit-msg`, `post-commit`, or `pre-push`.
    pub name: String,
    /// Whether git runs it.
    pub state: HookRun,
    /// The hook manager that calls it, when one does.
    pub manager: Option<String>,
    /// What is lost while it does not run, and what to do, or null when it runs.
    pub warning: Option<String>,
}

impl From<&HookStatus> for HookView {
    fn from(hook: &HookStatus) -> Self {
        let (state, manager) = match &hook.state {
            HookState::Active => (HookRun::Active, None),
            HookState::ThroughManager { manager } => {
                (HookRun::ThroughManager, Some((*manager).to_string()))
            }
            HookState::Inactive { .. } => (HookRun::Inactive, None),
            HookState::Missing => (HookRun::Missing, None),
        };
        Self {
            name: hook.name.to_string(),
            state,
            manager,
            warning: hook.warning(),
        }
    }
}

/// Malefica's state in this worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct StatusOutput {
    /// This server's session ID, which every entry it writes carries.
    pub session: String,
    /// Where the settings come from.
    pub base: BaseView,
    /// The settings and whether their commands are trusted.
    pub settings: SettingsView,
    /// Every cycle at red or green, whatever its key.
    pub open_cycles: Vec<OpenCycle>,
    /// How many runs hold a place in this worktree's gate queue.
    pub queued: usize,
    /// The record's last `seq`, or null before its first entry.
    pub head_seq: Option<u64>,
    /// Each of Malefica's git hooks, and whether git runs it.
    pub hooks: Vec<HookView>,
}

impl StatusOutput {
    pub fn of(status: &Status, session: &str) -> Self {
        Self {
            session: session.to_string(),
            base: (&status.base).into(),
            settings: (&status.settings).into(),
            open_cycles: status.open_cycles.iter().map(OpenCycle::from).collect(),
            queued: status.queued,
            head_seq: status.head_seq,
            hooks: status.hooks.iter().map(HookView::from).collect(),
        }
    }
}
