//! Markdown lint, by running `rumdl` at the version `tools.toml` pins.
//!
//! `rumdl` reads the repository's `.markdownlint.json` and honors the
//! `<!-- markdownlint-disable MD013 -->` comment that every Markdown file
//! here starts with.

use std::path::Path;
use std::process::Command;

use crate::error::{XtaskError, pattern};
use crate::finding::{Check, Finding};
use crate::tools;

const COMMAND: &str = "rumdl check --no-cache --output-format concise .";

/// Lints every Markdown file under `root`.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let output = lint(tools::require(root, "rumdl")?, root)?;
    findings_from(&output)
}

/// What `rumdl` printed and how it exited.
struct Linted {
    stdout: String,
    stderr: String,
    status: Option<i32>,
}

/// Runs `rumdl` in `dir`. The cache is off so a stale entry can never hide a
/// finding.
fn lint(mut rumdl: Command, dir: &Path) -> Result<Linted, XtaskError> {
    let output = rumdl
        .args(["check", "--no-cache", "--output-format", "concise", "."])
        .current_dir(dir)
        .output()
        .map_err(|source| XtaskError::Spawn {
            command: COMMAND.to_string(),
            source,
        })?;
    Ok(Linted {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        status: output.status.code(),
    })
}

/// Turns `rumdl`'s concise output into findings. Exit status 0 means no
/// findings and 1 means findings. Anything else, or findings that cannot be
/// read, is an error, so a failure is never reported as a pass.
fn findings_from(linted: &Linted) -> Result<Vec<Finding>, XtaskError> {
    let unreadable = |output: &str| XtaskError::UnreadableOutput {
        command: COMMAND.to_string(),
        output: output.trim().to_string(),
    };
    match linted.status {
        Some(0) => Ok(Vec::new()),
        Some(1) => {
            let findings = parse_findings(&linted.stdout)?;
            if findings.is_empty() {
                return Err(unreadable(&format!("{}{}", linted.stdout, linted.stderr)));
            }
            Ok(findings)
        }
        _ => Err(unreadable(&format!("{}{}", linted.stdout, linted.stderr))),
    }
}

/// Reads lines like `docs/a.md:3:1: [MD001] Expected heading level 2`.
fn parse_findings(text: &str) -> Result<Vec<Finding>, XtaskError> {
    let line = pattern(r"^(?P<path>[^:\n]+):(?P<line>\d+):\d+: \[(?P<rule>MD\d+)\] (?P<what>.+)$")?;
    Ok(text
        .lines()
        .filter_map(|text| line.captures(text))
        .map(|caps| {
            Finding::new(
                Check::Markdown,
                format!("{}:{}", &caps["path"], &caps["line"]),
                format!("[{}] {}", &caps["rule"], &caps["what"]),
                "edit the line, or run `rumdl fmt` and review what it changes",
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rumdl() -> Command {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        tools::require(root, "rumdl").unwrap()
    }

    fn linted(status: Option<i32>, stdout: &str) -> Linted {
        Linted {
            stdout: stdout.to_string(),
            stderr: String::new(),
            status,
        }
    }

    #[test]
    fn findings_are_read_from_concise_output() {
        let text = "a.md:3:1: [MD001] Expected heading level 2, but found heading level 3\n\
                    docs/b.md:5:1: [MD012] Multiple consecutive blank lines\n\
                    Issues: Found 2 issues in 2 files (0ms)\n";
        let findings = findings_from(&linted(Some(1), text)).unwrap();
        let places: Vec<&str> = findings.iter().map(|f| f.location.as_str()).collect();
        assert_eq!(places, ["a.md:3", "docs/b.md:5"]);
        assert!(findings[0].problem.starts_with("[MD001] Expected"));
    }

    #[test]
    fn a_clean_run_has_no_findings() {
        assert!(findings_from(&linted(Some(0), "")).unwrap().is_empty());
    }

    #[test]
    fn failures_and_unreadable_findings_are_errors() {
        for (status, text) in [
            (Some(1), "something unexpected\n"),
            (Some(2), "error: bad config\n"),
            (None, ""),
        ] {
            let error = findings_from(&linted(status, text)).unwrap_err();
            assert!(matches!(error, XtaskError::UnreadableOutput { .. }));
        }
    }

    #[test]
    fn rumdl_flags_a_bad_file_and_passes_a_good_one() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("good.md"), "# Title\n\nText.\n").unwrap();
        let findings = findings_from(&lint(rumdl(), dir.path()).unwrap()).unwrap();
        assert!(findings.is_empty(), "{findings:?}");

        std::fs::write(dir.path().join("bad.md"), "# Title\n\n### Skipped\n").unwrap();
        let findings = findings_from(&lint(rumdl(), dir.path()).unwrap()).unwrap();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].location, "bad.md:3");
    }

    #[test]
    fn the_disable_comment_and_markdownlint_config_are_honored() {
        let dir = tempfile::tempdir().unwrap();
        let long = "word ".repeat(40);
        let long = long.trim_end();
        std::fs::write(
            dir.path().join("commented.md"),
            format!("<!-- markdownlint-disable MD013 -->\n\n# Title\n\n{long}\n"),
        )
        .unwrap();
        assert!(
            findings_from(&lint(rumdl(), dir.path()).unwrap())
                .unwrap()
                .is_empty()
        );

        std::fs::write(dir.path().join("plain.md"), format!("# Title\n\n{long}\n")).unwrap();
        let findings = findings_from(&lint(rumdl(), dir.path()).unwrap()).unwrap();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].problem.starts_with("[MD013]"));

        std::fs::write(dir.path().join(".markdownlint.json"), r#"{"MD013": false}"#).unwrap();
        assert!(
            findings_from(&lint(rumdl(), dir.path()).unwrap())
                .unwrap()
                .is_empty()
        );
    }
}
