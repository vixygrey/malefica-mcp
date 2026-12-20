//! Tests for `check-edit`, with real git, records, and files, and payloads in each
//! host's documented shape.

use std::io;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::edit_check::tests::{open, project};
use crate::record_entry::{Body, Check};
use crate::test_git::{git, hermetic_git, write};
use crate::test_project::Project;

const SESSION: &str = "550e8400-e29b-41d4-a716-446655440000";

/// A Claude Code `PreToolUse` payload for an `Edit` of `path`, run in `cwd`.
fn claude(cwd: &Path, path: &str) -> Value {
    json!({
        "session_id": SESSION,
        "cwd": cwd,
        "hook_event_name": "PreToolUse",
        "tool_name": "Edit",
        "tool_input": {"file_path": path, "old_string": "a", "new_string": "b"},
        "tool_use_id": "toolu_1",
    })
}

fn answer_in(here: &Path, state: &StateDir, host: Host, payload: &[u8]) -> Answer {
    let place = Place {
        here,
        state,
        git: hermetic_git,
    };
    check_edit(host, payload, &place)
}

fn answer(project: &Project, host: Host, payload: &Value) -> Answer {
    answer_in(
        project.root(),
        &project.state,
        host,
        payload.to_string().as_bytes(),
    )
}

fn stderr(answer: &Answer) -> &str {
    answer.stderr.as_deref().unwrap_or_default()
}

#[test]
fn an_uncovered_implementation_edit_is_blocked_and_recorded_with_the_hosts_session() {
    let project = project();
    let blocked = answer(
        &project,
        Host::ClaudeCode,
        &claude(project.root(), "src/a.rs"),
    );
    assert_eq!(blocked.exit, BLOCKED);
    assert!(
        stderr(&blocked).starts_with(
            "malefica: refused: src/a.rs is not covered by an open TDD cycle. Write a failing test, then call malefica_tdd_cycle with step \"red\" and files [\"src/a.rs\"]."
        ),
        "{blocked:?}"
    );
    assert_eq!(blocked.stdout, None);
    let entry = project.record().read().unwrap().pop().unwrap();
    assert_eq!(entry.context.session.as_deref(), Some(SESSION));
    assert_eq!(entry.context.client.as_deref(), Some("claude-code"));
    assert!(
        matches!(
            &entry.body,
            Body::Refused { check: Check::Edit, paths, .. } if paths == &["src/a.rs"]
        ),
        "{:?}",
        entry.body
    );
}

#[test]
fn a_covered_edit_and_a_test_file_edit_are_allowed() {
    let project = project();
    let test_file = answer(
        &project,
        Host::ClaudeCode,
        &claude(project.root(), "tests/x.rs"),
    );
    assert_eq!(test_file, Answer::allowed(Host::ClaudeCode));
    open(&project, "invoice", &["src/a.rs"]);
    let covered = answer(
        &project,
        Host::ClaudeCode,
        &claude(project.root(), "src/a.rs"),
    );
    assert_eq!(covered, Answer::allowed(Host::ClaudeCode));
    let uncovered = answer(
        &project,
        Host::ClaudeCode,
        &claude(project.root(), "src/b.rs"),
    );
    assert_eq!(uncovered.exit, BLOCKED, "{uncovered:?}");
}

#[test]
fn relative_paths_are_resolved_against_the_payloads_directory() {
    let project = project();
    let blocked = answer(
        &project,
        Host::ClaudeCode,
        &claude(&project.root().join("src"), "a.rs"),
    );
    assert!(
        stderr(&blocked).contains("src/a.rs is not covered"),
        "{blocked:?}"
    );
    // With no `cwd`, the directory check-edit runs in is used.
    let payload = json!({"tool_name": "Write", "tool_input": {"file_path": "src/b.rs"}});
    let blocked = answer(&project, Host::ClaudeCode, &payload);
    assert!(
        stderr(&blocked).contains("src/b.rs is not covered"),
        "{blocked:?}"
    );
}

