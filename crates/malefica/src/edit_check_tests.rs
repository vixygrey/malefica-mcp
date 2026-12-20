//! Tests for the edit check, with real git, records, and files.

use std::fs;
use std::os::unix::fs::symlink;

use tempfile::TempDir;

use super::*;
use crate::record_entry::TrustSource;
use crate::record_store::Record;
use crate::tdd::TddStep;
use crate::tdd_step::{Request, tdd_step};
use crate::test_git::{git, hermetic_git, write};
use crate::test_project::{Project, gates};

pub(crate) fn project() -> Project {
    let project = Project::new(&[
        (
            ".malefica/config/gates.toml",
            &gates(&[("test", "true")], "sh {file}"),
        ),
        ("src/a.rs", "fn a() {}\n"),
        ("src/b.rs", "fn b() {}\n"),
    ]);
    project.choose_main();
    project
}

fn check_paths(project: &Project, paths: &[&str]) -> Verdict {
    check_from(project, project.root(), paths).unwrap()
}

fn check_from(project: &Project, cwd: &Path, paths: &[&str]) -> Result<Verdict, EditError> {
    let store = project.store();
    let record = project.record();
    let worktree = Worktree {
        root: project.root(),
        store: Some(&store),
        record: &record,
        git: hermetic_git,
        session: Some("h".repeat(32)),
        client: Some("claude-code".to_string()),
    };
    let paths: Vec<String> = paths.iter().map(ToString::to_string).collect();
    check(&worktree, cwd, &paths)
}

/// Opens a cycle for `files` with key `key`, through a real red step.
pub(crate) fn open(project: &Project, key: &str, files: &[&str]) {
    let settings = project.settings();
    let store = project.store();
    let record = project.record();
    if crate::trust::check(&store, &settings).is_err() {
        crate::trust::grant(
            &store,
            &record,
            &settings,
            TrustSource::Trust,
            jiff::Timestamp::UNIX_EPOCH,
        )
        .unwrap();
    }
    write(project.root(), "tests/t.rs", "exit 1\n");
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
    let files: Vec<String> = files.iter().map(ToString::to_string).collect();
    let request = Request {
        step: TddStep::Red,
        key,
        files: Some(&files),
        test_file: "tests/t.rs",
        test_name: None,
    };
    let lookup = |name: &str| (name == "PATH").then(|| OsString::from("/usr/bin:/bin"));
    assert!(
        tdd_step(&worktree, &settings, &request, lookup)
            .unwrap()
            .passed()
    );
}

fn refused(verdict: Verdict) -> String {
    match verdict {
        Verdict::Refused { message, .. } => message,
        Verdict::Allowed => panic!("expected a refusal"),
    }
}

fn last_refusal(project: &Project) -> (Vec<String>, String) {
    let entry = project.record().read().unwrap().pop().unwrap();
    assert_eq!(entry.context.session.as_deref(), Some(&*"h".repeat(32)));
    assert_eq!(entry.context.client.as_deref(), Some("claude-code"));
    match entry.body {
        Body::Refused {
            check: Check::Edit,
            paths,
            reason,
        } => (paths, reason),
        other => panic!("expected an edit refusal, got {other:?}"),
    }
}

#[test]
fn an_implementation_edit_no_cycle_covers_is_refused_with_the_next_step() {
    let project = project();
    let message = refused(check_paths(&project, &["src/a.rs"]));
    assert_eq!(
        message,
        "refused: src/a.rs is not covered by an open TDD cycle. Write a failing test, then call malefica_tdd_cycle with step \"red\" and files [\"src/a.rs\"]."
    );
    assert_eq!(
        last_refusal(&project),
        (vec!["src/a.rs".to_string()], OUTSIDE_CYCLE.to_string())
    );
}

#[test]
fn test_build_other_and_outside_files_need_no_cycle() {
    let project = project();
    let outside = TempDir::new().unwrap();
    let outside_file = outside.path().join("notes.rs");
    assert_eq!(
        check_paths(
            &project,
            &[
                "tests/new.rs",
                "Cargo.toml",
                "README.md",
                outside_file.to_str().unwrap(),
                "../elsewhere.rs"
            ]
        ),
        Verdict::Allowed
    );
    assert_eq!(check_paths(&project, &[]), Verdict::Allowed);
}

#[test]
fn an_open_cycle_of_any_key_covers_only_its_declared_files() {
    let project = project();
    open(&project, "invoice", &["src/a.rs"]);
    assert_eq!(check_paths(&project, &["src/a.rs"]), Verdict::Allowed);
    let message = refused(check_paths(&project, &["src/a.rs", "src/b.rs"]));
    assert!(
        message.starts_with("refused: src/b.rs is not covered"),
        "{message}"
    );
    assert!(
        message.ends_with(
            "The open cycles are `invoice`; a cycle covers only the files its red step named."
        ),
        "{message}"
    );
    open(&project, "tax", &["src/b.rs"]);
    assert_eq!(
        check_paths(&project, &["src/a.rs", "src/b.rs"]),
        Verdict::Allowed
    );
}

