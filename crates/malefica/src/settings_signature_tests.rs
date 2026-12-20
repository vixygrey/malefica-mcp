//! Tests for checking commit signatures, with real git and ssh-keygen.

use std::collections::BTreeSet;
use std::process::Command;

use tempfile::TempDir;

use super::*;
use crate::test_git::{git, git_output, hermetic_git, write};

/// An SSH key pair in `dir`, named `name`, and its allowed-signers line.
pub(crate) fn ssh_key(dir: &Path, name: &str) -> (PathBuf, String) {
    let key = dir.join(name);
    let status = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", name, "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(status.success());
    let public = fs::read_to_string(key.with_extension("pub")).unwrap();
    (key, format!("t@e.st {}", public.trim()))
}

/// Commits everything in `root`, signed with `key` when given.
pub(crate) fn commit(root: &Path, message: &str, key: Option<&Path>) -> ObjectId {
    git(root, &["add", "-A"]);
    let mut args = vec![
        "commit".to_string(),
        "-q".to_string(),
        "-m".to_string(),
        message.to_string(),
    ];
    let mut config = Vec::new();
    if let Some(key) = key {
        config = vec![
            "-c".to_string(),
            "gpg.format=ssh".to_string(),
            "-c".to_string(),
            format!("user.signingkey={}", key.display()),
        ];
        args.push("-S".to_string());
    }
    let all: Vec<&str> = config.iter().chain(&args).map(String::as_str).collect();
    git(root, &all);
    ObjectId::parse(&git_output(root, &["rev-parse", "HEAD"])).unwrap()
}

fn repo() -> TempDir {
    let dir = TempDir::new().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    dir
}

#[test]
fn a_commit_signed_by_a_listed_key_verifies() {
    let repo = repo();
    let keys = TempDir::new().unwrap();
    let (key, line) = ssh_key(keys.path(), "maintainer");
    write(repo.path(), "a.txt", "a\n");
    let signed = commit(repo.path(), "signed", Some(&key));
    let verdict = verify(
        repo.path(),
        &signed,
        format!("{line}\n").as_bytes(),
        hermetic_git,
    )
    .unwrap();
    assert_eq!(verdict, Signature::Verified);
}

#[test]
fn an_unlisted_key_or_no_signature_does_not_verify() {
    let repo = repo();
    let keys = TempDir::new().unwrap();
    let (key, _) = ssh_key(keys.path(), "agent");
    let (_, listed) = ssh_key(keys.path(), "maintainer");
    write(repo.path(), "a.txt", "a\n");
    let signed = commit(repo.path(), "signed by another key", Some(&key));
    let verdict = verify(repo.path(), &signed, listed.as_bytes(), hermetic_git).unwrap();
    assert!(matches!(verdict, Signature::Rejected { .. }), "{verdict:?}");
    write(repo.path(), "b.txt", "b\n");
    let unsigned = commit(repo.path(), "unsigned", None);
    assert_eq!(
        verify(repo.path(), &unsigned, listed.as_bytes(), hermetic_git).unwrap(),
        Signature::Unsigned
    );
}

#[test]
fn git_alone_reads_the_allowed_signers_file() {
    let repo = repo();
    let keys = TempDir::new().unwrap();
    let (key, line) = ssh_key(keys.path(), "maintainer");
    write(repo.path(), "a.txt", "a\n");
    let signed = commit(repo.path(), "signed", Some(&key));
    let (principal, public) = line.split_once(' ').unwrap();
    // Files that list the key, each read by git in a way a reader of its own could
    // get wrong: options, comments, line endings, and patterns.
    let files = [
        format!("{line}\n"),
        format!("{principal} namespaces=\"git\" {public}\n"),
        format!("{principal} namespaces=\"file\" {public}\n"),
        format!("{principal} valid-before=\"19700102\" {public}\n"),
        format!("# {line}\n"),
        format!("{line}\r\n"),
        format!("*@e.st {public}\n"),
        format!("{principal},other@e.st {public}\n"),
        format!("other@e.st {public}\n"),
    ];
    let mut outcomes = BTreeSet::new();
    for file in files {
        let verdict = verify(repo.path(), &signed, file.as_bytes(), hermetic_git).unwrap();
        let path = keys.path().join("allowed_signers");
        fs::write(&path, &file).unwrap();
        let setting = format!("gpg.ssh.allowedSignersFile={}", path.display());
        let git_verifies = hermetic_git()
            .args(["-c", &setting, "verify-commit", signed.as_str()])
            .current_dir(repo.path())
            .output()
            .unwrap()
            .status
            .success();
        assert_eq!(
            verdict == Signature::Verified,
            git_verifies,
            "{file:?}: {verdict:?}"
        );
        outcomes.insert(git_verifies);
    }
    assert_eq!(outcomes.len(), 2, "the files must include both outcomes");
}

#[test]
fn a_signature_that_is_not_ssh_is_refused_before_git_is_asked() {
    let object = b"tree 0\nauthor a\ngpgsig -----BEGIN PGP SIGNATURE-----\n x\n -----END PGP SIGNATURE-----\n\nmessage\ngpgsig -----BEGIN SSH SIGNATURE-----\n";
    assert_eq!(signature_kind(object), Some(false));
    assert_eq!(signature_kind(b"tree 0\n\nmessage\n"), None);
    assert_eq!(
        signature_kind(b"tree 0\ngpgsig-sha256 -----BEGIN SSH SIGNATURE-----\n\nm"),
        Some(true)
    );
}

#[test]
fn an_unknown_commit_is_an_error() {
    let repo = repo();
    let missing = ObjectId::parse(&"1".repeat(40)).unwrap();
    let error = verify(repo.path(), &missing, b"", hermetic_git).unwrap_err();
    assert!(matches!(error, SignatureError::Git { .. }), "{error:?}");
}
