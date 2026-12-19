//! Recording a task [a Charge] and a bug [an Indictment] (the
//! verification-and-provenance-layer decision, decided on #13).
//!
//! A task is the anchor evidence attaches to: a name, a grouping key that the TDD cycles
//! opened for it share, an optional tracker reference, and the requirement IDs it traces
//! to. When the key is left out, the task's name is its key.
//!
//! A bug names the red step of its regression test, which must be a red `tdd_step` that
//! passed with its content held still, so a bug always links to a test seen failing.
//!
//! Both entries record the settings at the base as a gate run would read them, so the
//! record says which rules were in force when the task or bug was written.

use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::base_config::{SettingsError, load};
use crate::base_ref::{BaseError, ResolvedBase, current_base};
use crate::cycle::{CycleError, CycleKey};
use crate::record_entry::{Body, Context, GateStatus, RecordEntry};
use crate::record_hash::Link;
use crate::record_store::{Record, RecordError};
use crate::repository_state::RepositoryStore;
use crate::tdd::TddStep;
use crate::trust::{self, TrustError};

/// The longest task name, bug ID, or tracker reference, in characters.
pub const MAX_NAME_CHARS: usize = 200;

/// The longest bug link, in characters.
pub const MAX_LINK_CHARS: usize = 500;

/// The most requirement IDs one task may trace to.
pub const MAX_REQUIREMENTS: usize = 50;

/// The longest requirement ID, in characters.
pub const MAX_REQUIREMENT_CHARS: usize = 64;

/// The most qualifying red steps a refusal names.
const MAX_SUGGESTED: usize = 5;

/// A task or bug Malefica will not record.
#[derive(Debug, Error)]
pub enum RecordInputError {
    #[error("`{field}` must be 1 to {max} characters with no control characters; {advice}")]
    Text {
        field: &'static str,
        max: usize,
        advice: &'static str,
    },
    #[error("{0}")]
    Key(CycleError),
    #[error(
        "`requirements` lists {count} IDs; a task traces to at most {MAX_REQUIREMENTS} requirements"
    )]
    TooManyRequirements { count: usize },
    #[error(
        "`requirements` entry {}, `{id}`, must be 1 to {MAX_REQUIREMENT_CHARS} characters with no whitespace or control characters, such as `REQ-12`",
        index + 1,
        id = id.escape_debug()
    )]
    Requirement { index: usize, id: String },
    #[error(
        "`red` is entry {red}, which is not a red step that passed with its content held still, so it shows no test seen failing; {}",
        suggest(candidates)
    )]
    NotARed { red: u64, candidates: Vec<u64> },
    #[error("{0}")]
    Record(#[from] RecordError),
}

fn suggest(candidates: &[u64]) -> String {
    if candidates.is_empty() {
        return "write the regression test, run red with malefica_tdd_cycle, then record the bug with that entry's seq".to_string();
    }
    let listed: Vec<String> = candidates.iter().map(u64::to_string).collect();
    format!(
        "pass the seq of the regression test's red step; the latest that qualify are {}",
        listed.join(", ")
    )
}

/// Why the settings a task or bug would record cannot be read.
#[derive(Debug, Error)]
pub enum ContextError {
    #[error("{0}")]
    Base(#[from] BaseError),
    #[error("{0}")]
    Settings(SettingsError),
    #[error("{0}")]
    Trust(#[from] TrustError),
}

/// The context a task or bug entry records: the settings at the base, read as a gate
/// run reads them, with the trusted command set when one is in force, and the writer.
///
/// A base with no settings yet records no `config` and no `commands`, as a refusal
/// there would.
///
/// # Errors
///
/// Returns [`ContextError`] when the base cannot be used or its settings cannot be read,
/// with what to do next.
pub fn entry_context<G: Fn() -> Command + Copy>(
    root: &Path,
    store: &RepositoryStore<'_>,
    git: G,
    session: Option<String>,
    client: Option<String>,
) -> Result<Context, ContextError> {
    let resolved = current_base(root, store, git)?;
    match load(root, resolved.as_base(), git) {
        Ok(settings) => {
            let commands = match trust::check(store, &settings) {
                Ok(trusted) => Some(trusted.digest().clone()),
                Err(TrustError::Untrusted { .. }) => None,
                Err(error) => return Err(error.into()),
            };
            Ok(trust::context(
                &settings,
                commands.as_ref(),
                session,
                client,
            )?)
        }
        Err(SettingsError::NotConfigured { .. } | SettingsError::NoCommits) => Ok(Context {
            config: None,
            commands: None,
            base: match resolved {
                ResolvedBase::Ref { commit, .. } => Some(commit),
                ResolvedBase::NoBase => None,
            },
            session,
            client,
        }),
        Err(error) => Err(ContextError::Settings(error)),
    }
}

/// A task as a tool call gives it.
#[derive(Debug, Clone, Copy)]
pub struct TaskInput<'a> {
    pub name: &'a str,
    pub key: Option<&'a str>,
    pub tracker: Option<&'a str>,
    pub requirements: &'a [String],
}

/// A bug as a tool call gives it.
#[derive(Debug, Clone, Copy)]
pub struct BugInput<'a> {
    pub bug: &'a str,
    pub link: Option<&'a str>,
    pub red: u64,
}

