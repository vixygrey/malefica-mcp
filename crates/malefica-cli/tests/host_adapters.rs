//! Every host adapter, run the way its host runs it, against the real executable and a
//! real repository (the host-adapters decision, decided on #172). From TrueNorth's
//! `harness_adapters.rs` (vixygrey/truenorth-mcp at 24e28f7).
//!
//! - The JSON adapters (Claude Code, Codex, Copilot CLI, Antigravity) run their
//!   configured command with `sh -c`, with the payload on standard input, as those
//!   hosts do. Antigravity's runs in `.agents/`, beside its hooks file, and the others
//!   in the project.
//! - The TypeScript adapters (Pi, Oh My Pi, OpenCode) are loaded by Node, which strips
//!   their types, and called with a stand-in for the host's event. The Node is the one
//!   `xtask/tools.toml` pins, which CI installs.
//!
//! Each must block an implementation edit before red, allow it at red, allow a test
//! file at any time, and let the edit run with a warning when `malefica` is missing.
// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use malefica::adapters::adapter;
use malefica::base_config::{Base, load};
use malefica::cancel::Cancel;
use malefica::edit_payload::Host;
use malefica::fs_boundary::RepositoryFs;
use malefica::gate_run::Worktree;
use malefica::progress::Progress;
use malefica::record_entry::TrustSource;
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

/// A repository whose first commit holds the settings, with no base chosen and the
/// commands trusted, and a `bin/` directory whose `malefica` is the built executable.
struct Fixture {
    repo: TempDir,
    home: TempDir,
    bin: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let fixture = Self {
            repo: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
            bin: TempDir::new().unwrap(),
        };
        symlink(
            env!("CARGO_BIN_EXE_malefica"),
            fixture.bin.path().join("malefica"),
        )
        .unwrap();
        fixture.git(&["init", "-q", "-b", "main"]);
        fixture.write(".malefica/config/gates.toml", GATES);
        fixture.write(".gitignore", ".malefica/runtime/\n");
        fixture.write("src/lib.rs", "fn a() {}\n");
        fixture.git(&["add", "-A"]);
        fixture.git(&["commit", "-q", "-m", "chore: configure malefica"]);
        let state = fixture.state();
        let git = || fixture.git_command();
        let store = RepositoryStore::open(fixture.root(), &state, git).unwrap();
        store
            .update(|state| state.base = Some(BaseChoice::NoBase))
            .unwrap();
        let settings = load(fixture.root(), Base::NoBase, git).unwrap();
        let fs = RepositoryFs::open(fixture.root()).unwrap();
        let record = Record::new(fixture.root(), &fs, &state, git);
        grant(
            &store,
            &record,
            &settings,
            TrustSource::Trust,
            jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        )
        .unwrap();
        fixture
    }

    fn root(&self) -> &Path {
        self.repo.path()
    }

    /// The environment every command here runs with: a private home and state
    /// directory, git without the machine's configuration, and a `PATH` that has
    /// `malefica` on it only when `with_malefica` is set.
    fn env(&self, with_malefica: bool) -> HashMap<&'static str, OsString> {
        // The system's directories, without any that hold a `malefica` already, so
        // "missing" means missing on a machine where Malefica is installed too.
        let system = std::env::var_os("PATH").unwrap_or_default();
        let mut paths: Vec<PathBuf> = std::env::split_paths(&system)
            .filter(|dir| !dir.join("malefica").exists())
            .collect();
        if with_malefica {
            paths.insert(0, self.bin.path().to_path_buf());
        }
        let path = std::env::join_paths(paths).unwrap();
        HashMap::from([
            ("HOME", self.home.path().as_os_str().to_owned()),
            (
                "XDG_STATE_HOME",
                self.home.path().join("state").into_os_string(),
            ),
            ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
            ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
            ("PATH", path),
        ])
    }

    fn state(&self) -> StateDir {
        let env = self.env(true);
        StateDir::locate_for(Platform::current(), |name| env.get(name).cloned()).unwrap()
    }

    fn git_command(&self) -> Command {
        let mut command = Command::new("git");
        command.envs(self.env(true));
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

    /// Opens a TDD cycle for `src/lib.rs` with a failing red step.
    fn red(&self) {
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
        let files = vec!["src/lib.rs".to_string()];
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

    fn malefica(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_malefica"))
            .args(args)
            .envs(self.env(true))
            .current_dir(self.root())
            .output()
            .unwrap()
    }
}

/// Runs `command` with `stdin` written to it. A command that exits without reading
/// standard input, such as a hook whose `malefica` is missing, closes the pipe first,
/// which is the outcome under test, not a failure.
fn with_stdin(mut command: Command, stdin: &str) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Err(error) = child.stdin.take().unwrap().write_all(stdin.as_bytes()) {
        assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe, "{error}");
    }
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The command a JSON adapter configures.
fn configured_command(host: Host) -> String {
    let config: Value = serde_json::from_str(adapter(host).contents).unwrap();
    let entry = match host {
        Host::Copilot => &config["hooks"]["preToolUse"][0],
        Host::Antigravity => &config["malefica-check-edit"]["PreToolUse"][0]["hooks"][0],
        _ => &config["hooks"]["PreToolUse"][0]["hooks"][0],
    };
    entry
        .get("command")
        .or_else(|| entry.get("bash"))
        .and_then(Value::as_str)
        .unwrap()
        .to_string()
}

