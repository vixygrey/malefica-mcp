//! Tests for host payload parsing, from TrueNorth's `edit_payload_tests.rs`
//! (vixygrey/truenorth-mcp at 24e28f7). Each payload follows the host's documented
//! shape.
use super::*;

fn paths(host: Host, payload: Value) -> Vec<String> {
    parse(host, &payload.to_string()).unwrap().paths
}

const PATCH: &str = "*** Begin Patch\n*** Add File: src/new.rs\n+fn f() {}\n*** Update File: src/old.rs\n*** Move to: src/moved.rs\n@@\n-a\n+b\n*** Delete File: docs/gone.md\n*** End Patch\n";

fn patch_files() -> Vec<String> {
    let mut files = vec!["docs/gone.md", "src/moved.rs", "src/new.rs", "src/old.rs"];
    files.sort_unstable();
    files.into_iter().map(str::to_string).collect()
}

#[test]
fn the_session_id_is_kept_only_when_it_is_an_identifier() {
    use serde_json::json;
    let session = |host: Host, payload: Value| parse(host, &payload.to_string()).unwrap().session;
    let edit = |key: &str, id: Value| {
        serde_json::json!({
            key: id,
            "tool_name": "Edit",
            "tool_input": {"file_path": "a.rs"},
        })
    };
    for id in [
        "abc123",
        "thr_123",
        "550e8400-e29b-41d4-a716-446655440000",
        "a.b:c",
    ] {
        assert_eq!(
            session(Host::ClaudeCode, edit("session_id", json!(id))).as_deref(),
            Some(id)
        );
    }
    let longest = "s".repeat(128);
    assert_eq!(
        session(Host::ClaudeCode, edit("session_id", json!(longest))).as_deref(),
        Some(&*longest)
    );
    for id in [
        json!("s".repeat(129)),
        json!(""),
        json!("has space"),
        json!("line\nbreak"),
        json!("é"),
        json!(7),
    ] {
        assert_eq!(
            session(Host::ClaudeCode, edit("session_id", id.clone())),
            None,
            "{id}"
        );
    }
    assert_eq!(
        session(Host::ClaudeCode, edit("sessionId", json!("abc"))),
        None
    );
    let copilot = |key: &str| {
        serde_json::json!({
            key: "cop-1",
            "toolName": "edit",
            "toolArgs": {"path": "a.rs"},
        })
    };
    for key in ["sessionId", "session_id"] {
        assert_eq!(
            session(Host::Copilot, copilot(key)).as_deref(),
            Some("cop-1")
        );
    }
    let antigravity = |field: &str| {
        serde_json::json!({
            field: "ec33ebf9-0cba-4100-8142-c61503f6c587",
            "toolCall": {"name": "write_file", "args": {"Path": "/repo/a.rs"}},
        })
    };
    assert_eq!(
        session(Host::Antigravity, antigravity("conversationId")).as_deref(),
        Some("ec33ebf9-0cba-4100-8142-c61503f6c587")
    );
    assert_eq!(session(Host::Antigravity, antigravity("session_id")), None);
}

#[test]
fn host_names_round_trip() {
    for host in Host::ALL {
        assert_eq!(Host::parse(host.name()), Some(host));
    }
    assert_eq!(Host::parse("cursor"), None);
}

#[test]
fn claude_code_edit_and_write_name_the_file_path() {
    let payload = serde_json::json!({
        "session_id": "s",
        "cwd": "/repo",
        "hook_event_name": "PreToolUse",
        "tool_name": "Edit",
        "tool_input": {"file_path": "/repo/src/lib.rs", "old_string": "a", "new_string": "b"},
        "tool_use_id": "t",
    });
    let request = parse(Host::ClaudeCode, &payload.to_string()).unwrap();
    assert_eq!(request.cwd, Some(PathBuf::from("/repo")));
    assert_eq!(request.paths, ["/repo/src/lib.rs"]);
    for tool in ["Write", "MultiEdit"] {
        let payload =
            serde_json::json!({"tool_name": tool, "tool_input": {"file_path": "/repo/a.rs"}});
        assert_eq!(paths(Host::ClaudeCode, payload), ["/repo/a.rs"], "{tool}");
    }
    let notebook = serde_json::json!({"tool_name": "NotebookEdit", "tool_input": {"notebook_path": "/repo/n.ipynb"}});
    assert_eq!(paths(Host::ClaudeCode, notebook), ["/repo/n.ipynb"]);
}

