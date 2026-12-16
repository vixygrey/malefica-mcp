//! The verify gate on Rust, JavaScript, Python, and Go projects, through the public
//! API: each project's own test command passes, then fails once its code is broken,
//! and each run is recorded under the trusted commands.
//!
//! The commands run with the real `PATH` and `HOME`, so these tests need `cargo`,
//! `node` and `npm`, `python3`, and `go` installed, as the CI runners have them.

// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::fs;
use std::path::Path;
use std::process::Command;

use malefica::base_config::{Base, load};
use malefica::fs_boundary::RepositoryFs;
use malefica::record_entry::{Body, GateStatus, ObjectId, TrustSource};
use malefica::record_store::Record;
use malefica::repository_state::{BaseChoice, RepositoryStore};
use malefica::state_dir::StateDir;
use malefica::trust;
use malefica::verify_gate::{Worktree, verify};
use tempfile::TempDir;

/// One project: its files, its verify command, and an edit that breaks its test.
struct Case {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    verify: &'static str,
    template: &'static str,
    broken: (&'static str, &'static str),
}

const CASES: &[Case] = &[
    Case {
        name: "rust",
        files: &[
            (
                "Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            ),
            (".gitignore", "target/\nCargo.lock\n"),
            (
                "src/lib.rs",
                "pub fn answer() -> u8 { 42 }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn returns_the_answer() {\n        assert_eq!(super::answer(), 42);\n    }\n}\n",
            ),
        ],
        verify: "cargo test --quiet",
        template: "cargo test --quiet {name}",
        broken: (
            "src/lib.rs",
            "pub fn answer() -> u8 { 41 }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn returns_the_answer() {\n        assert_eq!(super::answer(), 42);\n    }\n}\n",
        ),
    },
    Case {
        name: "javascript",
        files: &[
            (
                "package.json",
                "{\"name\": \"demo\", \"private\": true, \"scripts\": {\"test\": \"node --test\"}}\n",
            ),
            ("answer.js", "module.exports = () => 42;\n"),
            (
                "test/answer.test.js",
                "const test = require('node:test');\nconst assert = require('node:assert');\nconst answer = require('../answer.js');\ntest('returns the answer', () => assert.strictEqual(answer(), 42));\n",
            ),
        ],
        verify: "npm test --silent",
        template: "node --test {file}",
        broken: ("answer.js", "module.exports = () => 41;\n"),
    },
    Case {
        name: "python",
        files: &[
            ("answer.py", "def answer():\n    return 42\n"),
            ("tests/__init__.py", ""),
            (
                "tests/test_answer.py",
                "import unittest\n\nfrom answer import answer\n\n\nclass AnswerTest(unittest.TestCase):\n    def test_returns_the_answer(self):\n        self.assertEqual(answer(), 42)\n",
            ),
        ],
        verify: "python3 -B -m unittest discover -s tests -t .",
        template: "python3 -B -m unittest {name}",
        broken: ("answer.py", "def answer():\n    return 41\n"),
    },
    Case {
        name: "go",
        files: &[
            ("go.mod", "module example.com/demo\n\ngo 1.21\n"),
            (
                "answer.go",
                "package demo\n\nfunc Answer() int { return 42 }\n",
            ),
            (
                "answer_test.go",
                "package demo\n\nimport \"testing\"\n\nfunc TestAnswer(t *testing.T) {\n\tif Answer() != 42 {\n\t\tt.Fatal(\"wrong answer\")\n\t}\n}\n",
            ),
        ],
        verify: "go test ./...",
        template: "go test -run {name} ./...",
        broken: (
            "answer.go",
            "package demo\n\nfunc Answer() int { return 41 }\n",
        ),
    },
];

fn git() -> Command {
    let mut command = Command::new("git");
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

fn git_in(root: &Path, args: &[&str]) {
    let status = git()
        .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
        .args(args)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// Sets up `case` upstream, clones it, chooses `origin/main`, and trusts its commands.
fn exercise(case: &Case) {
    let upstream = TempDir::new().unwrap();
    for (path, body) in case.files {
        write(upstream.path(), path, body);
    }
    let gates = format!(
        "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"{}\"\ntimeout = \"10m\"\n[test]\ntemplate = \"{}\"\n",
        case.verify, case.template
    );
    write(upstream.path(), ".malefica/config/gates.toml", &gates);
    git_in(upstream.path(), &["init", "-q", "-b", "main"]);
    git_in(upstream.path(), &["add", "-A"]);
    git_in(upstream.path(), &["commit", "-q", "-m", "chore: start"]);
    let clone_dir = TempDir::new().unwrap();
    let clone = clone_dir.path().join("clone");
    git_in(
        upstream.path(),
        &[
            "clone",
            "-q",
            upstream.path().to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );

    let state_dir = TempDir::new().unwrap();
    let state = StateDir::at(state_dir.path().join("malefica"));
    let fs = RepositoryFs::open(&clone).unwrap();
    let store = RepositoryStore::open(&clone, &state, git).unwrap();
    let record = Record::new(&clone, &fs, &state, git);
    let output = git()
        .args(["rev-parse", "refs/remotes/origin/main"])
        .current_dir(&clone)
        .output()
        .unwrap();
    let base = String::from_utf8(output.stdout).unwrap().trim().to_string();
    store
        .update(|state| {
            state.base = Some(BaseChoice::Ref {
                name: "refs/remotes/origin/main".to_string(),
                accepted: ObjectId::parse(&base).unwrap(),
            });
        })
        .unwrap();
    let settings = load(
        &clone,
        Base::Ref {
            name: "origin/main",
            commit: &base,
        },
        git,
    )
    .unwrap();
    trust::grant(
        &store,
        &record,
        &settings,
        TrustSource::Trust,
        jiff::Timestamp::now(),
    )
    .unwrap();

    let worktree = Worktree {
        root: &clone,
        fs: &fs,
        store: &store,
        record: &record,
        git,
        session: None,
        client: None,
        cancel: &malefica::cancel::Cancel::new(),
        progress: &malefica::progress::Progress::none(),
    };
    let lookup = |name: &str| std::env::var_os(name);

    let passing = verify(&worktree, &settings, lookup).unwrap();
    assert!(passing.passed(), "{}: {:?}", case.name, passing.summary());

    write(&clone, case.broken.0, case.broken.1);
    let failing = verify(&worktree, &settings, lookup).unwrap();
    assert!(!failing.passed(), "{}: the broken code passed", case.name);
    assert_eq!(
        failing.receipts[0].status,
        GateStatus::Failure,
        "{}: {:?}",
        case.name,
        failing.summary()
    );
    assert!(
        failing.changed.is_empty(),
        "{}: {:?}",
        case.name,
        failing.changed
    );

    let entries = record.read().unwrap();
    let runs: Vec<&Body> = entries
        .iter()
        .map(|entry| &entry.body)
        .filter(|body| matches!(body, Body::VerifyGate { .. }))
        .collect();
    assert_eq!(runs.len(), 2, "{}", case.name);
    // The failing run observed the broken file; the passing run observed none.
    let Body::VerifyGate { tested_start, .. } = runs[1] else {
        unreachable!()
    };
    assert_eq!(tested_start.len(), 1, "{}: {tested_start:?}", case.name);
    assert_eq!(tested_start[0].path, case.broken.0, "{}", case.name);
}

#[test]
fn a_rust_project() {
    exercise(&CASES[0]);
}

#[test]
fn a_javascript_project() {
    exercise(&CASES[1]);
}

#[test]
fn a_python_project() {
    exercise(&CASES[2]);
}

#[test]
fn a_go_project() {
    exercise(&CASES[3]);
}
