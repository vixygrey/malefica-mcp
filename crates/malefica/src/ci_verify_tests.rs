//! Tests for `ci verify`, with real commands and git.

use std::process::Command;

use super::*;
use crate::gate_diagnostics::DiagnosticExcerpt;
use crate::test_git::{committed_repo, git, git_output, hermetic_git, write};
use crate::test_project::gates;

/// The environment the commands get in these tests: PATH, a private HOME, and a
/// variable no allowlist names, so a test can see it is left out.
fn lookup(name: &str) -> Option<OsString> {
    match name {
        "PATH" => Some(OsString::from(
            "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin",
        )),
        "HOME" => Some(OsString::from("/nonexistent-home")),
        "MALEFICA_TEST_UNLISTED" => Some(OsString::from("leaked")),
        _ => None,
    }
}

fn gates_file(verify: &[(&str, &str)]) -> String {
    gates(verify, "true {name}")
}

/// A repository whose one commit holds `gates.toml` with `verify`, and its commit ID.
fn repo(verify: &[(&str, &str)]) -> (tempfile::TempDir, String) {
    let repo = committed_repo(&[(".malefica/config/gates.toml", &gates_file(verify))]);
    let head = git_output(repo.path(), &["rev-parse", "HEAD"]);
    (repo, head)
}

fn run(root: &Path, base: &str) -> Result<CiVerdict, CiVerifyError> {
    verify(root, base, hermetic_git, lookup, &Cancel::new())
}

fn ran(verdict: &CiVerdict) -> (&[GateReceipt], &[Failure]) {
    match verdict {
        CiVerdict::Ran {
            receipts, failures, ..
        } => (receipts, failures),
        CiVerdict::Adoption { .. } => panic!("expected a run, got {verdict:?}"),
    }
}

#[test]
fn passing_commands_all_run_and_pass() {
    let (repo, base) = repo(&[("test", "true"), ("lint", "exit 0")]);
    let verdict = run(repo.path(), &base).unwrap();
    assert!(verdict.passed());
    let (receipts, failures) = ran(&verdict);
    let names: Vec<&str> = receipts.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["test", "lint"]);
    assert!(receipts.iter().all(|r| r.exit_code == Some(0)));
    assert!(failures.is_empty());
    let report = verdict.report().unwrap();
    assert!(
        report.starts_with("# Malefica verify commands passed\n"),
        "{report}"
    );
    assert!(report.contains(&format!("at base {base} ran")), "{report}");
    assert!(report.contains("- `test`: pass (exited 0, "), "{report}");
}

#[test]
fn every_command_runs_after_one_fails_and_its_error_output_is_reported() {
    let (repo, base) = repo(&[
        ("test", "echo the assertion failed >&2; exit 3"),
        ("lint", "true"),
    ]);
    let verdict = run(repo.path(), &base).unwrap();
    assert!(!verdict.passed());
    let (receipts, failures) = ran(&verdict);
    assert_eq!(receipts.len(), 2);
    assert_eq!(receipts[0].status, GateStatus::Failure);
    assert_eq!(receipts[0].exit_code, Some(3));
    assert_eq!(receipts[1].status, GateStatus::Pass);
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].name, "test");
    let report = verdict.report().unwrap();
    assert!(
        report.starts_with("# Malefica verify commands failed\n"),
        "{report}"
    );
    assert!(report.contains("- `test`: failure (exited 3, "), "{report}");
    assert!(
        report.contains("## `test` wrote to standard error\n\n```text\nthe assertion failed\n```"),
        "{report}"
    );
}

#[test]
fn a_command_that_outlives_its_timeout_is_stopped_and_fails() {
    let gates_toml = "version = 1\n[[verify.command]]\nname = \"slow\"\nrun = \"sleep 30\"\ntimeout = \"1s\"\n[test]\ntemplate = \"true {name}\"\n";
    let repo = committed_repo(&[(".malefica/config/gates.toml", gates_toml)]);
    let base = git_output(repo.path(), &["rev-parse", "HEAD"]);
    let verdict = run(repo.path(), &base).unwrap();
    assert!(!verdict.passed());
    let (receipts, _) = ran(&verdict);
    assert_eq!(receipts[0].status, GateStatus::Timeout);
    assert_eq!(receipts[0].exit_code, None);
    assert!(
        verdict
            .report()
            .unwrap()
            .contains("- `slow`: timeout (timed out and was stopped, "),
    );
}

