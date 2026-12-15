//! Tests for the server's description of itself and its tools.

use serde_json::{Value, json};

use super::*;

pub(super) const TOOL_NAMES: [&str; 6] = [
    "malefica_tdd_cycle",
    "malefica_verify_gate",
    "malefica_record_task",
    "malefica_record_bug",
    "malefica_read_record",
    "malefica_status",
];

pub(super) fn server() -> Server {
    Server::new(Err("not used".to_string()), "5".repeat(32))
}

/// Every tool, as `tools/list` sends it.
pub(in crate::mcp) fn listed_tools() -> Vec<Value> {
    server()
        .tool_router
        .list_all()
        .into_iter()
        .map(|tool| serde_json::to_value(tool).unwrap())
        .collect()
}

fn tool(name: &str) -> Value {
    listed_tools()
        .into_iter()
        .find(|tool| tool["name"] == name)
        .unwrap()
}

#[test]
fn the_server_lists_exactly_the_six_tools() {
    let mut names: Vec<String> = listed_tools()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    let mut expected = TOOL_NAMES.map(str::to_string).to_vec();
    expected.sort();
    assert_eq!(names, expected);
}

#[test]
fn every_tool_has_a_description_and_an_output_schema() {
    for tool in listed_tools() {
        let name = &tool["name"];
        assert!(
            tool["description"]
                .as_str()
                .is_some_and(|text| text.len() > 40),
            "{name}"
        );
        assert_eq!(tool["outputSchema"]["type"], "object", "{name}");
        assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
        assert_eq!(tool["annotations"]["openWorldHint"], false, "{name}");
    }
}

#[test]
fn only_the_reading_tools_are_marked_read_only() {
    for name in TOOL_NAMES {
        let read_only = matches!(name, "malefica_read_record" | "malefica_status");
        assert_eq!(
            tool(name)["annotations"]["readOnlyHint"],
            json!(read_only),
            "{name}"
        );
    }
    for name in [
        "malefica_tdd_cycle",
        "malefica_verify_gate",
        "malefica_record_task",
        "malefica_record_bug",
    ] {
        assert_eq!(
            tool(name)["annotations"]["destructiveHint"],
            false,
            "{name}"
        );
    }
}

#[test]
fn inputs_name_their_required_fields_and_take_no_others() {
    let required = |name: &str| {
        let mut fields: Vec<String> = tool(name)["inputSchema"]["required"]
            .as_array()
            .map(|fields| {
                fields
                    .iter()
                    .map(|field| field.as_str().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default();
        fields.sort();
        fields
    };
    assert_eq!(required("malefica_tdd_cycle"), ["key", "step", "test_file"]);
    assert_eq!(required("malefica_record_task"), ["name"]);
    assert_eq!(required("malefica_record_bug"), ["bug", "red"]);
    assert!(required("malefica_read_record").is_empty());
    for name in [
        "malefica_tdd_cycle",
        "malefica_record_task",
        "malefica_record_bug",
        "malefica_read_record",
    ] {
        assert_eq!(
            tool(name)["inputSchema"]["additionalProperties"],
            false,
            "{name}"
        );
    }
    assert_eq!(
        tool("malefica_read_record")["inputSchema"]["properties"]["kind"]["anyOf"][0]["$ref"],
        "#/$defs/EntryKind"
    );
}

#[test]
fn the_server_describes_itself_with_its_instructions() {
    let info = server().get_info();
    assert_eq!(info.server_info.name, "malefica");
    assert_eq!(info.server_info.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(info.instructions.as_deref(), Some(INSTRUCTIONS));
    assert!(info.capabilities.tools.is_some());
    let words = INSTRUCTIONS.split_whitespace().count();
    assert!((200..=260).contains(&words), "{words} words");
    for name in TOOL_NAMES {
        if name != "malefica_record_bug" {
            assert!(INSTRUCTIONS.contains(name), "{name}");
        }
    }
}
