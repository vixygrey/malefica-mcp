//! Property tests for hook payload parsing. Payloads come from the agent's host, so the
//! parser must never panic, must find every path an edit names, and must block an edit
//! whose path it cannot find.

use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;

/// Every edit tool each host can send, with the payload that names `path`.
fn edit_payload(host: Host, tool_index: usize, path: &str) -> Value {
    let patch = format!("*** Begin Patch\n*** Update File: {path}\n@@\n-a\n+b\n*** End Patch\n");
    let shapes: Vec<Value> = match host {
        Host::ClaudeCode => vec![
            json!({"tool_name": "Edit", "tool_input": {"file_path": path}}),
            json!({"tool_name": "Write", "tool_input": {"file_path": path}}),
            json!({"tool_name": "MultiEdit", "tool_input": {"file_path": path}}),
            json!({"tool_name": "NotebookEdit", "tool_input": {"notebook_path": path}}),
        ],
        Host::Codex => vec![
            json!({"tool_name": "apply_patch", "tool_input": {"command": patch}}),
            json!({"tool_name": "Edit", "tool_input": {"input": patch}}),
            json!({"tool_name": "Write", "tool_input": {"patch": patch}}),
        ],
        Host::Copilot => vec![
            json!({"toolName": "edit", "toolArgs": json!({"path": path}).to_string()}),
            json!({"toolName": "create", "toolArgs": {"path": path}}),
            json!({"toolName": "str_replace_editor", "toolArgs": {"filePath": path}}),
            json!({"toolName": "apply_patch", "toolArgs": {"input": patch}}),
            json!({"tool_name": "Edit", "tool_input": {"file_path": path}}),
        ],
        Host::Pi => vec![
            json!({"tool_name": "edit", "tool_input": {"path": path}}),
            json!({"tool_name": "write", "tool_input": {"path": format!("@{path}")}}),
        ],
        Host::OhMyPi => vec![
            json!({"tool_name": "edit", "tool_input": {"path": path}}),
            json!({"tool_name": "write", "tool_input": {"paths": [path]}}),
            json!({"tool_name": "edit", "tool_input": {"input": patch}}),
        ],
        Host::OpenCode => vec![
            json!({"tool_name": "edit", "tool_input": {"filePath": path}}),
            json!({"tool_name": "multiedit", "tool_input": {"path": path}}),
            json!({"tool_name": "patch", "tool_input": {"patchText": patch}}),
        ],
        Host::Antigravity => vec![
            json!({"toolCall": {"name": "write_file", "args": {"Path": path, "Content": ""}}}),
            json!({"toolCall": {"name": "edit_file", "args": {"Path": path, "Target": "a"}}}),
        ],
    };
    shapes[tool_index % shapes.len()].clone()
}

/// The same tools with every path field removed.
fn pathless_payload(host: Host, tool_index: usize) -> Value {
    let mut payload = edit_payload(host, tool_index, "x");
    for key in ["tool_input", "toolArgs"] {
        if payload.get(key).is_some() {
            payload[key] = json!({"content": "unrelated"});
        }
    }
    if payload.get("toolCall").is_some() {
        payload["toolCall"]["args"] = json!({"Content": "unrelated"});
    }
    payload
}

fn host() -> impl Strategy<Value = Host> {
    proptest::sample::select(Host::ALL.to_vec())
}

fn relative_path() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_]{0,7}(/[a-z][a-z0-9_]{0,7}){0,3}\\.(rs|ts|py|go)"
}

/// A line of a patch body, which never starts with a header's `***`.
fn body_line() -> impl Strategy<Value = String> {
    prop_oneof!["[+ -][ -~]{0,40}", Just("@@".to_string()),]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn parsing_never_panics_on_any_text(host in host(), payload in ".{0,400}") {
        let _result = parse(host, &payload);
    }

    #[test]
    fn parsing_never_panics_on_any_json_shape(
        host in host(),
        tool in "[A-Za-z_]{0,20}",
        input in prop_oneof![
            Just(Value::Null),
            any::<i64>().prop_map(Value::from),
            ".{0,40}".prop_map(Value::from),
            proptest::collection::vec(".{0,20}".prop_map(Value::from), 0..4).prop_map(Value::from),
        ],
    ) {
        for payload in [
            json!({"tool_name": tool, "tool_input": input}),
            json!({"toolName": tool, "toolArgs": input}),
            json!({"toolCall": {"name": tool, "args": input}}),
            json!({"toolCall": input}),
        ] {
            let _result = parse(host, &payload.to_string());
        }
    }

    #[test]
    fn every_edit_tool_reports_the_path_it_names(host in host(), tool in 0usize..8, path in relative_path()) {
        let request = parse(host, &edit_payload(host, tool, &path).to_string()).unwrap();
        prop_assert_eq!(request.paths, vec![path]);
    }

    #[test]
    fn an_edit_tool_with_no_path_is_blocked(host in host(), tool in 0usize..8) {
        let result = parse(host, &pathless_payload(host, tool).to_string());
        let is_no_path = matches!(result, Err(PayloadError::NoPath { .. }));
        prop_assert!(is_no_path, "{:?}", result);
    }

    #[test]
    fn patch_paths_finds_exactly_the_header_paths(
        files in proptest::collection::vec(
            (
                proptest::sample::select(vec!["*** Add File: ", "*** Update File: ", "*** Delete File: ", "*** Move to: "]),
                relative_path(),
                proptest::collection::vec(body_line(), 0..4),
            ),
            0..8,
        ),
        crlf in any::<bool>(),
    ) {
        let newline = if crlf { "\r\n" } else { "\n" };
        let mut patch = format!("*** Begin Patch{newline}");
        for (header, path, body) in &files {
            patch.push_str(&format!("{header}{path}{newline}"));
            for line in body {
                patch.push_str(&format!("{line}{newline}"));
            }
        }
        patch.push_str("*** End Patch");
        let expected: Vec<String> = files.iter().map(|(_, path, _)| path.clone()).collect();
        prop_assert_eq!(patch_paths(&patch), expected);
    }
}
