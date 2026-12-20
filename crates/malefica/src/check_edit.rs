//! `malefica check-edit`: the command a host's adapter runs before each file-edit tool
//! call (the host-adapters decision, decided on #14, #171, and #173).
//!
//! It reads the host's pre-edit hook payload, takes the paths the call edits from it,
//! and asks the edit check whether the call may go ahead, in the repository each path
//! is in (#179). The session's repository, the one the payload's directory is in, is
//! always judged. Another repository is judged only when Malefica is set up in it: a
//! base is chosen for it, or its `HEAD` commit has `.malefica/config/`. Otherwise its
//! paths are allowed and nothing is written there.
//!
//! The answer is in terms the host understands: 0 allows the edit, and [`BLOCKED`]
//! blocks it, with the reason on standard error, which Claude Code and Codex show the
//! agent. For Copilot CLI the reason is also its deny decision on standard output,
//! which is how Copilot passes a reason to the agent. Antigravity ignores a hook that
//! exits with anything but 0, so for Antigravity `check-edit` always exits 0 and its
//! decision, allow or deny, is on standard output.
//!
//! Every error blocks: a payload that is too large, not UTF-8, or not a shape Malefica
//! knows; a directory outside a repository; a repository git cannot read; and anything
//! the edit check cannot read or record. Only an adapter decides to let an edit run
//! when `check-edit` cannot start.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

use crate::commit_hooks::open_store;
use crate::committed_config::{head_commit, read_at};
use crate::config::repo_root;
use crate::edit_check::{self, Verdict, Worktree};
use crate::edit_payload::{self, Host};
use crate::fs_boundary::RepositoryFs;
use crate::record_store::Record;
use crate::state_dir::StateDir;

/// The exit code that blocks an edit: Claude Code and Codex treat exit 2 as a block
/// and any other failure as a hook error that lets the call run.
pub const BLOCKED: u8 = 2;

/// The largest payload read, in bytes. A `Write` call carries the whole file, so the
/// limit is far above any file an agent writes through a tool.
pub const MAX_PAYLOAD_BYTES: u64 = 64 * 1024 * 1024;

/// What `check-edit` tells the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The exit code: 0 to allow, [`BLOCKED`] to block, and 0 either way for
    /// Antigravity, which reads the decision from standard output.
    pub exit: u8,
    /// What to write on standard error.
    pub stderr: Option<String>,
    /// What to write on standard output.
    pub stdout: Option<String>,
}

impl Answer {
    fn allowed(host: Host) -> Self {
        // Antigravity counts a hook with no JSON output as a failed hook, which it
        // logs, so its allow is written out.
        let stdout = (host == Host::Antigravity).then(|| json!({"decision": "allow"}).to_string());
        Self {
            exit: 0,
            stderr: None,
            stdout,
        }
    }

    fn blocked(host: Host, reason: &str) -> Self {
        let text = format!("malefica: {reason}");
        let (exit, stdout) = match host {
            Host::Copilot => (
                BLOCKED,
                Some(
                    json!({
                        "permissionDecision": "deny",
                        "permissionDecisionReason": text,
                    })
                    .to_string(),
                ),
            ),
            // Antigravity lets a call run when its hook exits with anything but 0, so
            // the block is a deny decision from a hook that succeeded.
            Host::Antigravity => (
                0,
                Some(json!({"decision": "deny", "reason": text}).to_string()),
            ),
            _ => (BLOCKED, None),
        };
        Self {
            exit,
            stderr: Some(text),
            stdout,
        }
    }

    /// Blocks an edit the check could not judge, because of `error`.
    pub fn unchecked(host: Host, error: &str) -> Self {
        Self::blocked(host, &unchecked_reason(error))
    }
}

/// Where `check-edit` runs: its working directory, the user state directory, and git.
pub struct Place<'a, G: Fn() -> Command> {
    /// The directory the host started `check-edit` in.
    pub here: &'a Path,
    /// The user state directory, which holds trust, the base, and the record's heads.
    pub state: &'a StateDir,
    /// How to run git.
    pub git: G,
}

/// Answers `host`'s hook payload, read from `input`.
pub fn check_edit<G: Fn() -> Command + Copy>(
    host: Host,
    input: impl Read,
    place: &Place<'_, G>,
) -> Answer {
    let mut bytes = Vec::new();
    if let Err(error) = input.take(MAX_PAYLOAD_BYTES + 1).read_to_end(&mut bytes) {
        return Answer::unchecked(
            host,
            &format!("cannot read the hook payload from standard input: {error}; retry the edit"),
        );
    }
    if bytes.len() as u64 > MAX_PAYLOAD_BYTES {
        return Answer::unchecked(
            host,
            &format!(
                "the hook payload is larger than {MAX_PAYLOAD_BYTES} bytes; make the change in smaller edits"
            ),
        );
    }
    let Ok(payload) = String::from_utf8(bytes) else {
        return Answer::unchecked(
            host,
            &format!(
                "the {} hook payload is not UTF-8; check that the {} adapter is the one Malefica installed, then retry the edit",
                host.name(),
                host.name()
            ),
        );
    };
    let request = match edit_payload::parse(host, &payload) {
        Ok(request) => request,
        Err(error) => return Answer::unchecked(host, &error.to_string()),
    };
    if request.paths.is_empty() {
        return Answer::allowed(host);
    }
    match judge(host, place, request) {
        Ok(None) => Answer::allowed(host),
        Ok(Some(reason)) => Answer::blocked(host, &reason),
        Err(error) => Answer::unchecked(host, &error),
    }
}

