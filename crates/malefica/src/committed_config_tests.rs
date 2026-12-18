//! Tests for reading the committed settings at a commit, with real git.

use std::fs;
use std::process::Command;

use super::*;
use crate::test_git::{committed_repo, git, git_output, hermetic_git, write};

fn head(root: &Path) -> String {
    git_output(root, &["rev-parse", "HEAD"])
}

#[test]
fn a_commit_without_settings_is_not_configured() {
    let repo = committed_repo(&[("src/lib.rs", "fn a() {}\n")]);
    assert_eq!(
        read_at(repo.path(), &head(repo.path()), hermetic_git).unwrap(),
        None
    );
}

#[test]
fn every_settings_file_is_read_with_its_exact_bytes() {
    let repo = committed_repo(&[
        (".malefica/config/gates.toml", "version = 1\n"),
        (
            ".malefica/config/rules.toml",
            "[evidence]\nshare = \"commit\"\n",
        ),
        (
            ".malefica/config/keys/allowed_signers",
            "dev@example.com ssh-ed25519 AAAA\n",
        ),
        ("src/lib.rs", "fn a() {}\n"),
    ]);
    let root = repo.path();
    let commit = head(root);
    let config = read_at(root, &commit, hermetic_git).unwrap().unwrap();
    assert_eq!(config.commit, commit);
    assert_eq!(
        config.tree,
        git_output(root, &["rev-parse", &format!("{commit}:.malefica/config")])
    );
    let names: Vec<&str> = config.files.keys().map(String::as_str).collect();
    assert_eq!(names, ["gates.toml", "keys/allowed_signers", "rules.toml"]);
    assert_eq!(config.files["gates.toml"], b"version = 1\n");
}

#[test]
fn the_given_commit_is_read_not_head_or_the_working_tree() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let root = repo.path();
    let base = head(root);
    write(root, ".malefica/config/gates.toml", "version = 2\n");
    git(root, &["commit", "-q", "-am", "chore: loosen settings"]);
    write(root, ".malefica/config/gates.toml", "version = 3\n");
    let config = read_at(root, &base, hermetic_git).unwrap().unwrap();
    assert_eq!(config.files["gates.toml"], b"version = 1\n");
    let newer = read_at(root, &head(root), hermetic_git).unwrap().unwrap();
    assert_eq!(newer.files["gates.toml"], b"version = 2\n");
    assert_ne!(config.tree, newer.tree);
}

#[test]
fn an_executable_settings_file_is_still_a_regular_file() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let root = repo.path();
    git(
        root,
        &["update-index", "--chmod=+x", ".malefica/config/gates.toml"],
    );
    git(root, &["commit", "-q", "-m", "chore: mode"]);
    assert!(read_at(root, &head(root), hermetic_git).unwrap().is_some());
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_in_the_settings_is_refused() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let root = repo.path();
    std::os::unix::fs::symlink("/etc/hosts", root.join(".malefica/config/rules.toml")).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "chore: link"]);
    let error = read_at(root, &head(root), hermetic_git).unwrap_err();
    assert!(
        matches!(&error, ConfigReadError::NotARegularFile { path, kind, .. } if path == "rules.toml" && kind == "symbolic link"),
        "{error}"
    );
}

#[test]
fn a_submodule_in_the_settings_is_refused() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let root = repo.path();
    let commit = head(root);
    git(
        root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{commit},.malefica/config/vendor"),
        ],
    );
    git(root, &["commit", "-q", "-m", "chore: submodule"]);
    let error = read_at(root, &head(root), hermetic_git).unwrap_err();
    assert!(
        matches!(&error, ConfigReadError::NotARegularFile { kind, .. } if kind == "submodule"),
        "{error}"
    );
}

#[test]
fn a_settings_path_that_is_a_file_is_refused() {
    let repo = committed_repo(&[(".malefica/config", "not a directory\n")]);
    let error = read_at(repo.path(), &head(repo.path()), hermetic_git).unwrap_err();
    assert!(
        matches!(&error, ConfigReadError::NotADirectory { kind, .. } if kind == "file"),
        "{error}"
    );
}

#[test]
fn too_large_and_too_many_files_are_refused() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let root = repo.path();
    let limit = usize::try_from(MAX_CONFIG_FILE_BYTES).unwrap();
    fs::write(
        root.join(".malefica/config/big.toml"),
        vec![b'#'; limit + 1],
    )
    .unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "chore: big"]);
    let error = read_at(root, &head(root), hermetic_git).unwrap_err();
    assert!(
        matches!(error, ConfigReadError::FileTooLarge { .. }),
        "{error}"
    );

    fs::write(root.join(".malefica/config/big.toml"), vec![b'#'; limit]).unwrap();
    git(root, &["commit", "-q", "-am", "chore: at the limit"]);
    assert!(read_at(root, &head(root), hermetic_git).unwrap().is_some());

    for index in 0..MAX_CONFIG_FILES {
        write(
            root,
            &format!(".malefica/config/extra/{index}.toml"),
            "x = 1\n",
        );
    }
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "chore: many"]);
    let error = read_at(root, &head(root), hermetic_git).unwrap_err();
    assert!(
        matches!(error, ConfigReadError::TooManyFiles { .. }),
        "{error}"
    );
}

