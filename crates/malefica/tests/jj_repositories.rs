//! Colocated Jujutsu repositories (ADR-0013): each jj workspace is a worktree with its
//! own record, queue, and chain, trust and the base are shared, and `jj undo` and
//! `jj op restore` add no gap, because evidence binds to content.
//!
//! These tests run the `jj` that `cargo xtask install-tools` puts in
//! `target/xtask-tools/bin/jj`, at the version `xtask/tools.toml` pins.

// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use malefica::base_config::{Base, Settings, load};
use malefica::fs_boundary::RepositoryFs;
use malefica::gate_queue::wait_turn;
use malefica::gate_run::Worktree;
use malefica::record_entry::{ObjectId, TrustSource};
use malefica::record_query::{Coverage, covering_run, tree_ids};
use malefica::record_store::Record;
use malefica::repository_state::{BaseChoice, RepositoryStore};
use malefica::state_dir::StateDir;
use malefica::tested_content::identify;
use malefica::verify_gate::verify;
use malefica::{committed_config, trust};
use tempfile::TempDir;

const GATES: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"true {name}\"\n";

fn jj_binary() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/xtask-tools/bin/jj");
    assert!(
        path.exists(),
        "these tests need the pinned jj; run `cargo xtask install-tools jj-cli`"
    );
    path
}

fn jj(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(jj_binary())
        .args(args)
        .env("JJ_CONFIG", "/dev/null")
        .env("JJ_USER", "T")
        .env("JJ_EMAIL", "t@e.st")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "jj {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn git() -> Command {
    let mut command = Command::new("git");
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

fn lookup(name: &str) -> Option<OsString> {
    (name == "PATH").then(|| OsString::from("/usr/bin:/bin"))
}

/// A colocated jj repository whose first commit holds the settings and `src/a.rs`,
/// with a private state directory.
struct Repo {
    _dir: TempDir,
    main: PathBuf,
    _state_dir: TempDir,
    state: StateDir,
}

impl Repo {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let main = dir.path().join("main");
        fs::create_dir_all(main.join(".malefica/config")).unwrap();
        fs::create_dir_all(main.join("src")).unwrap();
        jj(&main, &["git", "init", "--colocate", "--quiet"]);
        fs::write(main.join(".malefica/config/gates.toml"), GATES).unwrap();
        fs::write(main.join("src/a.rs"), "fn a() {}\n").unwrap();
        // `malefica init` writes this rule (ADR-0002). Under jj it matters more than
        // under git: jj snapshots every file that is not ignored, so without it,
        // `jj undo` would rewind the evidence record itself.
        fs::write(main.join(".gitignore"), ".malefica/runtime/\n").unwrap();
        jj(&main, &["commit", "--quiet", "-m", "chore: start"]);
        let state_dir = TempDir::new().unwrap();
        Self {
            main,
            state: StateDir::at(state_dir.path().join("malefica")),
            _state_dir: state_dir,
            _dir: dir,
        }
    }

    fn store(&self, root: &Path) -> RepositoryStore<'_> {
        RepositoryStore::open(root, &self.state, git).unwrap()
    }

    fn settings(root: &Path) -> Settings {
        load(root, Base::NoBase, git).unwrap()
    }

    /// Chooses no base, as a repository with no remote does, and trusts the commands.
    fn trust_from(&self, root: &Path) {
        let store = self.store(root);
        store
            .update(|state| state.base = Some(BaseChoice::NoBase))
            .unwrap();
        let fs = RepositoryFs::open(root).unwrap();
        let record = Record::new(root, &fs, &self.state, git);
        trust::grant(
            &store,
            &record,
            &Self::settings(root),
            TrustSource::Trust,
            jiff::Timestamp::UNIX_EPOCH,
        )
        .unwrap();
    }

    /// Runs the verify gate in `root`, which passes.
    fn verify(&self, root: &Path) {
        let fs = RepositoryFs::open(root).unwrap();
        let store = self.store(root);
        let record = Record::new(root, &fs, &self.state, git);
        let worktree = Worktree {
            root,
            fs: &fs,
            store: &store,
            record: &record,
            git,
            session: None,
            client: None,
            cancel: &malefica::cancel::Cancel::new(),
            progress: &malefica::progress::Progress::none(),
        };
        assert!(
            verify(&worktree, &Self::settings(root), lookup)
                .unwrap()
                .passed()
        );
    }

    /// Whether a passing run in `root`'s record observed the current `src/a.rs`.
    fn observed(&self, root: &Path) -> bool {
        let fs = RepositoryFs::open(root).unwrap();
        let record = Record::new(root, &fs, &self.state, git);
        let current = identify(root, &["src/a.rs".to_string()], git).unwrap();
        let committed: BTreeMap<String, Option<ObjectId>> = current
            .into_iter()
            .map(|file| (file.path, file.blob))
            .collect();
        let entries = record.read().unwrap();
        let coverage = covering_run(&entries, &committed, |commit, paths: &BTreeSet<String>| {
            tree_ids(root, commit, paths, git)
        })
        .unwrap();
        matches!(coverage, Coverage::Covered { .. })
    }

    fn chain(root: &Path, state: &StateDir) -> Option<String> {
        let fs = RepositoryFs::open(root).unwrap();
        Record::new(root, &fs, state, git)
            .read()
            .unwrap()
            .first()
            .map(|entry| format!("{:?}", entry.body))
    }
}