/// Runs a JSON adapter's command as its host does: `sh -c` in the project.
fn run_command(fixture: &Fixture, command: &str, payload: &Value, with_malefica: bool) -> Output {
    run_command_in(fixture.root(), fixture, command, payload, with_malefica)
}

fn run_command_in(
    dir: &Path,
    fixture: &Fixture,
    command: &str,
    payload: &Value,
    with_malefica: bool,
) -> Output {
    let mut sh = Command::new("/bin/sh");
    sh.args(["-c", command])
        .env_clear()
        .envs(fixture.env(with_malefica))
        .current_dir(dir);
    with_stdin(sh, &payload.to_string())
}

/// The payload a JSON adapter's host sends for an edit of `relative`, in the shape
/// each host documents.
fn command_payload(fixture: &Fixture, host: Host, relative: &str) -> Value {
    let root = fixture.root();
    match host {
        Host::ClaudeCode => json!({
            "session_id": "claude-1",
            "transcript_path": "/tmp/t.jsonl",
            "cwd": root,
            "permission_mode": "default",
            "hook_event_name": "PreToolUse",
            "tool_name": "Edit",
            "tool_input": {"file_path": root.join(relative), "old_string": "a", "new_string": "b"},
            "tool_use_id": "toolu_1",
        }),
        Host::Codex => json!({
            "session_id": "codex-1",
            "turn_id": "t",
            "transcript_path": null,
            "cwd": root,
            "hook_event_name": "PreToolUse",
            "model": "gpt-5",
            "permission_mode": "default",
            "tool_name": "apply_patch",
            "tool_input": {
                "command": format!("*** Begin Patch\n*** Update File: {relative}\n@@\n-a\n+b\n*** End Patch\n"),
            },
            "tool_use_id": "call_1",
        }),
        Host::Copilot => json!({
            "sessionId": "copilot-1",
            "timestamp": 1_800_000_000_000_u64,
            "cwd": root,
            "toolName": "edit",
            "toolArgs": json!({"path": relative, "old_str": "a", "new_str": "b"}).to_string(),
        }),
        _ => unreachable!("not a JSON adapter"),
    }
}

const COMMAND_HOSTS: [Host; 3] = [Host::ClaudeCode, Host::Codex, Host::Copilot];

