//! Tests for the TDD step, with real commands, git, and records.
//!
//! The test template runs a shell script named like a Rust test file. The shell reads
//! `#[ignore]` as a comment, while the skip-marker count reads it as a Rust marker, so
//! the tamper checks can be exercised without a Rust toolchain.

use std::thread;

use super::*;
use crate::gate_run::Worktree;
use crate::record_entry::TrustSource;
use crate::record_query::cycle_state;
use crate::test_git::{hermetic_git, write};
use crate::test_project::{Project, gates};

const TEST: &str = "tests/a.rs";
/// Fails until `src/a.txt` says `fixed`.
const SCRIPT: &str = "grep -q fixed src/a.txt\n";

fn now() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_800_000_000).unwrap()
}

fn lookup(name: &str) -> Option<OsString> {
    (name == "PATH").then(|| OsString::from("/usr/bin:/bin"))
}

/// A trusted project whose template is `template`, with the failing test in place.
fn project_with(template: &str) -> Project {
    let project = Project::with_gates(&gates(&[("test", "true")], template));
    project.choose_main();
    trust::grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    write(project.root(), TEST, SCRIPT);
    write(project.root(), "src/a.txt", "broken\n");
    project
}

fn project() -> Project {
    project_with("sh {file}")
}

fn red(files: &[String]) -> Request<'_> {
    Request {
        step: TddStep::Red,
        key: "invoice",
        files: Some(files),
        test_file: TEST,
        test_name: None,
    }
}

fn after(step: TddStep) -> Request<'static> {
    Request {
        step,
        key: "invoice",
        files: None,
        test_file: TEST,
        test_name: None,
    }
}

fn run(project: &Project, request: &Request<'_>) -> Result<Stepped, StepError> {
    let store = project.store();
    let record = project.record();
    let worktree = Worktree {
        root: project.root(),
        fs: &project.fs,
        store: &store,
        record: &record,
        git: hermetic_git,
        session: Some("s".repeat(32)),
        client: Some("test-host".to_string()),
        cancel: &crate::cancel::Cancel::new(),
        progress: &crate::progress::Progress::none(),
    };
    tdd_step(&worktree, &project.settings(), request, lookup)
}

fn files() -> Vec<String> {
    vec!["src/a.txt".to_string()]
}

fn state(project: &Project) -> Option<CycleState> {
    cycle_state(&project.record().read().unwrap(), "invoice")
}

#[test]
fn a_step_reports_when_its_test_command_starts() {
    let project = project();
    let store = project.store();
    let record = project.record();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = std::sync::Arc::clone(&seen);
    let progress =
        crate::progress::Progress::new(move |stage| sink.lock().unwrap().push(stage.to_string()));
    let worktree = Worktree {
        root: project.root(),
        fs: &project.fs,
        store: &store,
        record: &record,
        git: hermetic_git,
        session: None,
        client: None,
        cancel: &crate::cancel::Cancel::new(),
        progress: &progress,
    };
    let files = files();
    tdd_step(&worktree, &project.settings(), &red(&files), lookup).unwrap();
    assert_eq!(*seen.lock().unwrap(), ["running the test command"]);
}

#[test]
fn a_full_cycle_runs_red_then_green_then_refactor() {
    let project = project();
    let files = files();
    let stepped = run(&project, &red(&files)).unwrap();
    assert!(stepped.passed(), "{:?}", stepped.summary());
    assert_eq!(stepped.receipt.exit_code, Some(1));
    assert_eq!(stepped.receipt.expectation, GateExpectation::Nonzero);
    assert!(stepped.summary()[1].starts_with("next: write the code"));
    let opened = state(&project).unwrap();
    assert_eq!(
        (opened.step, opened.red),
        (TddStep::Red, Some(stepped.link.seq))
    );

    let entry = project.record().read().unwrap().pop().unwrap();
    let Body::TddStep {
        selector,
        markers,
        files: recorded,
        ..
    } = &entry.body
    else {
        panic!("expected a tdd_step");
    };
    let selector = selector.as_ref().unwrap();
    assert_eq!(selector.file, TEST);
    assert_eq!(selector.name, None);
    assert_eq!(selector.bytes, SCRIPT.len() as u64);
    assert!(
        markers.iter().any(|m| m.path == TEST && m.count == 0),
        "{markers:?}"
    );
    assert_eq!(recorded, &files);
    assert_eq!(entry.context.session.as_deref(), Some(&*"s".repeat(32)));

    write(project.root(), "src/a.txt", "fixed\n");
    let green = run(&project, &after(TddStep::Green)).unwrap();
    assert!(green.passed(), "{:?}", green.summary());
    let evidence = green.test_file.clone().unwrap();
    assert!(evidence.exists && !evidence.changed && !evidence.shrank);
    let refactor = run(&project, &after(TddStep::Refactor)).unwrap();
    assert!(refactor.passed());
    assert!(refactor.summary()[1].starts_with("the cycle is closed"));
    let closed = state(&project).unwrap();
    assert!(!closed.is_open());
    assert_eq!(closed.files, files);
}

