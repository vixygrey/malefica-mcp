//! `malefica mcp` against MCP 2026-07-28, run as a host runs it: the real executable over
//! standard input and output, in a real repository with a private home directory.
//!
//! The official conformance suite reaches servers only over HTTP and calls diagnostic
//! tools that only SDK fixture servers have, so these tests check the requirements of
//! 2026-07-28 that apply to a stdio server with tools and the tasks extension (decided
//! on #13). Where the suite has a check for the same requirement, the test names its
//! ID. Every message the server sends is validated against the official schema, as
//! the suite's `wire-schema-valid` check does.
// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use malefica::base_config::{Base, load};
use malefica::fs_boundary::RepositoryFs;
use malefica::record_entry::TrustSource;
use malefica::record_store::Record;
use malefica::repository_state::{BaseChoice, RepositoryStore};
use malefica::state_dir::{Platform, StateDir};
use malefica::trust::grant;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// The official schema of MCP 2026-07-28, as `fixtures/mcp-2026-07-28/README.md`
/// describes.
const SCHEMA: &str = include_str!("fixtures/mcp-2026-07-28/schema.json");

/// The SHA-256 of [`SCHEMA`] at the pinned commit.
const SCHEMA_SHA256: &str = "2e3a8972df2154523045cd33e388f8856b3505cbcd7d38d048f3cd3cf6c5d937";

const LATEST: &str = "2026-07-28";
const TASKS: &str = "io.modelcontextprotocol/tasks";
const TEST: &str = "tests/a.sh";

/// How long any one message may take to arrive.
const PATIENCE: Duration = Duration::from_secs(30);

const GATES: &str = "version = 1\n[[verify.command]]\nname = \"check\"\nrun = \"grep -q fixed src/a.txt\"\n[test]\ntemplate = \"sh {file}\"\n";

// ---------------------------------------------------------------------------
// The schema
// ---------------------------------------------------------------------------

/// Validators for definitions in the official schema.
struct Schema {
    root: Value,
    validators: HashMap<String, jsonschema::Validator>,
}

impl Schema {
    fn new() -> Self {
        Self {
            root: serde_json::from_str(SCHEMA).unwrap(),
            validators: HashMap::new(),
        }
    }

    /// The errors of `value` against the definition `name`.
    fn errors(&mut self, name: &str, value: &Value) -> Vec<String> {
        if !self.validators.contains_key(name) {
            let mut schema = self.root.clone();
            schema["$ref"] = json!(format!("#/$defs/{name}"));
            let validator = jsonschema::validator_for(&schema).unwrap();
            self.validators.insert(name.to_string(), validator);
        }
        self.validators[name]
            .iter_errors(value)
            .map(|error| format!("{} at {}", error, error.instance_path()))
            .collect()
    }

    fn assert_valid(&mut self, name: &str, value: &Value) {
        let errors = self.errors(name, value);
        assert!(errors.is_empty(), "{name}: {errors:?} in {value}");
    }
}

/// The errors of `value` against a tool's published `outputSchema`.
fn output_errors(schema: &Value, value: &Value) -> Vec<String> {
    jsonschema::validator_for(schema)
        .unwrap()
        .iter_errors(value)
        .map(|error| format!("{} at {}", error, error.instance_path()))
        .collect()
}

// ---------------------------------------------------------------------------
// The project and the server
// ---------------------------------------------------------------------------

struct Project {
    repo: TempDir,
    home: TempDir,
}