#[test]
fn only_a_full_commit_id_is_accepted() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let root = repo.path();
    let commit = head(root);
    for given in [
        "HEAD",
        "main",
        "--output=/tmp/x",
        &commit[..12],
        &commit.to_uppercase(),
        "",
    ] {
        let error = read_at(root, given, hermetic_git).unwrap_err();
        assert!(
            matches!(error, ConfigReadError::NotACommitId { .. }),
            "{given}: {error}"
        );
    }
}

#[test]
fn an_unknown_commit_says_how_to_fix_it() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let error = read_at(repo.path(), &"a".repeat(40), hermetic_git).unwrap_err();
    assert!(
        matches!(error, ConfigReadError::UnknownCommit { .. }),
        "{error}"
    );
    assert!(
        error.to_string().contains("malefica trust --base"),
        "{error}"
    );
}

#[test]
fn a_tree_id_is_not_a_commit() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let root = repo.path();
    let tree = git_output(root, &["rev-parse", "HEAD^{tree}"]);
    let error = read_at(root, &tree, hermetic_git).unwrap_err();
    assert!(
        matches!(
            error,
            ConfigReadError::UnknownCommit { .. } | ConfigReadError::GitFailed { .. }
        ),
        "{error}"
    );
}

#[test]
fn a_missing_git_is_an_error() {
    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let commit = head(repo.path());
    let error = read_at(repo.path(), &commit, || {
        Command::new("malefica-no-such-git")
    })
    .unwrap_err();
    assert!(matches!(error, ConfigReadError::GitSpawn { .. }), "{error}");
}

#[test]
fn unreadable_tree_listings_are_errors() {
    for output in [
        &b"100644 blob abc\0"[..],
        b"100644 blob abc 12\0",
        b"100644 blob abc twelve\t.malefica/config/a\0",
        b"100644 blob abc 12 extra\t.malefica/config/a\0",
        b"100644 blob abc 12\t\0",
        b"\xff\xfe\t.malefica/config/a\0",
    ] {
        let error = parse_ls_tree(&["ls-tree"], output).unwrap_err();
        assert!(
            matches!(error, ConfigReadError::UnexpectedGitOutput { .. }),
            "{output:?}"
        );
    }
}

#[test]
fn each_git_answer_read_at_cannot_trust_is_an_error() {
    use crate::test_git::{faulty_git, script_git};

    let repo = committed_repo(&[(".malefica/config/gates.toml", "version = 1\n")]);
    let commit = git_output(repo.path(), &["rev-parse", "HEAD"]);
    let blob = git_output(
        repo.path(),
        &["rev-parse", "HEAD:.malefica/config/gates.toml"],
    );
    let dir = tempfile::tempdir().unwrap();
    for (name, prefix, answer, expected) in [
        (
            "outside",
            "ls-tree -r -l -z --full-tree",
            format!("printf '100644 blob {blob}      12\\t.other/gates.toml\\0'"),
            "is outside .malefica/config",
        ),
        (
            "sizeless",
            "ls-tree -r -l -z --full-tree",
            format!("printf '100644 blob {blob}       -\\t.malefica/config/gates.toml\\0'"),
            "has no size",
        ),
        (
            "tree",
            "rev-parse --verify ",
            "case \"$3\" in *:.malefica/config) echo not-a-tree ;; *) exec git \"$@\" ;; esac"
                .to_string(),
            "is not a tree ID",
        ),
        (
            "resolve",
            "rev-parse --verify --quiet",
            "echo not-a-commit".to_string(),
            "is not a commit ID",
        ),
    ] {
        let script = faulty_git(dir.path(), name, prefix, &answer);
        let error = read_at(repo.path(), &commit, script_git(&script)).unwrap_err();
        assert!(
            matches!(error, ConfigReadError::UnexpectedGitOutput { .. }),
            "{name}: {error}"
        );
        assert!(error.to_string().contains(expected), "{name}: {error}");
    }
    let script = faulty_git(
        dir.path(),
        "head",
        "rev-parse --verify --quiet HEAD",
        "echo not-a-commit",
    );
    let error = head_commit(repo.path(), script_git(&script)).unwrap_err();
    assert!(error.to_string().contains("is not a commit ID"), "{error}");
}
