//! `malefica trust`: a person chooses the base and trusts the commands it runs
//! (the project-trust decision, the settings-from-the-base decision).
//!
//! Choosing a base and granting trust both widen what Malefica will run, so they need
//! an interactive terminal: an agent cannot answer a prompt it never sees. Listing what
//! is trusted, and revoking trust, only inform or narrow, so they work anywhere.
//!
//! Everything here asks a person to act or tells them what happened, so it is plain,
//! with no themed words (identity rule 7).

use std::io;
use std::path::Path;
use std::process::Command;

use crate::base_config::{Pending, Settings, load};
use crate::base_ref::{
    ResolvedBase, current_base, proposed_base, remote_refs, resolve_ref, short_name,
};
use crate::command_set::CommandSet;
use crate::record_entry::TrustSource;
use crate::record_store::Record;
use crate::repository_state::{BaseChoice, Granted, MAX_TRUSTED_SETS, RepositoryStore};
use crate::trust::{grant, revoke};

/// Where the command talks to the person running it.
pub trait Terminal {
    /// Whether a person is at an interactive terminal.
    fn is_interactive(&self) -> bool;
    /// Shows `text`, followed by a newline.
    ///
    /// # Errors
    ///
    /// Returns the error writing failed with.
    fn say(&mut self, text: &str) -> io::Result<()>;
    /// Shows `question` and reads one line of answer, without its newline, or `None`
    /// at the end of input.
    ///
    /// # Errors
    ///
    /// Returns the error reading or writing failed with.
    fn ask(&mut self, question: &str) -> io::Result<Option<String>>;
}

/// What `malefica trust` was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Choose the base if none is chosen, then trust the base's commands.
    Trust,
    /// Choose the base again, then trust its commands.
    ChooseBase,
    /// Show the base and every trusted command set.
    List,
    /// Stop trusting the base's commands.
    Revoke,
}

/// What the command needs from the worktree it runs in.
pub struct Worktree<'a, G: Fn() -> Command> {
    /// The worktree root.
    pub root: &'a Path,
    /// The repository's trust and base file.
    pub store: &'a RepositoryStore<'a>,
    /// The worktree's evidence record, which records each grant.
    pub record: &'a Record<'a, G>,
    /// How to run git.
    pub git: G,
}

/// Runs `action`, talking to `terminal`, and returns the message to end with when the
/// command could not do its job.
///
/// # Errors
///
/// Returns the message to show, already saying what to do next.
pub fn run<G: Fn() -> Command + Copy>(
    action: Action,
    worktree: &Worktree<'_, G>,
    terminal: &mut impl Terminal,
    now: jiff::Timestamp,
) -> Result<(), String> {
    let result = match action {
        Action::List => list(worktree, terminal),
        Action::Revoke => revoke_base_commands(worktree, terminal),
        Action::Trust | Action::ChooseBase => {
            if !terminal.is_interactive() {
                return Err(
                    "`malefica trust` needs an interactive terminal, because only a person may choose the base and trust the commands Malefica runs; run it yourself in a terminal"
                        .to_string(),
                );
            }
            choose_then_trust(action, worktree, terminal, now)
        }
    };
    result.map_err(|problem| match problem {
        Problem::Io(error) => {
            format!("cannot use the terminal: {error}; run `malefica trust` again in a terminal")
        }
        Problem::Message(message) => message,
    })
}

fn choose_then_trust<G: Fn() -> Command + Copy>(
    action: Action,
    worktree: &Worktree<'_, G>,
    terminal: &mut impl Terminal,
    now: jiff::Timestamp,
) -> Result<(), Problem> {
    let chosen = worktree.store.read().map_err(message)?.base;
    if action == Action::ChooseBase || chosen.is_none() {
        choose_base(worktree, terminal)?;
    }
    trust_base_commands(worktree, terminal, now, TrustSource::Trust)
}

fn revoke_base_commands<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    terminal: &mut impl Terminal,
) -> Result<(), Problem> {
    let (_, settings) = settings(worktree)?;
    let revoked = revoke(worktree.store, &settings).map_err(message)?;
    terminal.say(if revoked {
        "Trust removed. Malefica will not run these commands until a person trusts them again with `malefica trust`."
    } else {
        "These commands were not trusted, so nothing changed."
    })?;
    Ok(())
}

/// A failure while talking to the person.
pub(crate) enum Problem {
    Io(io::Error),
    Message(String),
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// A failure that already says what to do next.
fn message(error: impl std::fmt::Display) -> Problem {
    Problem::Message(error.to_string())
}

/// Asks the person to choose the base, and keeps the choice.
pub(crate) fn choose_base<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    terminal: &mut impl Terminal,
) -> Result<(), Problem> {
    let refs = remote_refs(worktree.root, worktree.git).map_err(message)?;
    let choice = if refs.is_empty() {
        terminal.say(
            "This repository has no remote-tracking branches, so it has no base branch to read Malefica's settings from.",
        )?;
        let answer = terminal.ask(
            "Read the settings from HEAD instead? They then take effect as soon as they are committed. [y/N] ",
        )?;
        if !is_yes(answer.as_deref()) {
            return Err(Problem::Message(
                "No base chosen, so nothing changed. Add a remote and fetch it, then run `malefica trust` again.".to_string(),
            ));
        }
        BaseChoice::NoBase
    } else {
        let proposed = proposed_base(worktree.root, worktree.git)
            .map_err(message)?
            .filter(|name| refs.contains(name));
        terminal.say(
            "Malefica reads its settings from a base branch, as last fetched, so a settings change takes effect only after it is merged. The remote-tracking branches are:",
        )?;
        for name in &refs {
            terminal.say(&format!("  {}", short_name(name)))?;
        }
        let question = match &proposed {
            Some(name) => format!("Base branch [{}]: ", short_name(name)),
            None => "Base branch: ".to_string(),
        };
        let answer = terminal.ask(&question)?.unwrap_or_default();
        let answer = answer.trim();
        let name = if answer.is_empty() {
            proposed.ok_or_else(|| {
                Problem::Message("No base chosen, so nothing changed. Run `malefica trust` again and type one of the branches listed.".to_string())
            })?
        } else {
            let full = format!(
                "refs/remotes/{}",
                answer.trim_start_matches("refs/remotes/")
            );
            if !refs.contains(&full) {
                return Err(Problem::Message(format!(
                    "`{answer}` is not one of the remote-tracking branches listed, so nothing changed; run `malefica trust --base` again and type one of them"
                )));
            }
            full
        };
        let commit = resolve_ref(worktree.root, &name, &worktree.git).map_err(message)?;
        terminal.say(&format!(
            "Using {} at {} as the base.",
            short_name(&name),
            short_id(commit.as_str())
        ))?;
        BaseChoice::Ref {
            name,
            accepted: commit,
        }
    };
    worktree
        .store
        .update(|state| state.base = Some(choice))
        .map_err(message)
}