#[test]
fn json_adapters_block_implementation_edits_until_red() {
    for host in COMMAND_HOSTS {
        let fixture = Fixture::new();
        let name = host.name();
        let command = configured_command(host);
        let blocked = run_command(
            &fixture,
            &command,
            &command_payload(&fixture, host, "src/lib.rs"),
            true,
        );
        assert_eq!(blocked.status.code(), Some(BLOCKED), "{name}");
        let stderr = text(&blocked.stderr);
        assert!(
            stderr.contains("refused: src/lib.rs is not covered by an open TDD cycle"),
            "{name}: {stderr}"
        );
        if host == Host::Copilot {
            let decision: Value = serde_json::from_slice(&blocked.stdout).unwrap();
            assert_eq!(decision["permissionDecision"], "deny");
            assert!(
                decision["permissionDecisionReason"]
                    .as_str()
                    .is_some_and(|reason| reason.contains("src/lib.rs")),
                "{decision}"
            );
        }
        let test_file = run_command(
            &fixture,
            &command,
            &command_payload(&fixture, host, "tests/feature.rs"),
            true,
        );
        assert_eq!(
            test_file.status.code(),
            Some(0),
            "{name}: {}",
            text(&test_file.stderr)
        );
        fixture.red();
        let allowed = run_command(
            &fixture,
            &command,
            &command_payload(&fixture, host, "src/lib.rs"),
            true,
        );
        assert_eq!(
            allowed.status.code(),
            Some(0),
            "{name}: {}",
            text(&allowed.stderr)
        );
    }
}

#[test]
fn json_adapters_let_the_edit_run_when_malefica_is_missing() {
    for host in COMMAND_HOSTS {
        let fixture = Fixture::new();
        let output = run_command(
            &fixture,
            &configured_command(host),
            &command_payload(&fixture, host, "src/lib.rs"),
            false,
        );
        let stderr = text(&output.stderr);
        match host {
            // Claude Code and Codex let a call run on any exit but 2, and report the
            // hook's failure, here the shell's "not found".
            Host::ClaudeCode | Host::Codex => {
                assert_ne!(output.status.code(), Some(BLOCKED), "{}", host.name());
                assert_ne!(output.status.code(), Some(0), "{}", host.name());
                assert!(stderr.contains("malefica"), "{}: {stderr}", host.name());
            }
            // Copilot CLI denies on any non-zero exit, so its adapter exits 0 itself,
            // with the warning.
            _ => {
                assert_eq!(output.status.code(), Some(0), "{stderr}");
                assert!(
                    stderr.contains(
                        "malefica check-edit did not run (exit 127), so this edit was not checked"
                    ),
                    "{stderr}"
                );
            }
        }
    }
}

/// The Node driver that loads a TypeScript adapter as its host does and calls it once
/// for `tool` with `input`, printing whether it blocked the call.
const DRIVER: &str = r#"
const [adapterPath, kind, tool, inputJson, cwd] = process.argv.slice(2);
const input = JSON.parse(inputJson);
const warnings = [];
console.warn = (message) => warnings.push(String(message));
const mod = await import(adapterPath);
let outcome;
if (kind === "opencode") {
  let hook;
  await mod.default.setup({
    location: { directory: cwd },
    tool: { hook: async (name, callback) => { if (name === "execute.before") hook = callback; } },
  });
  try {
    await hook({ tool, input });
    outcome = { blocked: false };
  } catch (error) {
    outcome = { blocked: true, reason: error.message };
  }
} else {
  let handler;
  mod.default({ on: (event, callback) => { if (event === "tool_call") handler = callback; } });
  const result = await handler(
    { toolName: tool, toolCallId: "c", input },
    { cwd, hasUI: false, sessionManager: { getSessionId: () => "ts-session-1" } },
  );
  outcome = result?.block ? { blocked: true, reason: result.reason } : { blocked: false };
}
outcome.warnings = warnings;
process.stdout.write(JSON.stringify(outcome));
"#;