#[test]
fn a_tool_that_does_not_edit_yields_no_paths() {
    let cases = [
        (
            Host::ClaudeCode,
            serde_json::json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}),
        ),
        (
            Host::Codex,
            serde_json::json!({"tool_name": "Bash", "tool_input": {"command": "*** Add File: x.rs"}}),
        ),
        (
            Host::Copilot,
            serde_json::json!({"toolName": "bash", "toolArgs": "{\"command\":\"ls\"}"}),
        ),
        (
            Host::Pi,
            serde_json::json!({"tool_name": "read", "tool_input": {"path": "a.rs"}}),
        ),
        (
            Host::OhMyPi,
            serde_json::json!({"tool_name": "bash", "tool_input": {}}),
        ),
        (
            Host::OpenCode,
            serde_json::json!({"tool_name": "read", "tool_input": {"filePath": "a.rs"}}),
        ),
        (
            Host::Antigravity,
            serde_json::json!({"toolCall": {"name": "read_file", "args": {"Path": "/repo/a.rs"}}}),
        ),
    ];
    for (host, payload) in cases {
        assert!(paths(host, payload).is_empty(), "{}", host.name());
    }
}

#[test]
fn an_edit_tool_without_a_path_is_an_error() {
    let payload = serde_json::json!({"tool_name": "Edit", "tool_input": {"old_string": "a"}});
    let error = parse(Host::ClaudeCode, &payload.to_string()).unwrap_err();
    assert_eq!(
        error,
        PayloadError::NoPath {
            host: "claude-code",
            tool: "Edit".to_string()
        }
    );
    let message = error.to_string();
    assert!(message.contains("`Edit`"), "{message}");
    assert!(message.contains("retry the edit"), "{message}");
}

#[test]
fn a_payload_that_is_not_json_is_an_error() {
    let error = parse(Host::Codex, "not json").unwrap_err();
    assert!(
        matches!(error, PayloadError::NotJson { host: "codex", .. }),
        "{error}"
    );
    assert!(error.to_string().contains("adapter"), "{error}");
}

#[test]
fn copilot_tool_args_that_are_not_json_block_an_edit() {
    let payload = serde_json::json!({"toolName": "edit", "toolArgs": "{not json"});
    let error = parse(Host::Copilot, &payload.to_string()).unwrap_err();
    assert!(matches!(error, PayloadError::NoPath { .. }), "{error}");
}

#[test]
fn pi_expands_the_home_directory() {
    let home = std::env::var("HOME").unwrap();
    let payload = serde_json::json!({"tool_name": "write", "tool_input": {"path": "~/notes.rs"}});
    assert_eq!(paths(Host::Pi, payload), [format!("{home}/notes.rs")]);
    let bare = serde_json::json!({"tool_name": "write", "tool_input": {"path": "~"}});
    assert_eq!(paths(Host::Pi, bare), [home]);
}

#[test]
fn codex_apply_patch_names_every_patched_file() {
    let payload = serde_json::json!({
        "session_id": "s",
        "turn_id": "t",
        "cwd": "/repo",
        "hook_event_name": "PreToolUse",
        "tool_name": "apply_patch",
        "tool_input": {"command": PATCH},
    });
    assert_eq!(paths(Host::Codex, payload), patch_files());
}

#[test]
fn copilot_accepts_tool_args_as_a_string_or_an_object() {
    let string_args = serde_json::json!({
        "timestamp": 1,
        "cwd": "/repo",
        "toolName": "edit",
        "toolArgs": "{\"path\":\"src/lib.rs\",\"old_str\":\"a\"}",
    });
    assert_eq!(paths(Host::Copilot, string_args), ["src/lib.rs"]);
    let object_args = serde_json::json!({"toolName": "create", "toolArgs": {"path": "src/new.rs"}});
    assert_eq!(paths(Host::Copilot, object_args), ["src/new.rs"]);
    let patch = serde_json::json!({"toolName": "apply_patch", "toolArgs": {"input": PATCH}});
    assert_eq!(paths(Host::Copilot, patch), patch_files());
    let pascal =
        serde_json::json!({"tool_name": "Edit", "tool_input": {"file_path": "/repo/a.rs"}});
    assert_eq!(paths(Host::Copilot, pascal), ["/repo/a.rs"]);
}

