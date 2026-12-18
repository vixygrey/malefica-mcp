//! Tests for the tools, with real git, commands, and records, and every result checked
//! against the output schema the server publishes for it.

use std::sync::Arc;

use rmcp::handler::server::tool::schema_for_output;
use rmcp::model::JsonObject;
use schemars::JsonSchema;
use serde_json::{Value, json};

use super::*;
use crate::mcp::schema::Step;
use crate::mcp::test_place::{TEST, TestPlace, caller, git, write};

/// The output of `reply`, checked against `T`'s published schema.
fn output_of<T: JsonSchema + std::any::Any>(reply: &Reply) -> (&Value, &str, bool) {
    let Reply::Answer {
        output,
        summary,
        failed,
    } = reply
    else {
        panic!("{reply:?}");
    };
    let schema: Arc<JsonObject> = schema_for_output::<T>();
    let validator = jsonschema::validator_for(&Value::Object((*schema).clone())).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(output)
        .map(|error| error.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?} in {output}");
    (output, summary, *failed)
}

fn refusal(reply: &Reply) -> &str {
    let Reply::Refusal(message) = reply else {
        panic!("{reply:?}");
    };
    message
}

fn step(step: Step, files: Option<&[&str]>) -> TddCycleInput {
    TddCycleInput {
        step,
        key: "invoice".to_string(),
        files: files.map(|files| files.iter().map(|file| (*file).to_string()).collect()),
        test_file: TEST.to_string(),
        test_name: None,
    }
}

fn cycle(project: &TestPlace, input: &TddCycleInput) -> Reply {
    tdd_cycle(
        &project.place,
        &caller(),
        input,
        &Cancel::new(),
        &Progress::none(),
    )
}

#[test]
fn a_cycle_runs_red_green_and_refactor_and_records_each_step() {
    let project = TestPlace::trusted();
    let red = cycle(&project, &step(Step::Red, Some(&["src/a.txt"])));
    let (output, summary, failed) = output_of::<TddCycleOutput>(&red);
    assert!(!failed, "{summary}");
    assert_eq!(output["step"], "red");
    assert_eq!(output["key"], "invoice");
    assert_eq!(output["passed"], true);
    assert_eq!(output["run"]["expected"], "nonzero");
    assert_eq!(output["run"]["status"], "pass");
    assert!(summary.starts_with("red passed: entry "), "{summary}");
    let red_seq = output["entry"]["seq"].as_u64().unwrap();

    write(project.root(), "src/a.txt", "fixed\n");
    let green = cycle(&project, &step(Step::Green, None));
    let (output, _, failed) = output_of::<TddCycleOutput>(&green);
    assert!(!failed);
    assert_eq!(output["run"]["expected"], "zero");
    assert_eq!(output["test_file"]["changed"], false);
    assert_eq!(output["entry"]["seq"].as_u64(), Some(red_seq + 1));

    let refactor = cycle(&project, &step(Step::Refactor, None));
    let (output, summary, _) = output_of::<TddCycleOutput>(&refactor);
    assert_eq!(output["step"], "refactor");
    assert!(
        summary.contains("run the verify gate before committing"),
        "{summary}"
    );

    let entries = project.record().read().unwrap();
    let last = entries.last().unwrap();
    assert_eq!(last.context.session, Some(caller().session));
    assert_eq!(last.context.client.as_deref(), Some("test-host"));
}

#[test]
fn a_step_that_does_not_pass_is_a_failed_result_with_the_diagnostic() {
    let project = TestPlace::trusted();
    write(
        project.root(),
        TEST,
        "echo 'assertion failed: totals differ' >&2\nexit 0\n",
    );
    let red = cycle(&project, &step(Step::Red, Some(&["src/a.txt"])));
    let (output, summary, failed) = output_of::<TddCycleOutput>(&red);
    assert!(failed);
    assert_eq!(output["passed"], false);
    assert_eq!(output["run"]["status"], "failure");
    assert!(
        summary.contains("red needs the test to run and fail"),
        "{summary}"
    );
}

#[test]
fn a_step_out_of_order_is_refused_with_what_to_do() {
    let project = TestPlace::trusted();
    let message = refusal(&cycle(&project, &step(Step::Green, None))).to_string();
    assert!(message.contains("red"), "{message}");
}

#[test]
fn untrusted_commands_are_refused_and_the_refusal_is_recorded() {
    let project = TestPlace::untrusted();
    let message = refusal(&cycle(&project, &step(Step::Red, Some(&["src/a.txt"])))).to_string();
    assert!(message.contains("malefica trust"), "{message}");
    let seq = project.record().read().unwrap().last().unwrap().seq;
    assert!(
        message.ends_with(&format!("The refusal is recorded as entry {seq}.")),
        "{message}"
    );
    let message = refusal(&verify_gate(
        &project.place,
        &caller(),
        &Cancel::new(),
        &Progress::none(),
    ))
    .to_string();
    assert!(message.contains("malefica trust"), "{message}");
}

