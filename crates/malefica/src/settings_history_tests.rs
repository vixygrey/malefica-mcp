//! Tests for signed settings on the way to a new base, with real git and SSH keys.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::*;
use crate::settings_signature::tests::{commit, ssh_key};
use crate::test_git::{git, hermetic_git, write};

const GATES: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"true {name}\"\n";
const SIGNED: &str = "version = 1\n[settings]\nsigned_by = \".malefica/config/allowed_signers\"\n";
const UNSIGNED: &str = "version = 1\n";

struct History {
    repo: TempDir,
    _keys: TempDir,
    approved: PathBuf,
    other: PathBuf,
    approved_line: String,
    other_line: String,
}

impl History {
    /// A repository whose first commit holds settings with `rules` and the approved
    /// key in the allowed-signers file.
    fn new(rules: &str) -> (Self, ObjectId) {
        let repo = TempDir::new().unwrap();
        git(repo.path(), &["init", "-q", "-b", "main"]);
        let keys = TempDir::new().unwrap();
        let (approved, approved_line) = ssh_key(keys.path(), "approved");
        let (other, other_line) = ssh_key(keys.path(), "other");
        let history = Self {
            repo,
            _keys: keys,
            approved,
            other,
            approved_line,
            other_line,
        };
        history.write(".malefica/config/gates.toml", GATES);
        history.write(".malefica/config/rules.toml", rules);
        let signers = format!("{}\n", history.approved_line);
        history.write(".malefica/config/allowed_signers", &signers);
        let base = commit(history.root(), "chore: configure malefica", None);
        (history, base)
    }

    fn root(&self) -> &Path {
        self.repo.path()
    }

    fn write(&self, path: &str, body: &str) {
        write(self.root(), path, body);
    }

    fn problems(&self, from: &ObjectId, to: &ObjectId) -> Vec<String> {
        unsigned_settings_commits(self.root(), from, to, &hermetic_git).unwrap()
    }
}

#[test]
fn settings_commits_signed_by_an_approved_key_pass() {
    let (history, base) = History::new(SIGNED);
    history.write(
        ".malefica/config/gates.toml",
        &GATES.replace("true\"\n[test]", "true \"\n[test]"),
    );
    let signed = commit(
        history.root(),
        "chore: change a command",
        Some(&history.approved),
    );
    assert!(history.problems(&base, &signed).is_empty());
}

#[test]
fn code_commits_need_no_signature() {
    let (history, base) = History::new(SIGNED);
    history.write("src/lib.rs", "fn a() {}\n");
    let code = commit(history.root(), "feat: a", None);
    assert!(history.problems(&base, &code).is_empty());
}

#[test]
fn an_unsigned_or_wrongly_signed_settings_commit_is_named() {
    let (history, base) = History::new(SIGNED);
    history.write(".malefica/config/gates.toml", &format!("{GATES}\n"));
    let unsigned = commit(history.root(), "chore: unsigned", None);
    history.write(".malefica/config/gates.toml", &format!("{GATES}\n\n"));
    let other = commit(history.root(), "chore: another key", Some(&history.other));
    let problems = history.problems(&base, &other);
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert_eq!(
        problems[0],
        format!(
            "settings commit {unsigned} is not signed, and its parent's settings require a key .malefica/config/allowed_signers lists"
        )
    );
    assert!(
        problems[1].starts_with(&format!(
            "settings commit {other} has a signature git did not verify against .malefica/config/allowed_signers ("
        )),
        "{}",
        problems[1]
    );
}

