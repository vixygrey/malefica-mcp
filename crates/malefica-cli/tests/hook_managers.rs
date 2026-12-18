//! Malefica's hooks run from the real hook managers (#144, decision 9): husky,
//! lefthook, and the pre-commit framework, at the versions `xtask/tools.toml` pins.
//!
//! Each test sets a repository up with its manager, runs `malefica init`, applies the
//! lines it prints exactly as written, and then commits, makes a partial commit, and
//! pushes through all four hooks, with the real executable.
//!
//! The managers come from `target/xtask-tools`, where `cargo xtask install-tools`
//! puts them; without them the tests fail, and say how to install them. husky runs
//! on the system's `node`, and pre-commit on the system's `python3`.
// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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

/// A hook manager, as a project would have it before adopting Malefica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manager {
    Husky,
    Lefthook,
    PreCommit,
}

/// Where `cargo xtask install-tools` puts what the tests run.
fn tools_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/xtask-tools")
}

/// A directory of commands named as each manager's own, each running the pinned
/// copy, so the managers and the hooks they install find them on `PATH`.
fn tool_bin(dir: &Path) -> PathBuf {
    let tools = tools_dir();
    let husky = tools.join("husky/package/bin.js");
    let pre_commit = tools.join("pre-commit.pyz");
    let lefthook = tools.join("bin/lefthook");
    for path in [&husky, &pre_commit, &lefthook] {
        assert!(
            path.exists(),
            "{} is missing; install the hook managers these tests run with `cargo xtask install-tools lefthook husky pre-commit`",
            path.display()
        );
    }
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, body) in [
        ("husky", format!("exec node '{}' \"$@\"", husky.display())),
        (
            "pre-commit",
            format!("exec python3 '{}' \"$@\"", pre_commit.display()),
        ),
        ("lefthook", format!("exec '{}' \"$@\"", lefthook.display())),
    ] {
        let path = bin.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

struct Project {
    repo: TempDir,
    home: TempDir,
    path: OsString,
}

impl Project {
    /// A repository with code and `manager` set up, as a project that already uses it
    /// would be, with one commit and no Malefica.
    fn new(manager: Manager) -> Self {
        let home = TempDir::new().unwrap();
        let mut path = OsString::from(tool_bin(home.path()));
        path.push(":");
        path.push(Path::new(env!("CARGO_BIN_EXE_malefica")).parent().unwrap());
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        let project = Self {
            repo: TempDir::new().unwrap(),
            home,
            path,
        };
        project.git(&["init", "-q", "-b", "main"]);
        project.write("src/a.rs", "fn a() {}\n");
        project.write("README.md", "# demo\n");
        match manager {
            Manager::Husky => {}
            Manager::Lefthook => project.write("lefthook.yml", "# The project's hooks.\n"),
            Manager::PreCommit => project.write(".pre-commit-config.yaml", "repos: []\n"),
        }
        project.git(&["add", "-A"]);
        project.git(&["commit", "-q", "-m", "chore: start"]);
        match manager {
            Manager::Husky => project.run_ok("husky", &[]),
            Manager::Lefthook => project.run_ok("lefthook", &["install"]),
            Manager::PreCommit => {}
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
            (
                "XDG_CACHE_HOME",
                self.home.path().join("cache").into_os_string(),
            ),
            (
                "PRE_COMMIT_HOME",
                self.home.path().join("pre-commit").into_os_string(),
            ),
            ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
            ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
            ("GIT_AUTHOR_NAME", OsString::from("T")),
            ("GIT_AUTHOR_EMAIL", OsString::from("t@e.st")),
            ("GIT_COMMITTER_NAME", OsString::from("T")),
            ("GIT_COMMITTER_EMAIL", OsString::from("t@e.st")),
            ("PATH", self.path.clone()),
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

    fn run(&self, program: &str, args: &[&str]) -> Output {
        Command::new(program)
            .args(args)
            .envs(self.env())
            .current_dir(self.root())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn run_ok(&self, program: &str, args: &[&str]) {
        let output = self.run(program, args);
        assert!(
            output.status.success(),
            "{program} {args:?}: {}{}",
            text(&output.stdout),
            text(&output.stderr)
        );
    }

    fn try_git(&self, args: &[&str]) -> Output {
        self.run("git", args)
    }

    fn git(&self, args: &[&str]) -> String {
        let output = self.try_git(args);
        assert!(
            output.status.success(),
            "git {args:?}: {}{}",
            text(&output.stdout),
            text(&output.stderr)
        );
        text(&output.stdout).trim().to_string()
    }

    fn write(&self, relative: &str, body: &str) {
        let path = self.root().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn append(&self, relative: &str, body: &str) {
        let path = self.root().join(relative);
        let mut current = fs::read_to_string(&path).unwrap_or_default();
        if !current.is_empty() && !current.ends_with('\n') {
            current.push('\n');
        }
        current.push_str(body);
        self.write(relative, &current);
    }

    /// Chooses no base, as a person at `malefica trust`'s prompt would in a repository
    /// with no remote, so settings come from `HEAD`.
    fn choose_no_base(&self) {
        let state = self.state();
        let git = || self.git_command();
        RepositoryStore::open(self.root(), &state, git)
            .unwrap()
            .update(|state| state.base = Some(BaseChoice::NoBase))
            .unwrap();
    }

    /// Trusts the commands at `HEAD`, as a person at `malefica trust`'s prompt would.
    fn trust(&self) {
        let state = self.state();
        let git = || self.git_command();
        let store = RepositoryStore::open(self.root(), &state, git).unwrap();
        let fs = RepositoryFs::open(self.root()).unwrap();
        let record = Record::new(self.root(), &fs, &state, git);
        let settings = load(self.root(), Base::NoBase, git).unwrap();
        grant(
            &store,
            &record,
            &settings,
            TrustSource::Trust,
            jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        )
        .unwrap();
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

    fn changed_in_head(&self) -> Vec<String> {
        self.git(&["show", "--name-only", "--format=", "HEAD"])
            .lines()
            .map(str::to_string)
            .collect()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `malefica init` says to add for one manager: where, the lines to copy without
/// their indent, and the commands its notes say to run after.
struct Printed {
    place: String,
    lines: Vec<String>,
    commands: Vec<String>,
}

fn printed(output: &str) -> Printed {
    let mut rest = output
        .lines()
        .skip_while(|line| !line.starts_with("Hooks: "))
        .skip(1);
    let place = rest.next().unwrap_or_default().to_string();
    let mut lines = Vec::new();
    let mut commands = Vec::new();
    for line in rest {
        if let Some(copied) = line.strip_prefix("    ") {
            lines.push(copied.to_string());
        } else if let Some(note) = line.strip_prefix("Then run `") {
            commands.push(note.split('`').next().unwrap().to_string());
        } else if line.starts_with("Base and trust: ") {
            break;
        }
    }
    assert!(place.ends_with(':') && !lines.is_empty(), "{output}");
    Printed {
        place,
        lines,
        commands,
    }
}

/// Adds what `malefica init` printed to the manager's files, as a person copying it
/// would, and runs the commands it named.
fn apply(project: &Project, manager: Manager, output: &str) {
    let printed = printed(output);
    match manager {
        Manager::Husky => {
            assert_eq!(printed.place, "In each file under `.husky/`, add its line:");
            for line in &printed.lines {
                let (file, call) = line.split_once(": ").unwrap();
                project.append(file, &format!("{call}\n"));
            }
        }
        Manager::Lefthook => {
            assert_eq!(printed.place, "In `lefthook.yml`, add:");
            project.append("lefthook.yml", &(printed.lines.join("\n") + "\n"));
        }
        Manager::PreCommit => {
            assert_eq!(
                printed.place,
                "In `.pre-commit-config.yaml`, add under `repos:`:"
            );
            project.write(
                ".pre-commit-config.yaml",
                &format!("repos:\n{}\n", printed.lines.join("\n")),
            );
        }
    }
    for command in printed.commands {
        let words: Vec<&str> = command.split_whitespace().collect();
        project.run_ok(words[0], &words[1..]);
    }
}

/// Sets Malefica up through `manager` as `malefica init` says, then commits, makes a
/// partial commit, and pushes through all four of its hooks.
fn hooks_run_through(manager: Manager) {
    let project = Project::new(manager);
    let init = project.run(env!("CARGO_BIN_EXE_malefica"), &["init"]);
    let output = text(&init.stdout);
    assert_eq!(
        init.status.code(),
        Some(1),
        "{output}{}",
        text(&init.stderr)
    );
    apply(&project, manager, &output);

    // The person chooses no base and writes the settings by hand, because init found
    // no project commands to detect here. Each commit runs all four hooks.
    project.choose_no_base();
    project.git(&["add", "-A"]);
    project.git(&["commit", "-q", "-m", "chore: run Malefica's hooks"]);
    project.write(".malefica/config/gates.toml", GATES);
    project.git(&["add", ".malefica/config"]);
    project.git(&["commit", "-q", "-m", "chore: configure Malefica"]);
    project.trust();
    let status = project.run(env!("CARGO_BIN_EXE_malefica"), &["check-config"]);
    for hook in ["pre-commit", "commit-msg", "post-commit", "pre-push"] {
        assert!(
            text(&status.stdout).contains(&format!("hook {hook}: runs")),
            "{}",
            text(&status.stdout)
        );
    }

    // pre-commit stages the slice and commit-msg adds the trailer.
    project.write("src/a.rs", "fn a() { 1; }\n");
    project.verify();
    project.git(&["add", "src/a.rs"]);
    project.git(&["commit", "-q", "-m", "feat: change a"]);
    let changed = project.changed_in_head();
    assert!(changed.contains(&"src/a.rs".to_string()), "{changed:?}");
    assert!(
        changed
            .iter()
            .any(|path| path.starts_with(".malefica/evidence/")),
        "{manager:?}: {changed:?}"
    );
    let message = project.git(&["log", "-1", "--format=%B"]);
    assert!(
        message.contains("\nMalefica-Record: "),
        "{manager:?}: {message}"
    );

    // An unobserved commit is refused.
    project.write("src/a.rs", "fn a() { 2; }\n");
    project.git(&["add", "src/a.rs"]);
    let refused = project.try_git(&["commit", "-q", "-m", "feat: change a again"]);
    assert!(!refused.status.success(), "{manager:?}");

    // post-commit keeps a partial commit's slice in the index.
    project.verify();
    project.git(&[
        "commit",
        "-q",
        "-m",
        "feat: change a again",
        "--",
        "src/a.rs",
    ]);
    assert!(
        project
            .changed_in_head()
            .iter()
            .any(|path| path.starts_with(".malefica/evidence/")),
        "{manager:?}: {:?}",
        project.changed_in_head()
    );
    assert_eq!(project.git(&["status", "--porcelain"]), "", "{manager:?}");

    // pre-push lets observed commits go and refuses one committed without the hooks.
    let remote = TempDir::new().unwrap();
    let bare = Command::new("git")
        .args(["init", "-q", "--bare"])
        .envs(project.env())
        .current_dir(remote.path())
        .status()
        .unwrap();
    assert!(bare.success());
    project.git(&["remote", "add", "origin", remote.path().to_str().unwrap()]);
    project.git(&["push", "-q", "origin", "main"]);
    project.write("src/a.rs", "fn a() { 3; }\n");
    project.git(&["add", "src/a.rs"]);
    project.git(&["commit", "-q", "--no-verify", "-m", "feat: skip the checks"]);
    let pushed = project.try_git(&["push", "-q", "origin", "main"]);
    // The pre-commit framework prints its hooks' output on standard output.
    let shown = text(&pushed.stdout) + &text(&pushed.stderr);
    assert!(!pushed.status.success(), "{manager:?}: {shown}");
    assert!(
        shown.contains("The push is refused, because the pull request check would fail it."),
        "{manager:?}: {shown}"
    );
    assert_eq!(
        project.git(&["rev-parse", "origin/main"]),
        project.git(&["rev-parse", "HEAD~1"]),
        "{manager:?}"
    );
}

#[test]
fn the_hooks_run_through_husky() {
    hooks_run_through(Manager::Husky);
}

#[test]
fn the_hooks_run_through_lefthook() {
    hooks_run_through(Manager::Lefthook);
}

#[test]
fn the_hooks_run_through_the_pre_commit_framework() {
    hooks_run_through(Manager::PreCommit);
}
