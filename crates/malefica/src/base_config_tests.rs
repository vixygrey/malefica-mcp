//! Tests for choosing the settings that apply, with real git.

use std::process::Command;

use tempfile::TempDir;

use super::*;
use crate::rules_config::RulesConfig;
use crate::test_git::{committed_repo, git, git_output, hermetic_git, write};

const GATES: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"cargo test\"\n[test]\ntemplate = \"cargo test {name}\"\n";
const LOOSER: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"true {name}\"\n";

fn head(root: &Path) -> String {
    git_output(root, &["rev-parse", "HEAD"])
}

fn commit_all(root: &Path, message: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

fn base(commit: &str) -> Base<'_> {
    Base::Ref {
        name: "origin/main",
        commit,
    }
}

#[test]
fn settings_come_from_the_base_and_name_it() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let root = repo.path();
    let commit = head(root);
    let settings = load(root, base(&commit), hermetic_git).unwrap();
    assert_eq!(
        settings.base.as_ref().map(ObjectId::as_str),
        Some(commit.as_str())
    );
    assert_eq!(settings.config.commit, commit);
    assert_eq!(settings.gates.verify()[0].run(), "cargo test");
    assert_eq!(settings.pending, Pending::None);
}

#[test]
fn without_rules_toml_every_rule_is_the_default() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let root = repo.path();
    let settings = load(root, base(&head(root)), hermetic_git).unwrap();
    assert_eq!(settings.rules, RulesConfig::default());
}

#[test]
fn rules_come_from_the_base_and_head_changes_are_pending() {
    let repo = committed_repo(&[
        (".malefica/config/gates.toml", GATES),
        (
            ".malefica/config/rules.toml",
            "version = 1\n[evidence]\ntime = \"full\"\n",
        ),
        (
            ".malefica/config/keys/allowed_signers",
            "t@e.st ssh-ed25519 AAAA\n",
        ),
    ]);
    let root = repo.path();
    let base_commit = head(root);
    write(
        root,
        ".malefica/config/rules.toml",
        "version = 1\n[evidence]\nshare = \"none\"\n",
    );
    commit_all(root, "chore: stop sharing");
    let settings = load(root, base(&base_commit), hermetic_git).unwrap();
    assert_eq!(
        settings.rules.evidence().time,
        crate::rules_config::Time::Full
    );
    assert_eq!(
        settings.rules.evidence().share,
        crate::rules_config::Share::Commit
    );
    assert_eq!(settings.pending, Pending::Differs);
}

#[test]
fn the_signers_file_must_be_committed_with_the_rules() {
    let rules = "version = 1\n[settings]\nsigned_by = \".malefica/config/keys/allowed_signers\"\n";
    let repo = committed_repo(&[
        (".malefica/config/gates.toml", GATES),
        (".malefica/config/rules.toml", rules),
    ]);
    let root = repo.path();
    let error = load(root, base(&head(root)), hermetic_git).unwrap_err();
    assert!(
        matches!(error, SettingsError::InvalidRules { .. }),
        "{error:?}"
    );
    // The file in the working tree does not count: only the commit does.
    write(
        root,
        ".malefica/config/keys/allowed_signers",
        "t@e.st ssh-ed25519 AAAA\n",
    );
    let error = load(root, base(&head(root)), hermetic_git).unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains(
            "names .malefica/config/keys/allowed_signers, which is not a file at the same commit"
        ),
        "{message}"
    );
    assert!(
        message.contains("It was read from `origin/main`"),
        "{message}"
    );
    commit_all(root, "chore: add the signers");
    let settings = load(root, base(&head(root)), hermetic_git).unwrap();
    assert_eq!(
        settings.rules.signed_by(),
        Some(".malefica/config/keys/allowed_signers")
    );
}