impl Project {
    /// A repository whose commit holds the settings, with a failing test in the
    /// worktree. Nothing is trusted and no base is chosen.
    fn new() -> Self {
        let project = Self {
            repo: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        project.git(&["init", "-q", "-b", "main"]);
        project.write(".malefica/config/gates.toml", GATES);
        project.write("src/a.txt", "broken\n");
        project.git(&["add", "-A"]);
        project.git(&["commit", "-q", "-m", "chore: configure malefica"]);
        project.write(TEST, "grep -q fixed src/a.txt\n");
        project
    }

    /// As [`Self::new`], with no base chosen, so settings come from HEAD, and the
    /// commands trusted, as `malefica trust` would leave them.
    fn trusted() -> Self {
        let project = Self::new();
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

    /// The state directory the executable finds under [`Self::env`].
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
        let status = self
            .git_command()
            .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
            .args(args)
            .current_dir(self.root())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn write(&self, relative: &str, body: &str) {
        let path = self.root().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn serve(&self) -> Server {
        Server::start(self.root(), self.env(), true)
    }
}

/// A running `malefica mcp`.
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    next_id: u64,
    /// Whether to check each message against the 2026-07-28 schema.
    latest: bool,
    schema: Schema,
    /// Every message the server sent.
    received: Vec<Value>,
}

impl Server {
    fn start(dir: &Path, env: HashMap<&'static str, OsString>, latest: bool) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_malefica"))
            .arg("mcp")
            .envs(env)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { return };
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Self {
            stdin: child.stdin.take(),
            child,
            lines,
            next_id: 1,
            latest,
            schema: Schema::new(),
            received: Vec::new(),
        }
    }

    fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    /// The next message the server sends, checked against the schema.
    fn next(&mut self) -> Value {
        let line = match self.lines.recv_timeout(PATIENCE) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => panic!("no message in {PATIENCE:?}"),
            Err(RecvTimeoutError::Disconnected) => panic!("the server closed its output"),
        };
        let message: Value = serde_json::from_str(&line).unwrap_or_else(|error| {
            panic!("standard output held a line that is not JSON ({error}): {line}")
        });
        if self.latest {
            // The suite's `wire-schema-valid` check.
            self.schema.assert_valid("JSONRPCMessage", &message);
        }
        self.received.push(message.clone());
        message
    }

    /// Sends a request and returns its response, keeping any notifications.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let message = self.next();
            if message.get("method").is_some() {
                continue;
            }
            // The suite's `sep-2575-http-server-error-jsonrpc-id`: every response,
            // error or not, carries the request's ID.
            assert_eq!(message["id"], json!(id), "{message}");
            return message;
        }
    }

    /// The result of a request that must succeed.
    fn result(&mut self, method: &str, params: Value) -> Value {
        let response = self.request(method, params);
        assert!(response.get("error").is_none(), "{response}");
        response["result"].clone()
    }

    /// The error of a request that must fail.
    fn error(&mut self, method: &str, params: Value) -> Value {
        let response = self.request(method, params);
        assert!(response.get("result").is_none(), "{response}");
        response
    }

    fn call(&mut self, name: &str, arguments: Value, meta: Value) -> Value {
        self.result(
            "tools/call",
            json!({"name": name, "arguments": arguments, "_meta": meta}),
        )
    }

    /// Closes standard input and returns the exit code and standard error, after
    /// checking that nothing more was written.
    fn close(mut self) -> (Option<i32>, String) {
        drop(self.stdin.take());
        let status = self.child.wait().unwrap();
        if let Ok(line) = self.lines.recv_timeout(Duration::from_secs(1)) {
            panic!("the server wrote after its input closed: {line}");
        }
        // The suite's `sep-2575-server-no-log-without-loglevel`: no request here sets a
        // log level, so the server never logs to the client.
        let logs: Vec<&Value> = self
            .received
            .iter()
            .filter(|message| message["method"] == "notifications/message")
            .collect();
        assert!(logs.is_empty(), "{logs:?}");
        let mut stderr = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut stderr)
            .unwrap();
        (status.code(), stderr)
    }
}