#[test]
fn a_commit_cannot_add_the_key_that_signs_it() {
    let (history, base) = History::new(SIGNED);
    let both = format!("{}\n{}\n", history.approved_line, history.other_line);
    history.write(".malefica/config/allowed_signers", &both);
    let added = commit(history.root(), "chore: add a key", Some(&history.other));
    assert_eq!(history.problems(&base, &added).len(), 1);
    // Once an approved key made the change, the new key counts for the next one.
    let (history, base) = History::new(SIGNED);
    let both = format!("{}\n{}\n", history.approved_line, history.other_line);
    history.write(".malefica/config/allowed_signers", &both);
    commit(history.root(), "chore: add a key", Some(&history.approved));
    history.write(".malefica/config/gates.toml", &format!("{GATES}\n"));
    let next = commit(history.root(), "chore: change", Some(&history.other));
    assert!(history.problems(&base, &next).is_empty());
}

#[test]
fn turning_signatures_off_must_be_signed_and_turning_them_on_need_not_be() {
    let (history, base) = History::new(SIGNED);
    history.write(".malefica/config/rules.toml", UNSIGNED);
    let off = commit(history.root(), "chore: stop signing", None);
    assert_eq!(history.problems(&base, &off).len(), 1);

    let (history, base) = History::new(UNSIGNED);
    history.write(".malefica/config/rules.toml", SIGNED);
    let on = commit(history.root(), "chore: start signing", None);
    assert!(history.problems(&base, &on).is_empty());
    // From then on, settings commits must be signed.
    history.write(".malefica/config/gates.toml", &format!("{GATES}\n"));
    let after = commit(history.root(), "chore: change", None);
    assert_eq!(history.problems(&base, &after).len(), 1);
}

#[test]
fn a_merge_that_brings_in_a_signed_change_needs_no_signature() {
    let (history, base) = History::new(SIGNED);
    git(history.root(), &["switch", "-q", "-c", "side"]);
    history.write(".malefica/config/gates.toml", &format!("{GATES}\n"));
    commit(
        history.root(),
        "chore: signed change",
        Some(&history.approved),
    );
    git(history.root(), &["switch", "-q", "main"]);
    history.write("src/lib.rs", "fn a() {}\n");
    commit(history.root(), "feat: a", None);
    git(
        history.root(),
        &["merge", "-q", "--no-ff", "-m", "Merge side", "side"],
    );
    let merge = ObjectId::parse(&crate::test_git::git_output(
        history.root(),
        &["rev-parse", "HEAD"],
    ))
    .unwrap();
    assert!(history.problems(&base, &merge).is_empty());
}

#[test]
fn a_commit_that_follows_unreadable_settings_cannot_be_decided() {
    let (history, base) = History::new(SIGNED);
    history.write(".malefica/config/rules.toml", "version = 9\n");
    commit(
        history.root(),
        "chore: break the rules",
        Some(&history.approved),
    );
    history.write(".malefica/config/rules.toml", SIGNED);
    let fixed = commit(
        history.root(),
        "chore: fix the rules",
        Some(&history.approved),
    );
    let problems = history.problems(&base, &fixed);
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].contains("follows settings that cannot be read"),
        "{}",
        problems[0]
    );
}

#[test]
fn settings_added_where_there_were_none_need_no_signature() {
    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    write(repo.path(), "README.md", "# demo\n");
    let base = commit(repo.path(), "docs: start", None);
    write(repo.path(), ".malefica/config/gates.toml", GATES);
    let adopted = commit(repo.path(), "chore: adopt malefica", None);
    assert!(
        unsigned_settings_commits(repo.path(), &base, &adopted, &hermetic_git)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn git_that_fails_is_an_error() {
    let (history, base) = History::new(SIGNED);
    let unknown = ObjectId::parse(&"f".repeat(40)).unwrap();
    let error =
        unsigned_settings_commits(history.root(), &base, &unknown, &hermetic_git).unwrap_err();
    assert!(matches!(error, HistoryError::Git { .. }), "{error}");
    assert!(error.to_string().starts_with("`git rev-list"), "{error}");
    let missing = || std::process::Command::new("/nonexistent/git");
    assert!(unsigned_settings_commits(history.root(), &base, &base, &missing).is_err());
}
