//! Tests for the commit hooks, with real git, verify runs, and records.

use std::ffi::OsString;

use super::*;
use crate::record_entry::TrustSource;
use crate::test_git::{git, git_output, hermetic_git, write};
use crate::test_project::{Project, gates};

const SETTINGS: &str = ".malefica/config/gates.toml";
const RULES: &str = ".malefica/config/rules.toml";

/// A trusted project, based on `origin/main`, whose settings hold `extra` too.
fn project_with(extra: &[(&str, &str)]) -> Project {
    let gates = gates(&[("test", "true")], "sh {file}");
    let mut files = vec![
        (SETTINGS, gates.as_str()),
        ("src/a.rs", "fn a() {}\n"),
        ("README.md", "# demo\n"),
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

fn project() -> Project {
    project_with(&[])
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

fn pre(project: &Project) -> Result<PreCommit, HookError> {
    let store = project.store();
    let record = project.record();
    pre_commit(&Repository {
        root: project.root(),
        fs: &project.fs,
        store: Some(&store),
        record: &record,
        git: hermetic_git,
    })
}

fn msg(project: &Project, text: &str) -> (Result<CommitMsg, HookError>, String) {
    let file = project.root().join(".git/COMMIT_EDITMSG");
    std::fs::write(&file, text).unwrap();
    let store = project.store();
    let record = project.record();
    let result = commit_msg(
        &Repository {
            root: project.root(),
            fs: &project.fs,
            store: Some(&store),
            record: &record,
            git: hermetic_git,
        },
        &file,
    );
    (result, std::fs::read_to_string(&file).unwrap())
}

fn staged(result: Result<PreCommit, HookError>) -> Vec<String> {
    match result.unwrap() {
        PreCommit::Allowed { staged } => staged,
        refused => panic!("expected the commit to be allowed, got {refused:?}"),
    }
}

fn last_head(project: &Project) -> Head {
    let entries = project.record().read_entries().unwrap();
    let chain = chain_of(&entries).unwrap();
    let (entry, _) = entries.last().unwrap();
    Head {
        chain,
        seq: entry.seq(),
        hash: entry.hash().clone(),
    }
}

fn commit(project: &Project, message: &str) {
    git(
        project.root(),
        &["commit", "-q", "--no-verify", "-m", message],
    );
}

#[test]
fn an_observed_commit_is_allowed_with_its_slice_staged() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    let seq = verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    let slices = staged(pre(&project));
    assert_eq!(slices.len(), 1, "{slices:?}");
    let path = &slices[0];
    assert!(path.starts_with(".malefica/evidence/"), "{path}");
    // The slice is in the index, and reads back as a slice reaching the run.
    let index = git_output(project.root(), &["diff", "--cached", "--name-only"]);
    assert!(index.lines().any(|line| line == path), "{index}");
    let bytes = std::fs::read(project.root().join(path)).unwrap();
    let name = Path::new(path).file_name().unwrap().to_str().unwrap();
    let read = slice::parse(name, &bytes).unwrap();
    assert_eq!(read.header().from, 0);
    assert_eq!(read.header().to, seq);
}

#[test]
fn the_next_slice_starts_after_the_last_staged_one() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    let first = verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    staged(pre(&project));
    commit(&project, "feat: one");

    write(project.root(), "src/a.rs", "fn a() { 2; }\n");
    let second = verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    let slices = staged(pre(&project));
    assert_eq!(slices.len(), 1);
    let name = Path::new(&slices[0]).file_name().unwrap().to_str().unwrap();
    let (_, from, to) = slice::parse_file_name(name).unwrap();
    assert_eq!((from, to), (first + 1, second));

    // With nothing recorded since, a commit of other files stages no slice.
    commit(&project, "feat: two");
    write(project.root(), "README.md", "# changed\n");
    git(project.root(), &["add", "README.md"]);
    assert!(staged(pre(&project)).is_empty());
}

#[test]
fn an_unobserved_commit_is_refused_and_nothing_is_staged() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 9; }\n");
    git(project.root(), &["add", "src/a.rs"]);
    match pre(&project).unwrap() {
        PreCommit::Refused { message } => {
            assert!(message.starts_with("refused: "), "{message}");
        }
        allowed => panic!("expected a refusal, got {allowed:?}"),
    }
    let index = git_output(project.root(), &["diff", "--cached", "--name-only"]);
    assert_eq!(index, "src/a.rs");
}

