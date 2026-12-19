//! Trust and the base choice, kept for each repository in the user state directory
//! (the project-trust decision, the settings-from-the-base decision).
//!
//! Both are decisions a person makes, so they live outside the repository, where an
//! agent's edit to the working tree cannot reach them. They are keyed by the
//! repository's root commit and its shared git directory, so every worktree of a
//! repository shares them and a fresh clone asks again. The file is
//! `repositories/<key>.json`, where the key is the SHA-256 of the canonical JSON
//! `{"git_dir": ..., "root": ...}`, and it repeats both, so a file copied under
//! another repository's key is refused.
//!
//! Each change holds `repositories/<key>.lock` while the file is read and rewritten, so
//! two commands cannot overwrite each other's change. At most [`MAX_TRUSTED_SETS`]
//! command sets stay trusted; granting another drops the oldest, which only means
//! Malefica asks again.
//!
//! An agent with a shell can still edit this file, through a command the host's
//! approval shows the developer (the settings-from-the-base decision). Nothing here can
//! stop that.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

use crate::command_set::{CommandSet, CommandSetError};
use crate::record_entry::{ObjectId, RootCommitError, TrustSource, root_commit};
use crate::record_hash::Sha256Digest;
use crate::state_dir::{StateDir, StateDirError};

/// The directory, inside the user state directory, that holds one file per repository.
pub const REPOSITORIES_DIR: &str = "repositories";

/// The most command sets that stay trusted for one repository.
pub const MAX_TRUSTED_SETS: usize = 32;

/// The file's format version.
pub const VERSION: u64 = 1;

/// How long a change waits for another command's change to the same file.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// The prefix every base ref has: a base is always a remote-tracking ref (the
/// settings-from-the-base decision).
pub const REMOTE_REF_PREFIX: &str = "refs/remotes/";

/// What names a repository for trust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryId {
    /// The canonical absolute path of the shared git directory.
    pub git_dir: String,
    /// The root commit, from [`root_commit`].
    pub root: ObjectId,
}

/// The base the developer chose (the settings-from-the-base decision).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseChoice {
    /// A remote-tracking ref, and the last commit of it a person or Malefica accepted.
    Ref {
        /// The full ref name, starting with `refs/remotes/`.
        name: String,
        /// The last base commit accepted (section 8).
        accepted: ObjectId,
    },
    /// No base: settings come from `HEAD`.
    NoBase,
}

/// One trusted command set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustGrant {
    /// The commands, so `trust --list` can show what was trusted.
    pub commands: CommandSet,
    /// Their `commands` digest.
    pub digest: Sha256Digest,
    /// When trust was granted, in UTC, as `YYYY-MM-DDTHH:MM:SSZ`.
    pub granted: String,
    /// How it was granted.
    pub source: TrustSource,
}

/// Everything kept for one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryState {
    /// The base, or `None` before a person chose one.
    #[serde(with = "stored_base")]
    pub base: Option<BaseChoice>,
    /// The repository the file belongs to.
    pub repository: RepositoryId,
    /// The trusted command sets, oldest first.
    pub trusted: Vec<TrustGrant>,
    version: u64,
}

/// What a grant did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Granted {
    /// The set was newly trusted.
    New {
        /// The oldest set, dropped to stay within [`MAX_TRUSTED_SETS`].
        dropped: Option<TrustGrant>,
    },
    /// The set was already trusted, so nothing changed.
    Already,
}

/// Trust or base state Malefica cannot read or write.
#[derive(Debug, Error)]
pub enum StateError {
    #[error(
        "the repository has no commits, and trust is kept by the repository's first commit; commit .malefica/config/gates.toml, then try again"
    )]
    NoCommits,
    #[error(
        "cannot run `git rev-parse --git-common-dir` in {}: {detail}; run Malefica inside a git repository",
        dir.display()
    )]
    GitDir { dir: PathBuf, detail: String },
    #[error(
        "the git directory {} is not a UTF-8 path, and trust is kept by it; move the repository to a path that is valid UTF-8",
        path.display()
    )]
    NotUtf8 { path: PathBuf },
    #[error("{0}")]
    Root(#[from] RootCommitError),
    #[error("{0}")]
    StateDir(#[from] StateDirError),
    #[error(
        "{} cannot be read as Malefica's trust file: {detail}; remove it, then run `malefica trust` to choose the base and trust the commands again",
        path.display()
    )]
    Unreadable { path: PathBuf, detail: String },
    #[error(
        "{} belongs to another repository (git directory {}); it may have been copied, so remove it, then run `malefica trust` here",
        path.display(),
        found.git_dir
    )]
    OtherRepository { path: PathBuf, found: RepositoryId },
    #[error("cannot encode the trust file: {detail}; report this as a Malefica bug")]
    Encode { detail: String },
}

