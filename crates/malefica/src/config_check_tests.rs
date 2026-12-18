//! Tests for `check-config`, with real git, trust, and hook files.

use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::ci_install::{Pin, workflows};
use crate::record_entry::TrustSource;
use crate::record_store::Record;
use crate::repository_state::BaseChoice;
use crate::test_git::{git, hermetic_git, write};
use crate::test_project::{MAIN, Project, gates};

const SETTINGS: &str = ".malefica/config/gates.toml";

fn check(project: &Project) -> ConfigReport {
    check_config(
        project.root(),
        &project.fs,
        &project.store(),
        &project.record(),
        hermetic_git,
    )
    .unwrap()
}

fn texts(report: &ConfigReport) -> Vec<String> {
    report.lines.iter().map(|line| line.text.clone()).collect()
}

fn line<'a>(report: &'a ConfigReport, start: &str) -> &'a Line {
    report
        .lines
        .iter()
        .find(|line| line.text.starts_with(start))
        .unwrap_or_else(|| panic!("no line starts with {start:?}: {:#?}", texts(report)))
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

fn install_hooks(project: &Project) {
    for name in crate::hook_status::HOOKS {
        let path = project.root().join(".git/hooks").join(name);
        // It names the call, so it counts as active, and does nothing, so the tests'
        // own commits run it harmlessly.
        std::fs::write(&path, format!("#!/bin/sh\n: malefica hook {name}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A project with everything in place: settings, the workflows, and the ignore rule on
/// the base; the base chosen; its commands trusted; and every hook installed.
fn configured() -> Project {
    let pin = Pin {
        version: "1.2.3".to_string(),
        sha256: "0".repeat(64),
    };
    let [evidence, test] = workflows(&pin);
    let gates = gates(&[("test", "true"), ("lint", "true")], "true {name}");
    let project = Project::new(&[
        (SETTINGS, &gates),
        ("src/lib.rs", "fn a() {}\n"),
        (".gitignore", ".malefica/runtime/\n"),
        (evidence.path, &evidence.contents),
        (test.path, &test.contents),
    ]);
    project.choose_main();
    trust(&project);
    install_hooks(&project);
    project
}

#[test]
fn a_project_with_everything_in_place_passes() {
    let project = configured();
    let report = check(&project);
    assert!(report.passed(), "{:#?}", texts(&report));
    let base = line(&report, "base: `origin/main` at ");
    assert!(base.text.contains(", committed "), "{}", base.text);
    assert!(base.text.ends_with(" UTC"), "{}", base.text);
    assert_eq!(
        line(&report, "settings: ").text,
        "settings: verify commands `test`, `lint`, and a test template"
    );
    assert_eq!(
        line(&report, "trust: ").text,
        "trust: a person trusted these commands"
    );
    for name in crate::hook_status::HOOKS {
        assert!(line(&report, &format!("hook {name}: ")).ok);
    }
    assert!(line(&report, "ignore rule: ").ok);
    assert_eq!(
        line(
            &report,
            "workflow: `.github/workflows/malefica-evidence.yml`"
        )
        .text,
        "workflow: `.github/workflows/malefica-evidence.yml` on the base pins Malefica 1.2.3"
    );
    let rendered = report.render();
    assert!(rendered.starts_with("ok       base: "), "{rendered}");
    assert!(
        rendered.ends_with("Everything Malefica needs here is in place.\n"),
        "{rendered}"
    );
}

#[test]
fn a_fresh_project_reports_every_missing_piece_with_what_to_do() {
    let project = Project::new(&[("src/lib.rs", "fn a() {}\n")]);
    let report = check(&project);
    assert!(!report.passed());
    let base = line(&report, "base: ");
    assert!(
        !base.ok && base.text.contains("run `malefica trust` in a terminal"),
        "{}",
        base.text
    );
    // The base's line says to choose one, so the settings get no line of their own.
    assert!(
        !report
            .lines
            .iter()
            .any(|line| line.text.starts_with("settings: "))
    );
    assert!(!line(&report, "hook pre-commit: ").ok);
    let ignore = line(&report, "ignore rule: ");
    assert!(
        !ignore.ok
            && ignore
                .text
                .ends_with("add `.malefica/runtime/` to `.gitignore`")
    );
    let workflow = line(&report, "workflow: `.github/workflows/malefica-test.yml`");
    assert!(
        !workflow.ok
            && workflow.text.contains("is not on HEAD")
            && workflow.text.contains("run `malefica ci install`"),
        "{}",
        workflow.text
    );
    let rendered = report.render();
    assert!(rendered.starts_with("missing  base: "), "{rendered}");
    let missing = report.lines.iter().filter(|line| !line.ok).count();
    assert!(
        rendered.ends_with(&format!(
            "{missing} parts of the setup are missing; each line above says what to do.\n"
        )),
        "{rendered}"
    );
}

#[test]
fn a_base_with_no_settings_or_untrusted_commands_is_missing_them() {
    let project = Project::new(&[("src/lib.rs", "fn a() {}\n")]);
    project.choose_main();
    let report = check(&project);
    let settings = line(&report, "settings: ");
    assert_eq!(
        settings.text,
        "settings: the base has no `.malefica/config/`; commit `.malefica/config/gates.toml` and merge it into the base"
    );

    let project = Project::with_gates(&gates(&[("test", "true")], "true {name}"));
    project.choose_main();
    let report = check(&project);
    let trust = line(&report, "trust: ");
    assert!(
        !trust.ok && trust.text.ends_with("run `malefica trust` in a terminal"),
        "{}",
        trust.text
    );

    let project = Project::with_gates("version = 2\n");
    project.choose_main();
    let report = check(&project);
    assert!(!line(&report, "settings: ").ok);
}

#[test]
fn pending_settings_name_the_paths_they_would_move_out_of_implementation() {
    let project = configured();
    let moved = format!(
        "{}[files]\nother = [\"src/**\"]\n",
        gates(&[("test", "true"), ("lint", "true")], "true {name}")
    );
    write(project.root(), SETTINGS, &moved);
    git(
        project.root(),
        &["commit", "-q", "-am", "chore: move src out"],
    );
    let report = check(&project);
    assert!(line(&report, "pending: HEAD has settings changes").ok);
    assert_eq!(
        line(&report, "pending: once merged").text,
        "pending: once merged, the edit and commit checks stop judging `src/lib.rs`"
    );

    write(project.root(), SETTINGS, "version = 2\n");
    git(
        project.root(),
        &["commit", "-q", "-am", "chore: break the settings"],
    );
    let report = check(&project);
    assert!(!line(&report, "pending: HEAD's settings cannot be read").ok);
}

#[test]
fn a_workflow_that_ci_install_did_not_write_is_missing() {
    let project = configured();
    project.upstream_commit(&[(
        ".github/workflows/malefica-evidence.yml",
        "name: hand-written\n",
    )]);
    let report = check(&project);
    let evidence = line(
        &report,
        "workflow: `.github/workflows/malefica-evidence.yml`",
    );
    assert!(!evidence.ok, "{}", evidence.text);
    assert!(
        evidence.text.contains("pins no Malefica release"),
        "{}",
        evidence.text
    );
}

#[test]
fn the_fetch_time_shows_how_stale_the_rules_may_be() {
    let project = configured();
    assert!(line(&check(&project), "fetched: not since this clone was made").ok);
    project.upstream_commit(&[("README.md", "# demo\n")]);
    let report = check(&project);
    let fetched = line(&report, "fetched: last at ");
    assert!(
        fetched.text.contains(" UTC; run `git fetch`"),
        "{}",
        fetched.text
    );
    // The base moved forward with the fetch; the report shows the new commit without
    // accepting it.
    assert!(line(&report, "base: `origin/main` at ").ok);
}

#[test]
fn a_base_that_is_gone_or_rewritten_is_missing() {
    let project = configured();
    git(project.root(), &["update-ref", "-d", MAIN]);
    let gone = check(&project);
    assert!(!line(&gone, "base: `origin/main` no longer exists").ok);

    let project = configured();
    // A commit with no parent, so it does not descend from the accepted base. HEAD
    // stays, because the repository is known by its root commit.
    let unrelated = crate::test_git::git_output(
        project.root(),
        &[
            "-c",
            "user.email=t@e.st",
            "-c",
            "user.name=T",
            "commit-tree",
            "HEAD^{tree}",
            "-m",
            "chore: unrelated",
        ],
    );
    git(project.root(), &["update-ref", MAIN, &unrelated]);
    let rewritten = check(&project);
    assert!(!line(&rewritten, "base: `origin/main` moved from ").ok);
}

#[test]
fn with_no_base_by_choice_the_workflows_are_judged_on_head() {
    let project = configured();
    project
        .store()
        .update(|state| state.base = Some(BaseChoice::NoBase))
        .unwrap();
    trust(&project);
    let report = check(&project);
    assert!(line(&report, "base: none, by choice").ok);
    assert!(
        line(
            &report,
            "workflow: `.github/workflows/malefica-evidence.yml` on HEAD"
        )
        .ok
    );
}

#[test]
fn one_missing_piece_is_counted_in_the_singular() {
    let report = ConfigReport {
        lines: vec![Line::ok("a"), Line::missing("b")],
    };
    assert!(
        report
            .render()
            .ends_with("1 part of the setup is missing; the line above says what to do.\n")
    );
}

#[test]
fn git_that_cannot_start_is_an_error() {
    let project = configured();
    let error = check_config(
        project.root(),
        &project.fs,
        &project.store(),
        &project.record(),
        || std::process::Command::new("/nonexistent/git"),
    )
    .unwrap_err();
    assert!(!error.to_string().is_empty());
}

#[test]
fn settings_on_head_that_cannot_be_read_or_are_removed_are_reported() {
    let project = configured();
    // A link where a settings file belongs cannot be read as settings.
    std::os::unix::fs::symlink(
        "gates.toml",
        project.root().join(".malefica/config/linked.toml"),
    )
    .unwrap();
    git(project.root(), &["add", ".malefica/config/linked.toml"]);
    git(
        project.root(),
        &["commit", "-q", "-m", "chore: link a setting"],
    );
    let report = check(&project);
    let pending = line(
        &report,
        "pending: HEAD's settings cannot be read, and would be refused",
    );
    assert!(!pending.ok, "{}", pending.text);

    // Removing the settings on HEAD waits for a merge and moves no path by itself.
    let project = configured();
    git(project.root(), &["rm", "-q", "-r", ".malefica/config"]);
    git(
        project.root(),
        &["commit", "-q", "-m", "chore: remove the settings"],
    );
    let report = check(&project);
    assert!(line(&report, "pending: HEAD has settings changes").ok);
    assert!(
        !report
            .lines
            .iter()
            .any(|line| line.text.starts_with("pending: once merged"))
    );
}

#[test]
fn an_accepted_base_commit_that_is_gone_is_missing() {
    let project = configured();
    project
        .store()
        .update(|state| {
            state.base = Some(BaseChoice::Ref {
                name: MAIN.to_string(),
                accepted: ObjectId::parse(&"e".repeat(40)).unwrap(),
            });
        })
        .unwrap();
    let report = check(&project);
    let base = line(&report, "base: the last accepted commit of `origin/main`");
    assert!(
        !base.ok
            && base
                .text
                .ends_with("confirm the base with `malefica trust --base`")
    );
}

#[test]
fn git_answers_check_config_cannot_read_are_errors() {
    use crate::test_git::{faulty_git, script_git};

    let project = configured();
    let dir = tempfile::tempdir().unwrap();
    for (name, prefix) in [
        ("ignore", "check-ignore"),
        ("date", "show -s"),
        (
            "fetch-head",
            "rev-parse --path-format=absolute --git-path FETCH_HEAD",
        ),
    ] {
        let script = faulty_git(dir.path(), name, prefix, "echo broken >&2; exit 2");
        let faulty = script_git(&script);
        let record = Record::new(project.root(), &project.fs, &project.state, faulty);
        let error = check_config(
            project.root(),
            &project.fs,
            &project.store(),
            &record,
            faulty,
        )
        .unwrap_err();
        assert!(
            matches!(error, ConfigCheckError::Git { .. }),
            "{name}: {error}"
        );
        assert!(error.to_string().contains("broken"), "{name}: {error}");
    }
}