/// A request's `_meta` under 2026-07-28, with the tasks extension when `tasks`.
fn meta(tasks: bool) -> Value {
    let capabilities = if tasks {
        json!({"extensions": {TASKS: {}}})
    } else {
        json!({})
    };
    json!({
        "io.modelcontextprotocol/protocolVersion": LATEST,
        "io.modelcontextprotocol/clientInfo": {"name": "conformance", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": capabilities,
    })
}

fn without(meta: &Value, key: &str) -> Value {
    let mut meta = meta.clone();
    meta.as_object_mut().unwrap().remove(key);
    meta
}

fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

/// Every tool's published output schema, by name.
fn output_schemas(server: &mut Server) -> HashMap<String, Value> {
    let tools = server.result("tools/list", json!({"_meta": meta(false)}));
    tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| {
            (
                tool["name"].as_str().unwrap().to_string(),
                tool["outputSchema"].clone(),
            )
        })
        .collect()
}

/// Calls `name` and checks its result against the schema and its output schema.
fn checked_call(
    server: &mut Server,
    schemas: &HashMap<String, Value>,
    name: &str,
    arguments: Value,
) -> Value {
    let result = server.call(name, arguments, meta(false));
    server.schema.assert_valid("CallToolResult", &result);
    assert_eq!(result["resultType"], "complete", "{result}");
    if let Some(structured) = result.get("structuredContent") {
        let errors = output_errors(&schemas[name], structured);
        assert!(errors.is_empty(), "{name}: {errors:?} in {structured}");
    }
    result
}