/// The tool call each TypeScript adapter's host makes to edit `relative`.
fn ts_edit(host: Host, relative: &str) -> (&'static str, Value) {
    match host {
        Host::Pi | Host::OhMyPi => (
            "edit",
            json!({"path": relative, "oldText": "a", "newText": "b"}),
        ),
        Host::OpenCode => (
            "edit",
            json!({"path": relative, "oldString": "a", "newString": "b"}),
        ),
        _ => unreachable!("not a TypeScript adapter"),
    }
}

/// Loads `host`'s adapter in Node and calls it for an edit of `relative`.
fn run_ts_adapter(fixture: &Fixture, host: Host, relative: &str, with_malefica: bool) -> Value {
    let dir = TempDir::new().unwrap();
    let adapter_path: PathBuf = dir.path().join("adapter.ts");
    fs::write(&adapter_path, adapter(host).contents).unwrap();
    let driver = dir.path().join("driver.mjs");
    fs::write(&driver, DRIVER).unwrap();
    let kind = if host == Host::OpenCode {
        "opencode"
    } else {
        "pi"
    };
    let (tool, input) = ts_edit(host, relative);
    let output = Command::new("node")
        .arg(&driver)
        .arg(&adapter_path)
        .args([kind, tool, &input.to_string()])
        .arg(fixture.root())
        .env_clear()
        .envs(fixture.env(with_malefica))
        .current_dir(fixture.root())
        .output()
        .unwrap_or_else(|error| {
            panic!("cannot run node ({error}); install the Node that xtask/tools.toml pins")
        });
    assert!(
        output.status.success(),
        "{}: node failed; this needs the Node xtask/tools.toml pins, which strips TypeScript types: {}",
        host.name(),
        text(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

const TS_HOSTS: [Host; 3] = [Host::Pi, Host::OhMyPi, Host::OpenCode];

#[test]
fn typescript_adapters_block_implementation_edits_until_red() {
    for host in TS_HOSTS {
        let fixture = Fixture::new();
        let name = host.name();
        let blocked = run_ts_adapter(&fixture, host, "src/lib.rs", true);
        assert_eq!(blocked["blocked"], true, "{name}: {blocked}");
        assert!(
            blocked["reason"].as_str().is_some_and(
                |reason| reason.contains("src/lib.rs is not covered by an open TDD cycle")
            ),
            "{name}: {blocked}"
        );
        let test_file = run_ts_adapter(&fixture, host, "tests/feature.rs", true);
        assert_eq!(test_file["blocked"], false, "{name}: {test_file}");
        fixture.red();
        let allowed = run_ts_adapter(&fixture, host, "src/lib.rs", true);
        assert_eq!(allowed["blocked"], false, "{name}: {allowed}");
        assert_eq!(allowed["warnings"], json!([]), "{name}: {allowed}");
    }
}

#[test]
fn typescript_adapters_let_the_edit_run_with_a_warning_when_malefica_is_missing() {
    for host in TS_HOSTS {
        let fixture = Fixture::new();
        let outcome = run_ts_adapter(&fixture, host, "src/lib.rs", false);
        assert_eq!(outcome["blocked"], false, "{}: {outcome}", host.name());
        assert!(
            outcome["warnings"][0]
                .as_str()
                .is_some_and(
                    |warning| warning.contains("malefica check-edit did not run")
                        && warning.ends_with("so this edit was not checked.")
                ),
            "{}: {outcome}",
            host.name()
        );
    }
}

#[test]
fn the_typescript_adapters_pass_their_hosts_session() {
    let fixture = Fixture::new();
    for host in [Host::Pi, Host::OhMyPi] {
        run_ts_adapter(&fixture, host, "src/lib.rs", true);
        let state = fixture.state();
        let git = || fixture.git_command();
        let fs = RepositoryFs::open(fixture.root()).unwrap();
        let entry = Record::new(fixture.root(), &fs, &state, git)
            .read()
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(entry.context.session.as_deref(), Some("ts-session-1"));
        assert_eq!(entry.context.client.as_deref(), Some(host.name()));
    }
}

#[test]
fn an_installed_claude_code_adapter_blocks_through_settings_it_merged_into() {
    let fixture = Fixture::new();
    fixture.write(
        ".claude/settings.json",
        r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "true"}]}]}}"#,
    );
    let installed = fixture.malefica(&["adapters", "install", "claude-code", "codex"]);
    assert_eq!(
        installed.status.code(),
        Some(0),
        "{}",
        text(&installed.stderr)
    );
    let report = text(&installed.stdout);
    assert!(
        report.contains("Adapter for claude-code: added Malefica's hook entry to .claude/settings.json, after the entries already there."),
        "{report}"
    );
    assert!(
        report.contains("Adapter for codex: wrote .codex/hooks.json."),
        "{report}"
    );
    let settings: Value = serde_json::from_str(
        &fs::read_to_string(fixture.root().join(".claude/settings.json")).unwrap(),
    )
    .unwrap();
    let entry = &settings["hooks"]["PreToolUse"][1];
    assert_eq!(entry["matcher"], "Edit|Write|NotebookEdit");
    let command = entry["hooks"][0]["command"].as_str().unwrap();
    let blocked = run_command(
        &fixture,
        command,
        &command_payload(&fixture, Host::ClaudeCode, "src/lib.rs"),
        true,
    );
    assert_eq!(
        blocked.status.code(),
        Some(BLOCKED),
        "{}",
        text(&blocked.stderr)
    );
    let again = fixture.malefica(&["adapters", "install", "claude-code"]);
    assert!(
        text(&again.stdout).contains("Adapter for claude-code: already in .claude/settings.json.")
    );
}