#[test]
fn a_cancelled_run_records_nothing_and_says_so() {
    let project = TestPlace::trusted();
    let before = project.record().read().unwrap().len();
    let cancel = Cancel::new();
    cancel.cancel();
    let replies = [
        tdd_cycle(
            &project.place,
            &caller(),
            &step(Step::Red, Some(&["src/a.txt"])),
            &cancel,
            &Progress::none(),
        ),
        verify_gate(&project.place, &caller(), &cancel, &Progress::none()),
    ];
    for reply in &replies {
        let Reply::Cancelled(message) = reply else {
            panic!("{reply:?}");
        };
        assert!(message.contains("cancelled"), "{message}");
        assert!(message.contains("nothing"), "{message}");
    }
    assert_eq!(project.record().read().unwrap().len(), before);
}

#[test]
fn a_run_reports_its_stages_to_the_progress_it_is_given() {
    let project = TestPlace::trusted();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let progress = Progress::new(move |stage| sink.lock().unwrap().push(stage.to_string()));
    verify_gate(&project.place, &caller(), &Cancel::new(), &progress);
    tdd_cycle(
        &project.place,
        &caller(),
        &step(Step::Red, Some(&["src/a.txt"])),
        &Cancel::new(),
        &progress,
    );
    assert_eq!(
        *seen.lock().unwrap(),
        [
            "running `check`, verify command 1 of 1, with 0 left after it",
            "running the test command",
        ]
    );
}

#[test]
fn the_verify_gate_passes_or_fails_with_each_command() {
    let project = TestPlace::trusted();
    let failing = verify_gate(&project.place, &caller(), &Cancel::new(), &Progress::none());
    let (output, summary, failed) = output_of::<VerifyGateOutput>(&failing);
    assert!(failed);
    assert_eq!(output["passed"], false);
    assert_eq!(output["runs"][0]["name"], "check");
    assert_eq!(output["failures"][0]["name"], "check");
    assert!(summary.starts_with("verify gate failed"), "{summary}");

    write(project.root(), "src/a.txt", "fixed\n");
    let passing = verify_gate(&project.place, &caller(), &Cancel::new(), &Progress::none());
    let (output, _, failed) = output_of::<VerifyGateOutput>(&passing);
    assert!(!failed);
    assert_eq!(output["passed"], true);
    assert_eq!(output["failures"], json!([]));
}

#[test]
fn tasks_record_their_key_and_requirements() {
    let project = TestPlace::untrusted();
    let input = RecordTaskInput {
        name: "Total invoices".to_string(),
        key: None,
        tracker: Some("#4".to_string()),
        requirements: vec!["REQ-1".to_string()],
    };
    let reply = record_task(&project.place, &caller(), &input);
    let (output, summary, failed) = output_of::<RecordTaskOutput>(&reply);
    assert!(!failed);
    assert_eq!(output["key"], "Total invoices");
    assert!(
        summary.contains("use the key `Total invoices`"),
        "{summary}"
    );
    let entries = project.record().read().unwrap();
    let last = entries.last().unwrap();
    assert_eq!(last.seq, output["entry"]["seq"].as_u64().unwrap());
    assert_eq!(last.context.base, Some(project.base_commit()));
    assert_eq!(last.context.commands, None);

    let bad = RecordTaskInput {
        requirements: vec!["REQ 1".to_string()],
        ..input
    };
    let message = refusal(&record_task(&project.place, &caller(), &bad)).to_string();
    assert!(message.starts_with("`requirements` entry 1"), "{message}");
}

#[test]
fn a_bug_links_to_a_red_step_that_qualifies() {
    let project = TestPlace::trusted();
    let red = cycle(&project, &step(Step::Red, Some(&["src/a.txt"])));
    let red_seq = output_of::<TddCycleOutput>(&red).0["entry"]["seq"]
        .as_u64()
        .unwrap();
    let input = RecordBugInput {
        bug: "#9".to_string(),
        link: None,
        red: red_seq,
    };
    let reply = record_bug(&project.place, &caller(), &input);
    let (output, summary, _) = output_of::<RecordBugOutput>(&reply);
    assert_eq!(output["red"].as_u64(), Some(red_seq));
    assert!(
        summary.contains(&format!("red step at entry {red_seq}")),
        "{summary}"
    );

    let wrong = RecordBugInput {
        red: red_seq + 1,
        ..input
    };
    let message = refusal(&record_bug(&project.place, &caller(), &wrong)).to_string();
    assert!(
        message.ends_with(&format!("the latest that qualify are {red_seq}")),
        "{message}"
    );
}

