//! `malefica check-edit` as a host's adapter runs it: the real executable, a hook
//! payload on standard input, and a real repository with a private home directory.
// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use malefica::base_config::{Base, load};
use malefica::cancel::Cancel;
use malefica::fs_boundary::RepositoryFs;
use malefica::gate_run::Worktree;
use malefica::progress::Progress;
use malefica::record_entry::{Body, Check, TrustSource};
use malefica::record_store::Record;
use malefica::repository_state::{BaseChoice, RepositoryStore};
use malefica::state_dir::{Platform, StateDir};
use malefica::tdd::TddStep;
use malefica::tdd_step::{Request, tdd_step};
use malefica::trust::grant;
use serde_json::{Value, json};
use tempfile::TempDir;

const GATES: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"sh {file}\"\n";

/// The exit code that blocks an edit.
const BLOCKED: i32 = 2;

struct Project {
    repo: TempDir,
    home: TempDir,
}

impl Project {
    /// A repository whose first commit holds the settings, with no base chosen, so
    /// settings come from `HEAD`, and the commands trusted.
    fn new() -> Self {
        let project = Self {
            repo: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        project.git(&["init", "-q", "-b", "main"]);
        project.write(".malefica/config/gates.toml", GATES);
        project.write(".gitignore", ".malefica/runtime/\n");
        project.write("src/a.rs", "fn a() {}\n");
        project.git(&["add", "-A"]);
        project.git(&["commit", "-q", "-m", "chore: configure malefica"]);
        let state = project.state();
        let git = || project.git_command();
        let store = RepositoryStore::open(project.root(), &state, git).unwrap();
        store
            .update(|state| state.base = Some(BaseChoice::NoBase))
            .unwrap();
        let settings = load(project.root(), Base::NoBase, git).unwrap();
        let fs = RepositoryFs::open(project.root()).unwrap();
        let record = Record::new(project.root(), &fs, &state, git);
        grant(
            &store,
            &record,
            &settings,
            TrustSource::Trust,
            jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        )
        .unwrap();
        project
    }

    fn root(&self) -> &Path {
        self.repo.path()
    }

    fn env(&self) -> HashMap<&'static str, OsString> {
        HashMap::from([
            ("HOME", self.home.path().as_os_str().to_owned()),
            (
                "XDG_STATE_HOME",
                self.home.path().join("state").into_os_string(),
            ),
            ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
            ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
        ])
    }

    fn state(&self) -> StateDir {
        let env = self.env();
        StateDir::locate_for(Platform::current(), |name| env.get(name).cloned()).unwrap()
    }

    fn git_command(&self) -> Command {
        let mut command = Command::new("git");
        command.envs(self.env());
        command
    }