/// Why an edit Malefica could not judge, because of `error`, is blocked.
fn unchecked_reason(error: &str) -> String {
    format!("the edit is blocked because Malefica could not check it: {error}")
}

/// Runs the edit check on `request`, in the repository each path is in, and returns
/// why the edit is blocked, or `None` when it may go ahead. Each repository's refusal
/// is recorded in its own record; any refusal or error blocks the whole call.
fn judge<G: Fn() -> Command + Copy>(
    host: Host,
    place: &Place<'_, G>,
    request: edit_payload::EditRequest,
) -> Result<Option<String>, String> {
    // The payload's directory is the session's, which can differ from the one the host
    // started the hook in, for example after a session moves into another worktree.
    let start = request
        .cwd
        .as_deref()
        .map_or_else(|| place.here.to_path_buf(), |cwd| place.here.join(cwd));
    let session_root = repo_root(&start, place.git).map_err(|error| error.to_string())?;
    let session = session_root.canonicalize().map_err(|error| {
        format!(
            "cannot resolve the repository root {}: {error}; run the check from inside the repository",
            session_root.display()
        )
    })?;
    let mut mine = Vec::new();
    let mut others: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for path in request.paths {
        match edit_check::repository_of(&start, &path, place.git)
            .map_err(|error| error.to_string())?
        {
            None => {}
            Some(root) if root == session => mine.push(path),
            Some(root) => others.entry(root).or_default().push(path),
        }
    }
    let mut reasons = Vec::new();
    if !mine.is_empty() {
        match judge_in(
            host,
            place,
            request.session.as_deref(),
            &session_root,
            &start,
            &mine,
        ) {
            Ok(None) => {}
            Ok(Some((message, _))) => reasons.push(message),
            Err(error) => reasons.push(unchecked_reason(&error)),
        }
    }
    for (root, paths) in others {
        let answer = set_up(&root, place).and_then(|set_up| {
            if set_up {
                judge_in(
                    host,
                    place,
                    request.session.as_deref(),
                    &root,
                    &start,
                    &paths,
                )
            } else {
                Ok(None)
            }
        });
        match answer {
            Ok(None) => {}
            Ok(Some((message, reason))) => {
                let mut text = format!("in {}: {message}", root.display());
                if reason == edit_check::OUTSIDE_CYCLE {
                    // Malefica's tools work in the worktree their server started in.
                    text.push_str(&format!(
                        " That repository is not this session's, so open its cycle with a Malefica server started in {}.",
                        root.display()
                    ));
                }
                reasons.push(text);
            }
            Err(error) => reasons.push(format!(
                "in {}: {}",
                root.display(),
                unchecked_reason(&error)
            )),
        }
    }
    Ok((!reasons.is_empty()).then(|| reasons.join(" ")))
}

/// Whether Malefica is set up in the repository at `root`, which is not the session's:
/// a base is chosen for it, or its `HEAD` commit has `.malefica/config/`. A repository
/// with no commits has neither.
fn set_up<G: Fn() -> Command + Copy>(root: &Path, place: &Place<'_, G>) -> Result<bool, String> {
    let Some(store) =
        open_store(root, place.state, place.git).map_err(|error| error.to_string())?
    else {
        return Ok(false);
    };
    if store
        .read()
        .map_err(|error| error.to_string())?
        .base
        .is_some()
    {
        return Ok(true);
    }
    let Some(head) = head_commit(root, place.git).map_err(|error| error.to_string())? else {
        return Ok(false);
    };
    Ok(read_at(root, &head, place.git)
        .map_err(|error| error.to_string())?
        .is_some())
}

/// Runs the edit check on `paths`, all in the repository at `root`, and returns the
/// refusal's message and reason code, or `None` when the edit may go ahead there.
fn judge_in<G: Fn() -> Command + Copy>(
    host: Host,
    place: &Place<'_, G>,
    session: Option<&str>,
    root: &Path,
    start: &Path,
    paths: &[String],
) -> Result<Option<(String, &'static str)>, String> {
    let fs = RepositoryFs::open(root).map_err(|error| error.to_string())?;
    let store = open_store(root, place.state, place.git).map_err(|error| error.to_string())?;
    let record = Record::new(root, &fs, place.state, place.git);
    let worktree = Worktree {
        root,
        store: store.as_ref(),
        record: &record,
        git: place.git,
        session: session.map(str::to_string),
        client: Some(host.name().to_string()),
    };
    match edit_check::check(&worktree, start, paths).map_err(|error| error.to_string())? {
        Verdict::Allowed => Ok(None),
        Verdict::Refused {
            message, reason, ..
        } => Ok(Some((message, reason))),
    }
}

#[cfg(test)]
#[path = "check_edit_tests.rs"]
mod tests;