#[test]
fn reading_the_record_shows_entries_a_page_at_a_time() {
    let project = TestPlace::trusted();
    for name in ["one", "two", "three"] {
        let input = RecordTaskInput {
            name: name.to_string(),
            key: None,
            tracker: None,
            requirements: Vec::new(),
        };
        output_of::<RecordTaskOutput>(&record_task(&project.place, &caller(), &input));
    }
    let first = read_record(
        &project.place,
        &ReadRecordInput {
            kind: Some(EntryKind::Task),
            limit: Some(2),
            ..ReadRecordInput::default()
        },
    );
    let (output, summary, _) = output_of::<ReadRecordOutput>(&first);
    let entries = output["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["kind"], "task");
    assert_eq!(entries[0]["name"], "one");
    assert_eq!(entries[0]["key"], "one");
    assert_eq!(entries[0]["session"], json!(caller().session));
    assert!(entries[0]["hash"].as_str().unwrap().len() == 64);
    let next = output["next_seq"].as_u64().unwrap();
    assert!(
        summary.starts_with(&format!(
            "2 entries; read the next page with `from_seq` {next}"
        )),
        "{summary}"
    );
    let rest = read_record(
        &project.place,
        &ReadRecordInput {
            kind: Some(EntryKind::Task),
            from_seq: Some(next),
            ..ReadRecordInput::default()
        },
    );
    let (output, summary, _) = output_of::<ReadRecordOutput>(&rest);
    assert_eq!(output["entries"][0]["name"], "three");
    assert_eq!(output["next_seq"], Value::Null);
    assert!(
        summary.starts_with("1 entries; this is the last page"),
        "{summary}"
    );

    let none = read_record(
        &project.place,
        &ReadRecordInput {
            key: Some("missing".to_string()),
            ..ReadRecordInput::default()
        },
    );
    assert!(
        output_of::<ReadRecordOutput>(&none)
            .1
            .starts_with("no entries match")
    );

    let message = refusal(&read_record(
        &project.place,
        &ReadRecordInput {
            limit: Some(201),
            ..ReadRecordInput::default()
        },
    ))
    .to_string();
    assert!(message.starts_with("`limit` must be 1 to 200"), "{message}");
}

#[test]
fn every_kind_is_shown_with_the_fields_of_its_kind() {
    let project = TestPlace::trusted();
    let red = cycle(&project, &step(Step::Red, Some(&["src/a.txt"])));
    let red_seq = output_of::<TddCycleOutput>(&red).0["entry"]["seq"]
        .as_u64()
        .unwrap();
    verify_gate(&project.place, &caller(), &Cancel::new(), &Progress::none());
    record_bug(
        &project.place,
        &caller(),
        &RecordBugInput {
            bug: "#1".to_string(),
            link: Some("https://example.com/1".to_string()),
            red: red_seq,
        },
    );
    let all = read_record(&project.place, &ReadRecordInput::default());
    let (output, _, _) = output_of::<ReadRecordOutput>(&all);
    let kinds: Vec<&str> = output["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["opened", "trusted", "tdd_step", "verify_gate", "bug"]
    );
    let tdd = &output["entries"][2];
    assert_eq!(tdd["step"], "red");
    assert_eq!(tdd["files"], json!(["src/a.txt"]));
    assert_eq!(output["entries"][4]["link"], "https://example.com/1");
}

#[test]
fn every_entry_kind_the_record_holds_can_be_shown() {
    for kind in malefica::record_view::KINDS {
        assert_eq!(kind_of(kind).map(EntryKind::as_str), Some(*kind), "{kind}");
    }
}

#[test]
fn status_reports_the_base_trust_cycles_and_session() {
    let project = TestPlace::untrusted();
    let untrusted = status(&project.place, &caller());
    let (output, summary, failed) = output_of::<StatusOutput>(&untrusted);
    assert!(!failed);
    assert_eq!(output["session"], json!(caller().session));
    assert_eq!(output["base"]["kind"], "branch");
    assert_eq!(output["base"]["name"], "origin/main");
    assert_eq!(output["base"]["standing"], "current");
    assert_eq!(output["settings"]["state"], "configured");
    assert_eq!(output["settings"]["trusted"], false);
    assert!(summary.contains("commands not trusted"), "{summary}");
    assert!(summary.contains("open cycles: none"), "{summary}");

    let project = TestPlace::trusted();
    cycle(&project, &step(Step::Red, Some(&["src/a.txt"])));
    let trusted = status(&project.place, &caller());
    let (output, summary, _) = output_of::<StatusOutput>(&trusted);
    assert_eq!(output["settings"]["trusted"], true);
    assert_eq!(output["open_cycles"][0]["key"], "invoice");
    assert_eq!(output["open_cycles"][0]["step"], "red");
    assert_eq!(output["queued"], 0);
    assert!(
        summary.contains("open cycle `invoice`: at red"),
        "{summary}"
    );
}

#[test]
fn status_shows_a_base_not_chosen_and_pending_settings() {
    let project = TestPlace::new(&[(".malefica/config/gates.toml", crate::mcp::test_place::GATES)]);
    let reply = status(&project.place, &caller());
    let (output, summary, _) = output_of::<StatusOutput>(&reply);
    assert_eq!(output["base"]["kind"], "not_chosen");
    assert_eq!(output["settings"]["state"], "unusable");
    assert!(summary.starts_with("base: not chosen"), "{summary}");

    project.choose_main();
    write(
        project.root(),
        ".malefica/config/gates.toml",
        "version = 1\n[test]\ntemplate = \"true {file}\"\n",
    );
    git(project.root(), &["add", "-A"]);
    git(project.root(), &["commit", "-q", "-m", "chore: settings"]);
    let reply = status(&project.place, &caller());
    let (output, summary, _) = output_of::<StatusOutput>(&reply);
    assert_eq!(output["settings"]["pending"], "differs");
    assert!(summary.contains("HEAD has settings changes"), "{summary}");
}

#[test]
fn a_repository_without_commits_is_refused_by_every_tool() {
    let empty = tempfile::TempDir::new().unwrap();
    git(empty.path(), &["init", "-q"]);
    let place = Place {
        fs: malefica::fs_boundary::RepositoryFs::open(empty.path()).unwrap(),
        root: empty.path().to_path_buf(),
        state: malefica::state_dir::StateDir::at(empty.path().join("state")),
    };
    let task = RecordTaskInput {
        name: "t".to_string(),
        key: None,
        tracker: None,
        requirements: Vec::new(),
    };
    let bug = RecordBugInput {
        bug: "b".to_string(),
        link: None,
        red: 0,
    };
    let replies = [
        tdd_cycle(
            &place,
            &caller(),
            &step(Step::Red, Some(&["a"])),
            &Cancel::new(),
            &Progress::none(),
        ),
        verify_gate(&place, &caller(), &Cancel::new(), &Progress::none()),
        record_task(&place, &caller(), &task),
        record_bug(&place, &caller(), &bug),
        status(&place, &caller()),
    ];
    for reply in &replies {
        assert!(refusal(reply).contains("commit"), "{reply:?}");
    }
}

/// Installs `malefica hook <name>` for every hook where git runs hooks from.
fn install_hooks(project: &TestPlace) {
    use std::os::unix::fs::PermissionsExt;
    for name in malefica::hook_status::HOOKS {
        let path = project.root().join(".git/hooks").join(name);
        std::fs::write(
            &path,
            format!("#!/bin/sh\nexec malefica hook {name} \"$@\"\n"),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn the_gate_tools_and_status_say_which_hooks_do_not_run() {
    let project = TestPlace::trusted();
    let reply = verify_gate(&project.place, &caller(), &Cancel::new(), &Progress::none());
    let (output, summary, _) = output_of::<VerifyGateOutput>(&reply);
    assert_eq!(
        output["hooks_not_running"],
        json!(["pre-commit", "commit-msg", "post-commit", "pre-push"])
    );
    assert!(
        summary.contains("Malefica's pre-commit hook does not run here, so commits are not checked and carry no evidence slice; run `malefica init`, which installs it or says what to add to your hook manager"),
        "{summary}"
    );
    let reply = status(&project.place, &caller());
    let (output, summary, _) = output_of::<StatusOutput>(&reply);
    assert_eq!(output["hooks"][0]["name"], "pre-commit");
    assert_eq!(output["hooks"][0]["state"], "missing");
    assert!(
        output["hooks"][0]["warning"]
            .as_str()
            .unwrap()
            .starts_with("Malefica's pre-commit hook")
    );
    assert!(
        summary.contains("Malefica's pre-push hook does not run here"),
        "{summary}"
    );

    install_hooks(&project);
    let reply = cycle(&project, &step(Step::Red, Some(&["src/a.txt"])));
    let (output, summary, _) = output_of::<TddCycleOutput>(&reply);
    assert_eq!(output["hooks_not_running"], json!([]));
    assert!(!summary.contains("hook does not run"), "{summary}");
    let reply = status(&project.place, &caller());
    let (output, summary, _) = output_of::<StatusOutput>(&reply);
    assert_eq!(output["hooks"][3]["state"], "active");
    assert_eq!(output["hooks"][3]["warning"], json!(null));
    assert!(
        summary.contains("hooks: all of Malefica's git hooks run"),
        "{summary}"
    );
}