    fn git(&self, args: &[&str]) {
        let output = self
            .git_command()
            .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
            .args(args)
            .current_dir(self.root())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn write(&self, relative: &str, body: &str) {
        let path = self.root().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    /// Opens a TDD cycle for `files` with a failing red step.
    fn red(&self, files: &[&str]) {
        self.write("tests/t.rs", "exit 1\n");
        let state = self.state();
        let git = || self.git_command();
        let store = RepositoryStore::open(self.root(), &state, git).unwrap();
        let fs = RepositoryFs::open(self.root()).unwrap();
        let record = Record::new(self.root(), &fs, &state, git);
        let settings = load(self.root(), Base::NoBase, git).unwrap();
        let worktree = Worktree {
            root: self.root(),
            fs: &fs,
            store: &store,
            record: &record,
            git,
            session: None,
            client: None,
            cancel: &Cancel::new(),
            progress: &Progress::none(),
        };
        let files: Vec<String> = files.iter().map(ToString::to_string).collect();
        let request = Request {
            step: TddStep::Red,
            key: "invoice",
            files: Some(&files),
            test_file: "tests/t.rs",
            test_name: None,
        };
        let lookup = |name: &str| (name == "PATH").then(|| OsString::from("/usr/bin:/bin"));
        assert!(
            tdd_step(&worktree, &settings, &request, lookup)
                .unwrap()
                .passed()
        );
    }

    /// The last entry of the record.
    fn last_entry(&self) -> malefica::record_entry::RecordEntry {
        let state = self.state();
        let git = || self.git_command();
        let fs = RepositoryFs::open(self.root()).unwrap();
        Record::new(self.root(), &fs, &state, git)
            .read()
            .unwrap()
            .pop()
            .unwrap()
    }

    /// Runs `malefica check-edit --host <host>` in `dir` with `payload` on stdin.
    fn check_edit(&self, dir: &Path, host: &str, payload: &[u8]) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_malefica"))
            .args(["check-edit", "--host", host])
            .envs(self.env())
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A `check-edit` that exits without reading its input, as it does for a host
        // it does not know, can close the pipe before the payload is written. That is
        // an outcome the tests check by its exit code, not a failure (#177).
        if let Err(error) = child.stdin.take().unwrap().write_all(payload) {
            assert_eq!(
                error.kind(),
                std::io::ErrorKind::BrokenPipe,
                "write the payload: {error}"
            );
        }
        child.wait_with_output().unwrap()
    }

    /// A Claude Code `PreToolUse` payload for an `Edit` of `path`.
    fn claude(&self, path: &str) -> Vec<u8> {
        json!({
            "session_id": "abc123",
            "cwd": self.root(),
            "hook_event_name": "PreToolUse",
            "tool_name": "Edit",
            "tool_input": {"file_path": path, "old_string": "a", "new_string": "b"},
            "tool_use_id": "toolu_1",
        })
        .to_string()
        .into_bytes()
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn an_implementation_edit_is_blocked_until_red_and_allowed_after() {
    let project = Project::new();
    let before = project.check_edit(project.root(), "claude-code", &project.claude("src/a.rs"));
    assert_eq!(before.status.code(), Some(BLOCKED));
    assert_eq!(
        stderr(&before),
        "malefica: refused: src/a.rs is not covered by an open TDD cycle. Write a failing test, then call malefica_tdd_cycle with step \"red\" and files [\"src/a.rs\"].\n"
    );
    assert!(before.stdout.is_empty());
    let entry = project.last_entry();
    assert_eq!(entry.context.session.as_deref(), Some("abc123"));
    assert_eq!(entry.context.client.as_deref(), Some("claude-code"));
    assert!(matches!(
        entry.body,
        Body::Refused {
            check: Check::Edit,
            ..
        }
    ));

    project.red(&["src/a.rs"]);
    let after = project.check_edit(project.root(), "claude-code", &project.claude("src/a.rs"));
    assert_eq!(after.status.code(), Some(0), "{}", stderr(&after));
    assert!(after.stderr.is_empty() && after.stdout.is_empty());
}

#[test]
fn a_test_file_is_allowed_and_a_protected_path_blocked_from_any_directory() {
    let project = Project::new();
    project.write("src/nested/keep", "");
    let nested = project.root().join("src/nested");
    let test_file = project.check_edit(&nested, "claude-code", &project.claude("tests/x.rs"));
    assert_eq!(test_file.status.code(), Some(0), "{}", stderr(&test_file));
    let protected = project.check_edit(
        &nested,
        "claude-code",
        &project.claude(".malefica/config/gates.toml"),
    );
    assert_eq!(protected.status.code(), Some(BLOCKED));
    assert!(
        stderr(&protected).contains("version control or Malefica state"),
        "{}",
        stderr(&protected)
    );
}

#[test]
fn copilot_gets_its_deny_decision_on_standard_output() {
    let project = Project::new();
    let payload = json!({
        "sessionId": "cop-1",
        "timestamp": 1_800_000_000_000_u64,
        "cwd": project.root(),
        "toolName": "edit",
        "toolArgs": {"path": "src/a.rs"},
    });
    let output = project.check_edit(project.root(), "copilot", payload.to_string().as_bytes());
    assert_eq!(output.status.code(), Some(BLOCKED));
    let decision: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(decision["permissionDecision"], "deny");
    assert_eq!(
        format!(
            "{}\n",
            decision["permissionDecisionReason"].as_str().unwrap()
        ),
        stderr(&output)
    );
}

#[test]
fn antigravity_gets_its_decision_on_standard_output_with_exit_0() {
    let project = Project::new();
    let payload = |path: &str| {
        json!({
            "toolCall": {"id": "toolu_01", "name": "edit_file", "args": {"Path": path, "Target": "a", "Replacement": "b"}},
            "stepIdx": 4,
            "hookEventName": "PreToolUse",
            "cwd": project.root(),
            "conversationId": "ec33ebf9-0cba-4100-8142-c61503f6c587",
            "workspacePaths": [project.root()],
        })
        .to_string()
    };
    let blocked = project.check_edit(
        project.root(),
        "antigravity",
        payload("src/a.rs").as_bytes(),
    );
    assert_eq!(blocked.status.code(), Some(0), "{}", stderr(&blocked));
    let decision: Value = serde_json::from_slice(&blocked.stdout).unwrap();
    assert_eq!(decision["decision"], "deny");
    assert_eq!(
        format!("{}\n", decision["reason"].as_str().unwrap()),
        stderr(&blocked)
    );
    let allowed = project.check_edit(
        project.root(),
        "antigravity",
        payload("tests/a.rs").as_bytes(),
    );
    assert_eq!(allowed.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&allowed.stdout),
        "{\"decision\":\"allow\"}\n"
    );
    assert!(allowed.stderr.is_empty());
}

#[test]
fn a_payload_it_cannot_read_and_a_host_it_does_not_know_are_blocked() {
    let project = Project::new();
    let unreadable = project.check_edit(project.root(), "codex", b"not json");
    assert_eq!(unreadable.status.code(), Some(BLOCKED));
    assert!(
        stderr(&unreadable).starts_with(
            "malefica: the edit is blocked because Malefica could not check it: the codex hook payload is not JSON"
        ),
        "{}",
        stderr(&unreadable)
    );
    // A payload larger than any pipe buffer, so the refusal, which reads none of it,
    // always closes the pipe before the payload is written (#177).
    let large = json!({
        "tool_name": "Write",
        "tool_input": {"file_path": "src/a.rs", "content": "x".repeat(4 * 1024 * 1024)},
    })
    .to_string();
    let unknown = project.check_edit(project.root(), "cursor", large.as_bytes());
    assert_eq!(unknown.status.code(), Some(BLOCKED));
    assert!(
        stderr(&unknown).contains("the host is one of claude-code, codex, copilot"),
        "{}",
        stderr(&unknown)
    );
}

#[test]
fn a_call_that_edits_nothing_is_allowed() {
    let project = Project::new();
    let payload = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
    let output = project.check_edit(
        project.root(),
        "claude-code",
        payload.to_string().as_bytes(),
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty() && output.stdout.is_empty());
}
