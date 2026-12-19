//! Whether a commit carries an SSH signature that git verifies against an
//! allowed-signers file (the evidence-slices decision, the settings-from-the-base
//! decision, decided on #107).
//!
//! git decides, as for everything git decides (AGENTS.md): the file is handed to
//! `git verify-commit` as `gpg.ssh.allowedSignersFile`. Only SSH signatures count, so
//! the project's file decides, never a keyring on the machine that checks. The pull
//! request check passes the base's file; the local base check of #12 passes each
//! commit's parent's.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

use crate::record_entry::ObjectId;
use crate::record_hash::{RandomError, fill_random};

/// What a commit's signature is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signature {
    /// An SSH signature git verified against the allowed-signers file.
    Verified,
    /// The commit carries no signature.
    Unsigned,
    /// The commit is signed, but not with SSH, so the allowed-signers file cannot
    /// decide.
    NotSsh,
    /// git did not verify the SSH signature, with what it said.
    Rejected { detail: String },
}

/// A signature Malefica could not check.
#[derive(Debug, Error)]
pub enum SignatureError {
    #[error(
        "cannot write the allowed-signers file to a private temporary file in {}: {source}; check that the temporary directory is writable",
        dir.display()
    )]
    Temporary {
        dir: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Random(#[from] RandomError),
    #[error("`git {args}` failed: {detail}; check that git works in this repository")]
    Git { args: String, detail: String },
}

/// Checks `commit`'s signature against `signers`, the bytes of an SSH
/// allowed-signers file.
///
/// # Errors
///
/// Returns [`SignatureError`] when the commit cannot be read or the file cannot be
/// written for git.
pub fn verify(
    repo_root: &Path,
    commit: &ObjectId,
    signers: &[u8],
    git: impl Fn() -> Command,
) -> Result<Signature, SignatureError> {
    let git_error = |args: &str, detail: String| SignatureError::Git {
        args: args.to_string(),
        detail,
    };
    let object = git()
        .args(["cat-file", "commit", commit.as_str()])
        .current_dir(repo_root)
        .output()
        .map_err(|error| git_error("cat-file commit", error.to_string()))?;
    if !object.status.success() {
        return Err(git_error(
            "cat-file commit",
            String::from_utf8_lossy(&object.stderr).trim().to_string(),
        ));
    }
    match signature_kind(&object.stdout) {
        None => return Ok(Signature::Unsigned),
        Some(false) => return Ok(Signature::NotSsh),
        Some(true) => {}
    }
    let file = PrivateFile::write(signers)?;
    let setting = format!("gpg.ssh.allowedSignersFile={}", file.path.display());
    let output = git()
        .args(["-c", &setting, "verify-commit", commit.as_str()])
        .current_dir(repo_root)
        .output()
        .map_err(|error| git_error("verify-commit", error.to_string()))?;
    drop(file);
    if output.status.success() {
        Ok(Signature::Verified)
    } else {
        let detail = String::from_utf8_lossy(&output.stderr)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        Ok(Signature::Rejected { detail })
    }
}

/// Whether a raw commit object's header has a signature, and if so whether it is an
/// SSH signature: `None` when unsigned.
fn signature_kind(object: &[u8]) -> Option<bool> {
    let header_end = object
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .unwrap_or(object.len());
    let header = &object[..header_end];
    header.split(|byte| *byte == b'\n').find_map(|line| {
        let rest = line
            .strip_prefix(b"gpgsig ")
            .or_else(|| line.strip_prefix(b"gpgsig-sha256 "))?;
        Some(rest.starts_with(b"-----BEGIN SSH SIGNATURE-----"))
    })
}

/// A file only this user can read, removed when dropped.
struct PrivateFile {
    path: PathBuf,
}

impl PrivateFile {
    fn write(bytes: &[u8]) -> Result<Self, SignatureError> {
        let dir = std::env::temp_dir();
        let mut random = [0_u8; 16];
        fill_random(&mut random)?;
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = dir.join(format!("malefica-signers-{name}"));
        let failed = |source| SignatureError::Temporary {
            dir: dir.clone(),
            source,
        };
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(failed)?;
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        let private = Self { path };
        written.map_err(failed)?;
        Ok(private)
    }
}

impl Drop for PrivateFile {
    fn drop(&mut self) {
        // Removing a temporary file is best effort: it holds public keys only, and a
        // failure to remove it cannot change what git decided.
        if let Err(error) = fs::remove_file(&self.path) {
            eprintln!(
                "malefica: could not remove the temporary file {}: {error}",
                self.path.display()
            );
        }
    }
}

#[cfg(test)]
#[path = "settings_signature_tests.rs"]
pub(crate) mod tests;
