//! `malefica check-edit`: the command a host's adapter runs before each file-edit tool
//! call (the host-adapters decision, decided on #14 and #171).
//!
//! It reads the host's pre-edit hook payload, takes the paths the call edits from it,
//! and asks the edit check, in the repository the payload's directory is in, whether
//! the call may go ahead. The answer is an exit code
//! the host understands: 0 allows the edit, and [`BLOCKED`] blocks it, with the reason
//! on standard error, which Claude Code and Codex show the agent. For Copilot CLI the
//! reason is also its deny decision on standard output, which is how Copilot passes a
//! reason to the agent.
//!
//! Every error blocks: a payload that is too large, not UTF-8, or not a shape Malefica
//! knows; a directory outside a repository; and anything the edit check cannot read or
//! record. Only an adapter decides to let an edit run when `check-edit` cannot start.

use std::io::Read;
use std::path::Path;
use std::process::Command;

use serde_json::json;

use crate::commit_hooks::open_store;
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
    /// The exit code: 0 to allow, [`BLOCKED`] to block.
    pub exit: u8,
    /// What to write on standard error.
    pub stderr: Option<String>,
    /// What to write on standard output.
    pub stdout: Option<String>,
}

impl Answer {
    fn allowed() -> Self {
        Self {
            exit: 0,
            stderr: None,
            stdout: None,
        }
    }

    fn blocked(host: Host, reason: &str) -> Self {
        let text = format!("malefica: {reason}");
        let stdout = (host == Host::Copilot).then(|| {
            json!({
                "permissionDecision": "deny",
                "permissionDecisionReason": text,
            })
            .to_string()
        });
        Self {
            exit: BLOCKED,
            stderr: Some(text),
            stdout,
        }
    }

    /// Blocks an edit the check could not judge, because of `error`.
    pub fn unchecked(host: Host, error: &str) -> Self {
        Self::blocked(
            host,
            &format!("the edit is blocked because Malefica could not check it: {error}"),
        )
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
        return Answer::allowed();
    }
    match judge(host, place, request) {
        Ok(Verdict::Allowed) => Answer::allowed(),
        Ok(Verdict::Refused { message, .. }) => Answer::blocked(host, &message),
        Err(error) => Answer::unchecked(host, &error),
    }
}

/// Runs the edit check on `request` in the repository `place` is in.
fn judge<G: Fn() -> Command + Copy>(
    host: Host,
    place: &Place<'_, G>,
    request: edit_payload::EditRequest,
) -> Result<Verdict, String> {
    // The payload's directory is the session's, which can differ from the one the host
    // started the hook in, for example after a session moves into another worktree.
    let start = request
        .cwd
        .as_deref()
        .map_or_else(|| place.here.to_path_buf(), |cwd| place.here.join(cwd));
    let root = repo_root(&start, place.git).map_err(|error| error.to_string())?;
    let fs = RepositoryFs::open(&root).map_err(|error| error.to_string())?;
    let store = open_store(&root, place.state, place.git).map_err(|error| error.to_string())?;
    let record = Record::new(&root, &fs, place.state, place.git);
    let worktree = Worktree {
        root: &root,
        store: store.as_ref(),
        record: &record,
        git: place.git,
        session: request.session,
        client: Some(host.name().to_string()),
    };
    edit_check::check(&worktree, &start, &request.paths).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "check_edit_tests.rs"]
mod tests;
