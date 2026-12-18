//! `malefica check-config`, and its alias `examine`, through the real executable.

// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

fn run(dir: &Path, home: &Path, command: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_malefica"))
        .arg(command)
        .env("HOME", home)
        .env("XDG_STATE_HOME", home.join("state"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir)
        .output()
        .unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn a_fresh_repository_lists_what_is_missing_and_exits_1_under_either_name() {
    let repo = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(repo.path().join("README.md"), "# demo\n").unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "docs: start"]);
    let plain = run(repo.path(), home.path(), "check-config");
    assert_eq!(plain.status.code(), Some(1));
    let text = String::from_utf8(plain.stdout.clone()).unwrap();
    assert!(text.starts_with("missing  base: none chosen yet"), "{text}");
    assert!(text.contains("missing  hook pre-commit: "), "{text}");
    assert!(
        text.ends_with("parts of the setup are missing; each line above says what to do.\n"),
        "{text}"
    );
    let themed = run(repo.path(), home.path(), "examine");
    assert_eq!(themed.status.code(), Some(1));
    assert_eq!(themed.stdout, plain.stdout);
}

#[test]
fn outside_a_repository_it_cannot_check_and_exits_2() {
    let dir = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let output = run(dir.path(), home.path(), "check-config");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("malefica: ")
    );
}
