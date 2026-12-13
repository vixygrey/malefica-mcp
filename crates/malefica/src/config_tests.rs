//! Tests for repository root resolution and the secret denylist. The denylist cases
//! come from TrueNorth's `config_tests.rs` (vixygrey/truenorth-mcp at 24e28f7).

use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

use super::*;
use crate::test_git::{committed_repo, git, hermetic_git};

#[test]
fn the_root_is_the_worktree_top_level_from_any_subdirectory() {
    let repo = committed_repo(&[("src/deep/lib.rs", "fn a() {}\n")]);
    let expected = repo.path().canonicalize().unwrap();
    for dir in [repo.path().to_path_buf(), repo.path().join("src/deep")] {
        let root = repo_root(&dir, hermetic_git).unwrap();
        assert_eq!(root.canonicalize().unwrap(), expected, "{}", dir.display());
    }
}

#[test]
fn a_linked_worktree_is_its_own_root() {
    let repo = committed_repo(&[("a.rs", "fn a() {}\n")]);
    let linked = TempDir::new().unwrap();
    let path = linked.path().join("second");
    git(
        repo.path(),
        &[
            "worktree",
            "add",
            "-q",
            path.to_str().unwrap(),
            "-b",
            "second",
        ],
    );
    let root = repo_root(&path, hermetic_git).unwrap();
    assert_eq!(root.canonicalize().unwrap(), path.canonicalize().unwrap());
}

#[test]
fn outside_a_repository_is_an_error() {
    let dir = TempDir::new().unwrap();
    let error = repo_root(dir.path(), hermetic_git).unwrap_err();
    assert!(matches!(error, RootError::NotAWorktree { .. }), "{error}");
    assert!(
        error
            .to_string()
            .contains("run Malefica from the project's directory")
    );
}

#[test]
fn a_bare_repository_is_an_error() {
    let dir = TempDir::new().unwrap();
    git(dir.path(), &["init", "-q", "--bare"]);
    let error = repo_root(dir.path(), hermetic_git).unwrap_err();
    assert!(matches!(error, RootError::NotAWorktree { .. }), "{error}");
}

#[test]
fn a_missing_git_is_an_error() {
    let dir = TempDir::new().unwrap();
    let error = repo_root(dir.path(), || Command::new("malefica-no-such-git")).unwrap_err();
    assert!(matches!(error, RootError::GitSpawn { .. }), "{error}");
}

#[test]
fn environment_files_are_secret() {
    assert!(is_secret_path(Path::new("config/.env")));
    assert!(is_secret_path(Path::new(".env")));
    assert!(is_secret_path(Path::new("service/.env.local")));
}

#[test]
fn pem_files_are_secret() {
    assert!(is_secret_path(Path::new("keys/server.pem")));
    assert!(is_secret_path(Path::new("cert.PEM")));
}

#[test]
fn secret_and_credentials_markers_are_secret() {
    assert!(is_secret_path(Path::new("config/secret.yaml")));
    assert!(is_secret_path(Path::new("app/my_secrets/token.txt")));
    assert!(is_secret_path(Path::new("aws/credentials")));
    assert!(is_secret_path(Path::new("home/.aws/credentials.json")));
    assert!(is_secret_path(Path::new("SECRET")));
}

#[test]
fn ordinary_paths_are_not_secret() {
    for path in [
        "src/lib.rs",
        "README.md",
        ".environment/notes.md",
        "docs/env.md",
        "src/environment.rs",
        ".envrc",
        "keys/server.pem.md",
    ] {
        assert!(!is_secret_path(Path::new(path)), "{path}");
    }
}
