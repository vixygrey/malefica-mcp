//! Tests for resolving the base, with a real remote and clone.

use tempfile::TempDir;

use super::*;
use crate::state_dir::StateDir;
use crate::test_git::{committed_repo, git, git_output, hermetic_git, write};

const MAIN: &str = "refs/remotes/origin/main";

/// An upstream repository, a clone of it, and a state directory.
struct Fixture {
    upstream: TempDir,
    _clone_dir: TempDir,
    clone: std::path::PathBuf,
    state: StateDir,
    _state_dir: TempDir,
}

fn fixture() -> Fixture {
    let upstream = committed_repo(&[("a.txt", "a\n")]);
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
    Fixture {
        upstream,
        _clone_dir: clone_dir,
        clone,
        state: StateDir::at(state_dir.path().join("malefica")),
        _state_dir: state_dir,
    }
}

fn head(root: &Path) -> ObjectId {
    ObjectId::parse(&git_output(root, &["rev-parse", "HEAD"])).unwrap()
}

fn upstream_commit(f: &Fixture, file: &str) -> ObjectId {
    write(f.upstream.path(), file, "x\n");
    git(f.upstream.path(), &["add", "-A"]);
    git(f.upstream.path(), &["commit", "-q", "-m", "feat: more"]);
    git(&f.clone, &["fetch", "-q"]);
    head(f.upstream.path())
}

fn choose(store: &RepositoryStore<'_>, accepted: ObjectId) {
    store
        .update(|state| {
            state.base = Some(BaseChoice::Ref {
                name: MAIN.to_string(),
                accepted,
            });
        })
        .unwrap();
}

#[test]
fn a_remote_tracking_ref_resolves_to_its_commit() {
    let f = fixture();
    assert_eq!(
        resolve_ref(&f.clone, MAIN, &hermetic_git).unwrap(),
        head(f.upstream.path())
    );
}

#[test]
fn only_remote_tracking_refs_can_be_the_base() {
    let f = fixture();
    for name in [
        "refs/heads/main",
        "main",
        "origin/main",
        "refs/remotes/",
        "-x",
    ] {
        let error = resolve_ref(&f.clone, name, &hermetic_git).unwrap_err();
        assert!(
            matches!(error, BaseError::NotRemote { .. }),
            "{name}: {error:?}"
        );
        assert!(
            error
                .to_string()
                .contains("a branch the agent can commit or push to cannot be the base")
        );
    }
}

