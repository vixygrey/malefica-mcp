//! `malefica trust`, run as an agent would run it: the real executable, with no
//! terminal, in a real repository with a private home directory.

// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

struct Project {
    repo: TempDir,
    home: TempDir,
}

impl Project {
    fn new() -> Self {
        let project = Self {
            repo: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        project.git(&["init", "-q", "-b", "main"]);
        fs::create_dir_all(project.repo.path().join(".malefica/config")).unwrap();
        fs::write(
            project.repo.path().join(".malefica/config/gates.toml"),
            "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"true {name}\"\n",
        )
        .unwrap();
        project.git(&["add", "-A"]);
        project.git(&["commit", "-q", "-m", "chore: configure malefica"]);
        project
    }

    fn env(&self) -> HashMap<&'static str, OsString> {
        HashMap::from([
            ("HOME", self.home.path().as_os_str().to_owned()),
            (
                "XDG_STATE_HOME",
                self.home.path().join("state").into_os_string(),
            ),
            ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
            ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
        ])
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
            .args(args)
            .envs(self.env())
            .current_dir(self.repo.path())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    /// Runs the executable with standard input and output piped, as a tool call would.
    fn malefica(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_malefica"))
            .args(args)
            .envs(self.env())
            .current_dir(self.repo.path())
            .stdin(Stdio::piped())
            .output()
            .unwrap()
    }
}

#[test]
fn trusting_without_a_terminal_is_refused_and_grants_nothing() {
    let project = Project::new();
    for args in [&["trust"][..], &["trust", "--base"]] {
        let output = project.malefica(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.starts_with("malefica: `malefica trust` needs an interactive terminal"),
            "{stderr}"
        );
    }
    let output = project.malefica(&["trust", "--list"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Base: none chosen yet; run `malefica trust` in a terminal to choose one.\nNo command sets are trusted.\n"
    );
}

#[test]
fn only_one_action_may_be_given() {
    let output = Project::new().malefica(&["trust", "--list", "--revoke"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("cannot be used with")
    );
}

#[test]
fn revoking_before_a_base_is_chosen_says_how_to_choose_one() {
    let output = Project::new().malefica(&["trust", "--revoke"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("run `malefica trust` in a terminal to choose one"),
        "{stderr}"
    );
}
