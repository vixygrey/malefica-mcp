//! The user state directory: Malefica's files that live outside every repository.
//!
//! The evidence record's chain heads live here (the evidence-record decision), and so
//! do trust (the project-trust decision) and the chosen base (the
//! settings-from-the-base decision), in [`crate::repository_state`], because a file
//! inside the repository is one an agent can rewrite alongside the record. The
//! directory is:
//!
//! - on macOS, `~/Library/Application Support/malefica`;
//! - elsewhere, `$XDG_STATE_HOME/malefica` when `XDG_STATE_HOME` is an absolute path,
//!   and `~/.local/state/malefica` otherwise, as the XDG Base Directory specification
//!   says.
//!
//! Directories are created readable only by the user, and files are written atomically
//! and readable only by the user.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rustix::fs::FlockOperation;
use rustix::io::Errno;
use thiserror::Error;

/// The directory's name inside the platform's state directory.
const APP_DIR: &str = "malefica";

/// A failure to find, read, or write the user state directory.
#[derive(Debug, Error)]
pub enum StateDirError {
    /// No home directory to put the state directory in.
    #[error(
        "cannot find the user state directory: HOME is not set to an absolute path; run Malefica as a user with a home directory"
    )]
    NoHome,
    /// A path inside the state directory that is not a plain relative path.
    #[error(
        "`{}` is not a plain relative path inside the user state directory; report this as a Malefica bug",
        path.display()
    )]
    InvalidPath { path: PathBuf },
    /// Another Malefica command held a lock for the whole wait.
    #[error(
        "another Malefica command is still changing `{}` after {}s; wait for it to finish, then try again",
        path.display(),
        waited.as_secs()
    )]
    Busy { path: PathBuf, waited: Duration },
    /// The operating system refused the operation.
    #[error(
        "cannot {operation} `{}`: {source}; check the permissions of the user state directory",
        path.display()
    )]
    Io {
        operation: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// The platform rules that decide where the state directory is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// `~/Library/Application Support`.
    MacOs,
    /// `$XDG_STATE_HOME`, or `~/.local/state`.
    Xdg,
}

impl Platform {
    /// The platform Malefica was built for.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Xdg
        }
    }
}

/// Malefica's directory in the user state directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateDir {
    root: PathBuf,
}

impl StateDir {
    /// Finds the state directory for this platform from the process environment.
    ///
    /// # Errors
    ///
    /// Returns [`StateDirError::NoHome`] when `HOME` is unset or relative.
    pub fn locate() -> Result<Self, StateDirError> {
        Self::locate_for(Platform::current(), |name| std::env::var_os(name))
    }

    /// Finds the state directory under `platform`'s rules, reading variables through
    /// `var`.
    ///
    /// # Errors
    ///
    /// Returns [`StateDirError::NoHome`] when `HOME` is needed and is unset or relative.
    pub fn locate_for(
        platform: Platform,
        var: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Self, StateDirError> {
        let absolute = |name| {
            var(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        let base = match platform {
            Platform::MacOs => absolute("HOME")
                .ok_or(StateDirError::NoHome)?
                .join("Library/Application Support"),
            Platform::Xdg => match absolute("XDG_STATE_HOME") {
                Some(state) => state,
                None => absolute("HOME")
                    .ok_or(StateDirError::NoHome)?
                    .join(".local/state"),
            },
        };
        Ok(Self {
            root: base.join(APP_DIR),
        })
    }

    /// A state directory at `root`, for tests and for callers that already know it.
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    /// The directory's path.
    pub fn path(&self) -> &Path {
        &self.root
    }

    /// Reads a file in the state directory, or returns `None` when it is not there.
    ///
    /// # Errors
    ///
    /// Returns [`StateDirError`] when `relative` is not a plain relative path or the
    /// file cannot be read.
    pub fn read(&self, relative: &Path) -> Result<Option<Vec<u8>>, StateDirError> {
        let path = self.resolve(relative)?;
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(io_error("read", &path, source)),
        }
    }

    /// Replaces a file in the state directory atomically, creating it and its parent
    /// directories when they are not there.
    ///
    /// # Errors
    ///
    /// Returns [`StateDirError`] when `relative` is not a plain relative path or the
    /// file cannot be written.
    pub fn write_atomic(&self, relative: &Path, bytes: &[u8]) -> Result<(), StateDirError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = self.resolve(relative)?;
        let parent = path.parent().ok_or_else(|| StateDirError::InvalidPath {
            path: relative.to_path_buf(),
        })?;
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)
            .map_err(|source| io_error("create", parent, source))?;
        let temporary = parent.join(format!(
            ".malefica-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
            .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
            .map_err(|source| io_error("write", &temporary, source))
            .and_then(|()| {
                fs::rename(&temporary, &path).map_err(|source| io_error("replace", &path, source))
            });
        if written.is_err() {
            // The temporary name was created by this call. After a failure, the failure
            // is the error to report, and a failed removal must not replace it.
            return written.and(
                fs::remove_file(&temporary)
                    .map_err(|source| io_error("remove", &temporary, source)),
            );
        }
        fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|source| io_error("sync", parent, source))
    }

    /// Takes an exclusive lock on a file in the state directory, creating it and its
    /// parent directories when they are not there, and waits up to `max_wait` for
    /// another process to release it. The lock is released when the returned
    /// [`StateLock`] is dropped, or when the process exits.
    ///
    /// # Errors
    ///
    /// Returns [`StateDirError::Busy`] when the lock stayed held for the whole wait, and
    /// another [`StateDirError`] when the file cannot be created or locked.
    pub fn lock(&self, relative: &Path, max_wait: Duration) -> Result<StateLock, StateDirError> {
        let path = self.resolve(relative)?;
        let parent = path.parent().ok_or_else(|| StateDirError::InvalidPath {
            path: relative.to_path_buf(),
        })?;
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)
            .map_err(|source| io_error("create", parent, source))?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(&path)
            .map_err(|source| io_error("open", &path, source))?;
        let started = Instant::now();
        loop {
            match rustix::fs::flock(&file, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => return Ok(StateLock { _file: file }),
                Err(Errno::WOULDBLOCK) => {
                    let waited = started.elapsed();
                    if waited >= max_wait {
                        return Err(StateDirError::Busy { path, waited });
                    }
                    std::thread::sleep((max_wait - waited).min(LOCK_POLL));
                }
                Err(Errno::INTR) => {}
                Err(errno) => return Err(io_error("lock", &path, errno.into())),
            }
        }
    }

    fn resolve(&self, relative: &Path) -> Result<PathBuf, StateDirError> {
        let plain = !relative.as_os_str().is_empty()
            && relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
        if plain {
            Ok(self.root.join(relative))
        } else {
            Err(StateDirError::InvalidPath {
                path: relative.to_path_buf(),
            })
        }
    }
}

/// How often a waiting lock is tried again.
const LOCK_POLL: Duration = Duration::from_millis(25);

/// An exclusive lock on a file in the state directory, released when dropped.
#[derive(Debug)]
pub struct StateLock {
    _file: fs::File,
}

fn io_error(operation: &'static str, path: &Path, source: io::Error) -> StateDirError {
    StateDirError::Io {
        operation,
        path: path.to_path_buf(),
        source,
    }
}

#[cfg(test)]
#[path = "state_dir_tests.rs"]
mod tests;
