//! The commit hooks as git runs them: real `git commit`, with `pre-commit`,
//! `commit-msg`, and `post-commit` scripts in `.git/hooks` that call the real
//! executable, and then `malefica check-pr` judging the commits they made.

// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use malefica::base_config::{Base, load};
use malefica::cancel::Cancel;
use malefica::fs_boundary::RepositoryFs;
use malefica::gate_run::Worktree;
use malefica::progress::Progress;
use malefica::record_entry::TrustSource;
use malefica::record_store::Record;
use malefica::repository_state::{BaseChoice, RepositoryStore};
use malefica::state_dir::{Platform, StateDir};
use malefica::trust::grant;
use malefica::verify_gate::verify;
use tempfile::TempDir;

const GATES: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"sh {file}\"\n";

struct Project {
    repo: TempDir,
    home: TempDir,
    base: String,
}

impl Project {
    /// A repository whose first commit holds the settings, with no base chosen, so
    /// settings come from `HEAD`, the commands trusted, and the hooks installed as
    /// plain `.git/hooks` scripts.
    fn new() -> Self {
        let mut project = Self {
            repo: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
            base: String::new(),
        };
        project.git(&["init", "-q", "-b", "main"]);
        project.write(".malefica/config/gates.toml", GATES);
        project.write(".gitignore", ".malefica/runtime/\n");
        project.write("src/a.rs", "fn a() {}\n");
        project.write("README.md", "# demo\n");
        project.git(&["add", "-A"]);
        project.git(&["commit", "-q", "-m", "chore: configure malefica"]);
        project.base = project.git(&["rev-parse", "HEAD"]);
        let state = project.state();
        let git = || project.git_command();
        let store = RepositoryStore::open(project.root(), &state, git).unwrap();
        store
            .update(|state| state.base = Some(BaseChoice::NoBase))
            .unwrap();
        let settings = load(project.root(), Base::NoBase, git).unwrap();
        let fs = RepositoryFs::open(project.root()).unwrap();
        let record = Record::new(project.root(), &fs, &state, git);
        grant(
            &store,
            &record,
            &settings,
            TrustSource::Trust,
            jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        )
        .unwrap();
        let bin = env!("CARGO_BIN_EXE_malefica");
        for (hook, args) in [
            ("pre-commit", "pre-commit"),
            ("commit-msg", "commit-msg \"$1\""),
            ("post-commit", "post-commit"),
        ] {
            let path = project.root().join(".git/hooks").join(hook);
            fs::write(&path, format!("#!/bin/sh\nexec '{bin}' hook {args}\n")).unwrap();
            make_executable(&path);
        }
        project
    }

    fn root(&self) -> &Path {
        self.repo.path()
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

    fn state(&self) -> StateDir {
        let env = self.env();
        StateDir::locate_for(Platform::current(), |name| env.get(name).cloned()).unwrap()
    }

    fn git_command(&self) -> Command {
        let mut command = Command::new("git");
        command.envs(self.env());
        command
    }

    fn run_git(&self, args: &[&str]) -> Output {
        self.git_command()
            .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
            .args(args)
            .current_dir(self.root())
            .output()
            .unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = self.run_git(args);
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    fn write(&self, relative: &str, body: &str) {
        let path = self.root().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    /// Runs the verify gate, which passes, on the worktree as it is now.
    fn verify(&self) {
        let state = self.state();
        let git = || self.git_command();
        let store = RepositoryStore::open(self.root(), &state, git).unwrap();
        let fs = RepositoryFs::open(self.root()).unwrap();
        let record = Record::new(self.root(), &fs, &state, git);
        let settings = load(self.root(), Base::NoBase, git).unwrap();
        let worktree = Worktree {
            root: self.root(),
            fs: &fs,
            store: &store,
            record: &record,
            git,
            session: None,
            client: None,
            cancel: &Cancel::new(),
            progress: &Progress::none(),
        };
        let lookup = |name: &str| (name == "PATH").then(|| OsString::from("/usr/bin:/bin"));
        assert!(verify(&worktree, &settings, lookup).unwrap().passed());
    }

    fn check_pr(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_malefica"))
            .args(["check-pr", "--base", &self.base, "--head", "HEAD"])
            .envs(self.env())
            .current_dir(self.root())
            .output()
            .unwrap()
    }

    fn changed_in_head(&self) -> Vec<String> {
        self.git(&["show", "--name-only", "--format=", "HEAD"])
            .lines()
            .map(str::to_string)
            .collect()
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn an_observed_commit_carries_its_slice_and_trailer_and_passes_the_pull_request_check() {
    let project = Project::new();
    project.write("src/a.rs", "fn a() { 1; }\n");
    project.verify();
    project.git(&["add", "src/a.rs"]);
    let output = project.run_git(&["commit", "-q", "-m", "feat: change a"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("malefica: staged the evidence slice .malefica/evidence/"),
        "{}",
        stderr(&output)
    );
    let changed = project.changed_in_head();
    assert!(changed.contains(&"src/a.rs".to_string()), "{changed:?}");
    assert!(
        changed
            .iter()
            .any(|path| path.starts_with(".malefica/evidence/")),
        "{changed:?}"
    );
    let message = project.git(&["log", "-1", "--format=%B"]);
    assert!(message.contains("\nMalefica-Record: "), "{message}");

    let check = project.check_pr();
    assert_eq!(
        check.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
}

#[test]
fn a_partial_commit_carries_its_slice_too() {
    let project = Project::new();
    project.write("src/a.rs", "fn a() { 1; }\n");
    project.verify();
    project.git(&["add", "src/a.rs"]);
    let output = project.run_git(&["commit", "-q", "-m", "feat: change a", "--", "src/a.rs"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let changed = project.changed_in_head();
    assert!(
        changed
            .iter()
            .any(|path| path.starts_with(".malefica/evidence/")),
        "{changed:?}"
    );
    assert_eq!(project.git(&["status", "--porcelain"]), "");
}

#[test]
fn an_unobserved_commit_is_refused_and_makes_no_commit() {
    let project = Project::new();
    project.write("src/a.rs", "fn a() { 2; }\n");
    project.git(&["add", "src/a.rs"]);
    let output = project.run_git(&["commit", "-q", "-m", "feat: change a"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("malefica: refused: "),
        "{}",
        stderr(&output)
    );
    assert_eq!(project.git(&["rev-parse", "HEAD"]), project.base);
}

#[test]
fn a_commit_made_without_the_hooks_fails_the_pull_request_check() {
    let project = Project::new();
    project.write("src/a.rs", "fn a() { 3; }\n");
    project.git(&["add", "src/a.rs"]);
    project.git(&["commit", "-q", "--no-verify", "-m", "feat: change a"]);
    assert_eq!(project.changed_in_head(), ["src/a.rs"]);
    let message = project.git(&["log", "-1", "--format=%B"]);
    assert!(!message.contains("Malefica-Record"), "{message}");
    assert_eq!(project.check_pr().status.code(), Some(1));
}