/// Polls a task until `done` holds.
fn poll(server: &mut Server, id: &str, done: impl Fn(&Value) -> bool) -> Value {
    let started = Instant::now();
    loop {
        let task = server.result("tasks/get", json!({"taskId": id, "_meta": meta(true)}));
        if done(&task) {
            return task;
        }
        assert!(started.elapsed() < PATIENCE, "{task}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn terminal(task: &Value) -> bool {
    matches!(
        task["status"].as_str(),
        Some("completed" | "failed" | "cancelled")
    )
}

// ---------------------------------------------------------------------------
// The schema file
// ---------------------------------------------------------------------------

#[test]
fn the_vendored_schema_is_the_pinned_file() {
    let digest: String = Sha256::digest(SCHEMA.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(digest, SCHEMA_SHA256);
}

// ---------------------------------------------------------------------------
// Discovery and per-request metadata (SEP-2575)
// ---------------------------------------------------------------------------

/// `sep-2575-server-implements-discover`, `sep-2575-server-identifies-in-result-meta`,
/// and the tasks scenarios' capability advertisement.
#[test]
fn discover_lists_the_versions_capabilities_identity_and_instructions() {
    let project = Project::new();
    let mut server = project.serve();
    let result = server.result("server/discover", json!({"_meta": meta(false)}));
    server.schema.assert_valid("DiscoverResult", &result);
    assert_eq!(result["resultType"], "complete");
    let versions: Vec<&str> = result["supportedVersions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|version| version.as_str().unwrap())
        .collect();
    for version in [
        "2024-11-05",
        "2025-03-26",
        "2025-06-18",
        "2025-11-25",
        LATEST,
    ] {
        assert!(versions.contains(&version), "{versions:?}");
    }
    let capabilities = &result["capabilities"];
    assert!(capabilities["tools"].is_object(), "{capabilities}");
    assert!(
        capabilities["extensions"][TASKS].is_object(),
        "{capabilities}"
    );
    // The tasks scenarios: no version-1 `capabilities.tasks` slot.
    assert!(capabilities.get("tasks").is_none(), "{capabilities}");
    for unserved in ["prompts", "resources", "logging", "completions"] {
        assert!(capabilities.get(unserved).is_none(), "{capabilities}");
    }
    let identity = &result["_meta"]["io.modelcontextprotocol/serverInfo"];
    assert_eq!(identity["name"], "malefica", "{result}");
    assert_eq!(identity["version"], env!("CARGO_PKG_VERSION"), "{result}");
    assert!(
        result["instructions"]
            .as_str()
            .unwrap()
            .starts_with("Malefica records what the project's tests did")
    );
    assert_eq!(server.close(), (Some(0), String::new()));
}

/// `sep-2575-request-meta-invalid-missing-meta`, `-missing-protocol-version`, and
/// `-missing-client-capabilities`, and `sep-2575-request-meta-client-info-optional`.
#[test]
fn requests_without_the_required_metadata_are_invalid_params() {
    let project = Project::new();
    let mut server = project.serve();
    let full = meta(false);
    for params in [
        json!({}),
        json!({"_meta": without(&full, "io.modelcontextprotocol/protocolVersion")}),
        json!({"_meta": without(&full, "io.modelcontextprotocol/clientCapabilities")}),
    ] {
        let response = server.error("server/discover", params.clone());
        assert_eq!(
            response["error"]["code"], -32602,
            "{params} gave {response}"
        );
    }
    let optional = server.request(
        "server/discover",
        json!({"_meta": without(&full, "io.modelcontextprotocol/clientInfo")}),
    );
    assert!(optional.get("result").is_some(), "{optional}");
    server.close();
}

/// `sep-2575-server-unsupported-version-error`.
#[test]
fn an_unsupported_version_is_refused_with_the_supported_ones() {
    let project = Project::new();
    let mut server = project.serve();
    let supported =
        server.result("server/discover", json!({"_meta": meta(false)}))["supportedVersions"]
            .clone();
    let mut unsupported = meta(false);
    unsupported["io.modelcontextprotocol/protocolVersion"] = json!("v999.0.0");
    let response = server.error("server/discover", json!({"_meta": unsupported}));
    server
        .schema
        .assert_valid("UnsupportedProtocolVersionError", &response);
    let data = &response["error"]["data"];
    assert_eq!(data["requested"], "v999.0.0");
    let listed = data["supported"].as_array().unwrap();
    assert!(!listed.is_empty());
    assert!(
        listed
            .iter()
            .all(|version| supported.as_array().unwrap().contains(version)),
        "{response}"
    );
    server.close();
}

/// `sep-2575-http-server-method-not-found-404` and its removed-method cases, without
/// the HTTP status, and `sep-2575-discover-capabilities-match-handlers`.
#[test]
fn methods_the_server_does_not_serve_are_not_found() {
    let project = Project::new();
    let mut server = project.serve();
    for method in [
        "unknown/method",
        "ping",
        "logging/setLevel",
        "resources/subscribe",
        "resources/unsubscribe",
        "prompts/list",
        "resources/list",
        "completion/complete",
    ] {
        let response = server.error(method, json!({"_meta": meta(false)}));
        server
            .schema
            .assert_valid("JSONRPCErrorResponse", &response);
        assert_eq!(
            response["error"]["code"], -32601,
            "{method} gave {response}"
        );
    }
    let tools = server.result("tools/list", json!({"_meta": meta(false)}));
    assert!(tools["tools"].is_array());
    server.close();
}

/// `sep-2575-http-server-method-not-found-404-initialize`, without the HTTP status: the
/// handshake was removed in 2026-07-28, so a request in that version's form is not
/// found, and a handshake asking for 2026-07-28 settles on the newest version that
/// has one.
#[test]
fn initialize_never_negotiates_the_latest_version() {
    let project = Project::new();
    let mut server = project.serve();
    let response = server.error("initialize", json!({"_meta": meta(false)}));
    assert_eq!(response["error"]["code"], -32601, "{response}");
    server.close();

    // The answer is a 2025-11-25 message, which the 2026-07-28 schema does not cover.
    let mut server = Server::start(project.root(), project.env(), false);
    let result = server.result(
        "initialize",
        json!({
            "protocolVersion": LATEST,
            "capabilities": {},
            "clientInfo": {"name": "conformance", "version": "1"},
        }),
    );
    assert_eq!(result["protocolVersion"], "2025-11-25", "{result}");
    server.close();
}

#[test]
fn closing_input_before_any_request_stops_the_server_cleanly() {
    let project = Project::new();
    let server = project.serve();
    assert_eq!(server.close(), (Some(0), String::new()));
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

#[test]
fn the_tool_list_is_valid_and_every_tool_publishes_an_output_schema() {
    let project = Project::new();
    let mut server = project.serve();
    let result = server.result("tools/list", json!({"_meta": meta(false)}));
    server.schema.assert_valid("ListToolsResult", &result);
    let tools = result["tools"].as_array().unwrap();
    let mut names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "malefica_read_record",
            "malefica_record_bug",
            "malefica_record_task",
            "malefica_status",
            "malefica_tdd_cycle",
            "malefica_verify_gate",
        ]
    );
    for tool in tools {
        let schema = &tool["outputSchema"];
        assert_eq!(schema["type"], "object", "{tool}");
        // Each output schema is itself a valid JSON Schema.
        jsonschema::validator_for(schema).unwrap();
    }
    server.close();
}

/// Input that fails a tool's input schema, and a tool that does not exist.
#[test]
fn bad_arguments_are_tool_errors_and_an_unknown_tool_is_invalid_params() {
    let project = Project::new();
    let mut server = project.serve();
    let result = server.call("malefica_read_record", json!({"bogus": 1}), meta(false));
    server.schema.assert_valid("CallToolResult", &result);
    assert_eq!(result["isError"], true, "{result}");
    assert!(text(&result).contains("bogus"), "{result}");
    let response = server.error(
        "tools/call",
        json!({"name": "malefica_nothing", "arguments": {}, "_meta": meta(false)}),
    );
    assert_eq!(response["error"]["code"], -32602, "{response}");
    server.close();
}

/// A full cycle through the real executable: task, red, green, refactor, verify, bug,
/// the record, and the status, each result valid against its tool's output schema.
#[test]
fn an_agent_can_work_through_a_whole_cycle() {
    let project = Project::trusted();
    let mut server = project.serve();
    let schemas = output_schemas(&mut server);

    let task = checked_call(
        &mut server,
        &schemas,
        "malefica_record_task",
        json!({"name": "Total invoices", "key": "invoice", "requirements": ["REQ-1"]}),
    );
    assert_eq!(task["isError"], false, "{task}");
    assert_eq!(task["structuredContent"]["key"], "invoice");

    let red = checked_call(
        &mut server,
        &schemas,
        "malefica_tdd_cycle",
        json!({"step": "red", "key": "invoice", "files": ["src/a.txt"], "test_file": TEST}),
    );
    assert_eq!(red["isError"], false, "{red}");
    assert_eq!(red["structuredContent"]["run"]["status"], "pass");
    let red_seq = red["structuredContent"]["entry"]["seq"].as_u64().unwrap();

    let early = checked_call(&mut server, &schemas, "malefica_verify_gate", json!({}));
    assert_eq!(early["isError"], true, "{early}");
    assert_eq!(early["structuredContent"]["passed"], false);

    project.write("src/a.txt", "fixed\n");
    for step in ["green", "refactor"] {
        let result = checked_call(
            &mut server,
            &schemas,
            "malefica_tdd_cycle",
            json!({"step": step, "key": "invoice", "test_file": TEST}),
        );
        assert_eq!(result["isError"], false, "{result}");
    }
    let verified = checked_call(&mut server, &schemas, "malefica_verify_gate", json!({}));
    assert_eq!(verified["structuredContent"]["passed"], true, "{verified}");

    let bug = checked_call(
        &mut server,
        &schemas,
        "malefica_record_bug",
        json!({"bug": "#7", "red": red_seq}),
    );
    assert_eq!(bug["structuredContent"]["red"], json!(red_seq));

    let record = checked_call(
        &mut server,
        &schemas,
        "malefica_read_record",
        json!({"from_seq": red_seq}),
    );
    let entries = record["structuredContent"]["entries"].as_array().unwrap();
    let kinds: Vec<&str> = entries
        .iter()
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "tdd_step",
            "verify_gate",
            "tdd_step",
            "tdd_step",
            "verify_gate",
            "bug"
        ]
    );
    let session = entries[0]["session"].as_str().unwrap().to_string();
    assert_eq!(session.len(), 32);
    for entry in entries {
        assert_eq!(entry["session"], json!(session), "{entry}");
        assert_eq!(entry["client"], "conformance", "{entry}");
    }

    let status = checked_call(&mut server, &schemas, "malefica_status", json!({}));
    let status = &status["structuredContent"];
    assert_eq!(status["session"], json!(session));
    assert_eq!(status["base"]["kind"], "no_base");
    assert_eq!(status["settings"]["trusted"], true);
    assert_eq!(status["open_cycles"], json!([]));
    assert_eq!(status["head_seq"], entries.last().unwrap()["seq"]);
    assert_eq!(server.close(), (Some(0), String::new()));
}

#[test]
fn untrusted_commands_are_refused_with_what_to_do() {
    let project = Project::new();
    let mut server = project.serve();
    let schemas = output_schemas(&mut server);
    let result = checked_call(&mut server, &schemas, "malefica_verify_gate", json!({}));
    assert_eq!(result["isError"], true);
    assert!(result.get("structuredContent").is_none(), "{result}");
    assert!(text(&result).contains("malefica trust"), "{result}");
    server.close();
}

#[test]
fn outside_a_repository_every_tool_says_where_to_run() {
    let outside = TempDir::new().unwrap();
    let project = Project::new();
    let mut server = Server::start(outside.path(), project.env(), true);
    let result = server.call("malefica_status", json!({}), meta(false));
    assert_eq!(result["isError"], true, "{result}");
    assert!(text(&result).contains("git repository"), "{result}");
    server.close();
}

// ---------------------------------------------------------------------------
// The tasks extension (SEP-2663)
// ---------------------------------------------------------------------------

/// The `tasks-capability-negotiation` scenario's gating: without the extension, a gate
/// tool runs inline and the task methods need the missing capability.
#[test]
fn without_the_extension_gates_run_inline_and_task_methods_are_refused() {
    let project = Project::trusted();
    let mut server = project.serve();
    let result = server.call("malefica_verify_gate", json!({}), meta(false));
    assert_eq!(result["resultType"], "complete", "{result}");
    assert!(result.get("taskId").is_none(), "{result}");
    assert!(result["content"].is_array());
    for (method, params) in [
        ("tasks/get", json!({"taskId": "x"})),
        ("tasks/cancel", json!({"taskId": "x"})),
        ("tasks/update", json!({"taskId": "x", "inputResponses": {}})),
    ] {
        let mut params = params;
        params["_meta"] = meta(false);
        let response = server.error(method, params);
        server
            .schema
            .assert_valid("MissingRequiredClientCapabilityError", &response);
    }
    server.close();
}

/// The `tasks-lifecycle` scenario: a task is created flat, polls as working with no
/// result, and completes with the tool result inline, a failed run as `isError`.
#[test]
fn with_the_extension_a_gate_is_a_task_that_completes_with_its_result() {
    let project = Project::trusted();
    let mut server = project.serve();
    let schemas = output_schemas(&mut server);
    let created = server.call("malefica_verify_gate", json!({}), meta(true));
    assert_eq!(created["resultType"], "task", "{created}");
    assert!(
        created.get("task").is_none(),
        "no nested task wrapper: {created}"
    );
    assert_eq!(created["status"], "working");
    for field in ["createdAt", "lastUpdatedAt"] {
        let stamp = created[field].as_str().unwrap();
        assert!(stamp.parse::<jiff::Timestamp>().is_ok(), "{stamp}");
    }
    assert_eq!(created["ttlMs"], Value::Null, "{created}");
    assert!(created["pollIntervalMs"].as_u64().is_some());
    let id = created["taskId"].as_str().unwrap().to_string();

    let done = poll(&mut server, &id, |task| {
        if !terminal(task) {
            assert!(
                task.get("result").is_none() && task.get("error").is_none(),
                "{task}"
            );
        }
        terminal(task)
    });
    assert_eq!(done["status"], "completed", "{done}");
    let result = &done["result"];
    server.schema.assert_valid("CallToolResult", result);
    // The verify command fails until `src/a.txt` says `fixed`: a tool error, not a
    // failed task.
    assert_eq!(result["isError"], true, "{done}");
    let errors = output_errors(
        &schemas["malefica_verify_gate"],
        &result["structuredContent"],
    );
    assert!(errors.is_empty(), "{errors:?}");

    // A tool that never runs long is not a task, even when the client could take one.
    let status = server.call("malefica_status", json!({}), meta(true));
    assert_eq!(status["resultType"], "complete", "{status}");
    server.close();
}

/// The `tasks-lifecycle` scenario's cancellation: the ack is empty, the task settles
/// `cancelled`, a second cancel is the same ack, and an unknown task is invalid params.
#[test]
fn cancelling_a_task_stops_its_command_and_records_nothing() {
    let project = Project::trusted();
    project.write(TEST, "sleep 30\nexit 1\n");
    let mut server = project.serve();
    let created = server.call(
        "malefica_tdd_cycle",
        json!({"step": "red", "key": "invoice", "files": ["src/a.txt"], "test_file": TEST}),
        meta(true),
    );
    let id = created["taskId"].as_str().unwrap().to_string();
    poll(&mut server, &id, |task| {
        task["statusMessage"] == "running the test command"
    });
    let started = Instant::now();
    for _ in 0..2 {
        let ack = server.result("tasks/cancel", json!({"taskId": id, "_meta": meta(true)}));
        let mut fields: Vec<&String> = ack.as_object().unwrap().keys().collect();
        fields.retain(|field| *field != "_meta");
        assert_eq!(fields, ["resultType"], "{ack}");
        assert_eq!(ack["resultType"], "complete");
        poll(&mut server, &id, terminal);
    }
    assert!(started.elapsed() < Duration::from_secs(10));
    let done = poll(&mut server, &id, terminal);
    assert_eq!(done["status"], "cancelled", "{done}");
    assert!(done.get("result").is_none(), "{done}");
    assert!(
        done["statusMessage"]
            .as_str()
            .unwrap()
            .contains("nothing was recorded"),
        "{done}"
    );
    let record = server.call(
        "malefica_read_record",
        json!({"kind": "tdd_step"}),
        meta(true),
    );
    assert_eq!(
        record["structuredContent"]["entries"],
        json!([]),
        "{record}"
    );
    let unknown = server.error(
        "tasks/get",
        json!({"taskId": "no-such-task", "_meta": meta(true)}),
    );
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
    server.close();
}

// ---------------------------------------------------------------------------
// Earlier versions
// ---------------------------------------------------------------------------

/// Hosts that still speak 2025-11-25 open with `initialize`, and the tools work.
#[test]
fn the_initialize_handshake_works_under_2025_11_25() {
    let project = Project::trusted();
    let mut server = Server::start(project.root(), project.env(), false);
    let result = server.result(
        "initialize",
        json!({
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "older-host", "version": "1"},
        }),
    );
    assert_eq!(result["protocolVersion"], "2025-11-25", "{result}");
    assert_eq!(result["serverInfo"]["name"], "malefica");
    assert!(result["capabilities"]["tools"].is_object());
    assert!(result["instructions"].is_string());
    server.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let tools = server.result("tools/list", json!({}));
    assert_eq!(tools["tools"].as_array().unwrap().len(), 6);
    let verify = server.result(
        "tools/call",
        json!({"name": "malefica_verify_gate", "arguments": {}}),
    );
    assert!(verify.get("taskId").is_none(), "{verify}");
    let record = server.result(
        "tools/call",
        json!({"name": "malefica_read_record", "arguments": {"kind": "verify_gate"}}),
    );
    let entries = record["structuredContent"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{record}");
    // The client name comes from `initialize` under this version.
    assert_eq!(entries[0]["client"], "older-host");
    assert_eq!(server.close(), (Some(0), String::new()));
}