#[test]
fn invalid_rules_say_where_they_were_read_and_who_fixes_them() {
    let repo = committed_repo(&[
        (".malefica/config/gates.toml", GATES),
        (
            ".malefica/config/rules.toml",
            "version = 1\n[evidence]\nshare = \"all\"\n",
        ),
    ]);
    let root = repo.path();
    let commit = head(root);
    let message = load(root, base(&commit), hermetic_git)
        .unwrap_err()
        .to_string();
    assert!(
        message.starts_with(".malefica/config/rules.toml has 1 problem(s), so Malefica applies none of it: `evidence.share` is \"all\""),
        "{message}"
    );
    assert!(message.contains(&format!("(commit {commit})")), "{message}");
    assert!(
        message.ends_with("local changes to it are not applied until they merge"),
        "{message}"
    );
    let no_base = load(root, Base::NoBase, hermetic_git)
        .unwrap_err()
        .to_string();
    assert!(no_base.ends_with("fix it and commit the fix"), "{no_base}");
}

#[test]
fn a_settings_change_on_head_is_pending_and_never_applied() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let root = repo.path();
    let base_commit = head(root);
    write(root, ".malefica/config/gates.toml", LOOSER);
    commit_all(root, "chore: loosen the gates");
    let settings = load(root, base(&base_commit), hermetic_git).unwrap();
    assert_eq!(settings.gates.verify()[0].run(), "cargo test");
    assert_eq!(settings.pending, Pending::Differs);
}

#[test]
fn removing_the_settings_on_head_is_pending_too() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES), ("src/a.rs", "")]);
    let root = repo.path();
    let base_commit = head(root);
    git(root, &["rm", "-q", "-r", ".malefica"]);
    git(root, &["commit", "-q", "-m", "chore: drop malefica"]);
    let settings = load(root, base(&base_commit), hermetic_git).unwrap();
    assert_eq!(settings.pending, Pending::Differs);
}

#[test]
fn other_commits_on_head_leave_nothing_pending() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let root = repo.path();
    let base_commit = head(root);
    write(root, "src/lib.rs", "fn a() {}\n");
    commit_all(root, "feat: add code");
    let settings = load(root, base(&base_commit), hermetic_git).unwrap();
    assert_eq!(settings.pending, Pending::None);
}

#[test]
fn settings_on_head_that_cannot_be_read_are_pending_with_the_reason() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let root = repo.path();
    let base_commit = head(root);
    std::os::unix::fs::symlink("/etc/passwd", root.join(".malefica/config/link")).unwrap();
    commit_all(root, "chore: add a link");
    let settings = load(root, base(&base_commit), hermetic_git).unwrap();
    let Pending::Unreadable { reason } = &settings.pending else {
        panic!(
            "expected unreadable pending settings, got {:?}",
            settings.pending
        );
    };
    assert!(reason.contains("symbolic link"), "{reason}");
}

#[test]
fn uncommitted_settings_are_never_read() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let root = repo.path();
    write(root, ".malefica/config/gates.toml", LOOSER);
    let settings = load(root, base(&head(root)), hermetic_git).unwrap();
    assert_eq!(settings.gates.verify()[0].run(), "cargo test");
    assert_eq!(settings.pending, Pending::None);
}

#[test]
fn with_no_base_settings_come_from_head_and_nothing_is_pending() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let root = repo.path();
    write(root, ".malefica/config/gates.toml", LOOSER);
    commit_all(root, "chore: change the gates");
    let settings = load(root, Base::NoBase, hermetic_git).unwrap();
    assert_eq!(settings.base, None);
    assert_eq!(settings.config.commit, head(root));
    assert_eq!(settings.gates.verify()[0].run(), "true");
    assert_eq!(settings.pending, Pending::None);
}

#[test]
fn with_no_base_and_no_commits_the_message_says_to_commit() {
    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q"]);
    let error = load(repo.path(), Base::NoBase, hermetic_git).unwrap_err();
    assert!(matches!(error, SettingsError::NoCommits), "{error:?}");
    assert!(
        error
            .to_string()
            .contains("commit .malefica/config/gates.toml"),
        "{error}"
    );
}

