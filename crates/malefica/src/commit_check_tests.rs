//! Tests for the commit check, with real git, verify runs, and records.

use std::ffi::OsString;

use super::*;
use crate::record_entry::TrustSource;
use crate::test_git::{git, hermetic_git, write};
use crate::test_project::{Project, gates};

const SETTINGS: &str = ".malefica/config/gates.toml";

fn project() -> Project {
    let project = Project::new(&[
        (SETTINGS, &gates(&[("test", "true")], "sh {file}")),
        ("src/a.rs", "fn a() {}\n"),
        ("src/b.rs", "fn b() {}\n"),
        ("README.md", "# demo\n"),
    ]);
    project.choose_main();
    trust(&project);
    project
}

fn trust(project: &Project) {
    crate::trust::grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        jiff::Timestamp::UNIX_EPOCH,
    )
    .unwrap();
}

/// Runs the verify gate, which passes, on the worktree as it is now.
fn verify(project: &Project) -> u64 {
    let store = project.store();
    let record = project.record();
    let worktree = crate::gate_run::Worktree {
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
    let lookup = |name: &str| (name == "PATH").then(|| OsString::from("/usr/bin:/bin"));
    let verified = crate::verify_gate::verify(&worktree, &project.settings(), lookup).unwrap();
    assert!(verified.passed());
    verified.link.seq
}

fn judge(project: &Project) -> Verdict {
    let store = project.store();
    let record = project.record();
    check(&Worktree {
        root: project.root(),
        store: &store,
        record: &record,
        git: hermetic_git,
    })
    .unwrap()
}

fn stage(project: &Project, paths: &[&str]) {
    let mut args = vec!["add", "--"];
    args.extend_from_slice(paths);
    git(project.root(), &args);
}

fn refused(verdict: Verdict) -> String {
    match verdict {
        Verdict::Refused { message, .. } => message,
        allowed => panic!("expected a refusal, got {allowed:?}"),
    }
}

fn last_refusal(project: &Project) -> (Vec<String>, String) {
    match project.record().read().unwrap().pop().unwrap().body {
        Body::Refused {
            check: Check::Commit,
            paths,
            reason,
        } => (paths, reason),
        other => panic!("expected a commit refusal, got {other:?}"),
    }
}

#[test]
fn a_commit_of_observed_content_is_allowed_and_names_the_run() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    let seq = verify(&project);
    stage(&project, &["src/a.rs"]);
    assert_eq!(judge(&project), Verdict::Allowed { run: Some(seq) });
}

#[test]
fn content_edited_after_the_run_is_refused_with_the_differing_files() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    let seq = verify(&project);
    write(project.root(), "src/a.rs", "fn a() { 2; }\n");
    stage(&project, &["src/a.rs"]);
    let message = refused(judge(&project));
    assert_eq!(
        message,
        format!(
            "refused: src/a.rs differs from what the latest passing run (entry {seq}) observed; run the verify gate, or the cycle's refactor step, then commit again"
        )
    );
    assert_eq!(
        last_refusal(&project),
        (vec!["src/a.rs".to_string()], NOT_TESTED.to_string())
    );
}

#[test]
fn with_no_passing_run_the_commit_is_refused() {
    let project = project();
    write(project.root(), "tests/a.rs", "test\n");
    stage(&project, &["tests/a.rs"]);
    let message = refused(judge(&project));
    assert!(
        message.starts_with(
            "refused: no passing run under the base's current commands observed tests/a.rs;"
        ),
        "{message}"
    );
}

#[test]
fn build_files_are_judged_and_other_files_are_not() {
    let project = project();
    write(project.root(), "Cargo.toml", "[package]\n");
    stage(&project, &["Cargo.toml"]);
    assert!(matches!(judge(&project), Verdict::Refused { .. }));
    git(project.root(), &["reset", "-q"]);
    write(project.root(), "README.md", "# changed\n");
    stage(&project, &["README.md"]);
    assert_eq!(judge(&project), Verdict::Allowed { run: None });
}

#[test]
fn a_partial_commit_is_checked_file_by_file() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    write(project.root(), "src/b.rs", "fn b() { 1; }\n");
    let seq = verify(&project);
    stage(&project, &["src/a.rs"]);
    assert_eq!(judge(&project), Verdict::Allowed { run: Some(seq) });
}

#[test]
fn a_deletion_needs_a_run_that_saw_the_file_gone() {
    let project = project();
    verify(&project);
    git(project.root(), &["rm", "-q", "src/b.rs"]);
    assert!(matches!(judge(&project), Verdict::Refused { .. }));
    let seq = verify(&project);
    assert_eq!(judge(&project), Verdict::Allowed { run: Some(seq) });
}

