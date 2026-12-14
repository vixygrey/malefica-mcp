//! Tests for writing, reading, and finding `Malefica-Record` trailers, with real git.
use tempfile::TempDir;

use super::*;
use crate::test_git::{committed_repo, git, git_output, hermetic_git, write};

fn head(seq: u64) -> Head {
    Head {
        chain: ChainId::parse(&"ab".repeat(16)).unwrap(),
        seq,
        hash: Sha256Digest::parse(&"c".repeat(64)).unwrap(),
    }
}

fn commit_with(root: &Path, file: &str, message: &str) -> String {
    write(root, file, message);
    git(root, &["add", file]);
    git(root, &["commit", "-q", "-m", message]);
    git_output(root, &["rev-parse", "HEAD"])
}

#[test]
fn a_head_is_written_and_read_as_chain_seq_and_hash() {
    let value = head(12).to_value();
    assert_eq!(value, format!("{} 12 {}", "ab".repeat(16), "c".repeat(64)));
    assert_eq!(Head::from_value(&value), Some(head(12)));
    assert_eq!(
        head(0).trailer(),
        format!("Malefica-Record: {}", head(0).to_value())
    );
    assert_eq!(Head::from_value(&head(0).to_value()), Some(head(0)));
}

#[test]
fn heads_in_other_forms_are_not_read() {
    let chain = "ab".repeat(16);
    let hash = "c".repeat(64);
    for text in [
        String::new(),
        format!("{chain} 12"),
        format!("{chain} 12 {hash} extra"),
        format!("{chain}  12 {hash}"),
        format!("{chain} 012 {hash}"),
        format!("{chain} +12 {hash}"),
        format!("{chain} -1 {hash}"),
        format!("{chain} 99999999999999999999999 {hash}"),
        format!("{} 12 {hash}", chain.to_uppercase()),
        format!("{chain} 12 {}", hash.to_uppercase()),
        format!("{chain} 12 {hash} "),
    ] {
        assert_eq!(Head::from_value(&text), None, "{text:?}");
    }
}

#[test]
fn trailers_are_found_in_every_reachable_commit_newest_first() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let root = repo.path();
    let first = commit_with(
        root,
        "b.txt",
        &format!("feat: one\n\nBody.\n\n{}", head(1).trailer()),
    );
    let second = commit_with(
        root,
        "c.txt",
        &format!(
            "feat: two\n\nRefs: #7\n{}\n{}",
            head(2).trailer(),
            head(3).trailer()
        ),
    );
    commit_with(root, "d.txt", "chore: no trailer");
    let found = heads_in_history(root, hermetic_git).unwrap();
    let expected = [(second.clone(), 2), (second, 3), (first, 1)];
    assert_eq!(found.len(), expected.len());
    for (trailer, (commit, seq)) in found.iter().zip(expected) {
        assert_eq!(trailer.commit.as_str(), commit);
        assert_eq!(trailer.head, Ok(head(seq)));
    }
}

#[test]
fn a_trailer_that_is_not_a_head_is_kept_with_its_text() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let root = repo.path();
    let commit = commit_with(root, "b.txt", "fix: x\n\nMalefica-Record: not a head");
    let found = heads_in_history(root, hermetic_git).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].commit.as_str(), commit);
    assert_eq!(found[0].head, Err("not a head".to_string()));
}

#[test]
fn a_trailer_outside_the_last_paragraph_is_not_a_trailer() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let root = repo.path();
    commit_with(
        root,
        "b.txt",
        &format!("docs: x\n\n{}\n\nA closing paragraph.", head(1).trailer()),
    );
    assert_eq!(heads_in_history(root, hermetic_git).unwrap(), Vec::new());
}

#[test]
fn a_repository_without_commits_has_no_trailers() {
    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    assert_eq!(
        heads_in_history(repo.path(), hermetic_git).unwrap(),
        Vec::new()
    );
}

#[test]
fn git_failures_are_errors() {
    let outside = TempDir::new().unwrap();
    let ceiling = outside.path().to_path_buf();
    assert!(matches!(
        heads_in_history(outside.path(), move || {
            let mut command = hermetic_git();
            command.env("GIT_CEILING_DIRECTORIES", &ceiling);
            command
        }),
        Err(TrailerError::Git { .. })
    ));
    assert!(matches!(
        heads_in_history(outside.path(), || Command::new("malefica-no-such-git")),
        Err(TrailerError::Spawn { .. })
    ));
    let repo = committed_repo(&[("a.txt", "a\n")]);
    for script in [
        "case \"$1\" in rev-parse) exit 0;; *) echo broken >&2; exit 1;; esac",
        "case \"$1\" in rev-parse) exit 0;; *) printf 'not-a-commit\\0\\0';; esac",
    ] {
        let path = repo.path().join("fake-git");
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        assert!(
            matches!(
                heads_in_history(repo.path(), || Command::new(&path)),
                Err(TrailerError::Git { .. })
            ),
            "{script}"
        );
    }
}

#[test]
fn every_error_says_what_to_do() {
    for error in [
        TrailerError::Spawn {
            dir: "d".into(),
            source: std::io::Error::other("x"),
        },
        TrailerError::Git {
            dir: "d".into(),
            detail: "x".into(),
        },
    ] {
        assert!(error.to_string().contains("; "), "{error}");
    }
}
