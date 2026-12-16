//! Tests for the server's description of itself and its tools.

use std::time::{Duration, Instant};

use malefica::gate_queue::wait_turn;
use malefica::record_entry::Body;
use rmcp::model::{DetailedTask, TaskPayload, TaskStatus};
use serde_json::{Value, json};

use super::*;
use crate::mcp::test_place::{TEST, TestPlace, caller, write};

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

#[test]
fn the_server_declares_the_tasks_extension() {
    assert!(server().get_info().capabilities.supports_tasks());
}

/// A server for `project`'s worktree.
fn serving(project: &TestPlace) -> Server {
    Server::new(Ok(project.another_place()), "5".repeat(32))
}

fn verify_work() -> GateWork {
    Box::new(|place, cancel, progress| tools::verify_gate(place, &caller(), cancel, progress))
}

fn red_work() -> GateWork {
    Box::new(|place, cancel, progress| {
        let input = TddCycleInput {
            step: crate::mcp::schema::Step::Red,
            key: "invoice".to_string(),
            files: Some(vec!["src/a.txt".to_string()]),
            test_file: TEST.to_string(),
            test_name: None,
        };
        tools::tdd_cycle(place, &caller(), &input, cancel, progress)
    })
}

/// Polls the task until `done` holds, failing after 30 seconds.
async fn poll(server: &Server, id: &str, done: impl Fn(&DetailedTask) -> bool) -> DetailedTask {
    let started = Instant::now();
    loop {
        let task = server.tasks.get_task(id).unwrap();
        if done(&task) {
            return task;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{task:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn message(task: &DetailedTask) -> &str {
    task.task.status_message.as_deref().unwrap_or_default()
}

#[tokio::test]
async fn a_gate_task_starts_working_and_completes_with_the_tool_result() {
    let project = TestPlace::trusted();
    let server = serving(&project);
    let task = server.start_task(verify_work());
    assert_eq!(task.status, TaskStatus::Working);
    assert_eq!(task.status_message.as_deref(), Some(STARTING));
    assert_eq!(task.ttl_ms, None);
    let done = poll(&server, &task.task_id, |task| task.status().is_terminal()).await;
    assert_eq!(done.status(), TaskStatus::Completed);
    assert_eq!(message(&done), "finished");
    let TaskPayload::Completed { result } = &done.payload else {
        panic!("{done:?}");
    };
    // The verify command fails until `src/a.txt` says `fixed`.
    assert_eq!(result["isError"], true);
    assert_eq!(result["structuredContent"]["passed"], false);
    let seq = result["structuredContent"]["entry"]["seq"]
        .as_u64()
        .unwrap();
    let last = project.record().read().unwrap().last().unwrap().clone();
    assert_eq!(last.seq, seq);
    assert!(matches!(last.body, Body::VerifyGate { .. }));
}

#[tokio::test]
async fn a_task_cancelled_while_its_command_runs_stops_it_and_records_nothing() {
    let project = TestPlace::trusted();
    write(project.root(), TEST, "sleep 30\nexit 1\n");
    let before = project.record().read().unwrap().len();
    let server = serving(&project);
    let task = server.start_task(red_work());
    poll(&server, &task.task_id, |task| {
        message(task) == "running the test command"
    })
    .await;
    let started = Instant::now();
    server.tasks.cancel_task(&task.task_id).unwrap();
    let done = poll(&server, &task.task_id, |task| task.status().is_terminal()).await;
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(done.status(), TaskStatus::Cancelled);
    assert!(message(&done).contains("nothing was recorded"), "{done:?}");
    assert_eq!(project.record().read().unwrap().len(), before);
}

#[tokio::test]
async fn a_task_waiting_in_the_gate_queue_says_so_then_runs() {
    let project = TestPlace::trusted();
    let held = wait_turn(
        &project.place.fs,
        Duration::from_secs(5),
        &Cancel::new(),
        &Progress::none(),
    )
    .unwrap();
    let server = serving(&project);
    let task = server.start_task(verify_work());
    poll(&server, &task.task_id, |task| {
        message(task) == "waiting for 1 other run in this worktree to finish"
    })
    .await;
    drop(held);
    let done = poll(&server, &task.task_id, |task| task.status().is_terminal()).await;
    assert_eq!(done.status(), TaskStatus::Completed);
}

#[tokio::test]
async fn a_task_on_a_server_without_a_worktree_completes_with_the_refusal() {
    let server = Server::new(
        Err("run Malefica from the project's directory".to_string()),
        "5".repeat(32),
    );
    let task = server.start_task(verify_work());
    let done = poll(&server, &task.task_id, |task| task.status().is_terminal()).await;
    let TaskPayload::Completed { result } = &done.payload else {
        panic!("{done:?}");
    };
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["content"][0]["text"],
        "run Malefica from the project's directory"
    );
}
