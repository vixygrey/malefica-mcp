//! `malefica check-pr`, run as the evidence workflow runs it: the real executable in a
//! clone holding the base and the head, with a private home directory.
// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

const GATES: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"true {name}\"\n";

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
            repo.write(path, body);
        }
        repo.commit("chore: base");
        repo
    }

    fn root(&self) -> &Path {
        self.dir.path()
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

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
            .args(args)
            .envs(self.env())
            .current_dir(self.root())
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    fn write(&self, path: &str, body: &str) {
        let path = self.root().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn check(&self, base: &str, head: &str, result: Option<&Path>) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_malefica"));
        command.args(["check-pr", "--base", base, "--head", head]);
        if let Some(result) = result {
            command.arg("--result").arg(result);
        }
        command
            .envs(self.env())
            .current_dir(self.root())
            .output()
            .unwrap()
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn a_pull_request_that_changes_no_judged_file_passes_and_writes_its_result() {
    let repo = Repo::new(&[
        (".malefica/config/gates.toml", GATES),
        ("src/lib.rs", "fn a() {}\n"),
    ]);
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.write("README.md", "docs\n");
    let head = repo.commit("docs: readme");
    let out = TempDir::new().unwrap();
    let result = out.path().join("result.json");
    let output = repo.check(&base, &head, Some(&result));
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert!(stdout(&output).starts_with("# Malefica pull request check passed"));
    let statement: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&result).unwrap()).unwrap();
    assert_eq!(
        statement["subject"][0]["digest"]["gitCommit"],
        head.as_str()
    );
    assert_eq!(
        statement["predicate"]["verifier"]["policies"][0]["digest"]["gitCommit"],
        base.as_str()
    );
    let properties = statement["predicate"]["properties"].as_array().unwrap();
    assert!(properties.contains(&"MALEFICA_FINAL_CODE_SELF_REPORTED".into()));
}

#[test]
fn unobserved_code_fails_with_exit_1_and_writes_no_result() {
    let repo = Repo::new(&[
        (".malefica/config/gates.toml", GATES),
        ("src/lib.rs", "fn a() {}\n"),
    ]);
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.write("src/lib.rs", "fn a() { 1; }\n");
    let head = repo.commit("feat: change a");
    let out = TempDir::new().unwrap();
    let result = out.path().join("result.json");
    let output = repo.check(&base, &head, Some(&result));
    assert_eq!(output.status.code(), Some(1));
    let report = stdout(&output);
    assert!(
        report.starts_with("# Malefica pull request check failed"),
        "{report}"
    );
    assert!(report.contains("rerun the verify gate"), "{report}");
    assert!(!result.exists());
}

#[test]
fn an_adoption_judges_nothing_and_exits_0() {
    let repo = Repo::new(&[("src/lib.rs", "fn a() {}\n")]);
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.write(".malefica/config/gates.toml", GATES);
    let head = repo.commit("chore: adopt");
    let out = TempDir::new().unwrap();
    let result = out.path().join("result.json");
    let output = repo.check(&base, &head, Some(&result));
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("adopts Malefica"));
    assert!(!result.exists());
}

#[test]
fn an_unknown_commit_cannot_be_checked_and_exits_2() {
    let repo = Repo::new(&[(".malefica/config/gates.toml", GATES)]);
    let output = repo.check("no-such-commit", "HEAD", None);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("`no-such-commit` is not a commit"),
        "{stderr}"
    );
}

#[test]
fn an_adoption_whose_settings_cannot_be_used_exits_1() {
    let repo = Repo::new(&[("src/lib.rs", "fn a() {}\n")]);
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.write(".malefica/config/gates.toml", "version = 2\n");
    let head = repo.commit("chore: adopt broken settings");
    let output = repo.check(&base, &head, None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("The settings cannot be used"));
}

#[test]
fn a_repository_that_does_not_use_malefica_exits_0() {
    let repo = Repo::new(&[("src/lib.rs", "fn a() {}\n")]);
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.write("README.md", "docs\n");
    let head = repo.commit("docs: readme");
    let output = repo.check(&base, &head, None);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("not in use"));
}
