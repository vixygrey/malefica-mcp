//! Tests for installing the hooks, with real git.

use std::fs;
use std::os::unix::fs::symlink;
use std::process::Command;

use super::*;
use crate::hook_status::{HookState, hook_status};
use crate::test_git::{committed_repo, faulty_git, git, git_output, hermetic_git, script_git};

#[test]
fn with_no_manager_the_hooks_are_installed_and_run() {
    let repo = committed_repo(&[("README.md", "hello\n")]);
    let root = repo.path();
    assert!(managers(root, hermetic_git).unwrap().is_empty());
    let installed = install(root, hermetic_git).unwrap();
    assert_eq!(installed.written, HOOKS);
    assert!(installed.pointed);
    let common = git_output(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    assert_eq!(installed.dir, Path::new(&common).join("malefica/hooks"));
    for name in HOOKS {
        let path = installed.dir.join(name);
        assert_eq!(fs::read_to_string(&path).unwrap(), script(name));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }
    for status in hook_status(root, hermetic_git).unwrap() {
        assert_eq!(status.state, HookState::Active, "{}", status.name);
    }
    // Installed, Malefica's own directory is not a manager, and a second install
    // changes nothing.
    assert!(managers(root, hermetic_git).unwrap().is_empty());
    let again = install(root, hermetic_git).unwrap();
    assert!(again.written.is_empty() && !again.pointed, "{again:?}");
}

#[test]
fn a_changed_or_unexecutable_script_is_rewritten_and_a_link_is_refused() {
    let repo = committed_repo(&[("README.md", "hello\n")]);
    let root = repo.path();
    let installed = install(root, hermetic_git).unwrap();
    fs::write(installed.dir.join("pre-commit"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(
        installed.dir.join("commit-msg"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let again = install(root, hermetic_git).unwrap();
    assert_eq!(again.written, ["pre-commit", "commit-msg"]);
    let elsewhere = tempfile::tempdir().unwrap();
    let target = elsewhere.path().join("target");
    fs::write(&target, "keep\n").unwrap();
    fs::remove_file(installed.dir.join("pre-push")).unwrap();
    symlink(&target, installed.dir.join("pre-push")).unwrap();
    let error = install(root, hermetic_git).unwrap_err();
    assert!(
        matches!(error, HookInstallError::NotRegular { .. }),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), "keep\n");
}

#[test]
fn the_script_runs_malefica_and_refuses_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pre-commit");
    fs::write(&path, script("pre-commit")).unwrap();
    let output = Command::new("/bin/sh")
        .arg(&path)
        .env("PATH", dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("Malefica is not on PATH, so its pre-commit hook cannot run"),
        "{output:?}"
    );
    let bin = dir.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let fake = bin.join("malefica");
    fs::write(&fake, "#!/bin/sh\necho \"called $*\"\nexit 3\n").unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new("/bin/sh")
        .args([path.to_str().unwrap(), "a file"])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "called hook pre-commit a file\n"
    );
}

#[test]
fn each_named_manager_is_found_and_owns_the_hooks() {
    for (file, manager) in [
        (".husky/pre-commit", Manager::Husky),
        (
            ".lefthook.yml",
            Manager::Lefthook {
                file: ".lefthook.yml",
            },
        ),
        (".pre-commit-config.yaml", Manager::PreCommit),
    ] {
        let repo = committed_repo(&[(file, "x\n")]);
        // The hook a manager installs is the manager's, not a second manager.
        fs::write(repo.path().join(".git/hooks/pre-commit"), "#!/bin/sh\n").unwrap();
        assert_eq!(
            managers(repo.path(), hermetic_git).unwrap(),
            [manager],
            "{file}"
        );
    }
}

#[test]
fn another_hook_directory_or_hooks_in_gits_own_directory_are_managers() {
    let repo = committed_repo(&[("README.md", "hello\n")]);
    let root = repo.path();
    fs::write(root.join(".git/hooks/pre-commit"), "#!/bin/sh\n").unwrap();
    fs::write(root.join(".git/hooks/applypatch-msg.sample"), "#!/bin/sh\n").unwrap();
    assert_eq!(
        managers(root, hermetic_git).unwrap(),
        [Manager::GitHooks {
            dir: root.join(".git/hooks").canonicalize().unwrap(),
            hooks: vec!["pre-commit".to_string()],
        }]
    );
    git(root, &["config", "core.hooksPath", "tools/hooks"]);
    assert_eq!(
        managers(root, hermetic_git).unwrap(),
        [Manager::HooksPath {
            dir: root.join("tools/hooks"),
        }]
    );
}

#[test]
fn the_lines_for_each_manager_name_every_missing_hook() {
    let husky = manager_lines(&Manager::Husky, &["commit-msg", "pre-push"]);
    assert_eq!(husky.place, "in each file under `.husky/`, add its line");
    assert_eq!(
        husky.lines,
        [
            ".husky/commit-msg: malefica hook commit-msg \"$1\"",
            ".husky/pre-push: malefica hook pre-push \"$@\"",
        ]
    );
    assert!(husky.notes.is_empty());
    let dir = PathBuf::from("/repo/tools/hooks");
    let plain = manager_lines(&Manager::HooksPath { dir }, &["post-commit", "pre-push"]);
    assert_eq!(
        plain.place,
        "in each hook script in /repo/tools/hooks, add its line"
    );
    assert_eq!(
        plain.lines[0],
        "post-commit: malefica hook post-commit || exit $?"
    );
    assert!(plain.notes[0].contains("reads the refs git is pushing from standard input"));
    let quiet = manager_lines(
        &Manager::GitHooks {
            dir: PathBuf::from("/g"),
            hooks: vec!["pre-commit".to_string()],
        },
        &["pre-commit"],
    );
    assert!(quiet.notes.is_empty());
    let lefthook = manager_lines(
        &Manager::Lefthook {
            file: "lefthook.yml",
        },
        &HOOKS,
    );
    assert_eq!(lefthook.place, "in `lefthook.yml`, add");
    let yaml = lefthook.lines.join("\n");
    for line in [
        "run: malefica hook pre-commit",
        "run: malefica hook commit-msg {1}",
        "run: malefica hook post-commit",
        "run: malefica hook pre-push {1} {2}\n      use_stdin: true",
    ] {
        assert!(yaml.contains(line), "{line}: {yaml}");
    }
    assert_eq!(
        lefthook.notes,
        ["Then run `lefthook install`, so lefthook installs these hooks."]
    );
    let pre_commit = manager_lines(&Manager::PreCommit, &HOOKS);
    assert_eq!(
        pre_commit.place,
        "in `.pre-commit-config.yaml`, add under `repos:`"
    );
    let yaml = pre_commit.lines.join("\n");
    for line in [
        "      - id: malefica-pre-commit\n        name: malefica pre-commit\n        entry: malefica hook pre-commit\n        language: system\n        pass_filenames: false\n        always_run: true\n        stages: [pre-commit]",
        "      - id: malefica-commit-msg\n        name: malefica commit-msg\n        entry: malefica hook commit-msg\n        language: system\n        stages: [commit-msg]",
        "entry: sh -c 'exec malefica hook pre-push --to \"${PRE_COMMIT_TO_REF:-$PRE_COMMIT_LOCAL_BRANCH}\" ${PRE_COMMIT_FROM_REF:+--from \"$PRE_COMMIT_FROM_REF\"}'",
    ] {
        assert!(yaml.contains(line), "{line}: {yaml}");
    }
    assert_eq!(
        pre_commit.notes[0],
        "Then run `pre-commit install --hook-type pre-commit --hook-type commit-msg --hook-type post-commit --hook-type pre-push`, so the framework installs these stages."
    );
    assert!(pre_commit.notes[1].contains("push one branch at a time"));
    let without_push = manager_lines(&Manager::PreCommit, &["pre-commit"]);
    assert_eq!(without_push.notes.len(), 1);
    for manager in [
        Manager::Husky,
        Manager::PreCommit,
        Manager::Lefthook {
            file: "lefthook.yml",
        },
        Manager::HooksPath {
            dir: PathBuf::from("/h"),
        },
        Manager::GitHooks {
            dir: PathBuf::from("/g"),
            hooks: vec!["pre-commit".to_string()],
        },
    ] {
        assert!(!manager.describe().is_empty());
    }
}

#[test]
fn git_failures_are_reported_with_the_command() {
    let repo = committed_repo(&[("README.md", "hello\n")]);
    let dir = tempfile::tempdir().unwrap();
    let broken = faulty_git(dir.path(), "config", "config", "echo broken >&2; exit 3");
    let error = managers(repo.path(), script_git(&broken)).unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("`git config --type=path --get core.hooksPath` failed in"),
        "{error}"
    );
    let error = install(repo.path(), script_git(&broken)).unwrap_err();
    assert!(error.to_string().contains("broken"), "{error}");
    let lost = faulty_git(dir.path(), "rev-parse", "rev-parse", "exit 128");
    assert!(managers(repo.path(), script_git(&lost)).is_err());
}

#[test]
fn a_hook_directory_that_cannot_be_made_read_or_written_is_reported() {
    let repo = committed_repo(&[("README.md", "hello\n")]);
    let root = repo.path();
    fs::write(root.join(".git/malefica"), "not a directory\n").unwrap();
    let error = install(root, hermetic_git).unwrap_err();
    assert!(error.to_string().starts_with("cannot create "), "{error}");
    fs::remove_file(root.join(".git/malefica")).unwrap();

    let installed = install(root, hermetic_git).unwrap();
    let script_path = installed.dir.join("pre-commit");
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o000)).unwrap();
    let unreadable = install(root, hermetic_git);
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        unreadable
            .unwrap_err()
            .to_string()
            .starts_with("cannot read "),
        "a script Malefica cannot read is reported"
    );

    fs::write(&script_path, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&installed.dir, fs::Permissions::from_mode(0o500)).unwrap();
    let unwritable = install(root, hermetic_git);
    fs::set_permissions(&installed.dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        unwritable
            .unwrap_err()
            .to_string()
            .starts_with("cannot create "),
        "a directory Malefica cannot write is reported"
    );
}

#[test]
fn gits_hook_directory_that_cannot_be_listed_is_reported() {
    let repo = committed_repo(&[("README.md", "hello\n")]);
    let hooks = repo.path().join(".git/hooks");
    fs::set_permissions(&hooks, fs::Permissions::from_mode(0o000)).unwrap();
    let result = managers(repo.path(), hermetic_git);
    fs::set_permissions(&hooks, fs::Permissions::from_mode(0o755)).unwrap();
    let error = result.unwrap_err();
    assert!(error.to_string().starts_with("cannot list "), "{error}");
    fs::remove_dir_all(&hooks).unwrap();
    assert!(managers(repo.path(), hermetic_git).unwrap().is_empty());
}

#[test]
fn a_git_that_cannot_name_its_directory_stops_the_install() {
    let repo = committed_repo(&[("README.md", "hello\n")]);
    let dir = tempfile::tempdir().unwrap();
    let lost = faulty_git(
        dir.path(),
        "rev-parse",
        "rev-parse",
        "echo lost >&2; exit 128",
    );
    let error = install(repo.path(), script_git(&lost)).unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("`git rev-parse --git-common-dir` failed in"),
        "{error}"
    );
}
