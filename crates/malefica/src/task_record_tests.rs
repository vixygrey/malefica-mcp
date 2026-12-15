//! Tests for recording tasks and bugs.

use proptest::prelude::*;

use super::*;
use crate::command_set::CommandSet;
use crate::record_entry::TrustSource;
use crate::record_entry::{GateExpectation, GateReceipt, ObjectId, Stamp};
use crate::record_hash::Sha256Digest;
use crate::repository_state::BaseChoice;
use crate::test_git::hermetic_git;
use crate::test_project::{Project, gates};

fn context() -> Context {
    Context {
        config: None,
        commands: None,
        base: None,
        session: Some("a".repeat(32)),
        client: Some("client".to_string()),
    }
}

fn task<'a>(name: &'a str, requirements: &'a [String]) -> TaskInput<'a> {
    TaskInput {
        name,
        key: None,
        tracker: None,
        requirements,
    }
}

fn step_body(step: TddStep, status: GateStatus, changed: &[&str]) -> Body {
    Body::TddStep {
        step,
        key: "bug".to_string(),
        files: vec!["src/lib.rs".to_string()],
        receipt: GateReceipt {
            name: "test".to_string(),
            status,
            expectation: GateExpectation::Nonzero,
            exit_code: Some(1),
            duration_ms: 1,
            waited_ms: 0,
            command: Sha256Digest::parse(&"c".repeat(64)).unwrap(),
        },
        test_file: None,
        selector: None,
        markers: Vec::new(),
        head: Some(ObjectId::parse(&"a".repeat(40)).unwrap()),
        tested_start: Vec::new(),
        tested_end: Vec::new(),
        changed: changed.iter().map(|path| (*path).to_string()).collect(),
    }
}

fn entry(seq: u64, body: Body) -> RecordEntry {
    RecordEntry {
        seq,
        hash: Sha256Digest::parse(&"0".repeat(64)).unwrap(),
        stamp: Stamp::now(),
        context: context(),
        body,
    }
}

/// The rule the property test checks requirement IDs against.
fn plain_id(id: &str) -> bool {
    let length = id.chars().count();
    (1..=MAX_REQUIREMENT_CHARS).contains(&length)
        && !id.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn bug(red: u64) -> BugInput<'static> {
    BugInput {
        bug: "#7",
        link: Some("https://example.com/issues/7"),
        red,
    }
}

#[test]
fn a_task_without_a_key_is_keyed_by_its_name() {
    let requirements = vec!["REQ-1".to_string(), "REQ-2".to_string()];
    let body = task_body(&task("Parse dates", &requirements)).unwrap();
    assert_eq!(
        body,
        Body::Task {
            name: "Parse dates".to_string(),
            key: "Parse dates".to_string(),
            tracker: None,
            requirements,
        }
    );
}

#[test]
fn a_task_keeps_its_key_and_tracker() {
    let body = task_body(&TaskInput {
        name: "Parse dates",
        key: Some("dates"),
        tracker: Some("#12"),
        requirements: &[],
    })
    .unwrap();
    assert_eq!(
        body,
        Body::Task {
            name: "Parse dates".to_string(),
            key: "dates".to_string(),
            tracker: Some("#12".to_string()),
            requirements: Vec::new(),
        }
    );
}

#[test]
fn a_task_name_must_be_short_plain_text() {
    let long = "n".repeat(MAX_NAME_CHARS + 1);
    for name in ["", "two\nlines", long.as_str()] {
        let error = task_body(&task(name, &[])).unwrap_err();
        assert!(
            matches!(error, RecordInputError::Text { field: "name", .. }),
            "{error:?}"
        );
        assert!(
            error
                .to_string()
                .ends_with("name the task in a short phrase"),
            "{error}"
        );
    }
    let longest = "n".repeat(MAX_NAME_CHARS);
    assert!(task_body(&task(&longest, &[])).is_ok());
}

#[test]
fn a_bad_key_or_tracker_is_refused() {
    let key = task_body(&TaskInput {
        key: Some(""),
        ..task("Parse dates", &[])
    })
    .unwrap_err();
    assert!(matches!(key, RecordInputError::Key(_)), "{key:?}");
    let tracker = task_body(&TaskInput {
        tracker: Some("a\tb"),
        ..task("Parse dates", &[])
    })
    .unwrap_err();
    assert!(
        matches!(
            tracker,
            RecordInputError::Text {
                field: "tracker",
                ..
            }
        ),
        "{tracker:?}"
    );
}

#[test]
fn a_task_traces_to_at_most_fifty_requirements() {
    let requirements: Vec<String> = (0..=MAX_REQUIREMENTS).map(|n| format!("R{n}")).collect();
    let error = task_body(&task("Parse dates", &requirements)).unwrap_err();
    assert!(
        matches!(error, RecordInputError::TooManyRequirements { count: 51 }),
        "{error:?}"
    );
    assert!(task_body(&task("Parse dates", &requirements[..MAX_REQUIREMENTS])).is_ok());
}

