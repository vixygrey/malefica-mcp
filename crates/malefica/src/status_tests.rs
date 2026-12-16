//! Tests for reading the status of a worktree.

use std::time::Duration;

use super::*;
use crate::cancel::Cancel;
use crate::gate_queue::wait_turn;
use crate::record_entry::{Body, Context, GateExpectation, GateReceipt, GateStatus, TrustSource};
use crate::tdd::TddStep;
use crate::test_git::{git, hermetic_git, write};
use crate::test_project::{MAIN, Project, gates};
use crate::trust::grant;

fn project() -> Project {
    Project::with_gates(&gates(&[("test", "cargo test")], "cargo test {name}"))
}

fn read(project: &Project) -> Status {
    status(
        project.root(),
        &project.fs,
        &project.store(),
        &project.record(),
        hermetic_git,
    )
    .unwrap()
}

fn context() -> Context {
    Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: None,
    }
}

fn red(key: &str) -> Body {
    Body::TddStep {
        step: TddStep::Red,
        key: key.to_string(),
        files: vec!["src/lib.rs".to_string()],
        receipt: GateReceipt {
            name: "test".to_string(),
            status: GateStatus::Pass,
            expectation: GateExpectation::Nonzero,
            exit_code: Some(1),
            duration_ms: 1,
            waited_ms: 0,
            command: Sha256Digest::parse(&"c".repeat(64)).unwrap(),
        },
        test_file: None,
        selector: None,
        markers: Vec::new(),
        head: None,
        tested_start: Vec::new(),
        tested_end: Vec::new(),
        changed: Vec::new(),
    }
}

fn now() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_800_000_000).unwrap()
}

fn commands(project: &Project) -> Sha256Digest {
    CommandSet::of(&project.settings().gates).digest().unwrap()
}

#[test]
fn before_a_base_is_chosen_nothing_can_run_and_status_says_how_to_choose() {
    let project = project();
    let status = read(&project);
    assert_eq!(status.base, BaseStatus::NotChosen);
    assert_eq!(
        status.settings,
        SettingsStatus::Unusable {
            reason: BaseError::NotChosen.to_string()
        }
    );
    assert!(status.open_cycles.is_empty());
    assert_eq!(status.queued, 0);
    assert_eq!(status.head_seq, None);
}

#[test]
fn a_chosen_base_shows_its_commands_and_whether_they_are_trusted() {
    let project = project();
    project.choose_main();
    let untrusted = read(&project);
    assert_eq!(
        untrusted.base,
        BaseStatus::Ref {
            name: "origin/main".to_string(),
            accepted: project.base_commit(),
            standing: Some(Standing::Current),
        }
    );
    assert_eq!(
        untrusted.settings,
        SettingsStatus::Configured {
            trusted: false,
            commands: commands(&project),
            pending: Pending::None,
        }
    );
    grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    let trusted = read(&project);
    assert!(
        matches!(
            trusted.settings,
            SettingsStatus::Configured { trusted: true, .. }
        ),
        "{trusted:?}"
    );
    let head = project.record().read().unwrap().last().unwrap().seq;
    assert_eq!(trusted.head_seq, Some(head));
}

#[test]
fn a_base_that_moved_forward_is_read_at_its_new_commit_without_accepting_it() {
    let project = project();
    project.choose_main();
    let accepted = project.base_commit();
    project.upstream_commit(&[(
        ".malefica/config/gates.toml",
        &gates(&[("lint", "cargo clippy")], "cargo test {name}"),
    )]);
    let moved = project.base_commit();
    let status = read(&project);
    assert_eq!(
        status.base,
        BaseStatus::Ref {
            name: "origin/main".to_string(),
            accepted: accepted.clone(),
            standing: Some(Standing::MovedForward(moved)),
        }
    );
    assert!(
        matches!(&status.settings, SettingsStatus::Configured { commands: c, .. } if c == &commands(&project)),
        "{status:?}"
    );
    assert_eq!(
        project.store().read().unwrap().base,
        Some(BaseChoice::Ref {
            name: MAIN.to_string(),
            accepted
        })
    );
}