/// Shows the base's commands and, when the person agrees, trusts them, as granted
/// through `granted_by`.
pub(crate) fn trust_base_commands<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    terminal: &mut impl Terminal,
    now: jiff::Timestamp,
    granted_by: TrustSource,
) -> Result<(), Problem> {
    let (resolved, settings) = settings(worktree)?;
    let commands = CommandSet::of(&settings.gates);
    terminal.say(&format!(
        "Settings read from {}.",
        source(&resolved, &settings)
    ))?;
    if settings.pending != Pending::None {
        terminal.say(
            "HEAD has settings changes that are not merged yet. They are not shown here, and Malefica will not run them until they are merged and fetched.",
        )?;
    }
    let digest = commands.digest().map_err(message)?;
    if worktree
        .store
        .read()
        .map_err(message)?
        .trust_for(&digest)
        .is_some()
    {
        terminal.say("These commands are already trusted, so nothing changed.")?;
        return Ok(());
    }
    terminal.say("Malefica will run these commands, in this worktree and every other worktree of this repository, when your agent asks:")?;
    for line in commands.describe() {
        terminal.say(&line)?;
    }
    let answer = terminal.ask("Trust them? [y/N] ")?;
    if !is_yes(answer.as_deref()) {
        terminal.say("Not trusted, so nothing changed. Malefica will not run these commands.")?;
        return Ok(());
    }
    let granted =
        grant(worktree.store, worktree.record, &settings, granted_by, now).map_err(message)?;
    terminal.say(&format!(
        "Trusted. A `trusted` entry for {} is in the evidence record.",
        short_id(digest.as_str())
    ))?;
    if let Some(line) = dropped_line(&granted) {
        terminal.say(&line)?;
    }
    Ok(())
}

/// What to tell the person when a grant dropped the oldest trusted set, so no set is
/// dropped silently (TRUST-12).
pub(crate) fn dropped_line(granted: &Granted) -> Option<String> {
    let Granted::New {
        dropped: Some(dropped),
    } = granted
    else {
        return None;
    };
    Some(format!(
        "Malefica keeps trust for {MAX_TRUSTED_SETS} command sets per repository, so it no longer trusts the oldest one, granted {}.",
        dropped.granted
    ))
}

/// Shows the base and every trusted command set.
fn list<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    terminal: &mut impl Terminal,
) -> Result<(), Problem> {
    let state = worktree.store.read().map_err(message)?;
    terminal.say(&match &state.base {
        None => {
            "Base: none chosen yet; run `malefica trust` in a terminal to choose one.".to_string()
        }
        Some(BaseChoice::NoBase) => "Base: none; settings are read from HEAD.".to_string(),
        Some(BaseChoice::Ref { name, accepted }) => format!(
            "Base: {}, last accepted at {}.",
            short_name(name),
            short_id(accepted.as_str())
        ),
    })?;
    if state.trusted.is_empty() {
        terminal.say("No command sets are trusted.")?;
    }
    for grant in &state.trusted {
        let source = match grant.source {
            TrustSource::Init => "init",
            TrustSource::Trust => "trust",
        };
        terminal.say(&format!(
            "Trusted {} on {}, by `malefica {source}`:",
            short_id(grant.digest.as_str()),
            grant.granted
        ))?;
        for line in grant.commands.describe() {
            terminal.say(&line)?;
        }
    }
    Ok(())
}

/// The settings at the base, or the message saying why there are none.
fn settings<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
) -> Result<(ResolvedBase, Settings), Problem> {
    let resolved = current_base(worktree.root, worktree.store, worktree.git).map_err(message)?;
    let settings = load(worktree.root, resolved.as_base(), worktree.git).map_err(message)?;
    Ok((resolved, settings))
}

/// Where the settings came from, for the person to read.
fn source(resolved: &ResolvedBase, settings: &Settings) -> String {
    let commit = short_id(settings.config.commit.as_str());
    match resolved {
        ResolvedBase::Ref { name, .. } => format!("{} at {commit}", short_name(name)),
        ResolvedBase::NoBase => format!(
            "HEAD at {commit}; with no base branch, settings take effect as soon as they are committed"
        ),
    }
}

pub(crate) fn is_yes(answer: Option<&str>) -> bool {
    matches!(
        answer.map(str::trim),
        Some("y" | "Y" | "yes" | "Yes" | "YES")
    )
}

/// The first 12 characters of an ID, for people to read.
pub(crate) fn short_id(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

#[cfg(test)]
#[path = "trust_command_tests.rs"]
mod tests;