#[test]
fn protected_paths_are_refused_in_any_case_and_at_any_depth() {
    let project = project();
    open(&project, "all", &["src/**"]);
    for path in [
        ".malefica/config/gates.toml",
        ".malefica/evidence/x.json",
        ".malefica/runtime/evidence.jsonl",
        ".Malefica/runtime/queue/x",
        ".git/hooks/pre-commit",
        ".GIT/config",
        ".jj/repo/store",
        "src/vendor/.git/config",
        "src/sub/.jj/x",
    ] {
        let message = refused(check_paths(&project, &[path]));
        assert!(
            message.contains("which edit tools may not change"),
            "{path}: {message}"
        );
        assert_eq!(last_refusal(&project).1, PROTECTED_PATH, "{path}");
    }
    // A name that only contains the word is a project file.
    assert_eq!(
        check_paths(&project, &["src/git.rs", "docs/.gitignore"]),
        Verdict::Allowed
    );
}

#[test]
fn paths_are_judged_by_the_file_they_reach() {
    let project = project();
    // A link to an implementation file is judged as that file.
    symlink(
        project.root().join("src/a.rs"),
        project.root().join("tests/link.rs"),
    )
    .ok();
    std::fs::create_dir_all(project.root().join("tests")).unwrap();
    symlink(
        project.root().join("src/a.rs"),
        project.root().join("tests/link.rs"),
    )
    .unwrap();
    let message = refused(check_paths(&project, &["tests/link.rs"]));
    assert!(
        message.starts_with("refused: src/a.rs is not covered"),
        "{message}"
    );
    // A relative path is resolved against the host's directory, and `..` lexically.
    let src = project.root().join("src");
    assert!(matches!(
        check_from(&project, &src, &["a.rs"]).unwrap(),
        Verdict::Refused { .. }
    ));
    assert!(matches!(
        check_from(&project, &src, &["../src/./b.rs"]).unwrap(),
        Verdict::Refused { .. }
    ));
    // A link into a protected directory is protected.
    symlink(
        project.root().join(".malefica/config"),
        project.root().join("cfg"),
    )
    .unwrap();
    assert!(refused(check_paths(&project, &["cfg/gates.toml"])).contains("may not change"));
}

#[cfg(target_os = "macos")]
#[test]
fn on_macos_a_path_is_classified_by_its_stored_spelling() {
    let project = project();
    write(project.root(), "app/Answer_Test.go", "package app\n");
    let message = refused(check_paths(&project, &["app/answer_test.go"]));
    assert!(
        message.starts_with("refused: app/Answer_Test.go is not covered"),
        "{message}"
    );
}

#[test]
fn new_files_are_judged_by_the_name_they_will_have() {
    let project = project();
    assert!(matches!(
        check_paths(&project, &["src/new/deep/c.rs"]),
        Verdict::Refused { .. }
    ));
    assert_eq!(
        check_paths(&project, &["src/new/tests/c.rs"]),
        Verdict::Allowed
    );
}

// Only Linux file systems store names that are not UTF-8; APFS refuses to create one,
// so on macOS the case cannot arise.
#[cfg(target_os = "linux")]
#[test]
fn a_path_that_is_not_utf8_on_disk_is_an_error_not_outside() {
    use std::os::unix::ffi::OsStrExt;
    let project = project();
    let odd = std::ffi::OsStr::from_bytes(b"src/\xff");
    std::fs::create_dir_all(project.root().join(odd)).unwrap();
    symlink(project.root().join(odd), project.root().join("src/odd")).unwrap();
    let error = check_from(&project, project.root(), &["src/odd/x.rs"]).unwrap_err();
    assert!(matches!(error, EditError::Unresolvable { .. }), "{error:?}");
    assert!(error.to_string().contains("not UTF-8 on disk"), "{error}");
}

#[test]
fn the_repository_root_is_not_a_file() {
    let project = project();
    let error = check_from(&project, project.root(), &["."]).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("the repository root, not a file"),
        "{error}"
    );
}

#[test]
fn before_adoption_merges_implementation_edits_are_allowed_but_protected_paths_are_not() {
    let project = Project::new(&[("src/a.rs", "fn a() {}\n")]);
    project.choose_main();
    assert_eq!(check_paths(&project, &["src/a.rs"]), Verdict::Allowed);
    let message = refused(check_paths(&project, &[".malefica/config/gates.toml"]));
    assert!(message.contains("may not change"), "{message}");
    let entry = project.record().read().unwrap().pop().unwrap();
    assert_eq!(entry.context.config, None);
}

#[test]
fn with_no_base_chosen_every_inside_edit_is_an_error() {
    let project = Project::new(&[("src/a.rs", "fn a() {}\n")]);
    let error = check_from(&project, project.root(), &["src/a.rs"]).unwrap_err();
    assert!(
        matches!(error, EditError::Base(BaseError::NotChosen)),
        "{error:?}"
    );
    // Nothing inside the repository: nothing to judge, so no base is needed.
    let outside = TempDir::new().unwrap();
    let file = outside.path().join("x.rs");
    assert_eq!(
        check_from(&project, project.root(), &[file.to_str().unwrap()]).unwrap(),
        Verdict::Allowed
    );
}