/// Checks a task and builds its entry body.
///
/// # Errors
///
/// Returns [`RecordInputError`] naming the first field that is not acceptable.
pub fn task_body(input: &TaskInput<'_>) -> Result<Body, RecordInputError> {
    text(
        "name",
        input.name,
        MAX_NAME_CHARS,
        "name the task in a short phrase",
    )?;
    let key = CycleKey::parse(input.key.unwrap_or(input.name)).map_err(RecordInputError::Key)?;
    if let Some(tracker) = input.tracker {
        text(
            "tracker",
            tracker,
            MAX_NAME_CHARS,
            "pass the tracker reference, such as an issue number, or leave it out",
        )?;
    }
    if input.requirements.len() > MAX_REQUIREMENTS {
        return Err(RecordInputError::TooManyRequirements {
            count: input.requirements.len(),
        });
    }
    for (index, id) in input.requirements.iter().enumerate() {
        let length = id.chars().count();
        if length == 0
            || length > MAX_REQUIREMENT_CHARS
            || id.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(RecordInputError::Requirement {
                index,
                id: id.clone(),
            });
        }
    }
    Ok(Body::Task {
        name: input.name.to_string(),
        key: key.as_str().to_string(),
        tracker: input.tracker.map(str::to_string),
        requirements: input.requirements.to_vec(),
    })
}

/// Checks a bug against the record and builds its entry body.
///
/// # Errors
///
/// Returns [`RecordInputError`] naming the first field that is not acceptable, or
/// naming the red steps that would qualify when `red` does not.
pub fn bug_body(input: &BugInput<'_>, entries: &[RecordEntry]) -> Result<Body, RecordInputError> {
    text(
        "bug",
        input.bug,
        MAX_NAME_CHARS,
        "pass the bug's ID, such as its issue number",
    )?;
    if let Some(link) = input.link {
        text(
            "link",
            link,
            MAX_LINK_CHARS,
            "pass the tracker link, or leave it out",
        )?;
    }
    let qualifies = |entry: &RecordEntry| match &entry.body {
        Body::TddStep {
            step: TddStep::Red,
            receipt,
            changed,
            ..
        } => receipt.status == GateStatus::Pass && changed.is_empty(),
        _ => false,
    };
    if !entries
        .iter()
        .any(|entry| entry.seq == input.red && qualifies(entry))
    {
        let candidates = entries
            .iter()
            .rev()
            .filter(|entry| qualifies(entry))
            .take(MAX_SUGGESTED)
            .map(|entry| entry.seq)
            .collect();
        return Err(RecordInputError::NotARed {
            red: input.red,
            candidates,
        });
    }
    Ok(Body::Bug {
        bug: input.bug.to_string(),
        link: input.link.map(str::to_string),
        red: input.red,
    })
}

/// Records a task.
///
/// # Errors
///
/// Returns [`RecordInputError`] when the task is not acceptable or cannot be appended.
pub fn record_task<G: Fn() -> Command>(
    record: &Record<'_, G>,
    context: &Context,
    input: &TaskInput<'_>,
) -> Result<Link, RecordInputError> {
    let body = task_body(input)?;
    Ok(record.append(context, &body)?)
}

/// Records a bug.
///
/// # Errors
///
/// Returns [`RecordInputError`] when the bug is not acceptable or cannot be appended.
pub fn record_bug<G: Fn() -> Command>(
    record: &Record<'_, G>,
    context: &Context,
    input: &BugInput<'_>,
) -> Result<Link, RecordInputError> {
    let body = bug_body(input, &record.read()?)?;
    Ok(record.append(context, &body)?)
}

fn text(
    field: &'static str,
    value: &str,
    max: usize,
    advice: &'static str,
) -> Result<(), RecordInputError> {
    let length = value.chars().count();
    if length == 0 || length > max || value.chars().any(char::is_control) {
        return Err(RecordInputError::Text { field, max, advice });
    }
    Ok(())
}

#[cfg(test)]
#[path = "task_record_tests.rs"]
mod tests;
