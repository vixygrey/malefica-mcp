//! Repository checks for Malefica.
//!
//! Run `cargo xtask ci` before opening a pull request; CI runs the same command.
//! Each check reports findings as what is wrong, where, and what to do next.

mod ci;
mod coverage;
mod error;
mod finding;
mod fuzz;
mod hedgewitch;
mod ignored;
mod links;
mod markdown;
mod outdated;
mod steps;
mod toolchain;
mod tools;
mod workflows;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use error::XtaskError;
use finding::Finding;

const USAGE: &str = "usage: cargo xtask ci | cargo xtask check [links|markdown|workflows|toolchain|hedgewitch|coverage|deny] | cargo xtask install-tools [tool...] | cargo xtask outdated-tools | cargo xtask fuzz [seconds] | cargo xtask toolchain-version <toolchain>";

/// What a command produced.
#[derive(Debug)]
enum Outcome {
    /// A check ran; the list is empty when the repository passes.
    Findings(Vec<Finding>),
    /// A command that is not a check finished.
    Done(&'static str),
    /// A value for another program to read, printed alone on stdout.
    Value(String),
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(Outcome::Done(message)) => {
            println!("xtask: {message}");
            ExitCode::SUCCESS
        }
        Ok(Outcome::Value(value)) => {
            println!("{value}");
            ExitCode::SUCCESS
        }
        Ok(Outcome::Findings(findings)) if findings.is_empty() => {
            println!("xtask check: all checks passed");
            ExitCode::SUCCESS
        }
        Ok(Outcome::Findings(findings)) => {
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

fn run(args: &[String]) -> Result<Outcome, XtaskError> {
    let root = workspace_root()?;
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["ci"] => {
            ci::run(&root)?;
            check_all(&root).map(Outcome::Findings)
        }
        ["check"] => check_all(&root).map(Outcome::Findings),
        ["check", "links"] => links::check(&root).map(Outcome::Findings),
        ["check", "markdown"] => markdown::check(&root).map(Outcome::Findings),
        ["check", "coverage"] => coverage::check(&root).map(Outcome::Findings),
        ["check", "hedgewitch"] => hedgewitch::check(&root).map(Outcome::Findings),
        ["outdated-tools"] => outdated::check(&root).map(Outcome::Findings),
        ["fuzz"] => fuzz::run(&root, fuzz::DEFAULT_SECONDS).map(Outcome::Findings),
        ["fuzz", seconds] => fuzz::run(&root, fuzz::seconds(seconds)?).map(Outcome::Findings),
        ["toolchain-version", name] => tools::toolchain_version(&root, name).map(Outcome::Value),
        ["check", "workflows"] => workflows::check(&root).map(Outcome::Findings),
        ["check", "toolchain"] => toolchain::check(&root).map(Outcome::Findings),
        ["check", "deny"] => {
            ci::deny(&root).map(|()| Outcome::Done("the dependency policy passed"))
        }
        ["install-tools", only @ ..] => {
            tools::install(&root, only).map(|()| Outcome::Done("tools installed"))
        }
        _ => Err(XtaskError::Usage {
            got: args.join(" "),
            usage: USAGE,
        }),
    }
}

/// Runs every check against the repository at `root`.
fn check_all(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let mut findings = check_documents(root)?;
    findings.extend(hedgewitch::check(root)?);
    findings.extend(coverage::check(root)?);
    Ok(findings)
}

/// The checks that read files and run no tests. Coverage is not among them
/// because it runs this crate's own tests, one of which calls this function, and
/// neither is hedgewitch, which lists the workspace's tests, this crate's among them.
fn check_documents(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let mut findings = markdown::check(root)?;
    findings.extend(links::check(root)?);
    findings.extend(workflows::check(root)?);
    findings.extend(toolchain::check(root)?);
    findings.extend(ignored::check(root)?);
    Ok(findings)
}

/// The repository root: the parent of this crate's manifest directory.
///
/// The directory comes from `CARGO_MANIFEST_DIR` as Cargo sets it when it runs
/// xtask or its tests, not as it was when xtask was compiled. Cargo reuses a
/// build after the repository moves, and a compiled-in path would still name
/// the old location.
fn workspace_root() -> Result<PathBuf, XtaskError> {
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .ok_or(XtaskError::NotRunByCargo)?;
    manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or(XtaskError::NoWorkspaceRoot { manifest_dir })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_passes_every_check() {
        let root = workspace_root().unwrap();
        let findings = check_documents(&root).unwrap();
        let report: Vec<String> = findings.iter().map(ToString::to_string).collect();
        assert!(findings.is_empty(), "findings:\n{}", report.join("\n"));
    }

    #[test]
    fn unknown_command_is_a_usage_error() {
        let error = run(&["lint".to_string()]).unwrap_err();
        assert!(matches!(error, XtaskError::Usage { .. }));
    }
}
