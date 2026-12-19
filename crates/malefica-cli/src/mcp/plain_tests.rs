//! Everything a model reads stays plain (the identity decision, decided on #13): no themed word of
//! the lexicon appears, as a whole word in any case, in the server instructions, a tool
//! description, an input or output schema, or a result.

use malefica::cancel::Cancel;
use malefica::progress::{Progress, Stage};
use serde_json::Value;

use super::instructions::INSTRUCTIONS;
use super::reply::Reply;
use super::schema::{
    EntryKind, ReadRecordInput, RecordBugInput, RecordTaskInput, Step, TddCycleInput,
};
use super::server::tests::listed_tools;
use super::test_place::{TEST, TestPlace, caller, write};
use super::tools;

/// The identity decision's themed words.
const THEMED: [&str; 17] = [
    "ordeal",
    "inquisition",
    "accusation",
    "vindication",
    "purification",
    "verdict",
    "dossier",
    "charge",
    "indictment",
    "interdict",
    "proceedings",
    "ruling",
    "hearing",
    "jury",
    "trials",
    "perjury",
    "acquittal",
];

/// The themed words `text` holds, as whole words in any case.
fn themed_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|word| THEMED.contains(&word.as_str()))
        .collect()
}

fn assert_plain(what: &str, text: &str) {
    let found = themed_words(text);
    assert!(found.is_empty(), "{what} holds {found:?}: {text}");
}

fn reply_text(reply: &Reply) -> String {
    match reply {
        Reply::Answer {
            output, summary, ..
        } => format!("{summary}\n{output}"),
        Reply::Refusal(message) | Reply::Cancelled(message) => message.clone(),
    }
}

#[test]
fn the_check_finds_themed_words_whole_and_in_any_case() {
    assert_eq!(
        themed_words("The VERDICT: a Dossier."),
        ["verdict", "dossier"]
    );
    assert!(themed_words("discharged hearings verdicts").is_empty());
    assert_eq!(THEMED.len(), 17);
}

#[test]
fn the_instructions_tools_and_schemas_are_plain() {
    assert_plain("the server instructions", INSTRUCTIONS);
    let stages = [
        Stage::Queued { ahead: 1 },
        Stage::Queued { ahead: 2 },
        Stage::Test,
        Stage::Verify {
            name: "check",
            number: 1,
            total: 2,
        },
    ];
    for stage in stages {
        assert_plain("a task status message", &stage.to_string());
    }
    assert_plain("a task status message", super::server::STARTING);
    for tool in listed_tools() {
        assert_plain(&format!("tool {}", tool["name"]), &tool.to_string());
    }
}

#[test]
fn results_and_refusals_are_plain() {
    let mut texts = Vec::new();
    let project = TestPlace::trusted();
    let place = &project.place;
    let red = |files: Option<Vec<String>>, step: Step| TddCycleInput {
        step,
        key: "invoice".to_string(),
        files,
        test_file: TEST.to_string(),
        test_name: None,
    };
    let files = Some(vec!["src/a.txt".to_string()]);
    texts.push(tools::tdd_cycle(
        place,
        &caller(),
        &red(None, Step::Green),
        &Cancel::new(),
        &Progress::none(),
    ));
    texts.push(tools::tdd_cycle(
        place,
        &caller(),
        &red(files.clone(), Step::Red),
        &Cancel::new(),
        &Progress::none(),
    ));
    texts.push(tools::verify_gate(
        place,
        &caller(),
        &Cancel::new(),
        &Progress::none(),
    ));
    write(project.root(), "src/a.txt", "fixed\n");
    texts.push(tools::tdd_cycle(
        place,
        &caller(),
        &red(None, Step::Green),
        &Cancel::new(),
        &Progress::none(),
    ));
    texts.push(tools::verify_gate(
        place,
        &caller(),
        &Cancel::new(),
        &Progress::none(),
    ));
    let cancelled = Cancel::new();
    cancelled.cancel();
    texts.push(tools::verify_gate(
        place,
        &caller(),
        &cancelled,
        &Progress::none(),
    ));
    let task = RecordTaskInput {
        name: "Total invoices".to_string(),
        key: None,
        tracker: None,
        requirements: vec!["bad id".to_string()],
    };
    texts.push(tools::record_task(place, &caller(), &task));
    texts.push(tools::record_task(
        place,
        &caller(),
        &RecordTaskInput {
            requirements: Vec::new(),
            ..task
        },
    ));
    let bug = RecordBugInput {
        bug: "#1".to_string(),
        link: None,
        red: 999,
    };
    texts.push(tools::record_bug(place, &caller(), &bug));
    texts.push(tools::record_bug(
        place,
        &caller(),
        &RecordBugInput { red: 2, ..bug },
    ));
    texts.push(tools::read_record(place, &ReadRecordInput::default()));
    texts.push(tools::read_record(
        place,
        &ReadRecordInput {
            kind: Some(EntryKind::Refused),
            limit: Some(0),
            ..ReadRecordInput::default()
        },
    ));
    texts.push(tools::status(place, &caller()));
    let untrusted = TestPlace::untrusted();
    texts.push(tools::verify_gate(
        &untrusted.place,
        &caller(),
        &Cancel::new(),
        &Progress::none(),
    ));
    texts.push(tools::status(&untrusted.place, &caller()));
    let unchosen = TestPlace::new(&[("src/a.txt", "a\n")]);
    texts.push(tools::status(&unchosen.place, &caller()));
    texts.push(tools::record_task(
        &unchosen.place,
        &caller(),
        &RecordTaskInput {
            name: "t".to_string(),
            key: None,
            tracker: None,
            requirements: Vec::new(),
        },
    ));
    let answers = texts
        .iter()
        .filter(|reply| matches!(reply, Reply::Answer { .. }))
        .count();
    assert!(answers >= 8 && answers < texts.len(), "{texts:?}");
    for reply in &texts {
        assert_plain("a result", &reply_text(reply));
    }
    assert!(!texts.iter().any(|reply| matches!(
        reply,
        Reply::Answer {
            output: Value::Null,
            ..
        }
    )));
}
