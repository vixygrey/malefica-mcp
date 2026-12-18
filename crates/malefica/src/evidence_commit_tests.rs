//! Tests for `evidence commit`, with real git, verify runs, and records.

use std::ffi::OsString;
use std::path::Path;

use super::*;
use crate::commit_hooks::open_store;
use crate::fs_boundary::RepositoryFs;
use crate::record_entry::TrustSource;
use crate::record_store::Record;
use crate::test_git::{git, git_output, hermetic_git, write};
use crate::test_project::{Project, gates};

const SETTINGS: &str = ".malefica/config/gates.toml";
const RULES: &str = ".malefica/config/rules.toml";

/// A trusted project, based on `origin/main`, whose settings hold `extra` too.
pub(crate) fn project_with(extra: &[(&str, &str)]) -> Project {
    let gates = gates(&[("test", "true")], "sh {file}");
    let mut files = vec![
        (SETTINGS, gates.as_str()),
        ("src/a.rs", "fn a() {}\n"),
        ("README.md", "# demo\n"),
        (".gitignore", ".malefica/runtime/\n"),
    ];
    files.extend_from_slice(extra);
    let project = Project::new(&files);
    project.choose_main();
    crate::trust::grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        jiff::Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    project
}

/// Runs the verify gate, which passes, on the worktree as it is now.
pub(crate) fn verify(project: &Project) -> u64 {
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

/// `git` with a fixed identity, as the tests' commits need.
fn identified_git() -> std::process::Command {
    let mut command = hermetic_git();
    command
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@e.st")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@e.st");
    command
}

pub(crate) fn run(
    project: &Project,
    message: Option<&str>,
) -> Result<EvidenceCommit, EvidenceError> {
    let store = project.store();
    let record = project.record();
    evidence_commit(
        &Repository {
            root: project.root(),
            fs: &project.fs,
            store: Some(&store),
            record: &record,
            git: identified_git,
        },
        message,
    )
}

fn changed_in_head(root: &Path) -> Vec<String> {
    git_output(root, &["show", "--name-only", "--format=", "HEAD"])
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn new_evidence_gets_a_commit_of_its_own_with_its_trailer() {
    let project = project_with(&[]);
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    git(
        project.root(),
        &["commit", "-q", "--no-verify", "-m", "feat: a"],
    );
    // Another staged change stays staged and out of the evidence commit.
    write(project.root(), "README.md", "# changed\n");
    git(project.root(), &["add", "README.md"]);

    let EvidenceCommit::Committed { commit, slices } = run(&project, None).unwrap() else {
        panic!("expected an evidence commit");
    };
    assert_eq!(commit, git_output(project.root(), &["rev-parse", "HEAD"]));
    assert_eq!(slices.len(), 1);
    assert_eq!(changed_in_head(project.root()), slices);
    let message = git_output(project.root(), &["log", "-1", "--format=%B"]);
    assert!(message.starts_with(DEFAULT_MESSAGE), "{message}");
    assert!(message.contains("\n\nMalefica-Record: "), "{message}");
    assert_eq!(
        git_output(project.root(), &["diff", "--cached", "--name-only"]),
        "README.md"
    );

    // Nothing new since: no commit.
    assert!(matches!(
        run(&project, None).unwrap(),
        EvidenceCommit::Nothing { reason } if reason.contains("already in a committed slice")
    ));
}

#[test]
fn a_slice_staged_by_a_commit_that_was_abandoned_is_committed() {
    let project = project_with(&[]);
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    let store = project.store();
    let record = project.record();
    let repo = Repository {
        root: project.root(),
        fs: &project.fs,
        store: Some(&store),
        record: &record,
        git: hermetic_git,
    };
    let staged = commit_hooks::stage_slices(&repo, &project.settings()).unwrap();
    assert_eq!(staged.len(), 1);
    let EvidenceCommit::Committed { slices, .. } = run(&project, Some("chore: evidence")).unwrap()
    else {
        panic!("expected an evidence commit");
    };
    // The slice was already staged, so none was new, and the staged one is committed.
    assert!(slices.is_empty());
    assert_eq!(changed_in_head(project.root()), staged);
    assert_eq!(
        git_output(project.root(), &["log", "-1", "--format=%s"]),
        "chore: evidence"
    );
}

#[test]
fn a_base_that_asks_for_no_trailer_gets_an_evidence_commit_without_one() {
    let project = project_with(&[(RULES, "version = 1\n[evidence]\ncommit_trailer = false\n")]);
    verify(&project);
    assert!(matches!(
        run(&project, None).unwrap(),
        EvidenceCommit::Committed { .. }
    ));
    let message = git_output(project.root(), &["log", "-1", "--format=%B"]);
    assert_eq!(message, DEFAULT_MESSAGE);
}

#[test]
fn nothing_is_committed_when_the_base_shares_no_slices_or_has_no_settings() {
    let project = project_with(&[(RULES, "version = 1\n[evidence]\nshare = \"none\"\n")]);
    verify(&project);
    assert!(matches!(
        run(&project, None).unwrap(),
        EvidenceCommit::Nothing { reason } if reason.contains("share no slices")
    ));

    let unconfigured = Project::new(&[("README.md", "# demo\n")]);
    unconfigured.choose_main();
    assert!(matches!(
        run(&unconfigured, None).unwrap(),
        EvidenceCommit::Nothing { reason } if reason.contains("no `.malefica/config/` yet")
    ));
}

#[test]
fn before_the_first_commit_there_is_nothing_to_commit_on() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    let state_dir = tempfile::tempdir().unwrap();
    let state = crate::state_dir::StateDir::at(state_dir.path().join("malefica"));
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let record = Record::new(dir.path(), &fs, &state, hermetic_git);
    let store = open_store(dir.path(), &state, hermetic_git).unwrap();
    let repo = Repository {
        root: dir.path(),
        fs: &fs,
        store: store.as_ref(),
        record: &record,
        git: hermetic_git,
    };
    let error = evidence_commit(&repo, None).unwrap_err();
    assert!(matches!(error, EvidenceError::NoCommits), "{error}");
    assert!(
        error.to_string().contains("make the first commit"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn a_commit_git_refuses_is_an_error_with_git_s_reason() {
    use std::os::unix::fs::PermissionsExt;

    let project = project_with(&[]);
    verify(&project);
    let hook = project.root().join(".git/hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\necho no commits today >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let error = run(&project, None).unwrap_err();
    assert!(matches!(error, EvidenceError::Commit { .. }), "{error}");
    assert!(error.to_string().contains("no commits today"), "{error}");

    let store = project.store();
    let record = project.record();
    let missing = Repository {
        root: project.root(),
        fs: &project.fs,
        store: Some(&store),
        record: &record,
        git: || std::process::Command::new("/nonexistent/git"),
    };
    assert!(evidence_commit(&missing, None).is_err());
}