#[test]
fn a_ref_that_is_gone_says_how_to_bring_it_back() {
    let f = fixture();
    let error = resolve_ref(&f.clone, "refs/remotes/origin/gone", &hermetic_git).unwrap_err();
    assert!(matches!(error, BaseError::Missing { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        "the base `origin/gone` no longer exists; run `git fetch` to bring it back, or choose another base with `malefica trust --base`"
    );
}

#[test]
fn a_base_not_yet_chosen_is_refused_and_no_base_reads_head() {
    let f = fixture();
    let store = RepositoryStore::open(&f.clone, &f.state, hermetic_git).unwrap();
    let error = current_base(&f.clone, &store, hermetic_git).unwrap_err();
    assert!(matches!(error, BaseError::NotChosen), "{error:?}");
    assert!(
        error
            .to_string()
            .contains("run `malefica trust` in a terminal")
    );
    store
        .update(|state| state.base = Some(BaseChoice::NoBase))
        .unwrap();
    assert_eq!(
        current_base(&f.clone, &store, hermetic_git).unwrap(),
        ResolvedBase::NoBase
    );
    assert_eq!(ResolvedBase::NoBase.as_base(), Base::NoBase);
}

#[test]
fn an_unmoved_base_is_used_as_it_is() {
    let f = fixture();
    let store = RepositoryStore::open(&f.clone, &f.state, hermetic_git).unwrap();
    let commit = head(f.upstream.path());
    choose(&store, commit.clone());
    let resolved = current_base(&f.clone, &store, hermetic_git).unwrap();
    assert_eq!(
        resolved,
        ResolvedBase::Ref {
            name: MAIN.to_string(),
            commit: commit.clone()
        }
    );
    assert_eq!(
        resolved.as_base(),
        Base::Ref {
            name: "origin/main",
            commit: commit.as_str()
        }
    );
}

#[test]
fn a_base_that_moved_forward_is_accepted_and_remembered() {
    let f = fixture();
    let store = RepositoryStore::open(&f.clone, &f.state, hermetic_git).unwrap();
    choose(&store, head(f.upstream.path()));
    let newer = upstream_commit(&f, "b.txt");
    let resolved = current_base(&f.clone, &store, hermetic_git).unwrap();
    assert_eq!(
        resolved,
        ResolvedBase::Ref {
            name: MAIN.to_string(),
            commit: newer.clone()
        }
    );
    assert_eq!(
        store.read().unwrap().base,
        Some(BaseChoice::Ref {
            name: MAIN.to_string(),
            accepted: newer
        })
    );
}

#[test]
fn a_rewritten_base_is_refused_until_a_person_confirms_it() {
    let f = fixture();
    let store = RepositoryStore::open(&f.clone, &f.state, hermetic_git).unwrap();
    let first = head(f.upstream.path());
    let accepted = upstream_commit(&f, "b.txt");
    choose(&store, accepted.clone());
    // Rewrite upstream's main to a commit that does not contain the accepted one.
    git(
        f.upstream.path(),
        &["reset", "-q", "--hard", first.as_str()],
    );
    write(f.upstream.path(), "c.txt", "c\n");
    git(f.upstream.path(), &["add", "-A"]);
    git(
        f.upstream.path(),
        &["commit", "-q", "-m", "feat: rewritten"],
    );
    git(&f.clone, &["fetch", "-q", "--force"]);
    let error = current_base(&f.clone, &store, hermetic_git).unwrap_err();
    assert!(
        matches!(error, BaseError::NotDescendant { .. }),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .contains("confirm the new base with `malefica trust --base`")
    );
    // Nothing was accepted.
    assert_eq!(
        store.read().unwrap().base,
        Some(BaseChoice::Ref {
            name: MAIN.to_string(),
            accepted
        })
    );
}

#[test]
fn an_accepted_commit_that_is_gone_is_refused() {
    let f = fixture();
    let store = RepositoryStore::open(&f.clone, &f.state, hermetic_git).unwrap();
    let missing = ObjectId::parse(&"1".repeat(40)).unwrap();
    choose(&store, missing.clone());
    let error = current_base(&f.clone, &store, hermetic_git).unwrap_err();
    assert!(
        matches!(&error, BaseError::AcceptedMissing { accepted, .. } if accepted == &missing),
        "{error:?}"
    );
}

#[test]
fn the_proposed_base_is_where_origin_head_points() {
    let f = fixture();
    assert_eq!(
        proposed_base(&f.clone, hermetic_git).unwrap().as_deref(),
        Some(MAIN)
    );
    assert_eq!(
        proposed_base(f.upstream.path(), hermetic_git).unwrap(),
        None
    );
    let outside = TempDir::new().unwrap();
    assert!(matches!(
        proposed_base(outside.path(), hermetic_git).unwrap_err(),
        BaseError::Git { .. }
    ));
}

#[test]
fn every_remote_tracking_branch_can_be_chosen_except_symbolic_heads() {
    let f = fixture();
    git(f.upstream.path(), &["branch", "release"]);
    git(&f.clone, &["fetch", "-q"]);
    assert_eq!(
        remote_refs(&f.clone, hermetic_git).unwrap(),
        [MAIN, "refs/remotes/origin/release"]
    );
    assert!(
        remote_refs(f.upstream.path(), hermetic_git)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn git_that_cannot_start_is_an_error_naming_the_command() {
    let f = fixture();
    let error = resolve_ref(&f.clone, MAIN, &|| Command::new("malefica-no-such-git")).unwrap_err();
    assert!(
        error.to_string().contains("installed and on PATH"),
        "{error}"
    );
    let outside = TempDir::new().unwrap();
    assert!(matches!(
        remote_refs(outside.path(), hermetic_git).unwrap_err(),
        BaseError::Git { .. }
    ));
}

#[test]
fn a_base_another_command_accepted_meanwhile_is_checked_again() {
    let f = fixture();
    let store = RepositoryStore::open(&f.clone, &f.state, hermetic_git).unwrap();
    choose(&store, head(f.upstream.path()));
    let newer = upstream_commit(&f, "b.txt");
    // While this check runs git, another command accepts the newer commit first.
    let calls = std::cell::Cell::new(0);
    let racing = || {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            choose(&store, newer.clone());
        }
        hermetic_git()
    };
    let resolved = current_base(&f.clone, &store, racing).unwrap();
    assert_eq!(
        resolved,
        ResolvedBase::Ref {
            name: MAIN.to_string(),
            commit: newer
        }
    );
    assert!(calls.get() > 3, "the base was not checked again");
}

#[test]
fn a_base_whose_settings_commits_are_not_signed_is_refused_and_not_accepted() {
    use crate::settings_signature::tests::{commit, ssh_key};

    let f = fixture();
    let keys = TempDir::new().unwrap();
    let (approved, line) = ssh_key(keys.path(), "approved");
    let config = |name: &str, body: &str| {
        write(f.upstream.path(), &format!(".malefica/config/{name}"), body);
    };
    config(
        "gates.toml",
        "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"true {name}\"\n",
    );
    config(
        "rules.toml",
        "version = 1\n[settings]\nsigned_by = \".malefica/config/allowed_signers\"\n",
    );
    config("allowed_signers", &format!("{line}\n"));
    let configured = commit(f.upstream.path(), "chore: configure malefica", None);
    git(&f.clone, &["fetch", "-q"]);
    let store = RepositoryStore::open(&f.clone, &f.state, hermetic_git).unwrap();
    choose(&store, configured.clone());

    // A signed settings change is accepted.
    config(
        "gates.toml",
        "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true \"\n[test]\ntemplate = \"true {name}\"\n",
    );
    let signed = commit(f.upstream.path(), "chore: signed change", Some(&approved));
    git(&f.clone, &["fetch", "-q"]);
    assert_eq!(
        current_base(&f.clone, &store, hermetic_git).unwrap(),
        ResolvedBase::Ref {
            name: MAIN.to_string(),
            commit: signed.clone()
        }
    );

    // An unsigned one is refused, the accepted base stays, and the refusal says why
    // and what to do.
    config(
        "gates.toml",
        "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"false\"\n[test]\ntemplate = \"true {name}\"\n",
    );
    let unsigned = commit(f.upstream.path(), "chore: unsigned change", None);
    git(&f.clone, &["fetch", "-q"]);
    let error = current_base(&f.clone, &store, hermetic_git).unwrap_err();
    assert!(
        matches!(&error, BaseError::UnsignedSettings { commit, problems, .. } if commit == &unsigned && problems.len() == 1),
        "{error}"
    );
    let text = error.to_string();
    assert!(
        text.contains(&format!("settings commit {unsigned} is not signed")),
        "{text}"
    );
    assert!(
        text.contains(&format!("The base stays at {signed}")),
        "{text}"
    );
    assert!(
        text.ends_with("confirm the new base with `malefica trust --base` in a terminal"),
        "{text}"
    );
    assert_eq!(
        store.read().unwrap().base,
        Some(BaseChoice::Ref {
            name: MAIN.to_string(),
            accepted: signed
        })
    );
}