impl RepositoryState {
    fn empty(repository: RepositoryId) -> Self {
        Self {
            base: None,
            repository,
            trusted: Vec::new(),
            version: VERSION,
        }
    }

    /// The grant for `digest`, if that command set is trusted.
    pub fn trust_for(&self, digest: &Sha256Digest) -> Option<&TrustGrant> {
        self.trusted.iter().find(|grant| &grant.digest == digest)
    }

    /// Trusts `commands`, granted now by `source`.
    ///
    /// # Errors
    ///
    /// Returns [`CommandSetError`] when the set cannot be encoded.
    pub fn grant(
        &mut self,
        commands: CommandSet,
        source: TrustSource,
        at: jiff::Timestamp,
    ) -> Result<Granted, CommandSetError> {
        let digest = commands.digest()?;
        if self.trust_for(&digest).is_some() {
            return Ok(Granted::Already);
        }
        let dropped = (self.trusted.len() >= MAX_TRUSTED_SETS).then(|| self.trusted.remove(0));
        self.trusted.push(TrustGrant {
            commands,
            digest,
            granted: at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
            source,
        });
        Ok(Granted::New { dropped })
    }

    /// Stops trusting the set with `digest`, returning its grant if it was trusted.
    pub fn revoke(&mut self, digest: &Sha256Digest) -> Option<TrustGrant> {
        let index = self
            .trusted
            .iter()
            .position(|grant| &grant.digest == digest)?;
        Some(self.trusted.remove(index))
    }

    /// Checks what serde cannot: the version, the base ref, each digest, and the limit.
    fn check(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!(
                "it has version {}, and this Malefica reads version {VERSION}",
                self.version
            ));
        }
        if let Some(BaseChoice::Ref { name, .. }) = &self.base
            && !name.starts_with(REMOTE_REF_PREFIX)
        {
            return Err(format!("its base `{name}` is not a remote-tracking ref"));
        }
        if self.trusted.len() > MAX_TRUSTED_SETS {
            return Err(format!(
                "it trusts {} command sets, more than {MAX_TRUSTED_SETS}",
                self.trusted.len()
            ));
        }
        for grant in &self.trusted {
            let digest = grant.commands.digest().map_err(|error| error.to_string())?;
            if digest != grant.digest {
                return Err(format!(
                    "the trusted set recorded as {} holds commands whose digest is {digest}",
                    grant.digest
                ));
            }
        }
        Ok(())
    }
}

/// Where one repository's state is kept.
#[derive(Debug)]
pub struct RepositoryStore<'a> {
    state: &'a StateDir,
    id: RepositoryId,
    file: PathBuf,
    lock: PathBuf,
}

impl<'a> RepositoryStore<'a> {
    /// The store for the repository `repo_root` is in.
    ///
    /// # Errors
    ///
    /// Returns [`StateError`] when the repository has no commits, or git cannot name
    /// its root commit or shared git directory.
    pub fn open(
        repo_root: &Path,
        state: &'a StateDir,
        git: impl Fn() -> Command,
    ) -> Result<Self, StateError> {
        let root = root_commit(repo_root, &git)?.ok_or(StateError::NoCommits)?;
        let git_dir = common_git_dir(repo_root, &git)?;
        let id = RepositoryId { git_dir, root };
        let key = Sha256Digest::of(encode(&id)?.as_bytes());
        let base = Path::new(REPOSITORIES_DIR);
        Ok(Self {
            state,
            file: base.join(format!("{}.json", key.as_str())),
            lock: base.join(format!("{}.lock", key.as_str())),
            id,
        })
    }

    /// The repository this store belongs to.
    pub fn id(&self) -> &RepositoryId {
        &self.id
    }

