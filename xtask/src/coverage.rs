//! Test coverage, measured with `cargo-llvm-cov` at the version `tools.toml` pins.
//!
//! Two thresholds apply to line coverage, and lowering either takes a reviewed
//! change to this file:
//!
//! - 80% across every workspace crate.
//! - 95% for business logic, which is everything under `crates/malefica/src/`.
//!   The CLI and `xtask` count only toward the overall figure.
//!
//! Test files (`*_tests.rs`, `*_prop_tests.rs`, and `tests/` directories) are
//! left out of both figures. Inline `#[cfg(test)]` modules are not separable
//! and count as code.

use std::path::Path;
use std::process::Command;

use crate::error::{XtaskError, pattern};
use crate::finding::{Check, Finding};
use crate::tools;

/// Minimum line coverage across the workspace, in percent.
const OVERALL_MINIMUM: u64 = 80;
/// Minimum line coverage for business logic, in percent.
const BUSINESS_LOGIC_MINIMUM: u64 = 95;
/// Source files that count as business logic, relative to the repository root.
const BUSINESS_LOGIC_PREFIX: &str = "crates/malefica/src/";
/// Files left out of the measurement.
const IGNORED_FILES: &str = r"(_tests|_prop_tests)\.rs$|/tests/";
const COMMAND: &str = "cargo llvm-cov --workspace --locked --json --summary-only";

/// Runs the tests under `cargo-llvm-cov` and checks both thresholds.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let report = measure(tools::require(root, "cargo-llvm-cov")?, root)?;
    println!(
        "coverage: {}",
        report.overall.describe("overall", OVERALL_MINIMUM)
    );
    println!(
        "coverage: {}",
        report
            .business_logic
            .describe("business logic", BUSINESS_LOGIC_MINIMUM)
    );
    Ok(report.findings())
}

/// Executable lines and how many of them the tests ran.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Lines {
    count: u64,
    covered: u64,
}

impl Lines {
    /// True when `covered / count` is at least `minimum` percent. A group with
    /// no executable lines has nothing to cover and passes.
    fn meets(self, minimum: u64) -> bool {
        self.covered * 100 >= self.count * minimum
    }

    fn describe(self, name: &str, minimum: u64) -> String {
        if self.count == 0 {
            return format!("{name} has no executable lines yet (minimum {minimum}%)");
        }
        let tenths = self.covered * 1000 / self.count;
        format!(
            "{name} {}.{}% of {} lines (minimum {minimum}%)",
            tenths / 10,
            tenths % 10,
            self.count
        )
    }
}

/// The measured coverage of the workspace.
#[derive(Debug, PartialEq, Eq)]
struct Report {
    overall: Lines,
    business_logic: Lines,
}

impl Report {
    fn findings(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        for (name, lines, minimum) in [
            ("overall", self.overall, OVERALL_MINIMUM),
            (
                "business logic",
                self.business_logic,
                BUSINESS_LOGIC_MINIMUM,
            ),
        ] {
            if !lines.meets(minimum) {
                findings.push(Finding::new(
                    Check::Coverage,
                    name,
                    lines.describe(name, minimum),
                    "add tests for the lines that no test runs; \
                     `cargo llvm-cov --workspace --html` shows which",
                ));
            }
        }
        findings
    }
}

/// Runs the workspace tests under coverage and reads the summary.
fn measure(mut llvm_cov: Command, root: &Path) -> Result<Report, XtaskError> {
    let output = llvm_cov
        .args(["--workspace", "--locked", "--json", "--summary-only"])
        .args(["--ignore-filename-regex", IGNORED_FILES])
        .current_dir(root)
        .output()
        .map_err(|source| XtaskError::Spawn {
            command: COMMAND.to_string(),
            source,
        })?;
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        return Err(XtaskError::CommandFailed {
            command: COMMAND.to_string(),
            status: output.status.to_string(),
        });
    }
    parse(&String::from_utf8_lossy(&output.stdout), root)
}

