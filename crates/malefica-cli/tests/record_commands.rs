//! `malefica record anchor` and `malefica record verify`, run as a person runs them:
//! the real executable, in a real repository, with a private home directory so the
//! tests never touch the user state directory of whoever runs them.
// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use malefica::fs_boundary::RepositoryFs;
use malefica::record_entry::{Body, Check, Context};
use malefica::record_store::{RECORD_PATH, Record};
use malefica::state_dir::{Platform, StateDir};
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
        fs::write(project.repo.path().join("lib.rs"), "fn a() {}\n").unwrap();
        project.commit("chore: start");
        project
    }

    /// The environment the executable and git run with.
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

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
    }

    fn malefica(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_malefica"))
            .args(args)
            .envs(self.env())
            .current_dir(self.repo.path())
            .output()
            .unwrap()
    }

    /// Appends `count` entries through the library, with the state directory the
    /// executable finds from this project's environment.
    fn append(&self, count: usize) {
        let env = self.env();
        let state =
            StateDir::locate_for(Platform::current(), |name| env.get(name).cloned()).unwrap();
        let fs = RepositoryFs::open(self.repo.path()).unwrap();
        let record = Record::new(self.repo.path(), &fs, &state, || {
            let mut command = Command::new("git");
            command.envs(self.env());
            command
        });
        let context = Context {
            config: None,
            commands: None,
            base: None,
            session: None,
            client: Some("cli-test".to_string()),
        };
        for index in 0..count {
            let body = Body::Refused {
                check: Check::Edit,
                paths: vec![format!("src/{index}.rs")],
                reason: "edit_outside_cycle".to_string(),
            };
            record.append(&context, &body).unwrap();
        }
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn anchor_prints_nothing_before_the_first_entry() {
    let project = Project::new();
    let output = project.malefica(&["record", "anchor"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("there is no record"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_anchored_head_verifies_from_the_command_line_and_a_trailer() {
    let project = Project::new();
    project.append(2);
    let output = project.malefica(&["record", "anchor"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let head = stdout(&output).trim().to_string();
    let parts: Vec<&str> = head.split(' ').collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[1], "2");
    project.commit(&format!("feat: anchored\n\nMalefica-Record: {head}"));
    let output = project.malefica(&["record", "verify", "--head", &head]);
    let report = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{report}");
    assert!(report.contains("Head from --head"), "{report}");
    assert!(report.contains("Head from commit"), "{report}");
    assert!(report.ends_with("Result: verified.\n"), "{report}");
}

#[test]
fn a_cut_record_fails_verification_and_anchoring() {
    let project = Project::new();
    project.append(3);
    let path = project.repo.path().join(RECORD_PATH);
    let text = fs::read_to_string(&path).unwrap();
    let kept: Vec<&str> = text.lines().take(2).collect();
    fs::write(&path, kept.join("\n") + "\n").unwrap();
    let output = project.malefica(&["record", "verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("TAMPERED"), "{}", stdout(&output));
    let output = project.malefica(&["record", "anchor"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Run `malefica record verify`"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_malformed_head_is_a_usage_error() {
    let project = Project::new();
    let output = project.malefica(&["record", "verify", "--head", "not a head"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("<chain> <seq> <hash>"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn outside_a_repository_the_commands_say_where_to_run() {
    let outside = TempDir::new().unwrap();
    let project = Project::new();
    for command in ["anchor", "verify"] {
        let output = Command::new(env!("CARGO_BIN_EXE_malefica"))
            .args(["record", command])
            .envs(project.env())
            .env("GIT_CEILING_DIRECTORIES", outside.path())
            .current_dir(outside.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(
            stderr(&output).contains("not inside a git worktree"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn help_names_both_record_commands() {
    let project = Project::new();
    let output = project.malefica(&["record", "--help"]);
    let help = stdout(&output);
    assert!(help.contains("anchor"), "{help}");
    assert!(help.contains("verify"), "{help}");
    assert!(Path::new(env!("CARGO_BIN_EXE_malefica")).exists());
}
