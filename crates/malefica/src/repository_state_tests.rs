//! Tests for the per-repository trust and base file, with real git.

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::thread;

use tempfile::TempDir;

use super::*;
use crate::gates_config::parse;
use crate::test_git::{committed_repo, git, git_output, hermetic_git};

/// A command set that differs for each `n`.
pub(crate) fn set(n: usize) -> CommandSet {
    let text = format!(
        "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"run {n}\"\n[test]\ntemplate = \"t {{name}}\"\n"
    );
    CommandSet::of(&parse(text.as_bytes()).unwrap())
}

fn at(seconds: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_800_000_000 + seconds).unwrap()
}

fn commit(text: &str) -> ObjectId {
    ObjectId::parse(&text.repeat(40)).unwrap()
}

struct Fixture {
    repo: TempDir,
    state: StateDir,
    _state_dir: TempDir,
}

fn fixture() -> Fixture {
    let state_dir = TempDir::new().unwrap();
    Fixture {
        repo: committed_repo(&[("a.txt", "a\n")]),
        state: StateDir::at(state_dir.path().join("malefica")),
        _state_dir: state_dir,
    }
}

#[test]
fn a_new_repository_has_an_empty_state() {
    let f = fixture();
    let store = RepositoryStore::open(f.repo.path(), &f.state, hermetic_git).unwrap();
    let state = store.read().unwrap();
    assert_eq!(state.base, None);
    assert!(state.trusted.is_empty());
    assert_eq!(&state.repository, store.id());
    assert_eq!(
        store.id().git_dir,
        f.repo
            .path()
            .join(".git")
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
    );
    assert_eq!(
        store.id().root.as_str(),
        git_output(f.repo.path(), &["rev-parse", "HEAD"])
    );
}

#[test]
fn a_repository_with_no_commits_cannot_be_trusted_yet() {
    let f = fixture();
    let empty = TempDir::new().unwrap();
    git(empty.path(), &["init", "-q"]);
    let error = RepositoryStore::open(empty.path(), &f.state, hermetic_git).unwrap_err();
    assert!(matches!(error, StateError::NoCommits), "{error:?}");
    assert!(
        error
            .to_string()
            .contains("commit .malefica/config/gates.toml"),
        "{error}"
    );
}

#[test]
fn worktrees_share_the_state_and_a_fresh_clone_does_not() {
    let f = fixture();
    let root = f.repo.path();
    let worktree = TempDir::new().unwrap();
    let worktree_path = worktree.path().join("second");
    git(
        root,
        &["worktree", "add", "-q", worktree_path.to_str().unwrap()],
    );
    let clone = TempDir::new().unwrap();
    let clone_path = clone.path().join("clone");
    git(
        root,
        &[
            "clone",
            "-q",
            root.to_str().unwrap(),
            clone_path.to_str().unwrap(),
        ],
    );

    let main = RepositoryStore::open(root, &f.state, hermetic_git).unwrap();
    main.update(|state| state.grant(set(1), TrustSource::Trust, at(0)).unwrap())
        .unwrap();
    let second = RepositoryStore::open(&worktree_path, &f.state, hermetic_git).unwrap();
    assert_eq!(second.id(), main.id());
    assert_eq!(second.read().unwrap().trusted.len(), 1);
    let cloned = RepositoryStore::open(&clone_path, &f.state, hermetic_git).unwrap();
    assert_eq!(cloned.id().root, main.id().root);
    assert_ne!(cloned.id(), main.id());
    assert!(cloned.read().unwrap().trusted.is_empty());
}

#[test]
fn the_file_is_canonical_json_readable_only_by_the_user() {
    let f = fixture();
    let store = RepositoryStore::open(f.repo.path(), &f.state, hermetic_git).unwrap();
    store
        .update(|state| {
            state.base = Some(BaseChoice::Ref {
                name: "refs/remotes/origin/main".to_string(),
                accepted: commit("a"),
            });
            state.grant(set(1), TrustSource::Init, at(0)).unwrap()
        })
        .unwrap();
    let path = f.state.path().join(&store.file);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.ends_with("}\n"));
    assert!(
        text.starts_with(&format!(
            "{{\"base\":{{\"accepted\":\"{}\",\"ref\":\"refs/remotes/origin/main\"}},\"repository\":",
            "a".repeat(40)
        )),
        "{text}"
    );
    assert!(
        text.contains("\"granted\":\"2027-01-15T08:00:00Z\",\"source\":\"init\""),
        "{text}"
    );
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let read = store.read().unwrap();
    assert_eq!(read.trusted[0].commands, set(1));
}

