//! Repository checks for Malefica.
//!
//! Run `cargo xtask check` before opening a pull request; CI runs the same command.
//! Each check reports findings as what is wrong, where, and what to do next.

mod error;
mod finding;
mod links;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use error::XtaskError;
use finding::Finding;

const USAGE: &str = "usage: cargo xtask check [links]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(findings) if findings.is_empty() => {
            println!("xtask check: all checks passed");
            ExitCode::SUCCESS
        }
        Ok(findings) => {
            for finding in &findings {
                eprintln!("{finding}");
            }
            eprintln!("xtask check: {} problem(s) found", findings.len());
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<Vec<Finding>, XtaskError> {
    let root = workspace_root()?;
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["check"] => check_all(&root),
        ["check", "links"] => links::check(&root),
        _ => Err(XtaskError::Usage {
            got: args.join(" "),
            usage: USAGE,
        }),
    }
}

/// Runs every check against the repository at `root`.
fn check_all(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    links::check(root)
}

/// The repository root: the parent of this crate's manifest directory.
fn workspace_root() -> Result<PathBuf, XtaskError> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| XtaskError::NoWorkspaceRoot {
            manifest_dir: manifest_dir.to_path_buf(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_passes_every_check() {
        let root = workspace_root().unwrap();
        let findings = check_all(&root).unwrap();
        let report: Vec<String> = findings.iter().map(ToString::to_string).collect();
        assert!(findings.is_empty(), "findings:\n{}", report.join("\n"));
    }

    #[test]
    fn unknown_command_is_a_usage_error() {
        let error = run(&["lint".to_string()]).unwrap_err();
        assert!(matches!(error, XtaskError::Usage { .. }));
    }
}
