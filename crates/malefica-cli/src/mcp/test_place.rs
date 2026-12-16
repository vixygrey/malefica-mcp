//! A worktree fixture for the tool tests: an upstream repository holding the settings,
//! a clone whose `origin/main` is the base, and a private user state directory.

use std::fs;
use std::path::Path;
use std::process::Command;

use malefica::base_config::{Base, Settings, load};
use malefica::fs_boundary::RepositoryFs;
use malefica::record_entry::{ObjectId, TrustSource};
use malefica::record_store::Record;
use malefica::repository_state::{BaseChoice, RepositoryStore};
use malefica::state_dir::StateDir;
use malefica::trust::grant;
use tempfile::TempDir;

use super::tools::{Caller, Place};

/// The base ref the fixture chooses.
pub const MAIN: &str = "refs/remotes/origin/main";

/// The test file red runs.
pub const TEST: &str = "tests/a.sh";

/// Settings whose test template runs a shell script, and whose verify command checks
/// the same file the test does.
pub const GATES: &str = "version = 1\n[[verify.command]]\nname = \"check\"\nrun = \"grep -q fixed src/a.txt\"\n[test]\ntemplate = \"sh {file}\"\n";

/// A `git` command that ignores global and system configuration.
pub fn hermetic_git() -> Command {
    let mut command = Command::new("git");
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

/// Runs `git` in `root` with a fixed identity, and fails the test when it fails.
pub fn git(root: &Path, args: &[&str]) {
    let ok = hermetic_git()
        .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
        .args(args)
        .current_dir(root)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

/// Writes `body` to `relative` under `root`, creating parent directories.
pub fn write(root: &Path, relative: &str, body: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

pub struct TestPlace {
    _upstream: TempDir,
    _clone_dir: TempDir,
    _state_dir: TempDir,
    pub place: Place,
}

impl TestPlace {
    /// A clone of an upstream that commits `files`, with no base chosen yet.
    pub fn new(files: &[(&str, &str)]) -> Self {
        let upstream = TempDir::new().unwrap();
        for (path, body) in files {
            write(upstream.path(), path, body);
        }
        git(upstream.path(), &["init", "-q", "-b", "main"]);
        git(upstream.path(), &["add", "-A"]);
        git(upstream.path(), &["commit", "-q", "-m", "chore: fixture"]);
        let clone_dir = TempDir::new().unwrap();
        let root = clone_dir.path().join("clone");
        git(
            upstream.path(),
            &[
                "clone",
                "-q",
                upstream.path().to_str().unwrap(),
                root.to_str().unwrap(),
            ],
        );
        let state_dir = TempDir::new().unwrap();
        let place = Place {
            fs: RepositoryFs::open(&root).unwrap(),
            root,
            state: StateDir::at(state_dir.path().join("malefica")),
        };
        Self {
            _upstream: upstream,
            _clone_dir: clone_dir,
            _state_dir: state_dir,
            place,
        }
    }

    /// A project with [`GATES`], `origin/main` chosen as its base, and its commands
    /// trusted, with a failing test and the file it checks in the worktree.
    pub fn trusted() -> Self {
        let project = Self::untrusted();
        grant(
            &project.store(),
            &project.record(),
            &project.settings(),
            TrustSource::Trust,
            jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        )
        .unwrap();
        project
    }

    /// As [`Self::trusted`], without the trust.
    pub fn untrusted() -> Self {
        let project = Self::new(&[
            (".malefica/config/gates.toml", GATES),
            ("src/a.txt", "broken\n"),
        ]);
        project.choose_main();
        write(project.root(), TEST, "grep -q fixed src/a.txt\n");
        project
    }

    pub fn root(&self) -> &Path {
        &self.place.root
    }

    /// Another handle on this worktree and state directory, for a server to own.
    pub fn another_place(&self) -> Place {
        Place {
            root: self.place.root.clone(),
            fs: RepositoryFs::open(&self.place.root).unwrap(),
            state: self.place.state.clone(),
        }
    }

    pub fn store(&self) -> RepositoryStore<'_> {
        RepositoryStore::open(&self.place.root, &self.place.state, hermetic_git).unwrap()
    }

    pub fn record(&self) -> Record<'_, fn() -> Command> {
        Record::new(
            &self.place.root,
            &self.place.fs,
            &self.place.state,
            hermetic_git,
        )
    }

    pub fn base_commit(&self) -> ObjectId {
        let output = hermetic_git()
            .args(["rev-parse", MAIN])
            .current_dir(self.root())
            .output()
            .unwrap();
        assert!(output.status.success());
        ObjectId::parse(String::from_utf8(output.stdout).unwrap().trim()).unwrap()
    }

    pub fn choose_main(&self) {
        let accepted = self.base_commit();
        self.store()
            .update(|state| {
                state.base = Some(BaseChoice::Ref {
                    name: MAIN.to_string(),
                    accepted,
                });
            })
            .unwrap();
    }

    pub fn settings(&self) -> Settings {
        let commit = self.base_commit();
        load(
            self.root(),
            Base::Ref {
                name: "origin/main",
                commit: commit.as_str(),
            },
            hermetic_git,
        )
        .unwrap()
    }
}

/// The caller every tool test uses.
pub fn caller() -> Caller {
    Caller {
        session: "5".repeat(32),
        client: Some("test-host".to_string()),
    }
}
