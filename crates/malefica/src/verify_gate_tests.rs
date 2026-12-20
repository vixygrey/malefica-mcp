//! Tests for the verify gate, with real commands, git, and records.

use std::time::Duration;

use super::*;
use crate::gate_queue::wait_turn;
use crate::record_entry::{Body, Check, TrustSource};
use crate::test_git::{git, git_output, hermetic_git, write};
use crate::test_project::{Project, gates};

fn now() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_800_000_000).unwrap()
}

/// A trusted project with `verify` as its commands and `origin/main` as its base.
fn trusted(verify: &[(&str, &str)]) -> Project {
    let project = Project::with_gates(&gates(verify, "true {name}"));
    project.choose_main();
    trust::grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    project
}

/// The environment the gate's commands get in these tests: PATH, and a private HOME.
fn lookup(name: &str) -> Option<OsString> {
    match name {
        "PATH" => Some(OsString::from(
            "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin",
        )),
        "HOME" => Some(OsString::from("/nonexistent-home")),
        _ => None,
    }
}

fn run(project: &Project) -> Result<Verified, VerifyError> {
    run_with(project, &project.settings())
}

fn run_with(project: &Project, settings: &Settings) -> Result<Verified, VerifyError> {
    let store = project.store();
    let record = project.record();
    let worktree = Worktree {
        root: project.root(),
        fs: &project.fs,
        store: &store,
        record: &record,
        git: hermetic_git,
        session: Some("a".repeat(32)),
        client: Some("test-host".to_string()),
        cancel: &crate::cancel::Cancel::new(),
        progress: &crate::progress::Progress::none(),
    };
    verify(&worktree, settings, lookup)
}

#[test]
fn each_command_reports_its_start_in_order() {
    let project = trusted(&[("lint", "true"), ("test", "true")]);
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
    assert!(
        verify(&worktree, &project.settings(), lookup)
            .unwrap()
            .passed()
    );
    assert_eq!(
        *seen.lock().unwrap(),
        [
            "running `lint`, verify command 1 of 2, with 1 left after it",
            "running `test`, verify command 2 of 2, with 0 left after it",
        ]
    );
}

#[test]
fn untrusted_commands_never_run_and_the_refusal_is_recorded() {
    let project = Project::with_gates(&gates(&[("test", "touch ran")], "true {name}"));
    project.choose_main();
    let error = run(&project).unwrap_err();
    let VerifyError::Untrusted { message, link } = &error else {
        panic!("expected a refusal, got {error:?}");
    };
    assert!(message.contains("  verify test: touch ran\n"), "{message}");
    assert!(
        !project.root().join("ran").exists(),
        "an untrusted command ran"
    );
    let entries = project.record().read().unwrap();
    let last = entries.last().unwrap();
    assert_eq!(last.seq, link.seq);
    assert!(matches!(
        &last.body,
        Body::Refused {
            check: Check::Trust,
            ..
        }
    ));
    assert_eq!(last.context.commands, None);
    assert_eq!(last.context.client.as_deref(), Some("test-host"));
}

#[test]
fn a_passing_run_records_every_receipt_under_the_trusted_digest() {
    let project = trusted(&[("test", "true"), ("lint", "echo fine >&2")]);
    let verified = run(&project).unwrap();
    assert!(verified.passed());
    assert!(verified.failures.is_empty());
    let names: Vec<&str> = verified.receipts.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["test", "lint"]);
    assert!(verified.receipts.iter().all(|r| r.exit_code == Some(0)));

    let entry = project.record().read().unwrap().pop().unwrap();
    assert_eq!(entry.seq, verified.link.seq);
    let digest = CommandSet::of(&project.settings().gates).digest().unwrap();
    assert_eq!(entry.context.commands.as_ref(), Some(&digest));
    assert_eq!(entry.context.base.as_ref(), Some(&project.base_commit()));
    assert_eq!(entry.context.session.as_deref(), Some(&*"a".repeat(32)));
    let Body::VerifyGate {
        receipts,
        head,
        tested_start,
        tested_end,
        changed,
    } = entry.body
    else {
        panic!("expected a verify_gate entry");
    };
    assert_eq!(receipts, verified.receipts);
    assert_eq!(
        head.unwrap().as_str(),
        git_output(project.root(), &["rev-parse", "HEAD"])
    );
    assert!(tested_start.is_empty() && tested_end.is_empty() && changed.is_empty());

    let summary = verified.summary();
    assert_eq!(
        summary[0],
        format!(
            "verify gate passed: entry {}, 2 command(s)",
            verified.link.seq
        )
    );
    assert!(
        summary[1].starts_with("  test: pass (exited 0, "),
        "{summary:?}"
    );
}

