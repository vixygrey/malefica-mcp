//! Tests for the push check, with real git, verify runs, records, and slices.

use super::*;
use crate::evidence_commit::tests::{project_with, run as evidence_commit, verify};
use crate::repository_state::BaseChoice;
use crate::test_git::{git, git_output, hermetic_git, write};
use crate::test_project::Project;

const ZERO: &str = "0000000000000000000000000000000000000000";

fn head(project: &Project) -> String {
    git_output(project.root(), &["rev-parse", "HEAD"])
}

fn push(local: &str, remote: &str) -> Push {
    Push {
        local_ref: "refs/heads/work".to_string(),
        local: local.to_string(),
        remote_ref: "refs/heads/work".to_string(),
        remote: remote.to_string(),
    }
}

fn check(project: &Project, pushes: &[Push]) -> PushVerdict {
    let store = project.store();
    check_pushes(project.root(), Some(&store), pushes, hermetic_git).unwrap()
}

#[test]
fn git_s_lines_are_read_and_anything_else_is_refused() {
    let a = "a".repeat(40);
    let pushes = parse_pushes(&format!(
        "refs/heads/work {a} refs/heads/work {ZERO}\n(delete) {ZERO} refs/heads/old {a}\n\n"
    ))
    .unwrap();
    assert_eq!(pushes.len(), 2);
    assert_eq!(pushes[0], push(&a, ZERO));
    assert_eq!(pushes[1].local_ref, "(delete)");
    assert!(parse_pushes("").unwrap().is_empty());
    let sha256 = "b".repeat(64);
    assert!(parse_pushes(&format!("refs/heads/w {sha256} refs/heads/w {sha256}\n")).is_ok());
    for line in [
        format!("refs/heads/work {a} refs/heads/work"),
        format!("refs/heads/work {a} refs/heads/work {ZERO} extra"),
        format!("refs/heads/work {} refs/heads/work {ZERO}", "A".repeat(40)),
        format!("refs/heads/work {a}  refs/heads/work {ZERO}"),
        format!("refs/heads/work main refs/heads/work {ZERO}"),
    ] {
        let error = parse_pushes(&line).unwrap_err();
        assert!(matches!(error, PushError::Input { .. }), "{line}");
        assert!(
            error.to_string().contains("run the hook only from git"),
            "{error}"
        );
    }
}

#[test]
fn a_push_whose_code_a_pushed_slice_observed_is_allowed() {
    let project = project_with(&[]);
    git(project.root(), &["switch", "-q", "-c", "work"]);
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    git(
        project.root(),
        &["commit", "-q", "--no-verify", "-m", "feat: a"],
    );
    evidence_commit(&project, None).unwrap();
    assert_eq!(
        check(&project, &[push(&head(&project), ZERO)]),
        PushVerdict::Allowed { notes: Vec::new() }
    );
}

#[test]
fn a_push_of_unobserved_code_is_refused_once_per_commit() {
    let project = project_with(&[]);
    git(project.root(), &["switch", "-q", "-c", "work"]);
    write(project.root(), "src/a.rs", "fn a() { 2; }\n");
    git(project.root(), &["add", "src/a.rs"]);
    git(
        project.root(),
        &["commit", "-q", "--no-verify", "-m", "feat: a"],
    );
    let tip = head(&project);
    // The same commit under two refs is judged once.
    let mut twice = push(&tip, ZERO);
    twice.local_ref = "refs/heads/other".to_string();
    match check(&project, &[push(&tip, ZERO), twice]) {
        PushVerdict::Refused { reports } => {
            assert_eq!(reports.len(), 1);
            assert!(
                reports[0].starts_with("# Malefica pull request check failed"),
                "{}",
                reports[0]
            );
            assert!(reports[0].contains("`src/a.rs`"), "{}", reports[0]);
        }
        allowed => panic!("expected a refusal, got {allowed:?}"),
    }
    assert!(NEXT_STEP.contains("`malefica evidence commit`"));
}