/// Reads the per-file line counts from `cargo llvm-cov --json --summary-only`.
fn parse(json: &str, root: &Path) -> Result<Report, XtaskError> {
    let unreadable = |reason: String| XtaskError::UnreadableOutput {
        command: COMMAND.to_string(),
        output: reason,
    };
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| unreadable(error.to_string()))?;
    let files = value
        .pointer("/data/0/files")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| unreadable("there is no `data[0].files` list".to_string()))?;
    let ignored = pattern(IGNORED_FILES)?;
    let mut report = Report {
        overall: Lines::default(),
        business_logic: Lines::default(),
    };
    for file in files {
        let name = file
            .get("filename")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| unreadable("a file has no `filename`".to_string()))?;
        let number = |key: &str| {
            file.pointer(&format!("/summary/lines/{key}"))
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| unreadable(format!("{name} has no line `{key}`")))
        };
        let lines = Lines {
            count: number("count")?,
            covered: number("covered")?,
        };
        let relative = Path::new(name)
            .strip_prefix(root)
            .unwrap_or(Path::new(name))
            .to_string_lossy()
            .replace('\\', "/");
        if ignored.is_match(&relative) {
            continue;
        }
        report.overall.count += lines.count;
        report.overall.covered += lines.covered;
        if relative.starts_with(BUSINESS_LOGIC_PREFIX) {
            report.business_logic.count += lines.count;
            report.business_logic.covered += lines.covered;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "/repo";

    fn summary(files: &[(&str, u64, u64)]) -> String {
        let entries: Vec<String> = files
            .iter()
            .map(|(name, count, covered)| {
                format!(
                    r#"{{"filename":"{name}","summary":{{"lines":{{"count":{count},"covered":{covered}}}}}}}"#
                )
            })
            .collect();
        format!(r#"{{"data":[{{"files":[{}]}}]}}"#, entries.join(","))
    }

    fn report(files: &[(&str, u64, u64)]) -> Report {
        parse(&summary(files), Path::new(ROOT)).unwrap()
    }

    #[test]
    fn only_the_library_counts_as_business_logic() {
        let report = report(&[
            ("/repo/crates/malefica/src/record.rs", 100, 96),
            ("/repo/crates/malefica-cli/src/main.rs", 100, 50),
            ("/repo/xtask/src/main.rs", 100, 100),
        ]);
        assert_eq!(
            report.business_logic,
            Lines {
                count: 100,
                covered: 96
            }
        );
        assert_eq!(
            report.overall,
            Lines {
                count: 300,
                covered: 246
            }
        );
        assert!(report.findings().is_empty());
    }

    #[test]
    fn test_files_are_left_out_of_both_figures() {
        let report = report(&[
            ("/repo/crates/malefica/src/record.rs", 10, 10),
            ("/repo/crates/malefica/src/record_tests.rs", 1000, 0),
            ("/repo/crates/malefica/src/record_prop_tests.rs", 1000, 0),
            ("/repo/crates/malefica/tests/end_to_end.rs", 1000, 0),
        ]);
        assert_eq!(
            report.overall,
            Lines {
                count: 10,
                covered: 10
            }
        );
        assert_eq!(
            report.business_logic,
            Lines {
                count: 10,
                covered: 10
            }
        );
    }

    #[test]
    fn each_threshold_is_enforced_on_its_own() {
        let low_business = report(&[
            ("/repo/crates/malefica/src/a.rs", 100, 94),
            ("/repo/xtask/src/main.rs", 1000, 1000),
        ]);
        let findings = low_business.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].location, "business logic");

        let low_overall = report(&[
            ("/repo/crates/malefica/src/a.rs", 100, 100),
            ("/repo/xtask/src/main.rs", 1000, 600),
        ]);
        let findings = low_overall.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].location, "overall");
    }

    #[test]
    fn the_thresholds_are_inclusive() {
        assert!(
            Lines {
                count: 100,
                covered: 95
            }
            .meets(95)
        );
        assert!(
            !Lines {
                count: 100,
                covered: 94
            }
            .meets(95)
        );
        assert!(
            Lines {
                count: 5,
                covered: 4
            }
            .meets(80)
        );
        assert!(
            !Lines {
                count: 1000,
                covered: 799
            }
            .meets(80)
        );
    }

    #[test]
    fn a_group_with_no_lines_passes_and_says_so() {
        let empty = Lines::default();
        assert!(empty.meets(95));
        assert!(
            empty
                .describe("business logic", 95)
                .contains("no executable lines")
        );
    }

    #[test]
    fn percentages_are_shown_to_one_decimal_place() {
        let text = Lines {
            count: 3,
            covered: 2,
        }
        .describe("overall", 80);
        assert_eq!(text, "overall 66.6% of 3 lines (minimum 80%)");
    }

    #[test]
    fn unreadable_summaries_are_errors() {
        for text in [
            "not json",
            "{}",
            r#"{"data":[{"files":[{"summary":{}}]}]}"#,
            r#"{"data":[{"files":[{"filename":"/repo/a.rs","summary":{}}]}]}"#,
        ] {
            let error = parse(text, Path::new(ROOT)).unwrap_err();
            assert!(
                matches!(error, XtaskError::UnreadableOutput { .. }),
                "{text}"
            );
        }
    }
}