#[test]
fn a_base_that_shares_no_slices_stages_none() {
    let project = project_with(&[(RULES, "version = 1\n[evidence]\nshare = \"none\"\n")]);
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    assert!(staged(pre(&project)).is_empty());
}

#[test]
fn before_the_base_has_settings_both_hooks_allow_and_add_nothing() {
    let project = Project::new(&[("src/a.rs", "fn a() {}\n")]);
    project.choose_main();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    git(project.root(), &["add", "src/a.rs"]);
    assert!(staged(pre(&project)).is_empty());
    let (result, text) = msg(&project, "feat: a\n");
    assert_eq!(result.unwrap(), CommitMsg::Accepted { trailer: None });
    assert_eq!(text, "feat: a\n");
}

#[test]
fn before_the_first_commit_both_hooks_allow_and_add_nothing() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    write(dir.path(), "src/a.rs", "fn a() {}\n");
    git(dir.path(), &["add", "-A"]);
    let state_dir = tempfile::tempdir().unwrap();
    let state = crate::state_dir::StateDir::at(state_dir.path().join("malefica"));
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let record = Record::new(dir.path(), &fs, &state, hermetic_git);
    assert!(
        open_store(dir.path(), &state, hermetic_git)
            .unwrap()
            .is_none()
    );
    let repo = Repository {
        root: dir.path(),
        fs: &fs,
        store: None,
        record: &record,
        git: hermetic_git,
    };
    assert_eq!(
        pre_commit(&repo).unwrap(),
        PreCommit::Allowed { staged: Vec::new() }
    );
    let file = dir.path().join("message");
    std::fs::write(&file, "feat: first\n").unwrap();
    assert_eq!(
        commit_msg(&repo, &file).unwrap(),
        CommitMsg::Accepted { trailer: None }
    );
}

#[test]
fn the_trailer_names_the_last_entry_the_staged_slice_holds() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    staged(pre(&project));
    let head = last_head(&project);
    // A run recorded after the slice was cut is not what the trailer names.
    verify(&project);
    let (result, text) = msg(&project, "feat: a\n\nRefs: #1\n");
    let trailer = format!("Malefica-Record: {}", head.to_value());
    assert_eq!(
        result.unwrap(),
        CommitMsg::Accepted {
            trailer: Some(trailer.clone())
        }
    );
    assert_eq!(text, format!("feat: a\n\nRefs: #1\n{trailer}\n"));

    // Run again on that message, as `git commit --amend` would: the trailer is
    // replaced, not repeated.
    let (_, again) = msg(&project, &text);
    assert_eq!(again.matches("Malefica-Record:").count(), 1, "{again}");
}

#[test]
fn without_slices_the_trailer_names_the_record_s_last_entry() {
    let project = project_with(&[(RULES, "version = 1\n[evidence]\nshare = \"none\"\n")]);
    verify(&project);
    let head = last_head(&project);
    let (result, _) = msg(&project, "feat: a\n");
    assert_eq!(
        result.unwrap(),
        CommitMsg::Accepted {
            trailer: Some(head.trailer())
        }
    );
}

#[test]
fn a_base_that_asks_for_no_trailer_gets_none() {
    let project = project_with(&[(RULES, "version = 1\n[evidence]\ncommit_trailer = false\n")]);
    verify(&project);
    let (result, text) = msg(&project, "feat: a\n");
    assert_eq!(result.unwrap(), CommitMsg::Accepted { trailer: None });
    assert_eq!(text, "feat: a\n");
}

#[test]
fn a_record_that_stages_no_slice_gets_no_trailer() {
    // Trust was recorded, but nothing was sliced into the index yet.
    let project = project();
    let (result, _) = msg(&project, "feat: a\n");
    assert_eq!(result.unwrap(), CommitMsg::Accepted { trailer: None });
}

#[test]
fn a_staged_slice_the_record_does_not_hold_is_an_error() {
    let project = project();
    let chain = chain_of(&project.record().read_entries().unwrap()).unwrap();
    let name = slice::file_name(&chain, 0, 99);
    write(project.root(), &format!(".malefica/evidence/{name}"), "x\n");
    git(project.root(), &["add", ".malefica/evidence"]);
    let (result, _) = msg(&project, "feat: a\n");
    let error = result.unwrap_err();
    assert!(
        matches!(&error, HookError::Unrecorded { seq: 99, .. }),
        "{error}"
    );
    assert!(
        error.to_string().contains("run `malefica record verify`"),
        "{error}"
    );
}