#[test]
fn deletions_and_tags_are_not_judged() {
    let project = project_with(&[]);
    write(project.root(), "src/a.rs", "fn a() { 3; }\n");
    git(project.root(), &["add", "src/a.rs"]);
    git(
        project.root(),
        &["commit", "-q", "--no-verify", "-m", "feat: unobserved"],
    );
    let tip = head(&project);
    let deletion = Push {
        local_ref: "(delete)".to_string(),
        local: ZERO.to_string(),
        remote_ref: "refs/heads/old".to_string(),
        remote: tip.clone(),
    };
    let tag = Push {
        local_ref: "refs/tags/v1".to_string(),
        local: tip.clone(),
        remote_ref: "refs/tags/v1".to_string(),
        remote: ZERO.to_string(),
    };
    assert_eq!(
        check(&project, &[deletion, tag]),
        PushVerdict::Allowed { notes: Vec::new() }
    );
}

#[test]
fn with_no_base_a_branch_is_judged_against_what_the_remote_has() {
    let project = project_with(&[]);
    project
        .store()
        .update(|state| state.base = Some(BaseChoice::NoBase))
        .unwrap();
    let before = head(&project);
    write(project.root(), "src/a.rs", "fn a() { 4; }\n");
    git(project.root(), &["add", "src/a.rs"]);
    git(
        project.root(),
        &["commit", "-q", "--no-verify", "-m", "feat: a"],
    );
    let tip = head(&project);
    assert!(matches!(
        check(&project, &[push(&tip, &before)]),
        PushVerdict::Refused { .. }
    ));
    // A new branch has nothing to be judged against, and the note says so.
    match check(&project, &[push(&tip, ZERO)]) {
        PushVerdict::Allowed { notes } => {
            assert_eq!(notes.len(), 1);
            assert!(
                notes[0].starts_with("refs/heads/work is a new branch"),
                "{}",
                notes[0]
            );
            assert!(notes[0].contains("`malefica trust --base`"), "{}", notes[0]);
        }
        refused => panic!("expected the push to be allowed, got {refused:?}"),
    }
}

#[test]
fn a_repository_that_does_not_use_malefica_is_not_judged() {
    let project = Project::new(&[("README.md", "# demo\n")]);
    project.choose_main();
    write(project.root(), "src/a.rs", "fn a() {}\n");
    git(project.root(), &["add", "src/a.rs"]);
    git(project.root(), &["commit", "-q", "-m", "feat: a"]);
    assert_eq!(
        check(&project, &[push(&head(&project), ZERO)]),
        PushVerdict::Allowed { notes: Vec::new() }
    );
}

#[test]
fn an_adoption_is_judged_as_the_pull_request_check_would() {
    let project = Project::new(&[("README.md", "# demo\n")]);
    project.choose_main();
    write(
        project.root(),
        ".malefica/config/gates.toml",
        "version = 2\n",
    );
    git(project.root(), &["add", "-A"]);
    git(
        project.root(),
        &["commit", "-q", "-m", "chore: adopt malefica"],
    );
    match check(&project, &[push(&head(&project), ZERO)]) {
        PushVerdict::Refused { reports } => assert_eq!(reports.len(), 1),
        allowed => panic!("expected an adoption with unusable settings to fail, got {allowed:?}"),
    }
    write(
        project.root(),
        ".malefica/config/gates.toml",
        "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"cargo test\"\n[test]\ntemplate = \"cargo test {name}\"\n",
    );
    git(project.root(), &["add", "-A"]);
    git(
        project.root(),
        &["commit", "-q", "-m", "chore: fix the settings"],
    );
    assert_eq!(
        check(&project, &[push(&head(&project), ZERO)]),
        PushVerdict::Allowed { notes: Vec::new() }
    );
}

#[test]
fn without_a_store_or_a_base_the_check_cannot_judge() {
    let project = project_with(&[]);
    assert_eq!(
        check_pushes(
            project.root(),
            None,
            &[push(&head(&project), ZERO)],
            hermetic_git
        )
        .unwrap(),
        PushVerdict::Allowed { notes: Vec::new() }
    );
    project.store().update(|state| state.base = None).unwrap();
    let store = project.store();
    let error = check_pushes(
        project.root(),
        Some(&store),
        &[push(&head(&project), ZERO)],
        hermetic_git,
    )
    .unwrap_err();
    assert!(matches!(error, PushError::Base(_)), "{error}");

    project.choose_main();
    let store = project.store();
    let error = check_pushes(
        project.root(),
        Some(&store),
        &[push(&"f".repeat(40), ZERO)],
        hermetic_git,
    )
    .unwrap_err();
    assert!(matches!(error, PushError::Check(_)), "{error}");
}