#[test]
fn pi_strips_the_at_prefix() {
    let payload = serde_json::json!({"cwd": "/repo", "tool_name": "edit", "tool_input": {"path": "@src/lib.rs", "edits": []}});
    assert_eq!(paths(Host::Pi, payload), ["src/lib.rs"]);
    let write = serde_json::json!({"tool_name": "write", "tool_input": {"path": "src/new.rs", "content": ""}});
    assert_eq!(paths(Host::Pi, write), ["src/new.rs"]);
}

#[test]
fn oh_my_pi_reads_every_edit_mode_it_can() {
    let replace = serde_json::json!({"tool_name": "edit", "tool_input": {"path": "src/a.rs", "old_string": "x"}});
    assert_eq!(paths(Host::OhMyPi, replace), ["src/a.rs"]);
    let rename = serde_json::json!({"tool_name": "edit", "tool_input": {"path": "src/a.rs", "edits": [{"op": "update", "rename": "src/b.rs"}]}});
    assert_eq!(paths(Host::OhMyPi, rename), ["src/a.rs", "src/b.rs"]);
    let hashline = serde_json::json!({"tool_name": "edit", "tool_input": {"input": "[src/a.rs#1]", "paths": ["src/a.rs", "src/c.rs"]}});
    assert_eq!(paths(Host::OhMyPi, hashline), ["src/a.rs", "src/c.rs"]);
    let patch = serde_json::json!({"tool_name": "edit", "tool_input": {"input": PATCH}});
    assert_eq!(paths(Host::OhMyPi, patch), patch_files());
}

#[test]
fn opencode_reads_v1_and_v2_field_names() {
    let v1 = serde_json::json!({"tool_name": "edit", "tool_input": {"filePath": "/repo/src/a.rs"}});
    assert_eq!(paths(Host::OpenCode, v1), ["/repo/src/a.rs"]);
    let v2 = serde_json::json!({"tool_name": "write", "tool_input": {"path": "src/a.rs", "content": ""}});
    assert_eq!(paths(Host::OpenCode, v2), ["src/a.rs"]);
    for tool in ["apply_patch", "patch"] {
        let patch = serde_json::json!({"tool_name": tool, "tool_input": {"patchText": PATCH}});
        assert_eq!(paths(Host::OpenCode, patch), patch_files(), "{tool}");
    }
}

#[test]
fn patch_headers_need_the_exact_prefix() {
    assert_eq!(patch_paths("*** Update File: a.rs\r\n"), ["a.rs"]);
    assert!(
        patch_paths("** Update File: a.rs\n*** Update File:\n+*** Add File: b.rs\n").is_empty()
    );
}

#[test]
fn antigravity_write_file_and_edit_file_name_the_path() {
    // The documented `PreToolUse` input (https://antigravity.google/docs/hooks).
    let payload = serde_json::json!({
        "toolCall": {
            "id": "toolu_01",
            "name": "edit_file",
            "args": {"Path": "/workspace/project/src/lib.rs", "Target": "a", "Replacement": "b"},
        },
        "stepIdx": 19,
        "hookEventName": "PreToolUse",
        "cwd": "/workspace/project",
        "conversationId": "ec33ebf9-0cba-4100-8142-c61503f6c587",
        "rootConversationId": "ec33ebf9-0cba-4100-8142-c61503f6c587",
        "workspacePaths": ["/workspace/project"],
        "transcriptPath": "/t.jsonl",
        "artifactDirectoryPath": "/a",
        "modelName": "gemini-3.6-flash-medium",
    });
    let request = parse(Host::Antigravity, &payload.to_string()).unwrap();
    assert_eq!(request.cwd, Some(PathBuf::from("/workspace/project")));
    assert_eq!(request.paths, ["/workspace/project/src/lib.rs"]);
    let write = serde_json::json!({
        "cwd": "",
        "toolCall": {"name": "write_file", "args": {"Path": "src/new.rs", "Content": "", "Overwrite": true}},
    });
    let request = parse(Host::Antigravity, &write.to_string()).unwrap();
    // A conversation with no workspace sends an empty `cwd`, which names no directory.
    assert_eq!(request.cwd, None);
    assert_eq!(request.paths, ["src/new.rs"]);
    // Tool names Antigravity no longer uses are not edits it sends.
    let retired =
        serde_json::json!({"toolCall": {"name": "write_to_file", "args": {"TargetFile": "a.rs"}}});
    assert!(paths(Host::Antigravity, retired).is_empty());
}