const REQUIRED: &str =
    "version = 1\n[evidence]\ncommit_trailer = false\n[commits]\nrequire_reference = true\n";

#[test]
fn a_required_reference_is_checked_outside_comments() {
    let project = project_with(&[(RULES, REQUIRED)]);
    write(project.root(), "README.md", "# changed\n");
    git(project.root(), &["add", "README.md"]);

    let (result, text) = msg(&project, "docs: change the readme\n");
    match result.unwrap() {
        CommitMsg::Refused { message } => {
            assert!(
                message.starts_with("the commit message names no issue or ticket"),
                "{message}"
            );
            assert!(message.contains("such as `Refs: #12`"), "{message}");
        }
        accepted => panic!("expected a refusal, got {accepted:?}"),
    }
    assert_eq!(text, "docs: change the readme\n");

    // A reference only in a comment line, which git drops, does not count.
    let (result, _) = msg(&project, "docs: change the readme\n# Refs: #12\n");
    assert!(matches!(result.unwrap(), CommitMsg::Refused { .. }));

    for message in [
        "docs: change the readme\n\nRefs: #12\n",
        "PROJ-7: change the readme\n",
    ] {
        let (result, _) = msg(&project, message);
        assert_eq!(
            result.unwrap(),
            CommitMsg::Accepted { trailer: None },
            "{message}"
        );
    }
}

#[test]
fn an_evidence_commit_needs_no_reference() {
    let project = project_with(&[(RULES, REQUIRED)]);
    write(project.root(), ".malefica/evidence/note", "x\n");
    git(project.root(), &["add", ".malefica/evidence"]);
    let (result, _) = msg(&project, "chore: add Malefica evidence slices\n");
    assert_eq!(result.unwrap(), CommitMsg::Accepted { trailer: None });

    // Anything else in the commit, and the reference is required again.
    write(project.root(), "README.md", "# changed\n");
    git(project.root(), &["add", "README.md"]);
    let (result, _) = msg(&project, "chore: add Malefica evidence slices\n");
    assert!(matches!(result.unwrap(), CommitMsg::Refused { .. }));
}

#[test]
fn an_unreadable_message_or_failing_git_is_an_error() {
    let project = project_with(&[(RULES, REQUIRED)]);
    write(project.root(), "README.md", "# changed\n");
    git(project.root(), &["add", "README.md"]);
    let store = project.store();
    let record = project.record();
    let repo = Repository {
        root: project.root(),
        fs: &project.fs,
        store: Some(&store),
        record: &record,
        git: hermetic_git,
    };
    let error = commit_msg(&repo, &project.root().join("no-such-message")).unwrap_err();
    assert!(matches!(error, HookError::Message { .. }), "{error}");

    let broken = Repository {
        root: project.root(),
        fs: &project.fs,
        store: Some(&store),
        record: &record,
        git: || Command::new("/nonexistent/git"),
    };
    assert!(pre_commit(&broken).is_err());
    assert!(commit_msg(&broken, &project.root().join("x")).is_err());
}