#[test]
fn the_base_is_stored_in_its_three_forms() {
    let f = fixture();
    let store = RepositoryStore::open(f.repo.path(), &f.state, hermetic_git).unwrap();
    for (base, json) in [
        (None, "\"base\":null"),
        (Some(BaseChoice::NoBase), "\"base\":{\"none\":true}"),
        (
            Some(BaseChoice::Ref {
                name: "refs/remotes/upstream/main".to_string(),
                accepted: commit("b"),
            }),
            "\"ref\":\"refs/remotes/upstream/main\"",
        ),
    ] {
        store.update(|state| state.base = base.clone()).unwrap();
        let text = std::fs::read_to_string(f.state.path().join(&store.file)).unwrap();
        assert!(text.contains(json), "{text}");
        assert_eq!(store.read().unwrap().base, base);
    }
}

#[test]
fn granting_twice_changes_nothing_and_revoking_removes_the_set() {
    let mut state = RepositoryState::empty(fixture_id());
    assert_eq!(
        state.grant(set(1), TrustSource::Trust, at(0)).unwrap(),
        Granted::New { dropped: None }
    );
    assert_eq!(
        state.grant(set(1), TrustSource::Init, at(5)).unwrap(),
        Granted::Already
    );
    assert_eq!(state.trusted.len(), 1);
    assert_eq!(state.trusted[0].source, TrustSource::Trust);
    let digest = set(1).digest().unwrap();
    assert!(state.trust_for(&digest).is_some());
    assert_eq!(state.revoke(&digest).unwrap().commands, set(1));
    assert!(state.trust_for(&digest).is_none());
    assert_eq!(state.revoke(&digest), None);
}

fn fixture_id() -> RepositoryId {
    RepositoryId {
        git_dir: "/r/.git".to_string(),
        root: commit("c"),
    }
}

#[test]
fn the_oldest_set_is_dropped_past_the_limit() {
    let mut state = RepositoryState::empty(fixture_id());
    for n in 0..MAX_TRUSTED_SETS {
        state
            .grant(set(n), TrustSource::Trust, at(i64::try_from(n).unwrap()))
            .unwrap();
    }
    let granted = state.grant(set(99), TrustSource::Trust, at(99)).unwrap();
    let Granted::New {
        dropped: Some(dropped),
    } = granted
    else {
        panic!("expected the oldest set to be dropped, got {granted:?}");
    };
    assert_eq!(dropped.commands, set(0));
    assert_eq!(state.trusted.len(), MAX_TRUSTED_SETS);
    assert_eq!(state.trusted.last().unwrap().commands, set(99));
}