#[test]
fn a_settings_change_on_head_is_pending() {
    let project = project();
    project.choose_main();
    write(
        project.root(),
        ".malefica/config/gates.toml",
        &gates(&[("lint", "cargo clippy")], "cargo test {name}"),
    );
    git(project.root(), &["add", "-A"]);
    git(project.root(), &["commit", "-q", "-m", "chore: settings"]);
    let status = read(&project);
    assert!(
        matches!(
            status.settings,
            SettingsStatus::Configured {
                pending: Pending::Differs,
                ..
            }
        ),
        "{status:?}"
    );
}

#[test]
fn a_rewritten_or_missing_base_cannot_be_read_and_says_to_choose_again() {
    let project = project();
    project.choose_main();
    let first = project.base_commit();
    project.upstream_commit(&[("b.txt", "b\n")]);
    let accepted = project.base_commit();
    project
        .store()
        .update(|state| {
            state.base = Some(BaseChoice::Ref {
                name: MAIN.to_string(),
                accepted: accepted.clone(),
            });
        })
        .unwrap();
    git(
        project.upstream.path(),
        &["reset", "-q", "--hard", first.as_str()],
    );
    project.upstream_commit(&[("c.txt", "c\n")]);
    git(project.root(), &["fetch", "-q", "--force"]);
    let rewritten = read(&project);
    let BaseStatus::Ref { standing, .. } = &rewritten.base else {
        panic!("{rewritten:?}");
    };
    assert_eq!(standing, &Some(Standing::Rewritten(project.base_commit())));
    let SettingsStatus::Unusable { reason } = &rewritten.settings else {
        panic!("{rewritten:?}");
    };
    assert!(
        reason.ends_with("run `malefica trust --base` in a terminal to choose it again"),
        "{reason}"
    );

    git(project.root(), &["update-ref", "-d", MAIN]);
    let gone = read(&project);
    assert!(
        matches!(&gone.base, BaseStatus::Ref { standing: None, .. }),
        "{gone:?}"
    );
    assert!(
        matches!(gone.settings, SettingsStatus::Unusable { .. }),
        "{gone:?}"
    );
}

#[test]
fn with_no_base_settings_come_from_head() {
    let project = project();
    project
        .store()
        .update(|state| state.base = Some(BaseChoice::NoBase))
        .unwrap();
    let status = read(&project);
    assert_eq!(status.base, BaseStatus::NoBase);
    assert!(
        matches!(&status.settings, SettingsStatus::Configured { commands: c, trusted: false, pending: Pending::None } if c == &commands(&project)),
        "{status:?}"
    );
}

#[test]
fn a_base_without_settings_is_not_configured() {
    let project = Project::new(&[("src/lib.rs", "fn a() {}\n")]);
    project.choose_main();
    assert_eq!(read(&project).settings, SettingsStatus::NotConfigured);
}

#[test]
fn settings_that_cannot_be_used_give_the_reason() {
    let project = Project::new(&[(".malefica/config/gates.toml", "version = 99\n")]);
    project.choose_main();
    let status = read(&project);
    let SettingsStatus::Unusable { reason } = &status.settings else {
        panic!("{status:?}");
    };
    assert!(reason.contains("gates.toml"), "{reason}");
}

#[test]
fn open_cycles_and_queued_runs_are_counted() {
    let project = project();
    project.choose_main();
    let record = project.record();
    record.append(&context(), &red("one")).unwrap();
    record.append(&context(), &red("two")).unwrap();
    let _turn = wait_turn(
        &project.fs,
        Duration::from_secs(5),
        &Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    let status = read(&project);
    let keys: Vec<&str> = status
        .open_cycles
        .iter()
        .map(|cycle| cycle.key.as_str())
        .collect();
    assert_eq!(keys, vec!["one", "two"]);
    assert_eq!(status.queued, 1);
    assert_eq!(
        status.head_seq,
        Some(record.read().unwrap().last().unwrap().seq)
    );
}

#[test]
fn a_status_that_cannot_read_git_is_an_error() {
    let project = project();
    project.choose_main();
    let broken = || {
        let mut command = Command::new("git");
        command.arg("--no-such-option");
        command
    };
    let error = status(
        project.root(),
        &project.fs,
        &project.store(),
        &project.record(),
        broken,
    )
    .unwrap_err();
    assert!(matches!(error, StatusError::Base(_)), "{error:?}");
}