#[test]
fn the_repository_is_the_one_the_payloads_directory_is_in() {
    let project = project();
    // The host started the hook outside any repository, but the session is in the
    // project.
    let elsewhere = TempDir::new().unwrap();
    let blocked = answer_in(
        elsewhere.path(),
        &project.state,
        Host::ClaudeCode,
        claude(project.root(), "src/a.rs").to_string().as_bytes(),
    );
    assert!(
        stderr(&blocked).contains("src/a.rs is not covered"),
        "{blocked:?}"
    );
}

#[test]
fn a_protected_path_is_blocked() {
    let project = project();
    let blocked = answer(
        &project,
        Host::ClaudeCode,
        &claude(project.root(), ".malefica/config/gates.toml"),
    );
    assert_eq!(blocked.exit, BLOCKED);
    assert!(
        stderr(&blocked).contains("version control or Malefica state"),
        "{blocked:?}"
    );
}

#[test]
fn copilot_also_gets_its_deny_decision_on_standard_output() {
    let project = project();
    let payload = json!({
        "sessionId": "cop-1",
        "timestamp": 1_800_000_000_000_u64,
        "cwd": project.root(),
        "toolName": "edit",
        "toolArgs": {"path": "src/a.rs"},
    });
    let blocked = answer(&project, Host::Copilot, &payload);
    assert_eq!(blocked.exit, BLOCKED);
    let decision: Value = serde_json::from_str(blocked.stdout.as_deref().unwrap()).unwrap();
    assert_eq!(decision["permissionDecision"], "deny");
    assert_eq!(
        decision["permissionDecisionReason"].as_str(),
        blocked.stderr.as_deref()
    );
    let entry = project.record().read().unwrap().pop().unwrap();
    assert_eq!(entry.context.session.as_deref(), Some("cop-1"));
    assert_eq!(entry.context.client.as_deref(), Some("copilot"));
}

/// An Antigravity `PreToolUse` payload for a `write_file` of `path`, run in `cwd`.
fn antigravity(cwd: &Path, path: &str) -> Value {
    json!({
        "toolCall": {"id": "toolu_01", "name": "write_file", "args": {"Path": path, "Content": ""}},
        "stepIdx": 3,
        "hookEventName": "PreToolUse",
        "cwd": cwd,
        "conversationId": SESSION,
        "rootConversationId": SESSION,
        "workspacePaths": [cwd],
    })
}