#[test]
fn red_fails_when_the_test_already_passes_or_cannot_run() {
    let project = project();
    let files = files();
    write(project.root(), "src/a.txt", "fixed\n");
    let stepped = run(&project, &red(&files)).unwrap();
    assert!(!stepped.passed());
    assert!(
        stepped.summary()[0].contains("red needs the test to run and fail"),
        "{:?}",
        stepped.summary()
    );
    assert_eq!(state(&project), None);

    let project = project_with("malefica-no-such-runner {file}");
    let stepped = run(&project, &red(&files)).unwrap();
    assert_eq!(stepped.receipt.exit_code, Some(127));
    assert!(!stepped.passed());
    assert!(stepped.diagnostic.unwrap().text.contains("not found"));
}

#[test]
fn steps_out_of_order_are_refused_and_record_nothing() {
    let project = project();
    let before = project.record().read().unwrap().len();
    let error = run(&project, &after(TddStep::Green)).unwrap_err();
    assert!(matches!(error, StepError::Transition(_)), "{error:?}");
    assert!(error.to_string().contains("request red next"), "{error}");
    assert_eq!(project.record().read().unwrap().len(), before);
}

#[test]
fn red_needs_declared_files_that_do_not_cover_everything() {
    let project = project();
    let none: Vec<String> = Vec::new();
    let error = run(&project, &red(&none)).unwrap_err();
    assert!(
        matches!(error, StepError::Files(CycleError::Count { count: 0 })),
        "{error:?}"
    );
    let all = vec!["**".to_string()];
    let error = run(&project, &red(&all)).unwrap_err();
    assert!(
        matches!(error, StepError::Files(CycleError::TooBroad { .. })),
        "{error:?}"
    );
    let error = run(
        &project,
        &Request {
            files: None,
            ..red(&none)
        },
    )
    .unwrap_err();
    assert!(matches!(error, StepError::Files(_)), "{error:?}");
    let error = run(
        &project,
        &Request {
            key: "",
            ..red(&files())
        },
    )
    .unwrap_err();
    assert!(matches!(error, StepError::Key(_)), "{error:?}");
}

