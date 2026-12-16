//! `cargo xtask fuzz [seconds]`: runs every fuzz target in `fuzz/` for a fixed
//! time, with the pinned cargo-fuzz and the pinned nightly (decided on #106).
//!
//! libFuzzer needs compiler flags only nightly accepts, so this step installs the
//! nightly `xtask/tools.toml` pins with rustup and runs cargo-fuzz under it. Nothing
//! else builds with that nightly. A failing input is reported with where libFuzzer
//! saved it, so it can become a regression input that the stable tests replay.

use std::fs;
use std::path::Path;

use crate::error::XtaskError;
use crate::finding::{Check, Finding};
use crate::steps;
use crate::tools;

/// The fuzz targets, as `fuzz/Cargo.toml` names them.
pub const TARGETS: &[&str] = &["slice_parse", "slice_merge"];

/// How long each target runs when no time is given, in seconds.
pub const DEFAULT_SECONDS: u64 = 60;

/// Reads the time to fuzz each target, in whole seconds from 1.
pub fn seconds(text: &str) -> Result<u64, XtaskError> {
    match text.parse::<u64>() {
        Ok(seconds) if seconds > 0 => Ok(seconds),
        _ => Err(XtaskError::Usage {
            got: format!("fuzz {text}"),
            usage: "usage: cargo xtask fuzz [seconds], with a whole number of seconds from 1",
        }),
    }
}

/// Runs every target for `seconds` each, and reports each one that failed.
///
/// # Errors
///
/// Returns [`XtaskError`] when the nightly or cargo-fuzz cannot be installed or run.
pub fn run(root: &Path, seconds: u64) -> Result<Vec<Finding>, XtaskError> {
    let toolchain = format!(
        "nightly-{}",
        tools::toolchain_version(root, "rust-nightly")?
    );
    steps::run(
        &format!("rustup toolchain install {toolchain} --profile minimal"),
        std::process::Command::new("rustup").args([
            "toolchain",
            "install",
            &toolchain,
            "--profile",
            "minimal",
        ]),
    )?;
    let mut findings = Vec::new();
    for target in TARGETS {
        let corpus = format!("fuzz/corpus/{target}");
        fs::create_dir_all(root.join(&corpus)).map_err(|source| XtaskError::CreateDir {
            path: root.join(&corpus),
            source,
        })?;
        let seeds = format!("fuzz/seeds/{target}");
        let limit = format!("-max_total_time={seconds}");
        let mut command = tools::require(root, "cargo-fuzz")?;
        command
            .args([
                "run",
                "--fuzz-dir",
                "fuzz",
                target,
                &corpus,
                &seeds,
                "--",
                &limit,
            ])
            .env("RUSTUP_TOOLCHAIN", &toolchain)
            .current_dir(root);
        let label = format!("cargo fuzz run {target} for {seconds} seconds with {toolchain}");
        match steps::run(&label, &mut command) {
            Ok(()) => println!("xtask: {target} ran {seconds} seconds without a failure"),
            Err(XtaskError::CommandFailed { .. }) => findings.push(failure(target)),
            Err(error) => return Err(error),
        }
    }
    Ok(findings)
}

/// The finding for a target that failed.
fn failure(target: &str) -> Finding {
    Finding::new(
        Check::Fuzz,
        format!("fuzz/artifacts/{target}/"),
        format!(
            "the fuzz target {target} failed; libFuzzer saved the input that failed in this directory"
        ),
        format!(
            "copy that input to fuzz/regressions/{target}/, under a name saying what it breaks, fix the code until `cargo test` passes, and commit both"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_targets_are_the_ones_fuzz_cargo_toml_declares() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let manifest: toml::Table = fs::read_to_string(root.join("fuzz/Cargo.toml"))
            .unwrap()
            .parse()
            .unwrap();
        let declared: Vec<&str> = manifest["bin"]
            .as_array()
            .unwrap()
            .iter()
            .map(|bin| bin["name"].as_str().unwrap())
            .collect();
        assert_eq!(declared, TARGETS);
        for target in TARGETS {
            for dir in ["seeds", "regressions"] {
                assert!(
                    root.join("fuzz").join(dir).join(target).is_dir(),
                    "{dir}/{target}"
                );
            }
        }
    }

    #[test]
    fn the_time_is_a_whole_number_of_seconds_from_1() {
        assert_eq!(seconds("60").unwrap(), 60);
        for bad in ["0", "-1", "1.5", "a minute", ""] {
            assert!(
                matches!(seconds(bad), Err(XtaskError::Usage { .. })),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_failure_says_where_the_input_is_and_what_to_do() {
        let finding = failure("slice_parse");
        assert_eq!(finding.location, "fuzz/artifacts/slice_parse/");
        assert!(finding.fix.contains("fuzz/regressions/slice_parse/"));
    }
}
