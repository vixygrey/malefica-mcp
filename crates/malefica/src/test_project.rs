//! A project fixture for tests of trust and the gates: an upstream repository holding
//! `.malefica/config/gates.toml`, a clone whose `origin/main` is the base, a private
//! user state directory, and the clone's evidence record.

use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

use crate::base_config::{Base, Settings, load};
use crate::fs_boundary::RepositoryFs;
use crate::record_entry::ObjectId;
use crate::record_store::Record;
use crate::repository_state::{BaseChoice, RepositoryStore};
use crate::state_dir::StateDir;
use crate::test_git::{committed_repo, git, git_output, hermetic_git, write};

/// The base ref the fixture uses.
pub const MAIN: &str = "refs/remotes/origin/main";

/// A `gates.toml` whose commands pass, fail, or print as asked.
pub fn gates(verify: &[(&str, &str)], template: &str) -> String {
    let mut text = String::from("version = 1\n");
    for (name, run) in verify {
        text.push_str(&format!(
            "[[verify.command]]\nname = \"{name}\"\nrun = \"{run}\"\n"
        ));
    }
    text.push_str(&format!("[test]\ntemplate = \"{template}\"\n"));
    text
}

pub struct Project {
    pub upstream: TempDir,
    _clone_dir: TempDir,
    pub clone: PathBuf,
    pub state: StateDir,
    _state_dir: TempDir,
    pub fs: RepositoryFs,
}

impl Project {
    /// A project whose upstream commits `files` and whose clone has fetched them.
    pub fn new(files: &[(&str, &str)]) -> Self {
        let upstream = committed_repo(files);
        let clone_dir = TempDir::new().unwrap();
        let clone = clone_dir.path().join("clone");
        git(
            upstream.path(),
            &[
                "clone",
                "-q",
                upstream.path().to_str().unwrap(),
                clone.to_str().unwrap(),
            ],
        );
        let state_dir = TempDir::new().unwrap();
        let fs = RepositoryFs::open(&clone).unwrap();
        Self {
            upstream,
            _clone_dir: clone_dir,
            clone,
            state: StateDir::at(state_dir.path().join("malefica")),
            _state_dir: state_dir,
            fs,
        }
    }

    /// A project with `gates_toml` as its settings.
    pub fn with_gates(gates_toml: &str) -> Self {
        Self::new(&[
            (".malefica/config/gates.toml", gates_toml),
            ("src/lib.rs", "fn a() {}\n"),
        ])
    }

    pub fn root(&self) -> &Path {
        &self.clone
    }

    pub fn store(&self) -> RepositoryStore<'_> {
        RepositoryStore::open(&self.clone, &self.state, hermetic_git).unwrap()
    }

    pub fn record(&self) -> Record<'_, fn() -> Command> {
        Record::new(&self.clone, &self.fs, &self.state, hermetic_git)
    }

    /// The commit `origin/main` points to in the clone.
    pub fn base_commit(&self) -> ObjectId {
        ObjectId::parse(&git_output(&self.clone, &["rev-parse", MAIN])).unwrap()
    }

    /// Chooses `origin/main` as the base, at its current commit.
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

    /// The settings at the base.
    pub fn settings(&self) -> Settings {
        let commit = self.base_commit();
        load(
            &self.clone,
            Base::Ref {
                name: "origin/main",
                commit: commit.as_str(),
            },
            hermetic_git,
        )
        .unwrap()
    }

    /// Commits `files` upstream and fetches them into the clone.
    pub fn upstream_commit(&self, files: &[(&str, &str)]) {
        for (path, body) in files {
            write(self.upstream.path(), path, body);
        }
        git(self.upstream.path(), &["add", "-A"]);
        git(
            self.upstream.path(),
            &["commit", "-q", "-m", "chore: change"],
        );
        git(&self.clone, &["fetch", "-q"]);
    }
}