#[test]
fn commands_run_on_the_checkout_under_the_base_s_settings() {
    // The base runs `test -f src/new.rs`; the checkout adds the file and changes the
    // command to one that would fail. The base's command runs, on the checkout's files.
    let (repo, base) = repo(&[("test", "test -f src/new.rs")]);
    write(repo.path(), "src/new.rs", "fn new() {}\n");
    write(
        repo.path(),
        ".malefica/config/gates.toml",
        &gates_file(&[("test", "false")]),
    );
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "feat: head"]);
    let verdict = run(repo.path(), &base).unwrap();
    assert!(verdict.passed(), "{verdict:?}");
}

#[test]
fn a_base_given_by_name_is_resolved_to_its_commit() {
    let (repo, base) = repo(&[("test", "true")]);
    let verdict = run(repo.path(), "main").unwrap();
    assert!(matches!(&verdict, CiVerdict::Ran { base: found, .. } if found.as_str() == base));
}

#[test]
fn only_the_allowlisted_environment_reaches_the_commands() {
    let (repo, base) = repo(&[(
        "test",
        "test -z \\\"$MALEFICA_TEST_UNLISTED\\\" && test -n \\\"$PATH\\\"",
    )]);
    let verdict = run(repo.path(), &base).unwrap();
    assert!(verdict.passed(), "{verdict:?}");
}

#[test]
fn a_base_without_settings_is_an_adoption_and_runs_nothing() {
    let repo = committed_repo(&[("src/lib.rs", "fn a() {}\n")]);
    let base = git_output(repo.path(), &["rev-parse", "HEAD"]);
    let verdict = run(repo.path(), &base).unwrap();
    assert!(matches!(&verdict, CiVerdict::Adoption { base: found } if found.as_str() == base));
    assert!(verdict.passed());
    let report = verdict.report().unwrap();
    assert!(
        report.starts_with("# Malefica verify commands: none at the base\n"),
        "{report}"
    );
    assert!(report.contains(&format!(
        "The base commit {base} has no `.malefica/config/`"
    )));
    assert!(report.contains("`malefica check-pr`"));
}

#[test]
fn settings_the_base_cannot_use_are_an_error() {
    let invalid = committed_repo(&[(".malefica/config/gates.toml", "version = 2\n")]);
    let base = git_output(invalid.path(), &["rev-parse", "HEAD"]);
    let error = run(invalid.path(), &base).unwrap_err();
    assert!(
        matches!(error, CiVerifyError::BaseSettings { .. }),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .starts_with("the base's settings cannot be used: .malefica/config/"),
        "{error}"
    );
    assert!(error.to_string().ends_with("so fix them there"), "{error}");

    let no_gates = committed_repo(&[(".malefica/config/rules.toml", "version = 1\n")]);
    let base = git_output(no_gates.path(), &["rev-parse", "HEAD"]);
    let error = run(no_gates.path(), &base).unwrap_err();
    assert!(error.to_string().contains("has no gates.toml"), "{error}");

    let bad_rules = committed_repo(&[
        (
            ".malefica/config/gates.toml",
            &gates_file(&[("test", "true")]),
        ),
        (".malefica/config/rules.toml", "version = 9\n"),
    ]);
    let base = git_output(bad_rules.path(), &["rev-parse", "HEAD"]);
    let error = run(bad_rules.path(), &base).unwrap_err();
    assert!(
        matches!(error, CiVerifyError::BaseSettings { .. }),
        "{error}"
    );
}

