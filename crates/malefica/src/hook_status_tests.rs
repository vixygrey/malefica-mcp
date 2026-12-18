//! Tests for the hook status, with real git repositories and hook files.

use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::test_git::{committed_repo, git, hermetic_git, write};

fn script(path: &Path, body: &str, executable: bool) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    let mode = if executable { 0o755 } else { 0o644 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn state_of(root: &Path, name: &str) -> HookState {
    hook_status(root, hermetic_git)
        .unwrap()
        .into_iter()
        .find(|status| status.name == name)
        .unwrap()
        .state
}

fn calls(name: &str) -> String {
    format!("#!/bin/sh\nexec malefica hook {name} \"$@\"\n")
}

#[test]
fn with_no_hooks_every_one_is_missing_and_says_what_is_lost() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let statuses = hook_status(repo.path(), hermetic_git).unwrap();
    assert_eq!(
        statuses.iter().map(|s| s.name).collect::<Vec<_>>(),
        ["pre-commit", "commit-msg", "post-commit", "pre-push"]
    );
    assert!(
        statuses
            .iter()
            .all(|s| s.state == HookState::Missing && !s.runs())
    );
    let warning = statuses[0].warning().unwrap();
    assert_eq!(
        warning,
        "Malefica's pre-commit hook does not run here, so commits are not checked and carry no evidence slice; run `malefica init`, which installs it or says what to add to your hook manager"
    );
    for status in &statuses[1..] {
        let warning = status.warning().unwrap();
        assert!(
            warning.starts_with(&format!(
                "Malefica's {} hook does not run here",
                status.name
            )) && warning.ends_with(
                "run `malefica init`, which installs it or says what to add to your hook manager"
            ),
            "{warning}"
        );
    }
}

#[test]
fn hooks_installed_where_init_puts_them_are_active_once_git_runs_them_from_there() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let dir = hooks_dir(repo.path(), hermetic_git).unwrap();
    assert!(dir.ends_with(".git/malefica/hooks"), "{}", dir.display());
    for name in HOOKS {
        script(&dir.join(name), &calls(name), true);
    }
    let inactive = state_of(repo.path(), "pre-commit");
    assert!(
        matches!(&inactive, HookState::Inactive { reason } if reason.contains("is installed in") && reason.contains("but git runs hooks from")),
        "{inactive:?}"
    );
    git(
        repo.path(),
        &["config", "core.hooksPath", dir.to_str().unwrap()],
    );
    let statuses = hook_status(repo.path(), hermetic_git).unwrap();
    assert!(
        statuses.iter().all(|s| s.state == HookState::Active),
        "{statuses:?}"
    );
    assert!(statuses.iter().all(|s| s.warning().is_none()));
}

#[test]
fn every_worktree_shares_the_hooks() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let dir = hooks_dir(repo.path(), hermetic_git).unwrap();
    script(&dir.join("pre-commit"), &calls("pre-commit"), true);
    git(
        repo.path(),
        &["config", "core.hooksPath", dir.to_str().unwrap()],
    );
    let other = tempfile::tempdir().unwrap();
    let worktree = other.path().join("wt");
    git(
        repo.path(),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "wt",
            worktree.to_str().unwrap(),
        ],
    );
    assert_eq!(hooks_dir(&worktree, hermetic_git).unwrap(), dir);
    assert_eq!(state_of(&worktree, "pre-commit"), HookState::Active);
}

#[test]
fn a_plain_git_hook_that_calls_malefica_is_active_unless_it_cannot_run() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let hook = repo.path().join(".git/hooks/commit-msg");
    script(&hook, &calls("commit-msg"), false);
    assert!(
        matches!(state_of(repo.path(), "commit-msg"), HookState::Inactive { reason } if reason.ends_with("calls it, but is not executable")),
    );
    script(&hook, &calls("commit-msg"), true);
    assert_eq!(state_of(repo.path(), "commit-msg"), HookState::Active);
    // A hook that runs something else does not count.
    script(&hook, "#!/bin/sh\nexit 0\n", true);
    assert_eq!(state_of(repo.path(), "commit-msg"), HookState::Missing);
}

#[test]
fn a_manager_that_calls_malefica_counts_while_git_runs_the_manager() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    // husky: git runs `.husky/_/<hook>`, which runs `.husky/<hook>`.
    write(
        repo.path(),
        ".husky/pre-commit",
        "malefica hook pre-commit\n",
    );
    assert!(
        matches!(state_of(repo.path(), "pre-commit"), HookState::Inactive { reason } if reason.contains("the husky configuration calls it, but git has no pre-commit hook")),
    );
    script(
        &repo.path().join(".husky/_/pre-commit"),
        "#!/bin/sh\n. \"$(dirname \"$0\")/h\"\n",
        true,
    );
    git(repo.path(), &["config", "core.hooksPath", ".husky/_"]);
    assert_eq!(
        state_of(repo.path(), "pre-commit"),
        HookState::ThroughManager { manager: "husky" }
    );

    // The pre-commit framework: git runs its script, which reads the configuration.
    let repo = committed_repo(&[("a.txt", "a\n")]);
    write(
        repo.path(),
        ".pre-commit-config.yaml",
        "repos:\n  - repo: local\n    hooks:\n      - id: malefica\n        entry: malefica hook pre-push --to \"$PRE_COMMIT_TO_REF\"\n        stages: [pre-push]\n",
    );
    script(
        &repo.path().join(".git/hooks/pre-push"),
        "#!/bin/sh\nexec pre-commit hook-impl\n",
        true,
    );
    assert_eq!(
        state_of(repo.path(), "pre-push"),
        HookState::ThroughManager {
            manager: "pre-commit"
        }
    );

    // lefthook reads any of its configuration files.
    let repo = committed_repo(&[("a.txt", "a\n")]);
    write(
        repo.path(),
        ".lefthook.yml",
        "post-commit:\n  commands:\n    malefica:\n      run: malefica hook post-commit\n",
    );
    script(
        &repo.path().join(".git/hooks/post-commit"),
        "#!/bin/sh\nexec lefthook run post-commit\n",
        true,
    );
    assert_eq!(
        state_of(repo.path(), "post-commit"),
        HookState::ThroughManager {
            manager: "lefthook"
        }
    );
    let status = HookStatus {
        name: "post-commit",
        state: HookState::ThroughManager {
            manager: "lefthook",
        },
    };
    assert!(status.runs() && status.warning().is_none());
}

#[test]
fn an_inactive_hook_s_warning_says_why() {
    let status = HookStatus {
        name: "pre-push",
        state: HookState::Inactive {
            reason: "it is installed in a, but git runs hooks from b".to_string(),
        },
    };
    assert_eq!(
        status.warning().unwrap(),
        "Malefica's pre-push hook does not run here (it is installed in a, but git runs hooks from b), so pushes are not checked before they leave the machine; run `malefica init`, which installs it or says what to add to your hook manager"
    );
}

#[test]
fn git_that_fails_or_cannot_start_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let error = hook_status(dir.path(), hermetic_git).unwrap_err();
    assert!(error.to_string().contains("`git rev-parse"), "{error}");
    let repo = committed_repo(&[("a.txt", "a\n")]);
    assert!(hook_status(repo.path(), || Command::new("/nonexistent/git")).is_err());
    assert!(hooks_dir(repo.path(), || Command::new("/nonexistent/git")).is_err());
}