/// Writes `text` as the store's file, bypassing every check.
fn plant(f: &Fixture, store: &RepositoryStore<'_>, text: &str) {
    let path = f.state.path().join(&store.file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn files_that_are_not_valid_trust_files_are_refused_with_the_way_out() {
    let f = fixture();
    let store = RepositoryStore::open(f.repo.path(), &f.state, hermetic_git).unwrap();
    store
        .update(|state| state.grant(set(1), TrustSource::Trust, at(0)).unwrap())
        .unwrap();
    let good = std::fs::read_to_string(f.state.path().join(&store.file)).unwrap();
    let other_digest = set(2).digest().unwrap();
    let digest = set(1).digest().unwrap();
    for (text, reason) in [
        ("not json".to_string(), "expected"),
        (good.replace("\"version\":1", "\"version\":2"), "version 2"),
        (
            good.replace("\"version\":1", "\"version\":1,\"extra\":1"),
            "unknown field",
        ),
        (
            good.replace(digest.as_str(), other_digest.as_str()),
            "holds commands whose digest is",
        ),
        (
            good.replace(
                "\"base\":null",
                &format!("\"base\":{{\"accepted\":\"{}\"}}", "a".repeat(40)),
            ),
            "`base` must be",
        ),
        (
            good.replace("\"base\":null", "\"base\":{\"none\":false}"),
            "`base` must be",
        ),
        (
            good.replace(
                "\"base\":null",
                &format!(
                    "\"base\":{{\"accepted\":\"{}\",\"ref\":\"refs/heads/main\"}}",
                    "a".repeat(40)
                ),
            ),
            "is not a remote-tracking ref",
        ),
    ] {
        plant(&f, &store, &text);
        let error = store.read().unwrap_err();
        let message = error.to_string();
        assert!(
            matches!(error, StateError::Unreadable { .. }),
            "{text}: {error:?}"
        );
        assert!(message.contains(reason), "{text}: {message}");
        assert!(message.ends_with("remove it, then run `malefica trust` to choose the base and trust the commands again"), "{message}");
        // A change refuses too, so nothing is written over the bad file.
        assert!(store.update(|_| ()).is_err());
        assert_eq!(
            std::fs::read_to_string(f.state.path().join(&store.file)).unwrap(),
            text
        );
    }
}

#[test]
fn more_sets_than_the_limit_in_a_file_are_refused() {
    let mut state = RepositoryState::empty(fixture_id());
    for n in 0..=MAX_TRUSTED_SETS {
        state.trusted.push(TrustGrant {
            commands: set(n),
            digest: set(n).digest().unwrap(),
            granted: "2027-01-15T08:00:00Z".to_string(),
            source: TrustSource::Trust,
        });
    }
    assert!(state.check().unwrap_err().contains("more than 32"));
}

#[test]
fn a_file_from_another_repository_is_refused() {
    let f = fixture();
    let store = RepositoryStore::open(f.repo.path(), &f.state, hermetic_git).unwrap();
    let foreign = RepositoryState::empty(fixture_id());
    plant(&f, &store, &encode(&foreign).unwrap());
    let error = store.read().unwrap_err();
    assert!(
        matches!(error, StateError::OtherRepository { .. }),
        "{error:?}"
    );
    assert!(error.to_string().contains("/r/.git"), "{error}");
}

#[test]
fn concurrent_changes_are_all_kept() {
    let f = fixture();
    let state = Arc::new(StateDir::at(f.state.path().to_path_buf()));
    let root = f.repo.path().to_path_buf();
    let handles: Vec<_> = (0..8)
        .map(|n| {
            let state = Arc::clone(&state);
            let root = root.clone();
            thread::spawn(move || {
                let store = RepositoryStore::open(&root, &state, hermetic_git).unwrap();
                store
                    .update(|state| state.grant(set(n), TrustSource::Trust, at(0)).unwrap())
                    .unwrap();
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    let store = RepositoryStore::open(&root, &state, hermetic_git).unwrap();
    assert_eq!(store.read().unwrap().trusted.len(), 8);
}

#[test]
fn a_held_state_lock_makes_others_wait_and_then_give_up() {
    let f = fixture();
    let lock = Path::new("repositories/x.lock");
    let held = f.state.lock(lock, Duration::ZERO).unwrap();
    let error = f.state.lock(lock, Duration::from_millis(100)).unwrap_err();
    assert!(matches!(error, StateDirError::Busy { .. }), "{error:?}");
    assert!(
        error.to_string().contains("wait for it to finish"),
        "{error}"
    );
    drop(held);
    // A child process another test forks can hold the file for a moment until it
    // execs, so the released lock gets a short wait rather than none.
    f.state.lock(lock, Duration::from_secs(5)).unwrap();
    assert!(f.state.lock(Path::new("../x"), Duration::ZERO).is_err());
}

#[test]
fn git_failures_are_errors() {
    let f = fixture();
    let outside = TempDir::new().unwrap();
    let error = RepositoryStore::open(outside.path(), &f.state, hermetic_git).unwrap_err();
    assert!(matches!(error, StateError::Root(_)), "{error:?}");
    let error = common_git_dir(outside.path(), &hermetic_git).unwrap_err();
    assert!(matches!(error, StateError::GitDir { .. }), "{error:?}");
    let error =
        common_git_dir(f.repo.path(), &|| Command::new("malefica-no-such-git")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("run Malefica inside a git repository"),
        "{error}"
    );
}