#[test]
fn a_spec_that_is_not_a_commit_is_refused_before_anything_runs() {
    let (repo, _) = repo(&[("test", "true")]);
    let tree = git_output(repo.path(), &["rev-parse", "HEAD^{tree}"]);
    for spec in ["", "-h", "--all", "no-such-branch", &"0".repeat(40), &tree] {
        let error = run(repo.path(), spec).unwrap_err();
        assert!(
            matches!(&error, CiVerifyError::UnknownCommit { spec: given } if given == spec),
            "{spec}: {error}"
        );
        assert!(
            error
                .to_string()
                .ends_with("fetch the base branch, then pass the base's commit ID"),
            "{error}"
        );
    }
}

#[test]
fn git_that_cannot_start_is_an_error() {
    let (repo, base) = repo(&[("test", "true")]);
    let error = verify(
        repo.path(),
        &base,
        || Command::new("/nonexistent/git"),
        lookup,
        &Cancel::new(),
    )
    .unwrap_err();
    assert!(matches!(error, CiVerifyError::Git { .. }), "{error}");
    assert!(
        error
            .to_string()
            .contains("check that git is installed and on PATH"),
        "{error}"
    );
}

#[test]
fn a_run_stopped_from_outside_is_an_error_not_a_result() {
    let (repo, base) = repo(&[("test", "true")]);
    let cancel = Cancel::new();
    cancel.cancel();
    let error = verify(repo.path(), &base, hermetic_git, lookup, &cancel).unwrap_err();
    assert!(
        matches!(&error, CiVerifyError::Run { name, source: RunError::Cancelled } if name == "test"),
        "{error}"
    );
    assert!(
        error.to_string().starts_with("verify command `test`: "),
        "{error}"
    );
}

fn receipt(name: &str, status: GateStatus, exit_code: Option<i32>) -> GateReceipt {
    GateReceipt {
        name: name.to_string(),
        status,
        expectation: GateExpectation::Zero,
        exit_code,
        duration_ms: 5,
        waited_ms: 0,
        command: crate::record_hash::Sha256Digest::parse(&"e".repeat(64)).unwrap(),
    }
}

fn failure(name: &str, text: &str, truncated: bool, excerpt_truncated: bool) -> Failure {
    Failure {
        name: name.to_string(),
        diagnostic: DiagnosticExcerpt {
            text: text.to_string(),
            truncated: excerpt_truncated,
            captured_bytes: text.len(),
            returned_bytes: text.len(),
        },
        truncated,
    }
}

#[test]
fn a_command_a_signal_ended_is_reported_as_such() {
    let base = ObjectId::parse(&"a".repeat(40)).unwrap();
    let verdict = CiVerdict::Ran {
        base,
        receipts: vec![receipt("test", GateStatus::Failure, None)],
        failures: vec![failure("test", "", false, false)],
    };
    assert!(
        verdict
            .report()
            .unwrap()
            .contains("- `test`: failure (was ended by a signal, 5 ms)")
    );
}

#[test]
fn output_with_backticks_cannot_end_its_fence() {
    let base = ObjectId::parse(&"a".repeat(40)).unwrap();
    let verdict = CiVerdict::Ran {
        base,
        receipts: vec![receipt("test", GateStatus::Failure, Some(1))],
        failures: vec![failure("test", "a ```` b\n", false, false)],
    };
    let report = verdict.report().unwrap();
    assert!(report.contains("\n`````text\na ```` b\n`````"), "{report}");
    assert_eq!(fence_for("no backticks"), "```");
    assert_eq!(fence_for("`a` ``b``"), "```");
    assert_eq!(fence_for("````"), "`````");
}

#[test]
fn output_cut_before_the_excerpt_says_so_once() {
    let base = ObjectId::parse(&"a".repeat(40)).unwrap();
    let note = "The output was cut; run the command yourself for all of it.";
    let report = |truncated, excerpt_truncated| {
        CiVerdict::Ran {
            base: base.clone(),
            receipts: vec![receipt("test", GateStatus::Failure, Some(1))],
            failures: vec![failure("test", "x\n", truncated, excerpt_truncated)],
        }
        .report()
        .unwrap()
    };
    assert!(report(true, false).contains(note));
    // The excerpt already marks its own cut, so the note is not repeated.
    assert!(!report(true, true).contains(note));
    assert!(!report(false, false).contains(note));
}