#[test]
fn each_jj_workspace_is_a_worktree_sharing_trust_and_the_base() {
    let repo = Repo::new();
    let second = repo.main.parent().unwrap().join("second");
    jj(
        &repo.main,
        &[
            "workspace",
            "add",
            "--quiet",
            "-r",
            "@-",
            second.to_str().unwrap(),
        ],
    );
    assert!(
        committed_config::head_commit(&second, git)
            .unwrap()
            .is_some()
    );

    // Trust and the base, chosen in one workspace, hold in the other.
    repo.trust_from(&repo.main);
    let shared = repo.store(&second);
    assert_eq!(shared.id(), repo.store(&repo.main).id());
    assert_eq!(shared.read().unwrap().base, Some(BaseChoice::NoBase));
    trust::check(&shared, &Repo::settings(&second)).unwrap();

    // Each workspace has its own record and chain.
    repo.verify(&repo.main);
    assert!(!second.join(".malefica/runtime").exists());
    repo.verify(&second);
    let main_chain = Repo::chain(&repo.main, &repo.state).unwrap();
    let second_chain = Repo::chain(&second, &repo.state).unwrap();
    assert_ne!(main_chain, second_chain);

    // And its own gate queue: a run held in one does not wait in the other.
    let main_fs = RepositoryFs::open(&repo.main).unwrap();
    let second_fs = RepositoryFs::open(&second).unwrap();
    let _held = wait_turn(
        &main_fs,
        Duration::from_secs(5),
        &malefica::cancel::Cancel::new(),
        &malefica::progress::Progress::none(),
    )
    .unwrap();
    let turn = wait_turn(
        &second_fs,
        Duration::from_millis(200),
        &malefica::cancel::Cancel::new(),
        &malefica::progress::Progress::none(),
    )
    .unwrap();
    assert!(turn.waited_ms() < 200);
}

#[test]
fn jj_undo_and_op_restore_leave_evidence_bound_to_content() {
    let repo = Repo::new();
    repo.trust_from(&repo.main);
    let main = repo.main.clone();

    fs::write(main.join("src/a.rs"), "fn a() { 1; }\n").unwrap();
    jj(&main, &["status"]);
    repo.verify(&main);
    assert!(repo.observed(&main), "the verified content is observed");

    // A change jj records as an operation leaves the code unobserved.
    fs::write(main.join("src/a.rs"), "fn a() { 2; }\n").unwrap();
    jj(&main, &["status"]);
    let changed_op = jj(
        &main,
        &[
            "op",
            "log",
            "--no-graph",
            "-n",
            "1",
            "-T",
            "self.id().short()",
        ],
    );
    assert!(!repo.observed(&main), "edited content is not observed");

    // Undoing it restores the observed content, which stays observed.
    jj(&main, &["undo", "--quiet"]);
    assert_eq!(
        fs::read_to_string(main.join("src/a.rs")).unwrap(),
        "fn a() { 1; }\n"
    );
    assert!(repo.observed(&main), "restored content is observed again");

    // Restoring the operation brings back the unobserved code.
    jj(&main, &["op", "restore", "--quiet", changed_op.trim()]);
    assert_eq!(
        fs::read_to_string(main.join("src/a.rs")).unwrap(),
        "fn a() { 2; }\n"
    );
    assert!(
        !repo.observed(&main),
        "content restored by jj op restore is not observed"
    );
}

/// ADR-0013: a pull request pushed from jj, its code in one commit and its slice in an
/// evidence commit at the tip, passes the pull request check once its final code was
/// observed. Writing the slice is what `malefica evidence commit` does (#12).
#[test]
fn a_pull_request_with_one_evidence_commit_at_its_tip_passes() {
    use malefica::pr_check::{Verdict, check};
    use malefica::rules_config::Evidence;
    use malefica::slice::{Cut, EVIDENCE_DIR, cut, history_heads, next_from, published_paths};

    let repo = Repo::new();
    let root = repo.main.clone();
    repo.trust_from(&root);
    let rev = |spec: &str| {
        let output = git()
            .args(["rev-parse", spec])
            .current_dir(&root)
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    let base = rev("HEAD");
    fs::write(root.join("src/a.rs"), "fn a() { 1; }\n").unwrap();
    repo.verify(&root);
    jj(&root, &["commit", "--quiet", "-m", "feat: change a"]);

    // The evidence commit: a slice of every entry, committed alone with jj.
    let fs_root = RepositoryFs::open(&root).unwrap();
    let record = Record::new(&root, &fs_root, &repo.state, git);
    let entries = record.read_entries().unwrap();
    let malefica::record_entry::Body::Opened { chain, .. } = &entries[0].1.body else {
        panic!()
    };
    let tip = ObjectId::parse(&rev("HEAD")).unwrap();
    let tree = rev("HEAD^{tree}");
    let published = published_paths(&root, &[&tree, &base], git).unwrap();
    let history = history_heads(&root, Some(&tip), &entries, git).unwrap();
    let evidence = Evidence::default();
    let slices = cut(
        &entries,
        &Cut {
            from: next_from(chain, []),
            config: None,
            published: &published,
            history: &history,
            evidence: &evidence,
        },
    )
    .unwrap();
    fs::create_dir_all(root.join(EVIDENCE_DIR)).unwrap();
    for slice in &slices {
        fs::write(
            root.join(EVIDENCE_DIR).join(slice.file_name()),
            slice.to_bytes().unwrap(),
        )
        .unwrap();
    }
    jj(
        &root,
        &["commit", "--quiet", "-m", "chore: evidence", EVIDENCE_DIR],
    );

    let head = rev("HEAD");
    let Verdict::Judged(judgement) = check(&root, &base, &head, git).unwrap() else {
        panic!("not judged")
    };
    assert!(judgement.passed(), "{}", judgement.report().unwrap());
    assert_eq!(judgement.files.len(), 1);
    assert_eq!(judgement.commits.len(), 2);
    // The code commit itself carries no slice, which the per-commit report shows is
    // fine: its content was observed by the run the tip's slice holds.
    assert!(judgement.commits[0].unobserved.is_empty());
}
