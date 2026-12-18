//! `malefica init`, run as a person or an agent would run it: the real executable, with
//! no terminal, in a real repository with a private home directory, and then the hooks
//! it installed running the same executable as git commits.
// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use malefica::repository_state::{BaseChoice, RepositoryStore};
use malefica::state_dir::{Platform, StateDir};
use tempfile::TempDir;

struct Project {
    repo: TempDir,
    home: TempDir,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let project = Self {
            repo: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        project.git(&["init", "-q", "-b", "main"]);
        for (path, body) in files {
            fs::write(project.repo.path().join(path), body).unwrap();
        }
        project.git(&["add", "-A"]);
        project.git(&["commit", "-q", "-m", "chore: start"]);
        project
    }

    fn root(&self) -> &Path {
        self.repo.path()
    }

    /// The environment every command runs with: a private home and state directory,
    /// no global git settings, and the `malefica` under test first on `PATH`, as the
    /// hooks find it.
    fn env(&self) -> HashMap<&'static str, OsString> {
        let binary = Path::new(env!("CARGO_BIN_EXE_malefica"));
        let mut path = OsString::from(binary.parent().unwrap());
        path.push(":/usr/bin:/bin");
        HashMap::from([
            ("HOME", self.home.path().as_os_str().to_owned()),
            (
                "XDG_STATE_HOME",
                self.home.path().join("state").into_os_string(),
            ),
            ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
            ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
            ("PATH", path),
        ])
    }

    /// Chooses no base, as a person at `malefica trust`'s prompt would in a repository
    /// with no remote.
    fn choose_no_base(&self) {
        let env = self.env();
        let state =
            StateDir::locate_for(Platform::current(), |name| env.get(name).cloned()).unwrap();
        let git = || {
            let mut command = Command::new("git");
            command.envs(self.env());
            command
        };
        RepositoryStore::open(self.root(), &state, git)
            .unwrap()
            .update(|state| state.base = Some(BaseChoice::NoBase))
            .unwrap();
    }

    fn git(&self, args: &[&str]) -> Output {
        let output = Command::new("git")
            .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
            .args(args)
            .envs(self.env())
            .current_dir(self.root())
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        output
    }

    fn malefica(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_malefica"))
            .args(args)
            .envs(self.env())
            .current_dir(self.root())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn init_without_a_terminal_sets_up_everything_but_the_base_and_trust() {
    let project = Project::new(&[("Cargo.toml", "[package]\nname = \"a\"\n")]);
    let output = project.malefica(&["init"]);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    for line in [
        "Ignore rule: created `.gitignore` with `.malefica/runtime/`",
        "Detected Rust (`Cargo.toml`).",
        "Settings: wrote `.malefica/config/gates.toml` and `.malefica/config/rules.toml`",
        "Hooks: installed the pre-commit, commit-msg, post-commit, and pre-push hooks in ",
        "nothing was chosen or trusted; run `malefica trust` in a terminal",
        "Evidence: wrote `.malefica/evidence/",
        "Next: commit any change to `.gitignore` on its own",
    ] {
        assert!(stdout.contains(line), "{line}: {stdout}");
    }
    assert!(project.root().join(".malefica/config/gates.toml").is_file());

    // The alias runs the same command, and a second run changes nothing it wrote.
    let gates = fs::read(project.root().join(".malefica/config/gates.toml")).unwrap();
    let again = project.malefica(&["convene"]);
    assert_eq!(again.status.code(), Some(1), "{again:?}");
    assert!(text(&again.stdout).contains("already exists, so `malefica init` leaves it as it is"));
    assert_eq!(
        fs::read(project.root().join(".malefica/config/gates.toml")).unwrap(),
        gates
    );
}

#[test]
fn the_hooks_init_installs_run_the_real_command_on_each_commit() {
    let project = Project::new(&[("Cargo.toml", "[package]\nname = \"a\"\n")]);
    let init = text(&project.malefica(&["init"]).stdout);
    assert!(
        init.contains("Before you commit, run `malefica trust` in a terminal to choose the base"),
        "{init}"
    );
    project.choose_no_base();
    // Before the settings are committed, the hooks run and let every commit through.
    project.git(&["add", ".gitignore"]);
    let first = project.git(&["commit", "-q", "-m", "chore: ignore the record"]);
    assert!(text(&first.stderr).is_empty(), "{first:?}");
    project.git(&["add", ".malefica"]);
    let second = project.git(&["commit", "-q", "-m", "chore: adopt Malefica"]);
    assert!(text(&second.stderr).is_empty(), "{second:?}");
    let shown = text(
        &project
            .git(&["show", "--name-only", "--format=", "HEAD"])
            .stdout,
    );
    assert!(shown.contains(".malefica/config/gates.toml"), "{shown}");
    assert!(shown.contains(".malefica/evidence/"), "{shown}");
    let check = project.malefica(&["check-config"]);
    let report = text(&check.stdout);
    for hook in ["pre-commit", "commit-msg", "post-commit", "pre-push"] {
        assert!(report.contains(&format!("hook {hook}: runs")), "{report}");
    }
}

#[test]
fn a_directory_that_is_not_a_repository_is_refused() {
    let dir = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_malefica"))
        .arg("init")
        .env("HOME", home.path())
        .env("XDG_STATE_HOME", home.path().join("state"))
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(dir.path().read_dir().unwrap().next().is_none());
}