#[test]
fn a_requirement_id_is_one_word_and_names_its_position() {
    let long = "R".repeat(MAX_REQUIREMENT_CHARS + 1);
    for bad in ["", "REQ 1", "REQ\u{7}", long.as_str()] {
        let requirements = vec!["REQ-1".to_string(), bad.to_string()];
        let error = task_body(&task("Parse dates", &requirements)).unwrap_err();
        assert!(
            matches!(&error, RecordInputError::Requirement { index: 1, id } if id == bad),
            "{error:?}"
        );
        assert!(
            error.to_string().starts_with("`requirements` entry 2"),
            "{error}"
        );
    }
}

#[test]
fn a_bug_names_a_red_step_that_passed_with_its_content_held_still() {
    let entries = vec![
        entry(1, step_body(TddStep::Red, GateStatus::Pass, &[])),
        entry(2, step_body(TddStep::Green, GateStatus::Pass, &[])),
    ];
    let body = bug_body(&bug(1), &entries).unwrap();
    assert_eq!(
        body,
        Body::Bug {
            bug: "#7".to_string(),
            link: Some("https://example.com/issues/7".to_string()),
            red: 1,
        }
    );
}

#[test]
fn a_bug_whose_red_does_not_qualify_lists_the_latest_that_do() {
    let mut entries = vec![
        entry(1, step_body(TddStep::Red, GateStatus::Failure, &[])),
        entry(
            2,
            step_body(TddStep::Red, GateStatus::Pass, &["src/lib.rs"]),
        ),
        entry(3, step_body(TddStep::Green, GateStatus::Pass, &[])),
    ];
    for red in [1, 2, 3, 99] {
        let error = bug_body(&bug(red), &entries).unwrap_err();
        assert!(
            matches!(&error, RecordInputError::NotARed { red: r, candidates } if *r == red && candidates.is_empty()),
            "{error:?}"
        );
        assert!(
            error.to_string().ends_with(
                "run red with malefica_tdd_cycle, then record the bug with that entry's seq"
            ),
            "{error}"
        );
    }
    for seq in 4..=10 {
        entries.push(entry(seq, step_body(TddStep::Red, GateStatus::Pass, &[])));
    }
    let error = bug_body(&bug(2), &entries).unwrap_err();
    assert!(
        matches!(&error, RecordInputError::NotARed { candidates, .. } if candidates == &[10, 9, 8, 7, 6]),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .ends_with("the latest that qualify are 10, 9, 8, 7, 6"),
        "{error}"
    );
}

#[test]
fn a_bad_bug_id_or_link_is_refused() {
    let entries = vec![entry(1, step_body(TddStep::Red, GateStatus::Pass, &[]))];
    let id = bug_body(&BugInput { bug: "", ..bug(1) }, &entries).unwrap_err();
    assert!(
        matches!(id, RecordInputError::Text { field: "bug", .. }),
        "{id:?}"
    );
    let long = "l".repeat(MAX_LINK_CHARS + 1);
    let link = bug_body(
        &BugInput {
            link: Some(&long),
            ..bug(1)
        },
        &entries,
    )
    .unwrap_err();
    assert!(
        matches!(
            link,
            RecordInputError::Text {
                field: "link",
                max: MAX_LINK_CHARS,
                ..
            }
        ),
        "{link:?}"
    );
    let no_link = bug_body(
        &BugInput {
            link: None,
            ..bug(1)
        },
        &entries,
    )
    .unwrap();
    assert!(
        matches!(no_link, Body::Bug { link: None, .. }),
        "{no_link:?}"
    );
}

#[test]
fn tasks_and_bugs_are_appended_to_the_record_with_their_context() {
    let project = Project::with_gates(&gates(&[], "true"));
    let record = project.record();
    let requirements = vec!["REQ-1".to_string()];
    let link = record_task(&record, &context(), &task("Parse dates", &requirements)).unwrap();
    let red = record
        .append(&context(), &step_body(TddStep::Red, GateStatus::Pass, &[]))
        .unwrap();
    let bug_link = record_bug(&record, &context(), &bug(red.seq)).unwrap();
    let entries = record.read().unwrap();
    let task_entry = entries.iter().find(|entry| entry.seq == link.seq).unwrap();
    assert_eq!(task_entry.hash, link.hash);
    assert_eq!(task_entry.context, context());
    assert!(matches!(&task_entry.body, Body::Task { key, .. } if key == "Parse dates"));
    let last = entries.last().unwrap();
    assert_eq!(last.seq, bug_link.seq);
    assert!(matches!(&last.body, Body::Bug { red: r, .. } if *r == red.seq));
}

#[test]
fn a_refused_task_or_bug_writes_nothing() {
    let project = Project::with_gates(&gates(&[], "true"));
    let record = project.record();
    record_task(&record, &context(), &task("Parse dates", &[])).unwrap();
    let before = record.read().unwrap().len();
    assert!(record_task(&record, &context(), &task("", &[])).is_err());
    assert!(record_bug(&record, &context(), &bug(0)).is_err());
    assert_eq!(record.read().unwrap().len(), before);
}