#[test]
fn red_records_its_test_and_markers_and_green_and_refactor_neither() {
    let project = project();
    // Written out of path order, so the record's order comes from sorting.
    write(project.root(), "tests/z.rs", "#[ignore]\n");
    write(project.root(), "tests/0.rs", "fn zero() {}\n");
    let files = files();
    run(&project, &red(&files)).unwrap();
    write(project.root(), "src/a.txt", "fixed\n");
    run(&project, &after(TddStep::Green)).unwrap();
    run(&project, &after(TddStep::Refactor)).unwrap();
    let steps: Vec<_> = project
        .record()
        .read()
        .unwrap()
        .into_iter()
        .filter_map(|entry| match entry.body {
            Body::TddStep {
                step,
                selector,
                markers,
                ..
            } => Some((step, selector, markers)),
            _ => None,
        })
        .collect();
    assert_eq!(
        steps.iter().map(|(step, ..)| *step).collect::<Vec<_>>(),
        [TddStep::Red, TddStep::Green, TddStep::Refactor]
    );
    let (_, selector, markers) = &steps[0];
    assert_eq!(selector.as_ref().unwrap().file, TEST);
    let paths: Vec<&str> = markers.iter().map(|marker| marker.path.as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort_unstable();
    assert_eq!(paths, sorted);
    assert!(
        markers
            .iter()
            .any(|marker| marker.path == TEST && marker.count == 0),
        "{markers:?}"
    );
    assert!(
        markers
            .iter()
            .any(|marker| marker.path == "tests/z.rs" && marker.count == 1),
        "{markers:?}"
    );
    assert!(
        markers.iter().any(|marker| marker.path == "tests/0.rs"),
        "{markers:?}"
    );
    for (step, selector, markers) in &steps[1..] {
        assert_eq!(selector, &None, "{step:?}");
        assert!(markers.is_empty(), "{step:?}");
    }
}

#[test]
fn green_keeps_reds_files_and_reds_test() {
    let project = project_with("sh {file} {name}");
    let files = files();
    run(
        &project,
        &Request {
            test_name: Some("adds"),
            ..red(&files)
        },
    )
    .unwrap();
    let error = run(
        &project,
        &Request {
            files: Some(&files),
            test_name: Some("adds"),
            ..after(TddStep::Green)
        },
    )
    .unwrap_err();
    assert!(
        matches!(error, StepError::FilesAfterRed { step: "green" }),
        "{error:?}"
    );
    for name in [None, Some("other")] {
        let error = run(
            &project,
            &Request {
                test_name: name,
                ..after(TddStep::Green)
            },
        )
        .unwrap_err();
        assert!(
            matches!(&error, StepError::NotRedsTest { named: true, .. }),
            "{name:?}: {error:?}"
        );
        assert!(
            error
                .to_string()
                .contains("with the test name red was given")
        );
    }
    write(project.root(), "tests/b.rs", SCRIPT);
    let error = run(
        &project,
        &Request {
            test_file: "tests/b.rs",
            test_name: Some("adds"),
            ..after(TddStep::Green)
        },
    )
    .unwrap_err();
    assert!(matches!(error, StepError::NotRedsTest { .. }), "{error:?}");
    write(project.root(), "src/a.txt", "fixed\n");
    let green = run(
        &project,
        &Request {
            test_name: Some("adds"),
            ..after(TddStep::Green)
        },
    )
    .unwrap();
    assert!(green.passed());
}

fn open_red(project: &Project) {
    let files = files();
    assert!(run(project, &red(&files)).unwrap().passed());
}

fn last_refusal(project: &Project) -> (Check, Vec<String>, String) {
    match project.record().read().unwrap().pop().unwrap().body {
        Body::Refused {
            check,
            paths,
            reason,
        } => (check, paths, reason),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_test_file_deleted_since_red_is_a_recorded_tamper_refusal() {
    let project = project();
    open_red(&project);
    std::fs::remove_file(project.root().join(TEST)).unwrap();
    let error = run(&project, &after(TddStep::Green)).unwrap_err();
    assert!(matches!(error, StepError::TestFileGone { .. }), "{error:?}");
    assert!(
        error.to_string().contains("restore it, or run red again"),
        "{error}"
    );
    assert_eq!(
        last_refusal(&project),
        (
            Check::Tamper,
            vec![TEST.to_string()],
            TEST_FILE_GONE.to_string()
        )
    );
}

#[test]
fn a_skip_marker_added_since_red_is_a_recorded_tamper_refusal() {
    let project = project();
    open_red(&project);
    // Make the script pass while marking it ignored.
    write(project.root(), TEST, "#[ignore]\nexit 0\n");
    let error = run(&project, &after(TddStep::Green)).unwrap_err();
    let StepError::MarkersAdded { added, .. } = &error else {
        panic!("expected added markers, got {error:?}");
    };
    assert_eq!(added[0].path, TEST);
    assert!(error.to_string().contains("tests/a.rs: 0 to 1"), "{error}");
    let (check, paths, reason) = last_refusal(&project);
    assert_eq!(
        (check, paths, reason.as_str()),
        (Check::Tamper, vec![TEST.to_string()], MARKERS_ADDED)
    );
    assert_eq!(state(&project).unwrap().step, TddStep::Red);
}

#[test]
fn a_test_file_that_changed_or_shrank_is_reported_not_refused() {
    let project = project();
    open_red(&project);
    write(project.root(), TEST, "true\n");
    let green = run(&project, &after(TddStep::Green)).unwrap();
    let evidence = green.test_file.clone().unwrap();
    assert!(evidence.changed && evidence.shrank, "{evidence:?}");
    assert!(
        green
            .summary()
            .iter()
            .any(|line| line.contains("changed since red and shrank"))
    );
}

#[test]
fn the_test_template_runs_through_bin_sh_in_the_worktree_root() {
    let project = project();
    let root = std::fs::canonicalize(project.root()).unwrap();
    // `$0` is the shell's own name under `sh -c`, and `pwd -P` the directory it ran
    // in; the test process runs in another directory. Green passes only when both
    // hold, because the test itself passes there.
    let template = format!(
        "test \\\"$0\\\" = /bin/sh && test \\\"$(pwd -P)\\\" = '{}' && sh {{file}}",
        root.display()
    );
    project.upstream_commit(&[(
        ".malefica/config/gates.toml",
        &gates(&[("test", "true")], &template),
    )]);
    project.choose_main();
    trust::grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    assert_ne!(std::env::current_dir().unwrap(), root);
    let files = files();
    let red = run(&project, &red(&files)).unwrap();
    assert!(red.passed(), "{:?}", red.summary());
    write(project.root(), "src/a.txt", "fixed\n");
    let green = run(&project, &after(TddStep::Green)).unwrap();
    assert!(green.passed(), "{:?}", green.summary());
}

#[test]
fn untrusted_commands_are_refused_before_anything_runs() {
    let project = Project::with_gates(&gates(&[("test", "true")], "touch ran; sh {file}"));
    project.choose_main();
    write(project.root(), TEST, SCRIPT);
    let error = run(&project, &red(&files())).unwrap_err();
    assert!(matches!(error, StepError::Untrusted { .. }), "{error:?}");
    assert!(!project.root().join("ran").exists());
    assert_eq!(last_refusal(&project).0, Check::Trust);
}

#[test]
fn a_refused_selector_runs_nothing_and_leaves_the_record_unchanged() {
    let project = project_with("touch ran; sh {file}");
    let before = project.record().read_entries().unwrap().len();
    for test_file in [".env", "../a.rs", "tests/missing.rs"] {
        let error = run(
            &project,
            &Request {
                test_file,
                ..red(&files())
            },
        )
        .unwrap_err();
        assert!(
            matches!(error, StepError::Selector(_)),
            "{test_file}: {error:?}"
        );
    }
    assert!(!project.root().join("ran").exists());
    assert_eq!(project.record().read_entries().unwrap().len(), before);
    assert_eq!(state(&project), None);
}

#[test]
fn a_step_whose_content_changed_does_not_move_the_cycle() {
    let project = project_with("echo more >> src/a.txt; sh {file}");
    let stepped = run(&project, &red(&files())).unwrap();
    assert_eq!(stepped.receipt.status, GateStatus::Pass);
    assert_eq!(stepped.changed, ["src/a.txt"]);
    assert!(!stepped.passed());
    assert!(stepped.summary()[0].starts_with("red did not count: files changed"));
    assert_eq!(state(&project), None);
}

#[test]
fn red_names_other_open_cycles_that_cover_its_files() {
    let project = project();
    open_red(&project);
    let broad = vec!["src/**".to_string()];
    let other = run(
        &project,
        &Request {
            key: "tax",
            ..red(&broad)
        },
    )
    .unwrap();
    assert_eq!(other.overlapping, ["invoice"]);
    assert!(
        other
            .summary()
            .iter()
            .any(|line| line == "other open cycles already cover some of these files: invoice")
    );
    let narrow = vec!["src/a.txt".to_string()];
    let third = run(
        &project,
        &Request {
            key: "refund",
            ..red(&narrow)
        },
    )
    .unwrap();
    assert_eq!(third.overlapping, ["invoice", "tax"]);
}

#[test]
fn two_servers_run_cycles_for_different_keys_in_one_worktree() {
    let project = project();
    write(project.root(), "tests/b.rs", "grep -q fixed src/b.txt\n");
    write(project.root(), "src/b.txt", "broken\n");
    let root = project.root().to_path_buf();
    let state_path = project.state.path().to_path_buf();
    let settings = project.settings();
    let agents: Vec<_> = [
        ("invoice", TEST, "src/a.txt"),
        ("tax", "tests/b.rs", "src/b.txt"),
    ]
    .into_iter()
    .map(|(key, test, code)| {
        let root = root.clone();
        let state_path = state_path.clone();
        let settings = settings.clone();
        thread::spawn(move || {
            // Each agent is its own server: its own handles and session.
            let state = crate::state_dir::StateDir::at(state_path);
            let fs = crate::fs_boundary::RepositoryFs::open(&root).unwrap();
            let store = crate::repository_state::RepositoryStore::open(&root, &state, hermetic_git)
                .unwrap();
            let record = crate::record_store::Record::new(&root, &fs, &state, hermetic_git);
            let worktree = Worktree {
                root: &root,
                fs: &fs,
                store: &store,
                record: &record,
                git: hermetic_git,
                session: Some(format!("{key:0>32}")),
                client: None,
                cancel: &crate::cancel::Cancel::new(),
                progress: &crate::progress::Progress::none(),
            };
            let files = vec![code.to_string()];
            let red = Request {
                step: TddStep::Red,
                key,
                files: Some(&files),
                test_file: test,
                test_name: None,
            };
            let mut results = vec![tdd_step(&worktree, &settings, &red, lookup).unwrap()];
            write(&root, code, "fixed\n");
            for step in [TddStep::Green, TddStep::Refactor] {
                let request = Request {
                    step,
                    files: None,
                    ..red
                };
                // A run the other agent's edit invalidated is repeated, as the
                // result says to.
                loop {
                    let stepped = tdd_step(&worktree, &settings, &request, lookup).unwrap();
                    let counted = stepped.passed();
                    results.push(stepped);
                    if counted {
                        break;
                    }
                }
            }
            results
        })
    })
    .collect();
    for agent in agents {
        let results = agent.join().unwrap();
        assert!(
            results
                .iter()
                .all(|stepped| stepped.receipt.status == GateStatus::Pass)
        );
    }
    let entries = project.record().read().unwrap();
    for key in ["invoice", "tax"] {
        assert_eq!(
            cycle_state(&entries, key).unwrap().step,
            TddStep::Refactor,
            "{key}"
        );
    }
}

/// A step result as `run_step` would build it, for the summary's wording alone.
fn stepped(step: TddStep, status: GateStatus, exit_code: Option<i32>) -> Stepped {
    Stepped {
        link: crate::record_hash::Link {
            seq: 7,
            hash: crate::record_hash::Sha256Digest::parse(&"e".repeat(64)).unwrap(),
        },
        step,
        receipt: GateReceipt {
            name: "test".to_string(),
            status,
            expectation: GateExpectation::Zero,
            exit_code,
            duration_ms: 1,
            waited_ms: 0,
            command: crate::record_hash::Sha256Digest::parse(&"e".repeat(64)).unwrap(),
        },
        diagnostic: None,
        changed: Vec::new(),
        test_file: None,
        overlapping: Vec::new(),
        pending: Pending::None,
    }
}

#[test]
fn a_summary_says_how_the_test_ended_and_what_waits() {
    let timed_out = stepped(TddStep::Green, GateStatus::Timeout, None).summary();
    assert_eq!(
        timed_out[0],
        "green failed: entry 7, the test timed out and was stopped, and this step needs the test to pass; the cycle is unchanged"
    );
    let killed = stepped(TddStep::Refactor, GateStatus::Failure, None).summary();
    assert!(
        killed[0].contains("the test was ended by a signal"),
        "{killed:?}"
    );
    let mut pending = stepped(TddStep::Red, GateStatus::Failure, Some(1));
    pending.pending = Pending::Differs;
    assert_eq!(
        pending.summary().last().unwrap(),
        "HEAD has settings changes that are not applied until they are merged into the base and fetched"
    );
}