    /// The state, or an empty one when nothing was kept yet.
    ///
    /// # Errors
    ///
    /// Returns [`StateError`] when the file cannot be read, is not a valid trust file,
    /// or belongs to another repository.
    pub fn read(&self) -> Result<RepositoryState, StateError> {
        let Some(bytes) = self.state.read(&self.file)? else {
            return Ok(RepositoryState::empty(self.id.clone()));
        };
        let path = self.state.path().join(&self.file);
        let unreadable = |detail: String| StateError::Unreadable {
            path: path.clone(),
            detail,
        };
        let state: RepositoryState =
            serde_json::from_slice(&bytes).map_err(|error| unreadable(error.to_string()))?;
        state.check().map_err(unreadable)?;
        if state.repository != self.id {
            return Err(StateError::OtherRepository {
                path,
                found: state.repository,
            });
        }
        Ok(state)
    }

    /// Reads the state, applies `change`, and writes it back, holding the lock
    /// throughout, so no other command's change is lost.
    ///
    /// # Errors
    ///
    /// Returns [`StateError`] when the lock, the read, or the write fails. Nothing is
    /// written when [`Self::read`] fails.
    pub fn update<T>(
        &self,
        change: impl FnOnce(&mut RepositoryState) -> T,
    ) -> Result<T, StateError> {
        let _lock = self.state.lock(&self.lock, LOCK_WAIT)?;
        let mut state = self.read()?;
        let result = change(&mut state);
        let mut line = encode(&state)?;
        line.push('\n');
        self.state.write_atomic(&self.file, line.as_bytes())?;
        Ok(result)
    }
}

fn encode(value: &impl Serialize) -> Result<String, StateError> {
    serde_json_canonicalizer::to_string(value).map_err(|error| StateError::Encode {
        detail: error.to_string(),
    })
}

/// The canonical absolute path of the git directory every worktree of the repository
/// shares.
fn common_git_dir(repo_root: &Path, git: &impl Fn() -> Command) -> Result<String, StateError> {
    let failed = |detail: String| StateError::GitDir {
        dir: repo_root.to_path_buf(),
        detail,
    };
    let output = git()
        .args(["rev-parse", "--git-common-dir"])
        .current_dir(repo_root)
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        return Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    let printed = std::str::from_utf8(&output.stdout)
        .map_err(|_| failed("git printed a path that is not UTF-8".to_string()))?
        .trim_end_matches('\n');
    // git prints the path relative to the directory it ran in, or absolute.
    let path = repo_root
        .join(printed)
        .canonicalize()
        .map_err(|error| failed(format!("cannot resolve `{printed}`: {error}")))?;
    path.to_str()
        .map(str::to_string)
        .ok_or(StateError::NotUtf8 { path })
}

/// The base as the file holds it: `{"accepted": ..., "ref": ...}`, `{"none": true}`, or
/// `null` before a choice.
mod stored_base {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Stored {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        accepted: Option<ObjectId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        none: Option<bool>,
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    }

    pub(super) fn serialize<S: Serializer>(
        base: &Option<BaseChoice>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let stored = base.as_ref().map(|base| match base {
            BaseChoice::Ref { name, accepted } => Stored {
                accepted: Some(accepted.clone()),
                none: None,
                name: Some(name.clone()),
            },
            BaseChoice::NoBase => Stored {
                accepted: None,
                none: Some(true),
                name: None,
            },
        });
        stored.serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<BaseChoice>, D::Error> {
        let Some(stored) = Option::<Stored>::deserialize(deserializer)? else {
            return Ok(None);
        };
        match stored {
            Stored {
                accepted: Some(accepted),
                none: None,
                name: Some(name),
            } => Ok(Some(BaseChoice::Ref { name, accepted })),
            Stored {
                accepted: None,
                none: Some(true),
                name: None,
            } => Ok(Some(BaseChoice::NoBase)),
            _ => Err(serde::de::Error::custom(
                "`base` must be `{\"accepted\": <commit>, \"ref\": <ref>}`, `{\"none\": true}`, or null",
            )),
        }
    }
}

#[cfg(test)]
#[path = "repository_state_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "repository_state_prop_tests.rs"]
mod prop_tests;