#[test]
fn every_command_runs_even_after_one_fails() {
    let project = trusted(&[
        ("test", "echo 'error: 2 tests failed' >&2; exit 3"),
        ("lint", "touch linted"),
    ]);
    let verified = run(&project).unwrap();
    assert!(!verified.passed());
    assert!(
        project.root().join("linted").exists(),
        "the second command did not run"
    );
    assert_eq!(verified.receipts[0].status, GateStatus::Failure);
    assert_eq!(verified.receipts[0].exit_code, Some(3));
    assert_eq!(verified.failures.len(), 1);
    assert_eq!(verified.failures[0].name, "test");
    assert!(
        verified.failures[0]
            .diagnostic
            .text
            .contains("error: 2 tests failed")
    );
    let summary = verified.summary().join("\n");
    assert!(summary.starts_with("verify gate failed: "), "{summary}");
    assert!(summary.contains("  test: failure (exited 3, "), "{summary}");
    assert!(
        summary.contains("test wrote:\nerror: 2 tests failed"),
        "{summary}"
    );
}

#[test]
fn the_receipt_names_a_timeout_and_a_signal() {
    let project = Project::with_gates(
        &(gates(
            &[("slow", "sleep 5"), ("crash", "kill -KILL $$")],
            "true {name}",
        )
        .replace("run = \"sleep 5\"", "run = \"sleep 5\"\ntimeout = \"1s\"")),
    );
    project.choose_main();
    trust::grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    let verified = run(&project).unwrap();
    assert_eq!(verified.receipts[0].status, GateStatus::Timeout);
    assert_eq!(verified.receipts[1].status, GateStatus::Failure);
    assert_eq!(verified.receipts[1].exit_code, None);
    let summary = verified.summary().join("\n");
    assert!(
        summary.contains("  slow: timeout (timed out and was stopped, "),
        "{summary}"
    );
    assert!(
        summary.contains("  crash: failure (was ended by a signal, "),
        "{summary}"
    );
}

#[test]
fn a_file_changed_during_the_run_keeps_it_from_passing() {
    let project = trusted(&[("test", "echo more >> src/lib.rs")]);
    let verified = run(&project).unwrap();
    assert_eq!(verified.receipts[0].status, GateStatus::Pass);
    assert_eq!(verified.changed, ["src/lib.rs"]);
    assert!(!verified.passed());
    assert!(verified.summary().join("\n").contains(
        "files changed while the commands ran, so this run does not count as passing: src/lib.rs"
    ));
}

#[test]
fn a_commit_during_the_run_is_a_change() {
    let project = trusted(&[(
        "test",
        "git -c user.email=t@e.st -c user.name=T commit -q -a -m wip",
    )]);
    write(project.root(), "src/lib.rs", "fn b() {}\n");
    let verified = run(&project).unwrap();
    assert_eq!(verified.changed, ["src/lib.rs"]);
    assert!(!verified.passed());
}

#[test]
fn a_checkout_during_the_run_is_a_change_even_with_a_clean_tree() {
    let project = trusted(&[("test", "git checkout -q other")]);
    let root = project.root();
    git(root, &["checkout", "-q", "-b", "other"]);
    write(root, "src/lib.rs", "fn other() {}\n");
    git(root, &["commit", "-q", "-a", "-m", "other"]);
    git(root, &["checkout", "-q", "main"]);
    let verified = run(&project).unwrap();
    assert_eq!(verified.changed, ["src/lib.rs"]);
}

