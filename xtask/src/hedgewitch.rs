//! `cargo xtask check hedgewitch`: the decision records and requirement areas, checked
//! with hedgewitch's `tend` at the version `tools.toml` pins (#182).
//!
//! `tend` checks the records' format and length, their index, the requirement areas'
//! format, and every link into them. The areas are anchored, so it is also given:
//!
//! - **The test list**, from `cargo test --workspace --locked -- --list --format terse`,
//!   so every `Test:` must name a test the workspace has.
//! - **The base, `origin/main`**, so a change that touches an area's `paths` must touch
//!   the area too. The change is everything since the merge base with `origin/main`, so
//!   a clone needs that branch and enough history to reach the merge base.
//!
//! Its problems become findings, and its warnings are printed without failing the
//! check, as `tend` itself treats them.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::{XtaskError, pattern};
use crate::finding::{Check, Finding};
use crate::tools::{self, cargo};

/// The branch a change is compared with.
pub const BASE: &str = "origin/main";

/// The exit code `tend` uses when a rule fails; 0 is a pass, and anything else means
/// `tend` could not check.
const RULE_FAILED: i32 = 1;

/// Runs `tend` on the repository at `root` and reports its problems as findings.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let tend = tools::require(root, "hedgewitch")?;
    merge_base(root)?;
    let tests = test_list(root)?;
    let path = tools::install_root(root).join("hedgewitch-tests.txt");
    std::fs::create_dir_all(tools::install_root(root)).map_err(|source| XtaskError::CreateDir {
        path: tools::install_root(root),
        source,
    })?;
    std::fs::write(&path, tests).map_err(|source| XtaskError::Write {
        path: path.clone(),
        source,
    })?;
    run(tend, root, &path)
}

/// Fails with what to fetch when `BASE` or its merge base with `HEAD` is missing, so
/// the paths check is never skipped.
fn merge_base(root: &Path) -> Result<(), XtaskError> {
    let output = Command::new("git")
        .args(["merge-base", BASE, "HEAD"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| XtaskError::Spawn {
            command: format!("git merge-base {BASE} HEAD"),
            source,
        })?;
    if output.status.success() {
        return Ok(());
    }
    Err(XtaskError::NoBase {
        base: BASE,
        detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

/// The names of every test in the workspace, as the test harness lists them.
fn test_list(root: &Path) -> Result<Vec<u8>, XtaskError> {
    const LABEL: &str = "cargo test --workspace --locked -- --list --format terse";
    let output = cargo()
        .args(["test", "--workspace", "--locked", "--"])
        .args(["--list", "--format", "terse"])
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|source| XtaskError::Spawn {
            command: LABEL.to_string(),
            source,
        })?;
    if !output.status.success() {
        return Err(XtaskError::CommandFailed {
            command: LABEL.to_string(),
            status: output.status.to_string(),
        });
    }
    Ok(output.stdout)
}

/// Runs `tend` with the test list at `tests`, and reads what it printed.
fn run(mut tend: Command, root: &Path, tests: &Path) -> Result<Vec<Finding>, XtaskError> {
    let label = format!(
        "hedgewitch tend . --tests {} --base {BASE}",
        tests.display()
    );
    let output = tend
        .arg("tend")
        .arg(root)
        .arg("--tests")
        .arg(tests)
        .args(["--base", BASE])
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|source| XtaskError::Spawn {
            command: label.clone(),
            source,
        })?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    match output.status.code() {
        Some(0) | Some(RULE_FAILED) => {}
        _ => {
            return Err(XtaskError::CommandFailed {
                command: label,
                status: output.status.to_string(),
            });
        }
    }
    let report = read_report(&stdout)?;
    for warning in &report.warnings {
        eprintln!("hedgewitch: {warning}");
    }
    let failed = output.status.code() == Some(RULE_FAILED);
    if failed == report.findings.is_empty() {
        // A failure with no problem, or problems with a pass, is not `tend`'s format.
        return Err(XtaskError::UnreadableOutput {
            command: label,
            output: stdout.trim().to_string(),
        });
    }
    Ok(report.findings)
}

/// What `tend` printed: each problem as a finding, and each warning or note as its line.
#[derive(Debug, Default, PartialEq, Eq)]
struct Report {
    findings: Vec<Finding>,
    warnings: Vec<String>,
}

/// Reads `tend`'s output: a `<path>:<line>: <message>` line for each problem, a
/// `<path>:<line>: warning: <message>` line for each warning, a
/// `<path>:<line>: note: <message>` line for each note, and a summary line last.
fn read_report(stdout: &str) -> Result<Report, XtaskError> {
    let line_pattern = pattern(r"^([^:\s][^:]*):(\d+): (.+)$")?;
    let mut report = Report::default();
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        let Some(caps) = line_pattern.captures(line) else {
            // The summary, which counts what the lines above already say.
            continue;
        };
        let location = format!("{}:{}", &caps[1], &caps[2]);
        let message = &caps[3];
        if message.starts_with("warning: ") || message.starts_with("note: ") {
            report.warnings.push(line.to_string());
        } else {
            report.findings.push(Finding::new(
                Check::Hedgewitch,
                location,
                message,
                "fix it as the message says, then run `cargo xtask check hedgewitch`",
            ));
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn problems_become_findings_and_warnings_do_not() {
        let report = read_report(
            "docs/decisions/host-adapters.md:7: the record has 284 words without frontmatter and History; the limit is 250.\n\
             docs/requirements/edit-check.md:12: warning: \"fast\" has no number nearby.\n\
             1 problem in 17 decision records, 4 requirement areas, and their links, with 1 warning.\n",
        )
        .unwrap();
        assert_eq!(
            report.findings,
            [Finding::new(
                Check::Hedgewitch,
                "docs/decisions/host-adapters.md:7",
                "the record has 284 words without frontmatter and History; the limit is 250.",
                "fix it as the message says, then run `cargo xtask check hedgewitch`",
            )]
        );
        assert_eq!(
            report.warnings,
            ["docs/requirements/edit-check.md:12: warning: \"fast\" has no number nearby."]
        );
    }

    #[test]
    fn notes_are_shown_like_warnings_and_are_not_findings() {
        let report = read_report(
            "docs/requirements/rules-format.md:39: note: RULES-9 cites tests this change touches: pr_check::tests::a\n\
             17 decision records and 5 requirement areas, all in order.\n",
        )
        .unwrap();
        assert!(report.findings.is_empty(), "{:?}", report.findings);
        assert_eq!(
            report.warnings,
            [
                "docs/requirements/rules-format.md:39: note: RULES-9 cites tests this change touches: pr_check::tests::a"
            ]
        );
    }

    #[test]
    fn a_passing_report_has_no_findings() {
        let report =
            read_report("17 decision records and 4 requirement areas, all in order.\n").unwrap();
        assert_eq!(report, Report::default());
    }

    #[test]
    fn a_missing_base_says_what_to_fetch() {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .args(args)
                    .current_dir(dir.path())
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        };
        git(&["init", "-q", "-b", "main"]);
        git(&[
            "-c",
            "user.email=t@e.st",
            "-c",
            "user.name=T",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "first",
        ]);
        let error = merge_base(dir.path()).unwrap_err();
        assert!(matches!(error, XtaskError::NoBase { .. }), "{error}");
        let message = error.to_string();
        assert!(message.contains("git fetch origin main"), "{message}");
        assert!(message.contains("git fetch --unshallow"), "{message}");
    }
}