#[test]
fn a_git_that_stops_reading_the_message_is_judged_by_its_answer() {
    let project = project_with(&[(RULES, REQUIRED)]);
    write(project.root(), "README.md", "# changed\n");
    git(project.root(), &["add", "README.md"]);
    // More text than a pipe holds, so the write fails with a broken pipe every time.
    let message = project.root().join("message");
    std::fs::write(&message, "x".repeat(256 * 1024)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let script = crate::test_git::faulty_git(
        dir.path(),
        "closed",
        "stripspace",
        "exec 0<&-; echo 'fatal: out of memory' >&2; exit 128",
    );
    let git = crate::test_git::script_git(&script);
    let store = project.store();
    let record = crate::record_store::Record::new(project.root(), &project.fs, &project.state, git);
    let repo = Repository {
        root: project.root(),
        fs: &project.fs,
        store: Some(&store),
        record: &record,
        git,
    };
    let error = commit_msg(&repo, &message).unwrap_err();
    assert!(matches!(error, HookError::Git { .. }), "{error}");
    assert!(
        error.to_string().contains("fatal: out of memory"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn a_slice_that_cannot_be_written_is_an_error() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    // A file where the evidence directory belongs.
    write(project.root(), ".malefica/evidence", "not a directory\n");
    let error = pre(&project).unwrap_err();
    assert!(matches!(error, HookError::Write { .. }), "{error}");
    assert!(
        error
            .to_string()
            .contains("check that `.malefica/evidence/`"),
        "{error}"
    );
}

fn post(project: &Project) -> Vec<String> {
    let store = project.store();
    let record = project.record();
    post_commit(&Repository {
        root: project.root(),
        fs: &project.fs,
        store: Some(&store),
        record: &record,
        git: hermetic_git,
    })
    .unwrap()
}

#[test]
fn a_slice_the_index_dropped_after_a_commit_is_put_back() {
    let project = project();
    write(project.root(), "src/a.rs", "fn a() { 1; }\n");
    verify(&project);
    git(project.root(), &["add", "src/a.rs"]);
    let slices = staged(pre(&project));
    commit(&project, "feat: a");
    // As a partial commit leaves the real index: the slice is in HEAD, not the index.
    git(project.root(), &["rm", "-q", "--cached", "--", &slices[0]]);
    assert_eq!(post(&project), slices);
    assert_eq!(
        git_output(project.root(), &["diff", "--cached", "--name-only", "HEAD"]),
        ""
    );
    // Nothing left to put back.
    assert!(post(&project).is_empty());
}

#[test]
fn post_commit_before_any_commit_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    let state_dir = tempfile::tempdir().unwrap();
    let state = crate::state_dir::StateDir::at(state_dir.path().join("malefica"));
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let record = Record::new(dir.path(), &fs, &state, hermetic_git);
    let repo = Repository {
        root: dir.path(),
        fs: &fs,
        store: None,
        record: &record,
        git: hermetic_git,
    };
    assert!(post_commit(&repo).unwrap().is_empty());
}

#[test]
fn an_untrusted_project_still_lets_other_files_through_with_nothing_added() {
    // A base with settings, chosen, but no command set trusted and nothing recorded.
    let project = Project::new(&[
        (SETTINGS, &gates(&[("test", "true")], "sh {file}")),
        ("README.md", "# demo\n"),
    ]);
    project.choose_main();
    write(project.root(), "README.md", "# changed\n");
    git(project.root(), &["add", "README.md"]);
    assert!(staged(pre(&project)).is_empty());
    let (result, text) = msg(&project, "docs: a\n");
    assert_eq!(result.unwrap(), CommitMsg::Accepted { trailer: None });
    assert_eq!(text, "docs: a\n");
}

#[test]
fn settings_the_base_cannot_use_are_an_error() {
    let project = Project::new(&[(SETTINGS, "version = 2\n"), ("README.md", "# demo\n")]);
    project.choose_main();
    let (result, _) = msg(&project, "docs: a\n");
    assert!(matches!(result, Err(HookError::Settings(_))), "{result:?}");
}

#[test]
fn a_directory_outside_any_repository_has_no_store_to_open() {
    let dir = tempfile::tempdir().unwrap();
    let state_dir = tempfile::tempdir().unwrap();
    let state = crate::state_dir::StateDir::at(state_dir.path().join("malefica"));
    assert!(open_store(dir.path(), &state, hermetic_git).is_err());
}

#[test]
fn git_that_fails_or_cannot_start_is_an_error_naming_the_command() {
    let project = project();
    let store = project.store();
    let record = project.record();
    let failing = || {
        let mut command = hermetic_git();
        command.arg("--no-such-option");
        command
    };
    let missing = || Command::new("/nonexistent/git");
    for git in [failing as fn() -> Command, missing] {
        let repo = Repository {
            root: project.root(),
            fs: &project.fs,
            store: Some(&store),
            record: &record,
            git,
        };
        let error = stripped(&repo, "feat: a\n").unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("`git stripspace --strip-comments` failed"),
            "{error}"
        );
        let error = git_bytes(&repo, &["write-tree"]).unwrap_err();
        assert!(
            error.to_string().starts_with("`git write-tree` failed"),
            "{error}"
        );
    }
}