#[test]
fn runs_under_other_commands_do_not_count() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    verify(&project);
    project.upstream_commit(&[(
        SETTINGS,
        &gates(&[("test", "true"), ("lint", "true")], "sh {file}"),
    )]);
    // Untrusted at first: the message says to trust.
    stage(&project, &["src/a.rs"]);
    let message = refused(judge(&project));
    assert!(
        message.contains(
            "those commands are not trusted yet; ask the developer to run `malefica trust`"
        ),
        "{message}"
    );
    trust(&project);
    let message = refused(judge(&project));
    assert!(
        message.starts_with("refused: no passing run under the base's current commands"),
        "{message}"
    );
    let seq = verify(&project);
    assert_eq!(judge(&project), Verdict::Allowed { run: Some(seq) });
}

#[test]
fn a_settings_change_must_stand_alone() {
    let project = project();
    write(
        project.root(),
        SETTINGS,
        &gates(&[("test", "false")], "sh {file}"),
    );
    write(project.root(), "README.md", "# changed\n");
    stage(&project, &[SETTINGS, "README.md"]);
    let message = refused(judge(&project));
    assert!(
        message.contains("settings changes stand alone"),
        "{message}"
    );
    assert_eq!(
        last_refusal(&project),
        (
            vec![SETTINGS.to_string(), "README.md".to_string()],
            SETTINGS_NOT_ALONE.to_string()
        )
    );
    git(project.root(), &["reset", "-q", "README.md"]);
    write(project.root(), ".malefica/evidence/slice.json", "{}\n");
    stage(&project, &[".malefica/evidence/slice.json"]);
    assert_eq!(judge(&project), Verdict::Allowed { run: None });
}

#[test]
fn the_adoption_commit_may_hold_settings_and_code() {
    let project = Project::new(&[("src/a.rs", "fn a() {}\n")]);
    project.choose_main();
    write(
        project.root(),
        SETTINGS,
        &gates(&[("test", "true")], "sh {file}"),
    );
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    stage(&project, &[SETTINGS, "src/a.rs"]);
    // The base has no settings yet, so nothing is judged.
    assert_eq!(judge(&project), Verdict::Allowed { run: None });
}

#[test]
fn a_missing_base_is_an_error() {
    let project = project();
    git(
        project.root(),
        &["update-ref", "-d", "refs/remotes/origin/main"],
    );
    let store = project.store();
    let record = project.record();
    let error = check(&Worktree {
        root: project.root(),
        store: &store,
        record: &record,
        git: hermetic_git,
    })
    .unwrap_err();
    assert!(
        matches!(error, CommitError::Base(BaseError::Missing { .. })),
        "{error:?}"
    );
}

#[test]
fn under_matches_a_directory_and_what_is_in_it() {
    assert!(under(".malefica/config", CONFIG_DIR));
    assert!(under(".malefica/config/gates.toml", CONFIG_DIR));
    assert!(!under(".malefica/configs/x", CONFIG_DIR));
}

#[test]
fn long_lists_are_shortened() {
    let paths: Vec<String> = (0..7).map(|i| format!("f{i}")).collect();
    assert_eq!(listed(&paths), "f0, f1, f2, f3, f4, and 2 more");
}

#[test]
fn git_failures_reading_the_index_are_errors() {
    let project = project();
    let broken = || Command::new("malefica-no-such-git");
    let error = output(project.root(), broken, &["status"]).unwrap_err();
    assert!(matches!(error, CommitError::Git { .. }), "{error:?}");
    let error = output(project.root(), hermetic_git, &["no-such-subcommand"]).unwrap_err();
    assert!(
        error
            .to_string()
            .ends_with("check that git works in this repository, then commit again"),
        "{error}"
    );
    let missing = "0".repeat(40);
    assert!(staged(project.root(), hermetic_git, Some(&missing)).is_err());
}

#[test]
fn the_first_commit_compares_with_the_empty_tree() {
    let repo = tempfile::TempDir::new().unwrap();
    git(repo.path(), &["init", "-q"]);
    write(repo.path(), "a.rs", "fn a() {}\n");
    git(repo.path(), &["add", "a.rs"]);
    let staged = staged(repo.path(), hermetic_git, None).unwrap();
    assert_eq!(staged.keys().collect::<Vec<_>>(), ["a.rs"]);
    assert!(staged["a.rs"].is_some());
}

#[test]
fn a_run_whose_content_changed_never_satisfies_the_commit_check() {
    // The verify command rewrites the file it is checking, as a concurrent edit would.
    let project = Project::new(&[
        (
            SETTINGS,
            &gates(&[("test", "echo 'fn a() { 1; }' > src/a.rs")], "sh {file}"),
        ),
        ("src/a.rs", "fn a() {}\n"),
    ]);
    project.choose_main();
    trust(&project);
    let store = project.store();
    let record = project.record();
    let worktree = crate::gate_run::Worktree {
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
    let lookup = |name: &str| (name == "PATH").then(|| OsString::from("/usr/bin:/bin"));
    let verified = crate::verify_gate::verify(&worktree, &project.settings(), lookup).unwrap();
    assert_eq!(
        verified.receipts[0].status,
        crate::record_entry::GateStatus::Pass
    );
    assert_eq!(verified.changed, ["src/a.rs"]);
    // The content the run ended with is exactly what gets committed.
    stage(&project, &["src/a.rs"]);
    assert!(matches!(judge(&project), Verdict::Refused { .. }));
}