#[test]
fn a_base_without_settings_is_not_configured_and_says_to_merge() {
    let repo = committed_repo(&[("src/lib.rs", "")]);
    let root = repo.path();
    let error = load(root, base(&head(root)), hermetic_git).unwrap_err();
    assert!(
        matches!(error, SettingsError::NotConfigured { .. }),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(
        message.starts_with("Malefica is not configured on `origin/main` (commit "),
        "{message}"
    );
    assert!(
        message.ends_with("merge the pull request that adds .malefica/config/, then fetch"),
        "{message}"
    );

    let error = load(root, Base::NoBase, hermetic_git).unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("Malefica is not configured on `HEAD`"),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .ends_with("commit the settings, then try again"),
        "{error}"
    );
}

#[test]
fn settings_without_gates_toml_are_refused() {
    let repo = committed_repo(&[(".malefica/config/rules.toml", "")]);
    let root = repo.path();
    let error = load(root, base(&head(root)), hermetic_git).unwrap_err();
    assert!(
        matches!(error, SettingsError::NoGatesFile { .. }),
        "{error:?}"
    );
    assert!(error.to_string().contains("has no gates.toml"), "{error}");
}

#[test]
fn an_invalid_gates_toml_on_the_base_says_where_it_was_read_and_who_fixes_it() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let root = repo.path();
    let commit = head(root);
    let error = load(root, base(&commit), hermetic_git).unwrap_err();
    let message = error.to_string();
    assert!(
        message.starts_with(
            ".malefica/config/gates.toml has 2 problem(s), so Malefica applies none of it: "
        ),
        "{message}"
    );
    assert!(
        message.contains(&format!(
            ". It was read from `origin/main` (commit {commit}); ask a maintainer to fix it"
        )),
        "{message}"
    );

    let error = load(root, Base::NoBase, hermetic_git).unwrap_err();
    assert!(
        error.to_string().ends_with("fix it and commit the fix"),
        "{error}"
    );
}

#[test]
fn an_unknown_base_commit_is_a_read_error() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let missing = "0".repeat(40);
    let error = load(repo.path(), base(&missing), hermetic_git).unwrap_err();
    assert!(
        matches!(
            error,
            SettingsError::Read(ConfigReadError::UnknownCommit { .. })
        ),
        "{error:?}"
    );
    assert!(error.to_string().contains("choose another base"), "{error}");
}

#[test]
fn git_failures_while_checking_head_are_errors_not_pending() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", GATES)]);
    let root = repo.path();
    let commit = head(root);
    // A git that works for reading the base, then fails for every later call.
    let calls = std::cell::Cell::new(0);
    let flaky = || {
        calls.set(calls.get() + 1);
        if calls.get() <= 4 {
            hermetic_git()
        } else {
            Command::new("malefica-no-such-git")
        }
    };
    let error = load(root, base(&commit), flaky).unwrap_err();
    // The base was read in full; the failure is the lookup of HEAD.
    let SettingsError::Read(ConfigReadError::GitSpawn { args, .. }) = &error else {
        panic!("expected git to fail to start, got {error:?}");
    };
    assert_eq!(args, "rev-parse --verify --quiet HEAD^{commit}");
}

#[test]
fn head_is_none_before_the_first_commit() {
    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q"]);
    assert_eq!(head_commit(repo.path(), hermetic_git).unwrap(), None);
    let repo = committed_repo(&[("a", "")]);
    assert_eq!(
        head_commit(repo.path(), hermetic_git).unwrap(),
        Some(head(repo.path()))
    );
}

#[test]
fn head_outside_a_repository_is_an_error() {
    let dir = TempDir::new().unwrap();
    let error = head_commit(dir.path(), hermetic_git).unwrap_err();
    assert!(
        matches!(error, ConfigReadError::GitFailed { .. }),
        "{error:?}"
    );
}