#[test]
fn invalid_settings_on_the_base_are_an_error() {
    let project = Project::new(&[
        (".malefica/config/gates.toml", "version = 1\n"),
        ("src/a.rs", ""),
    ]);
    project.choose_main();
    let error = check_from(&project, project.root(), &["src/a.rs"]).unwrap_err();
    assert!(
        matches!(error, EditError::Settings(SettingsError::Invalid { .. })),
        "{error:?}"
    );
}

#[test]
fn a_repository_with_no_commits_refuses_only_protected_paths() {
    let repo = TempDir::new().unwrap();
    crate::test_git::git(repo.path(), &["init", "-q"]);
    // With no commits there is no root commit to key a store by, so there is none.
    let state_dir = TempDir::new().unwrap();
    let state = crate::state_dir::StateDir::at(state_dir.path().to_path_buf());
    let fs = crate::fs_boundary::RepositoryFs::open(repo.path()).unwrap();
    let record = Record::new(repo.path(), &fs, &state, hermetic_git);
    let worktree = Worktree {
        root: repo.path(),
        store: None,
        record: &record,
        git: hermetic_git,
        session: None,
        client: None,
    };
    let verdict = check(&worktree, repo.path(), &["src/a.rs".to_string()]).unwrap();
    assert_eq!(verdict, Verdict::Allowed);
    let verdict = check(
        &worktree,
        repo.path(),
        &[".malefica/config/gates.toml".to_string()],
    )
    .unwrap();
    assert!(matches!(verdict, Verdict::Refused { .. }), "{verdict:?}");
}

#[test]
fn long_lists_are_shortened_in_the_message_but_recorded_in_full() {
    let project = project();
    let paths: Vec<String> = (0..7).map(|i| format!("src/f{i}.rs")).collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let message = refused(check_paths(&project, &refs));
    assert!(
        message.contains("src/f4.rs, and 2 more are not covered"),
        "{message}"
    );
    assert_eq!(last_refusal(&project).0.len(), 7);
}

#[test]
fn protection_ignores_case_and_depth() {
    for path in [".malefica", ".MALEFICA/x", "a/.git", "a/b/.Jj/c"] {
        assert!(is_protected(path), "{path}");
    }
    for path in [
        "malefica/x",
        "a/.gitignore",
        "a/jj",
        ".github/workflows/ci.yml",
    ] {
        assert!(!is_protected(path), "{path}");
    }
}

#[test]
fn a_path_s_repository_is_the_worktree_git_finds_from_its_nearest_directory() {
    let project = project();
    let root = project.root().canonicalize().unwrap();
    let of = |cwd: &Path, path: &str| repository_of(cwd, path, hermetic_git).unwrap();
    assert_eq!(of(project.root(), "src/a.rs"), Some(root.clone()));
    assert_eq!(
        of(&project.root().join("src"), "../src/a.rs"),
        Some(root.clone())
    );
    // A file that does not exist yet, under directories that do not either.
    assert_eq!(of(project.root(), "new/deep/x.rs"), Some(root.clone()));
    // Version control state belongs to the worktree it serves.
    assert_eq!(of(project.root(), ".git/config"), Some(root.clone()));
    assert_eq!(
        of(project.root(), ".GIT/hooks/pre-commit"),
        Some(root.clone())
    );
    // A repository inside the project is its own.
    let nested = project.root().join("vendor/lib");
    fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q", "-b", "main"]);
    assert_eq!(
        of(project.root(), "vendor/lib/src/x.rs"),
        Some(nested.canonicalize().unwrap())
    );
    assert_eq!(of(project.root(), "vendor/README.md"), Some(root));
}

#[test]
fn a_path_in_no_repository_has_none_and_a_repository_git_cannot_read_is_an_error() {
    let dir = TempDir::new().unwrap();
    let of = |path: &Path| repository_of(dir.path(), path.to_str().unwrap(), hermetic_git);
    assert_eq!(of(&dir.path().join("loose/x.rs")).unwrap(), None);
    // `..` that climbs above the file system root names no file at all.
    assert_eq!(
        repository_of(dir.path(), "/../x.rs", hermetic_git).unwrap(),
        None
    );
    // A `.git` git cannot use is a broken repository, never no repository.
    let broken = dir.path().join("broken");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join(".git"), "gitdir: /nonexistent/malefica\n").unwrap();
    let error = of(&broken.join("src/x.rs")).unwrap_err();
    assert!(matches!(error, EditError::Repository { .. }), "{error}");
    let message = error.to_string();
    assert!(
        message.starts_with("cannot tell which repository"),
        "{message}"
    );
    assert!(
        message.contains("fix that repository, then try again"),
        "{message}"
    );
}