fn context_of(project: &Project) -> Result<Context, ContextError> {
    entry_context(
        project.root(),
        &project.store(),
        hermetic_git,
        Some("s".repeat(32)),
        Some("client".to_string()),
    )
}

#[test]
fn an_entry_records_the_base_settings_and_the_trusted_commands_in_force() {
    let project = Project::with_gates(&gates(&[("test", "cargo test")], "cargo test {name}"));
    project.choose_main();
    let untrusted = context_of(&project).unwrap();
    assert!(untrusted.config.is_some());
    assert_eq!(untrusted.commands, None);
    assert_eq!(untrusted.base, Some(project.base_commit()));
    assert_eq!(untrusted.session, Some("s".repeat(32)));
    assert_eq!(untrusted.client.as_deref(), Some("client"));
    let settings = project.settings();
    crate::trust::grant(
        &project.store(),
        &project.record(),
        &settings,
        TrustSource::Trust,
        jiff::Timestamp::from_second(1_800_000_000).unwrap(),
    )
    .unwrap();
    let trusted = context_of(&project).unwrap();
    assert_eq!(
        trusted.commands,
        Some(CommandSet::of(&settings.gates).digest().unwrap())
    );
    assert_eq!(trusted.config, untrusted.config);
}

#[test]
fn a_base_without_settings_records_neither_settings_nor_commands() {
    let project = Project::new(&[("src/lib.rs", "fn a() {}\n")]);
    project.choose_main();
    let context = context_of(&project).unwrap();
    assert_eq!(context.config, None);
    assert_eq!(context.commands, None);
    assert_eq!(context.base, Some(project.base_commit()));
    project
        .store()
        .update(|state| state.base = Some(BaseChoice::NoBase))
        .unwrap();
    assert_eq!(context_of(&project).unwrap().base, None);
}

#[test]
fn an_unusable_base_or_unreadable_settings_say_what_to_do() {
    let project = Project::with_gates(&gates(&[], "true"));
    let not_chosen = context_of(&project).unwrap_err();
    assert!(
        matches!(not_chosen, ContextError::Base(BaseError::NotChosen)),
        "{not_chosen:?}"
    );
    let invalid = Project::new(&[(".malefica/config/gates.toml", "version = 99\n")]);
    invalid.choose_main();
    let error = context_of(&invalid).unwrap_err();
    assert!(matches!(error, ContextError::Settings(_)), "{error:?}");
    assert!(error.to_string().contains("gates.toml"), "{error}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// A requirement ID is accepted exactly when it is 1 to 64 characters with no
    /// whitespace or control characters, and an accepted list is kept as given.
    #[test]
    fn a_requirement_id_is_accepted_exactly_when_it_is_one_short_word(
        ids in proptest::collection::vec("[a-zA-Z0-9 \t\n\u{0}\u{7f}\u{a0}é-]{0,70}", 0..5)
    ) {
        let valid = ids.iter().all(|id| plain_id(id));
        match task_body(&task("Parse dates", &ids)) {
            Ok(Body::Task { requirements, .. }) => {
                prop_assert!(valid);
                prop_assert_eq!(requirements, ids);
            }
            Ok(other) => prop_assert!(false, "{other:?}"),
            Err(RecordInputError::Requirement { index, id }) => {
                prop_assert!(!valid);
                prop_assert_eq!(&ids[index], &id);
                prop_assert!(ids[..index].iter().all(|earlier| plain_id(earlier)));
            }
            Err(error) => prop_assert!(false, "{error:?}"),
        }
    }

    /// A bug is accepted exactly when its `red` is a red step that passed with nothing
    /// changed.
    #[test]
    fn a_bug_is_accepted_exactly_when_its_red_qualifies(
        steps in proptest::collection::vec((0..3u8, any::<bool>(), any::<bool>()), 1..12),
        red in 0..14u64,
    ) {
        let entries: Vec<RecordEntry> = steps
            .iter()
            .enumerate()
            .map(|(seq, (kind, passed, changed))| {
                let step = [TddStep::Red, TddStep::Green, TddStep::Refactor][usize::from(*kind)];
                let status = if *passed { GateStatus::Pass } else { GateStatus::Failure };
                let changed: &[&str] = if *changed { &["src/lib.rs"] } else { &[] };
                entry(seq as u64, step_body(step, status, changed))
            })
            .collect();
        let qualifies = |seq: u64| {
            steps.get(usize::try_from(seq).unwrap()).is_some_and(|(kind, passed, changed)| {
                *kind == 0 && *passed && !*changed
            })
        };
        match bug_body(&bug(red), &entries) {
            Ok(_) => prop_assert!(qualifies(red)),
            Err(RecordInputError::NotARed { candidates, .. }) => {
                prop_assert!(!qualifies(red));
                prop_assert!(candidates.len() <= 5);
                prop_assert!(candidates.iter().all(|seq| qualifies(*seq)));
                prop_assert!(candidates.windows(2).all(|pair| pair[0] > pair[1]));
            }
            Err(error) => prop_assert!(false, "{error:?}"),
        }
    }
}