#[test]
fn an_install_with_a_conflict_writes_nothing_and_says_so() {
    let fixture = Fixture::new();
    fixture.write(".opencode/plugins/malefica-check-edit.ts", "// mine\n");
    let output = fixture.malefica(&["adapters", "install", "pi", "opencode"]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    let report = text(&output.stdout);
    assert!(
        report.contains("Adapter for opencode: not installed, because .opencode/plugins/malefica-check-edit.ts: it exists with other content; compare it with `malefica adapters print opencode`"),
        "{report}"
    );
    assert!(!fixture.root().join(".pi").exists());
}

#[test]
fn adapters_print_writes_the_adapter_and_names_its_target() {
    let fixture = Fixture::new();
    for host in Host::ALL {
        let output = fixture.malefica(&["adapters", "print", host.name()]);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(text(&output.stdout), adapter(host).contents);
        assert_eq!(
            text(&output.stderr),
            format!(
                "malefica: the {} adapter goes in {}\n",
                host.name(),
                adapter(host).target
            )
        );
    }
}

/// The `PreToolUse` input Antigravity sends for an `edit_file` of `relative`, in its
/// documented shape (https://antigravity.google/docs/hooks).
fn antigravity_payload(fixture: &Fixture, relative: &str) -> Value {
    let root = fixture.root();
    json!({
        "toolCall": {
            "id": "toolu_01",
            "name": "edit_file",
            "args": {"Path": root.join(relative), "Target": "a", "Replacement": "b"},
        },
        "stepIdx": 4,
        "hookEventName": "PreToolUse",
        "cwd": root,
        "conversationId": "ec33ebf9-0cba-4100-8142-c61503f6c587",
        "rootConversationId": "ec33ebf9-0cba-4100-8142-c61503f6c587",
        "workspacePaths": [root],
        "transcriptPath": "/tmp/t.jsonl",
        "artifactDirectoryPath": "/tmp/a",
        "modelName": "gemini-3.6-flash-medium",
    })
}

/// Runs the Antigravity hook `command` as Antigravity does, beside its hooks file, and
/// returns its exit code and its decision.
fn run_antigravity(
    fixture: &Fixture,
    command: &str,
    payload: &Value,
    with_malefica: bool,
) -> (Output, Value) {
    let agents = fixture.root().join(".agents");
    fs::create_dir_all(&agents).unwrap();
    let output = run_command_in(&agents, fixture, command, payload, with_malefica);
    // Antigravity reads a decision only from a hook that exits 0.
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let decision = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", text(&output.stdout)));
    (output, decision)
}

#[test]
fn the_installed_antigravity_adapter_denies_implementation_edits_until_red() {
    let fixture = Fixture::new();
    fixture.write(
        ".agents/hooks.json",
        "{\n  \"lint\": {\"PostToolUse\": [{\"matcher\": \"run_command\", \"hooks\": [{\"command\": \"true\"}]}]}\n}\n",
    );
    let installed = fixture.malefica(&["adapters", "install", "antigravity"]);
    assert_eq!(
        installed.status.code(),
        Some(0),
        "{}",
        text(&installed.stderr)
    );
    let hooks: Value = serde_json::from_str(
        &fs::read_to_string(fixture.root().join(".agents/hooks.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(hooks["lint"]["PostToolUse"][0]["matcher"], "run_command");
    let entry = &hooks["malefica-check-edit"]["PreToolUse"][0];
    assert_eq!(entry["matcher"], "write_file|edit_file");
    let command = entry["hooks"][0]["command"].as_str().unwrap();
    assert_eq!(command, configured_command(Host::Antigravity));

    let (_, denied) = run_antigravity(
        &fixture,
        command,
        &antigravity_payload(&fixture, "src/lib.rs"),
        true,
    );
    assert_eq!(denied["decision"], "deny", "{denied}");
    assert!(
        denied["reason"]
            .as_str()
            .is_some_and(|reason| reason.contains("src/lib.rs is not covered by an open TDD cycle")),
        "{denied}"
    );
    let state = fixture.state();
    let git = || fixture.git_command();
    let fs = RepositoryFs::open(fixture.root()).unwrap();
    let refused = Record::new(fixture.root(), &fs, &state, git)
        .read()
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(
        refused.context.session.as_deref(),
        Some("ec33ebf9-0cba-4100-8142-c61503f6c587")
    );
    assert_eq!(refused.context.client.as_deref(), Some("antigravity"));

    let (_, test_file) = run_antigravity(
        &fixture,
        command,
        &antigravity_payload(&fixture, "tests/feature.rs"),
        true,
    );
    assert_eq!(test_file, json!({"decision": "allow"}));
    fixture.red();
    let (allowed, decision) = run_antigravity(
        &fixture,
        command,
        &antigravity_payload(&fixture, "src/lib.rs"),
        true,
    );
    assert_eq!(decision, json!({"decision": "allow"}));
    assert!(allowed.stderr.is_empty(), "{}", text(&allowed.stderr));
}

#[test]
fn the_antigravity_adapter_finds_the_project_without_a_cwd() {
    // A payload from an Antigravity release without `cwd`, or with the empty `cwd` of
    // a conversation with no workspace: the hook runs in `.agents/`, which is in the
    // project.
    let fixture = Fixture::new();
    let mut payload = antigravity_payload(&fixture, "src/lib.rs");
    payload["cwd"] = json!("");
    let (_, decision) = run_antigravity(
        &fixture,
        &configured_command(Host::Antigravity),
        &payload,
        true,
    );
    assert_eq!(decision["decision"], "deny", "{decision}");
}

#[test]
fn the_antigravity_adapter_lets_the_edit_run_with_a_warning_when_malefica_is_missing() {
    let fixture = Fixture::new();
    let (output, decision) = run_antigravity(
        &fixture,
        &configured_command(Host::Antigravity),
        &antigravity_payload(&fixture, "src/lib.rs"),
        false,
    );
    let warning = "malefica check-edit did not run (exit 127), so this edit was not checked";
    assert_eq!(decision, json!({"decision": "allow", "reason": warning}));
    assert!(
        text(&output.stderr).contains(warning),
        "{}",
        text(&output.stderr)
    );
}