#[test]
fn antigravity_gets_its_decision_on_standard_output_and_exit_0_either_way() {
    let project = project();
    let blocked = answer(
        &project,
        Host::Antigravity,
        &antigravity(project.root(), "src/a.rs"),
    );
    // Antigravity lets a call run when its hook exits with anything but 0.
    assert_eq!(blocked.exit, 0);
    let decision: Value = serde_json::from_str(blocked.stdout.as_deref().unwrap()).unwrap();
    assert_eq!(decision["decision"], "deny");
    assert_eq!(decision["reason"].as_str(), blocked.stderr.as_deref());
    assert!(
        stderr(&blocked).contains("src/a.rs is not covered"),
        "{blocked:?}"
    );
    let entry = project.record().read().unwrap().pop().unwrap();
    assert_eq!(entry.context.session.as_deref(), Some(SESSION));
    assert_eq!(entry.context.client.as_deref(), Some("antigravity"));
    let allowed = answer(
        &project,
        Host::Antigravity,
        &antigravity(project.root(), "tests/x.rs"),
    );
    assert_eq!(allowed.exit, 0);
    assert_eq!(allowed.stdout.as_deref(), Some(r#"{"decision":"allow"}"#));
    assert_eq!(allowed.stderr, None);
    // A payload it cannot read is a deny too, never a failed hook Antigravity ignores.
    let unchecked = answer_in(project.root(), &project.state, Host::Antigravity, b"{");
    assert_eq!(unchecked.exit, 0);
    let decision: Value = serde_json::from_str(unchecked.stdout.as_deref().unwrap()).unwrap();
    assert_eq!(decision["decision"], "deny");
}

#[test]
fn a_tool_that_edits_nothing_is_allowed_without_reading_anything() {
    // Not even a repository: nothing is read for a call that edits no file.
    let dir = TempDir::new().unwrap();
    let state = StateDir::at(dir.path().join("state"));
    let payload = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
    let answer = answer_in(
        dir.path(),
        &state,
        Host::ClaudeCode,
        payload.to_string().as_bytes(),
    );
    assert_eq!(answer, Answer::allowed(Host::ClaudeCode));
    assert!(!dir.path().join("state").exists());
}

#[test]
fn a_payload_malefica_cannot_read_is_blocked() {
    let project = project();
    let state = &project.state;
    let here = project.root();
    let cases: [(&[u8], &str); 3] = [
        (b"not json", "is not JSON"),
        (
            b"{\"tool_name\": \"Edit\", \"tool_input\": {}}",
            "names no file path",
        ),
        (&[0xff, 0xfe], "is not UTF-8"),
    ];
    for (payload, expected) in cases {
        let blocked = answer_in(here, state, Host::ClaudeCode, payload);
        assert_eq!(blocked.exit, BLOCKED);
        assert!(
            stderr(&blocked)
                .starts_with("malefica: the edit is blocked because Malefica could not check it: "),
            "{blocked:?}"
        );
        assert!(stderr(&blocked).contains(expected), "{blocked:?}");
    }
    assert_eq!(project.record().read().unwrap(), Vec::new());
}

#[test]
fn a_payload_over_the_limit_is_blocked_unread() {
    let project = project();
    let place = Place {
        here: project.root(),
        state: &project.state,
        git: hermetic_git,
    };
    let huge = io::repeat(b' ').take(MAX_PAYLOAD_BYTES + 1);
    let blocked = check_edit(Host::ClaudeCode, huge, &place);
    assert_eq!(blocked.exit, BLOCKED);
    assert!(stderr(&blocked).contains("larger than"), "{blocked:?}");
}

#[test]
fn a_payload_that_cannot_be_read_is_blocked() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("the pipe broke"))
        }
    }
    let project = project();
    let place = Place {
        here: project.root(),
        state: &project.state,
        git: hermetic_git,
    };
    let blocked = check_edit(Host::Codex, Broken, &place);
    assert_eq!(blocked.exit, BLOCKED);
    assert!(stderr(&blocked).contains("the pipe broke"), "{blocked:?}");
}

#[test]
fn an_edit_malefica_cannot_judge_is_blocked() {
    // Outside any repository.
    let dir = TempDir::new().unwrap();
    let state = StateDir::at(dir.path().join("state"));
    let payload = claude(dir.path(), "a.rs");
    let blocked = answer_in(
        dir.path(),
        &state,
        Host::ClaudeCode,
        payload.to_string().as_bytes(),
    );
    assert_eq!(blocked.exit, BLOCKED, "{blocked:?}");
    assert!(
        stderr(&blocked)
            .starts_with("malefica: the edit is blocked because Malefica could not check it: "),
        "{blocked:?}"
    );
    // A repository whose base was never chosen.
    let unchosen = Project::new(&[("src/a.rs", "fn a() {}\n")]);
    let blocked = answer(
        &unchosen,
        Host::ClaudeCode,
        &claude(unchosen.root(), "src/a.rs"),
    );
    assert_eq!(blocked.exit, BLOCKED, "{blocked:?}");
    assert!(stderr(&blocked).contains("malefica trust"), "{blocked:?}");
}

#[test]
fn a_repository_with_no_commits_blocks_only_protected_paths() {
    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q"]);
    write(repo.path(), "src/a.rs", "fn a() {}\n");
    let state_dir = TempDir::new().unwrap();
    let state = StateDir::at(state_dir.path().join("malefica"));
    let edit = |path: &str| {
        answer_in(
            repo.path(),
            &state,
            Host::ClaudeCode,
            claude(repo.path(), path).to_string().as_bytes(),
        )
    };
    assert_eq!(edit("src/a.rs"), Answer::allowed(Host::ClaudeCode));
    assert_eq!(edit(".malefica/runtime/evidence.jsonl").exit, BLOCKED);
}
