//! `malefica ci verify`, run as the test workflow runs it: the real executable in a
//! checkout of the pull request, with the base's commit given, and a private home.

// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

fn gates(run: &str) -> String {
    format!(
        "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"{run}\"\n[test]\ntemplate = \"true {{name}}\"\n"
    )
}

struct Repo {
    dir: TempDir,
    home: TempDir,
}

impl Repo {
    fn new(files: &[(&str, &str)]) -> Self {
        let repo = Self {
            dir: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        repo.git(&["init", "-q", "-b", "main"]);
        for (path, body) in files {
            let path = repo.dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "chore: base"]);
        repo
    }

    fn state(&self) -> std::path::PathBuf {
        self.home.path().join("state")
    }

    fn env(&self) -> HashMap<&'static str, OsString> {
        HashMap::from([
            ("HOME", self.home.path().as_os_str().to_owned()),
            ("XDG_STATE_HOME", self.state().into_os_string()),
            ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
            ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
        ])
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
            .args(args)
            .envs(self.env())
            .current_dir(self.dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    fn verify_in(&self, dir: &Path, base: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_malefica"))
            .args(["ci", "verify", "--base", base])
            .envs(self.env())
            .current_dir(dir)
            .output()
            .unwrap()
    }

    fn verify(&self, base: &str) -> Output {
        self.verify_in(self.dir.path(), base)
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn passing_commands_exit_0_and_leave_no_state_behind() {
    let repo = Repo::new(&[(".malefica/config/gates.toml", &gates("true"))]);
    let output = repo.verify("main");
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).starts_with("# Malefica verify commands passed\n"));
    assert!(stdout(&output).contains("- `test`: pass (exited 0, "));
    // No trust step and no record: the state directory and `.malefica/runtime/` are
    // never created.
    assert!(!repo.state().exists());
    assert!(!repo.dir.path().join(".malefica/runtime").exists());
}

#[test]
fn a_failing_command_exits_1_with_its_error_output() {
    let repo = Repo::new(&[(
        ".malefica/config/gates.toml",
        &gates("echo it broke >&2; exit 1"),
    )]);
    let output = repo.verify("main");
    assert_eq!(output.status.code(), Some(1));
    let report = stdout(&output);
    assert!(
        report.starts_with("# Malefica verify commands failed\n"),
        "{report}"
    );
    assert!(report.contains("```text\nit broke\n```"), "{report}");
}

#[test]
fn a_base_without_settings_runs_nothing_and_exits_0() {
    let repo = Repo::new(&[("README.md", "hello\n")]);
    let output = repo.verify("main");
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("# Malefica verify commands: none at the base\n"));
}

#[test]
fn unusable_settings_and_unknown_commits_exit_2_with_what_to_do() {
    let repo = Repo::new(&[(".malefica/config/gates.toml", "version = 2\n")]);
    let output = repo.verify("main");
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).starts_with("malefica: the base's settings cannot be used: "),
        "{}",
        stderr(&output)
    );

    let output = repo.verify("no-such-branch");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("fetch the base branch"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn outside_a_repository_exits_2() {
    let repo = Repo::new(&[(".malefica/config/gates.toml", &gates("true"))]);
    let elsewhere = TempDir::new().unwrap();
    let output = repo.verify_in(elsewhere.path(), "main");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).starts_with("malefica: "),
        "{}",
        stderr(&output)
    );
}
