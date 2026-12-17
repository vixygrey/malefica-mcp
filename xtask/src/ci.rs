//! `cargo xtask ci`: every check CI runs, in CI's order, with one command.
//!
//! A fresh clone passes with only this command: it installs the pinned tools
//! first. CI runs the same command, so the two cannot drift apart.

use std::path::Path;
use std::process::Command;

use crate::error::XtaskError;
use crate::steps;
use crate::tools::{self, cargo};

/// One command `ci` runs.
pub struct Step {
    /// How the step is shown to the reader.
    pub label: &'static str,
    pub command: Command,
}

/// The commands that run before the repository checks, in order. The
/// repository checks run last because coverage is the slowest step.
pub fn steps(root: &Path) -> Result<Vec<Step>, XtaskError> {
    let mut format = cargo();
    format.args(["fmt", "--all", "--check"]);
    let mut lint = cargo();
    lint.args([
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ]);
    let mut test = cargo();
    test.args(["test", "--workspace", "--locked"]);
    Ok([
        ("cargo fmt --all --check", format),
        (
            "cargo clippy --workspace --all-targets --locked -- -D warnings",
            lint,
        ),
        ("cargo test --workspace --locked", test),
    ]
    .into_iter()
    .map(|(label, mut command)| {
        command.current_dir(root);
        Step { label, command }
    })
    .chain([deny_step(root)?])
    .collect())
}

/// The dependency policy in `deny.toml`, run with the pinned `cargo-deny`.
fn deny_step(root: &Path) -> Result<Step, XtaskError> {
    let mut command = tools::require(root, "cargo-deny")?;
    command.args(["--locked", "check"]).current_dir(root);
    Ok(Step {
        label: "cargo deny --locked check",
        command,
    })
}

/// Runs only the dependency policy. CI's `deny` job uses this, and
/// `cargo xtask ci` runs the same step.
pub fn deny(root: &Path) -> Result<(), XtaskError> {
    let mut step = deny_step(root)?;
    steps::run(step.label, &mut step.command)
}

/// Installs the pinned tools, then runs every step, stopping at the first
/// failure.
pub fn run(root: &Path) -> Result<(), XtaskError> {
    println!("==> cargo xtask install-tools");
    tools::install(root, &[])?;
    for mut step in steps(root)? {
        println!("==> {}", step.label);
        steps::run(step.label, &mut step.command)?;
    }
    println!("==> cargo xtask check");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(command: &Command) -> Vec<String> {
        std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn steps_match_the_documented_checks() {
        let root = crate::workspace_root().unwrap();
        let root = root.as_path();
        let steps = steps(root).unwrap();
        let labels: Vec<&str> = steps.iter().map(|step| step.label).collect();
        assert_eq!(
            labels,
            [
                "cargo fmt --all --check",
                "cargo clippy --workspace --all-targets --locked -- -D warnings",
                "cargo test --workspace --locked",
                "cargo deny --locked check",
            ]
        );
        for step in &steps {
            let args = words(&step.command)[1..].join(" ");
            assert!(step.label.ends_with(&args), "{} runs `{args}`", step.label);
            assert_eq!(step.command.get_current_dir(), Some(root));
        }
        let deny = words(&steps[3].command);
        assert!(
            deny[0].ends_with("target/xtask-tools/bin/cargo-deny"),
            "{deny:?}"
        );
    }
}