#[test]
fn only_the_first_receipt_carries_the_queue_wait() {
    let project = trusted(&[("a", "true"), ("b", "true")]);
    let held = wait_turn(
        &project.fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    let queue = project.root().join(crate::gate_queue::QUEUE_DIR);
    let releaser = std::thread::spawn(move || {
        // Release only once the gate holds its own ticket, so it waits the full
        // hold however long the setup before the queue took.
        let tickets = || {
            std::fs::read_dir(&queue)
                .unwrap()
                .filter(|entry| {
                    entry
                        .as_ref()
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .ends_with(".ticket")
                })
                .count()
        };
        while tickets() < 2 {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    let verified = run(&project).unwrap();
    releaser.join().unwrap();
    assert!(
        verified.receipts[0].waited_ms >= 300,
        "{}",
        verified.receipts[0].waited_ms
    );
    assert_eq!(verified.receipts[1].waited_ms, 0);
}

#[test]
fn a_run_that_waits_past_the_queue_limit_gives_up_and_records_nothing() {
    let project = Project::with_gates(
        &(gates(&[("t", "true")], "true {name}") + "[queue]\nmax_wait = \"1s\"\n"),
    );
    project.choose_main();
    trust::grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    let entries = project.record().read().unwrap().len();
    let _held = wait_turn(
        &project.fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    let error = run(&project).unwrap_err();
    assert!(
        matches!(error, VerifyError::Queue(QueueError::Busy { .. })),
        "{error:?}"
    );
    assert_eq!(project.record().read().unwrap().len(), entries);
}

#[test]
fn commands_run_through_bin_sh_in_the_worktree_root() {
    let project = Project::with_gates(&gates(&[("t", "true")], "true {name}"));
    let root = std::fs::canonicalize(project.root()).unwrap();
    // `$0` is the shell's own name under `sh -c`, and `pwd -P` the directory it ran
    // in; the test process runs in another directory.
    let check = format!(
        "test \\\"$0\\\" = /bin/sh && test \\\"$(pwd -P)\\\" = '{}'",
        root.display()
    );
    project.upstream_commit(&[(
        ".malefica/config/gates.toml",
        &gates(&[("where", &check)], "true {name}"),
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
    let verified = run(&project).unwrap();
    assert!(verified.passed(), "{:?}", verified.failures);
}

#[test]
fn commands_get_only_the_environment_trust_covers() {
    let project = trusted(&[("env", "env >&2; exit 1")]);
    let verified = run(&project).unwrap();
    let text = &verified.failures[0].diagnostic.text;
    assert!(text.contains("PATH=[REDACTED_ENV]"), "{text}");
    assert!(text.contains("HOME=[REDACTED_ENV]"), "{text}");
    assert!(!text.contains("USER="), "{text}");
}

#[test]
fn pending_settings_are_named_in_the_summary() {
    let project = trusted(&[("t", "true")]);
    write(
        project.root(),
        ".malefica/config/gates.toml",
        &gates(&[("t", "false")], "x {name}"),
    );
    git(
        project.root(),
        &["commit", "-q", "-a", "-m", "chore: loosen"],
    );
    let verified = run(&project).unwrap();
    assert_eq!(verified.pending, Pending::Differs);
    assert!(verified.passed(), "the base's commands ran, not HEAD's");
    assert_eq!(
        verified.summary().last().unwrap(),
        "HEAD has settings changes that are not applied until they are merged into the base and fetched"
    );
}

#[test]
fn proof_of_trust_for_other_commands_is_refused() {
    let project = trusted(&[("t", "true")]);
    let first = project.settings();
    let proof = trust::check(&project.store(), &first).unwrap();
    project.upstream_commit(&[(
        ".malefica/config/gates.toml",
        &gates(&[("t", "touch ran")], "true {name}"),
    )]);
    let store = project.store();
    let record = project.record();
    let worktree = Worktree {
        root: project.root(),
        fs: &project.fs,
        store: &store,
        record: &record,
        git: hermetic_git,
        session: None,
        client: None,
        cancel: &crate::cancel::Cancel::new(),
        progress: &crate::progress::Progress::none(),
    };
    let error = run_trusted(&worktree, &project.settings(), &proof, lookup).unwrap_err();
    assert!(matches!(error, VerifyError::Mismatch), "{error:?}");
    assert!(!project.root().join("ran").exists());
}

#[test]
fn long_error_output_says_it_was_cut() {
    let project = trusted(&[(
        "t",
        "head -c 100000 /dev/zero | tr '\\\\0' a >&2; echo; echo 'error: failed' >&2; exit 1",
    )]);
    let verified = run(&project).unwrap();
    assert!(verified.failures[0].truncated);
}

#[test]
fn a_cancelled_run_records_nothing() {
    let project = trusted(&[("slow", "sleep 30")]);
    let before = project.record().read().unwrap().len();
    let store = project.store();
    let record = project.record();
    let cancel = crate::cancel::Cancel::new();
    let signal = cancel.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        signal.cancel();
    });
    let worktree = Worktree {
        root: project.root(),
        fs: &project.fs,
        store: &store,
        record: &record,
        git: hermetic_git,
        session: None,
        client: None,
        cancel: &cancel,
        progress: &crate::progress::Progress::none(),
    };
    let error = verify(&worktree, &project.settings(), lookup).unwrap_err();
    canceller.join().unwrap();
    assert!(
        matches!(
            &error,
            VerifyError::Run {
                source: RunError::Cancelled,
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(project.record().read().unwrap().len(), before);
}
