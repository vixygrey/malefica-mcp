//! `malefica ci install`, run as a person runs it, through the real executable.

// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::process::Command;

use tempfile::TempDir;

/// This executable is a development build, version 0.0.0, so it pins no release and
/// must refuse before it downloads or writes anything.
#[test]
fn a_development_build_refuses_and_writes_nothing() {
    assert_eq!(env!("CARGO_PKG_VERSION"), "0.0.0");
    let dir = TempDir::new().unwrap();
    let ok = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let output = Command::new(env!("CARGO_BIN_EXE_malefica"))
        .args(["ci", "install"])
        .current_dir(dir.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("malefica: this is a development build of Malefica (version 0.0.0)"),
        "{stderr}"
    );
    assert!(output.stdout.is_empty());
    assert!(!dir.path().join(".github").exists());
}

/// An owner CODEOWNERS cannot hold is refused before anything else, so a typo writes
/// nothing.
#[test]
fn an_unusable_owner_is_refused_before_anything_is_written() {
    let dir = TempDir::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_malefica"))
        .args(["ci", "install", "--codeowners", "@alice", "not-an-owner"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("malefica: `not-an-owner` is not a CODEOWNERS owner"),
        "{stderr}"
    );
    assert!(!dir.path().join(".github").exists());

    let output = Command::new(env!("CARGO_BIN_EXE_malefica"))
        .args(["ci", "install", "--codeowners"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(2),
        "clap refuses a flag with no owner"
    );
}
