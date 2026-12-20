//! Opens files relative to directory descriptors, never following a symbolic link,
//! and writes only where Malefica may write.
//!
//! An agent shares the developer's file access, so it can swap a directory for a link
//! between Malefica's checks and its writes. Every path here is walked one component at
//! a time from a descriptor pinned to the repository root, with `O_NOFOLLOW` on each
//! step, so a link anywhere in a path is refused rather than followed, and a write lands
//! in the directory that was checked.
//!
//! Malefica writes only under `.malefica/`. It never reads `.malefica/config/` here,
//! and writes it only through [`RepositoryFs::write_new_setting`]: only a person
//! changes the settings, and Malefica reads them only from a commit, through
//! [`crate::committed_config::read_at`] (the verification-and-provenance-layer
//! decision, the settings-from-the-base decision). The settings name is compared
//! without ASCII case, because macOS file systems usually ignore case.
//!
//! Commands a person runs make the only three writes outside that rule. `malefica
//! init` creates a settings file with [`RepositoryFs::write_new_setting`], never
//! replacing one, and appends the ignore rule to the root `.gitignore` with
//! [`RepositoryFs::append_root_ignore`] (the evidence-slices decision, the
//! project-trust decision, decided on #144). `malefica init --host` and `malefica
//! adapters install` write the host adapter files with [`RepositoryFs::write_adapter`],
//! and only those (the host-adapters decision, decided on #172). Writes are atomic: new content goes to a temporary file in the same
//! directory, is synced, and is renamed or linked into place, and then the directory is
//! synced. Appends, for the evidence record, refuse a file with other hard links, so
//! they never change a file outside `.malefica/` through a second name.
//!
//! The calls go through `rustix`, which wraps the same system calls as raw `libc`
//! without `unsafe` code.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rustix::fs::{AtFlags, Dir, FileType, FlockOperation, Mode, OFlags};
use rustix::io::Errno;
use thiserror::Error;

use crate::committed_config::CONFIG_DIR;
use crate::config::is_secret_path;

/// The directory Malefica owns, relative to the repository root.
pub const WORKSPACE_DIR: &str = ".malefica";

/// The name of the settings directory inside [`WORKSPACE_DIR`].
const SETTINGS_NAME: &str = "config";

/// How many times [`open_or_create`] tries before it gives up.
const CREATE_ATTEMPTS: usize = 16;

/// How long [`RepositoryFs::lock`] sleeps between attempts.
const LOCK_POLL: Duration = Duration::from_millis(20);

/// A file operation the boundary refused, or one that failed.
#[derive(Debug, Error)]
pub enum FsError {
    /// The path is not a plain path relative to the repository root.
    #[error("refused `{}`: {reason}", path.display())]
    InvalidPath { path: PathBuf, reason: &'static str },
    /// The path, or a directory on it, is a secret.
    #[error(
        "refused `{}`: it is a secret path, and Malefica never reads or writes secrets; choose another path",
        path.display()
    )]
    Secret { path: PathBuf },
    /// The path is the settings directory or is under it.
    #[error(
        "refused `{}`: {CONFIG_DIR}/ holds the settings, which only a person changes and Malefica reads only from a commit; choose a path outside it",
        path.display()
    )]
    Settings { path: PathBuf },
    /// A write outside the directory Malefica may write.
    #[error(
        "refused to write `{}`: Malefica writes only under {WORKSPACE_DIR}/; choose a path there",
        path.display()
    )]
    OutsideWorkspace { path: PathBuf },
    /// A symbolic link, or something that is not a directory, is in the path.
    #[error(
        "refused `{}`: a symbolic link or a non-directory is in the path, and Malefica never follows links; replace it with a regular file or directory",
        path.display()
    )]
    Link { path: PathBuf },
    /// The target exists but is not a regular file.
    #[error(
        "refused `{}`: it is not a regular file, and Malefica reads and writes only regular files; remove or replace it",
        path.display()
    )]
    NotRegular { path: PathBuf },
    /// The target has more than one hard link, so writing it would change another file.
    #[error(
        "refused `{}`: it has other hard links, so writing it would change another file too; remove it and let Malefica create it again",
        path.display()
    )]
    HardLinked { path: PathBuf },
    /// A create-only write found the target already there.
    #[error(
        "`{}` already exists, and Malefica does not overwrite it; choose another name",
        path.display()
    )]
    AlreadyExists { path: PathBuf },
    /// The target does not exist.
    #[error("`{}` does not exist; check the path", path.display())]
    NotFound { path: PathBuf },
    /// The operating system refused the operation.
    #[error(
        "cannot {operation} `{}`: {source}; check the permissions of the repository and {WORKSPACE_DIR}/",
        path.display()
    )]
    Io {
        operation: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// A failure to take a file lock.
#[derive(Debug, Error)]
pub enum LockError {
    /// The lock file could not be opened or locked.
    #[error(transparent)]
    Fs(#[from] FsError),
    /// Another process held the lock for the whole wait.
    #[error(
        "`{}` is locked by another process and stayed locked for {} ms; wait for that run to finish, then try again",
        path.display(),
        waited.as_millis()
    )]
    Busy { path: PathBuf, waited: Duration },
}

/// A repository root, held open, that every path is opened relative to.
#[derive(Debug)]
pub struct RepositoryFs {
    root: OwnedFd,
}

impl RepositoryFs {
    /// Opens the repository root. A root reached through a link is resolved first, so
    /// the repository itself may sit behind one, but nothing inside it may.
    ///
    /// # Errors
    ///
    /// Returns [`FsError::Io`] when the root cannot be resolved or opened.
    pub fn open(root: &Path) -> Result<Self, FsError> {
        let io_error = io_error("open the repository root", root);
        let resolved = root.canonicalize().map_err(&io_error)?;
        let root_fd = rustix::fs::open(
            &resolved,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|errno| io_error(errno.into()))?;
        Ok(Self { root: root_fd })
    }

    /// Checks that `path` is a plain repository-relative path, outside the settings,
    /// and not a secret.
    ///
    /// # Errors
    ///
    /// Returns [`FsError::InvalidPath`], [`FsError::Settings`], or [`FsError::Secret`].
    pub fn validate_path(path: &Path) -> Result<(), FsError> {
        validate_location(path)?;
        if names_settings(path) {
            return Err(FsError::Settings {
                path: path.to_path_buf(),
            });
        }
        let mut prefix = PathBuf::new();
        for part in path.components() {
            prefix.push(part);
            if is_secret_path(&prefix) {
                return Err(FsError::Secret {
                    path: path.to_path_buf(),
                });
            }
        }
        Ok(())
    }

    /// Opens a regular file for reading, refusing links anywhere in the path.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the path is refused, missing, or not a regular file.
    pub fn open_read(&self, path: &Path) -> Result<File, FsError> {
        Self::validate_path(path)?;
        let (parent, name) = self.parent(path)?;
        // O_NONBLOCK keeps a FIFO from blocking the open, so it can be refused below.
        let file = File::from(open_at(
            &parent,
            name,
            OFlags::RDONLY | OFlags::NONBLOCK,
            path,
        )?);
        require_regular(&file, path)?;
        Ok(file)
    }

    /// Reads a regular file's bytes, refusing links anywhere in the path.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the path is refused, missing, or unreadable.
    pub fn read(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        let mut bytes = Vec::new();
        self.open_read(path)?
            .read_to_end(&mut bytes)
            .map_err(io_error("read", path))?;
        Ok(bytes)
    }

    /// The names in a directory, sorted, without `.` and `..`, refusing links in the
    /// path.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the path is refused, missing, or unreadable.
    pub fn read_dir_names(&self, path: &Path) -> Result<Vec<OsString>, FsError> {
        Self::validate_path(path)?;
        let directory = self.directory(path, false, path)?;
        let list_error = |errno| errno_error(errno, "list", path);
        let mut names = Vec::new();
        for entry in Dir::read_from(&directory).map_err(list_error)? {
            let entry = entry.map_err(list_error)?;
            let name = entry.file_name().to_bytes();
            if name != b"." && name != b".." {
                names.push(OsStr::from_bytes(name).to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// Creates a directory and its parents under `.malefica/`, refusing links.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the path is refused or a directory cannot be created.
    pub fn create_dir_all(&self, path: &Path) -> Result<(), FsError> {
        require_writable(path)?;
        self.directory(path, true, path).map(|_| ())
    }

    /// Writes a new file under `.malefica/`, failing with [`FsError::AlreadyExists`]
    /// if it is there. Missing parent directories are not created.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the path is refused or the write fails.
    pub fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        self.write(path, bytes, false)
    }

    /// Replaces a file under `.malefica/` atomically, creating it if it is not there.
    /// Missing parent directories are not created.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the path is refused or the write fails.
    pub fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        self.write(path, bytes, true)
    }

    /// Removes a regular file under `.malefica/`, refusing links.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the path is refused or the file cannot be removed.
    pub fn remove_file(&self, path: &Path) -> Result<(), FsError> {
        require_writable(path)?;
        let (parent, name) = self.parent(path)?;
        regular_target(&parent, name, false, path)?;
        // unlinkat removes the entry itself, so a link swapped in cannot redirect it.
        rustix::fs::unlinkat(&parent, name, AtFlags::empty())
            .map_err(|errno| errno_error(errno, "remove", path))
    }

    /// Opens a regular file under `.malefica/` for reading and appending, creating it
    /// empty when it is not there. Every write through the handle goes to the end of
    /// the file, and the handle can also shorten the file.
    ///
    /// A file with other hard links is refused, because appending to it would change
    /// the other file too.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the path is refused, a link or non-regular file is in
    /// the way, or the file cannot be opened.
    pub fn open_append(&self, path: &Path) -> Result<File, FsError> {
        require_writable(path)?;
        let (parent, name) = self.parent(path)?;
        regular_target(&parent, name, true, path)?;
        let file = File::from(open_or_create(
            &parent,
            name,
            OFlags::RDWR | OFlags::APPEND | OFlags::NONBLOCK,
            path,
        )?);
        // The name may have been swapped between the check and the open.
        let metadata = file.metadata().map_err(io_error("inspect", path))?;
        if !metadata.is_file() {
            return Err(FsError::NotRegular {
                path: path.to_path_buf(),
            });
        }
        if metadata.nlink() != 1 {
            return Err(FsError::HardLinked {
                path: path.to_path_buf(),
            });
        }
        Ok(file)
    }

    /// Takes an exclusive lock on a file under `.malefica/`, creating the file if it is
    /// not there, and waits up to `max_wait` for another process to release it. The lock
    /// is released when the returned [`FileLock`] is dropped, or when the process exits.
    ///
    /// The lock file is opened read-only and never written, so a lock file that is a
    /// hard link to another file cannot change that file.
    ///
    /// # Errors
    ///
    /// Returns [`LockError::Busy`] when the lock stayed held for the whole wait, and
    /// [`LockError::Fs`] when the lock file cannot be opened or locked.
    pub fn lock(&self, path: &Path, max_wait: Duration) -> Result<FileLock, LockError> {
        require_writable(path)?;
        let (parent, name) = self.parent(path)?;
        regular_target(&parent, name, true, path)?;
        let file = File::from(open_or_create(
            &parent,
            name,
            OFlags::RDONLY | OFlags::NONBLOCK,
            path,
        )?);
        // The name may have been swapped between the check and the open.
        require_regular(&file, path)?;
        let started = Instant::now();
        loop {
            match rustix::fs::flock(&file, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => return Ok(FileLock { _file: file }),
                Err(Errno::WOULDBLOCK) => {
                    let waited = started.elapsed();
                    if waited >= max_wait {
                        return Err(LockError::Busy {
                            path: path.to_path_buf(),
                            waited,
                        });
                    }
                    std::thread::sleep((max_wait - waited).min(LOCK_POLL));
                }
                Err(errno) => return Err(errno_error(errno, "lock", path).into()),
            }
        }
    }

    /// Writes a new file named `name` in `.malefica/config/`, creating the directories,
    /// and fails with [`FsError::AlreadyExists`] if it is there. Only `malefica init`
    /// calls this, with the settings it detected and the defaults; it never replaces a
    /// file, so it never changes a setting a person wrote.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when the name is not a plain file name, a link is in the
    /// way, or the write fails.
    pub fn write_new_setting(&self, name: &str, bytes: &[u8]) -> Result<(), FsError> {
        let path = Path::new(WORKSPACE_DIR).join(SETTINGS_NAME).join(name);
        let portable = !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
        if !portable || name.starts_with('.') {
            return Err(FsError::InvalidPath {
                path,
                reason: "a settings file Malefica writes is named with ASCII letters, digits, `.`, `_`, and `-` only, and does not start with `.`",
            });
        }
        self.directory(path.parent().unwrap_or(&path), true, &path)?;
        self.place(&path, bytes, false)
    }

    /// Writes `bytes` to `path`, one of the host adapter targets
    /// [`crate::adapters::TARGETS`] names, creating its directories. With `replace`
    /// unset it creates the file and fails with [`FsError::AlreadyExists`] if one is
    /// there; with it set it replaces the file atomically. Only `malefica init --host`
    /// and `malefica adapters install`, which a person runs, call this (the
    /// host-adapters decision).
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when `path` is not an adapter target, a link is in the way,
    /// or the write fails.
    pub fn write_adapter(&self, path: &Path, bytes: &[u8], replace: bool) -> Result<(), FsError> {
        if !crate::adapters::is_target(path) {
            return Err(FsError::InvalidPath {
                path: path.to_path_buf(),
                reason: "Malefica writes outside .malefica/ only to the host adapter files it names",
            });
        }
        self.directory(path.parent().unwrap_or(path), true, path)?;
        self.place(path, bytes, replace)
    }

    /// Appends `rule` as a line of its own to the root `.gitignore`, creating the file
    /// when it is not there, and returns whether the file was created. A file that does
    /// not end with a newline gets one first. Only `malefica init` calls this, to add
    /// the rule that keeps the record out of commits (the evidence-record decision).
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] when `.gitignore` is a link, not a regular file, or has
    /// other hard links, or when it cannot be read or written.
    pub fn append_root_ignore(&self, rule: &str) -> Result<bool, FsError> {
        let path = Path::new(".gitignore");
        let root = Directory::Root(self.root.as_fd());
        let existed = match rustix::fs::statat(&root, path.as_os_str(), AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => true,
            Ok(_) => {
                return Err(FsError::NotRegular {
                    path: path.to_path_buf(),
                });
            }
            Err(Errno::NOENT) => false,
            Err(errno) => return Err(errno_error(errno, "inspect", path)),
        };
        let mut file = File::from(open_or_create(
            &root,
            path.as_os_str(),
            OFlags::RDWR | OFlags::APPEND | OFlags::NONBLOCK,
            path,
        )?);
        let metadata = file.metadata().map_err(io_error("inspect", path))?;
        if !metadata.is_file() {
            return Err(FsError::NotRegular {
                path: path.to_path_buf(),
            });
        }
        if metadata.nlink() != 1 {
            return Err(FsError::HardLinked {
                path: path.to_path_buf(),
            });
        }
        let mut existing = Vec::new();
        file.read_to_end(&mut existing)
            .map_err(io_error("read", path))?;
        let mut text = Vec::new();
        if !existing.is_empty() && !existing.ends_with(b"\n") {
            text.push(b'\n');
        }
        text.extend_from_slice(rule.as_bytes());
        text.push(b'\n');
        file.write_all(&text)
            .and_then(|()| file.sync_all())
            .map_err(io_error("write", path))?;
        Ok(!existed)
    }

    fn write(&self, path: &Path, bytes: &[u8], replace: bool) -> Result<(), FsError> {
        require_writable(path)?;
        self.place(path, bytes, replace)
    }

    /// Writes `bytes` to `path` through a temporary file, replacing what is there when
    /// `replace` is set. The caller has checked that Malefica may write `path`.
    fn place(&self, path: &Path, bytes: &[u8], replace: bool) -> Result<(), FsError> {
        let (parent, name) = self.parent(path)?;
        regular_target(&parent, name, true, path)?;
        let (mut temporary, temporary_name) = temporary_file(&parent, path)?;
        let placed = temporary
            .write_all(bytes)
            .and_then(|()| temporary.sync_all())
            .map_err(io_error("write", path))
            .and_then(|()| regular_target(&parent, name, true, path))
            .and_then(|()| {
                // Both names resolve relative to the same pinned parent, never by
                // pathname. Neither call follows a link at the destination: rename
                // replaces the entry, and link fails if any entry is there.
                if replace {
                    rustix::fs::renameat(&parent, &temporary_name, &parent, name)
                        .map_err(|errno| errno_error(errno, "replace", path))
                } else {
                    rustix::fs::linkat(&parent, &temporary_name, &parent, name, AtFlags::empty())
                        .map_err(|errno| match errno {
                            Errno::EXIST => FsError::AlreadyExists {
                                path: path.to_path_buf(),
                            },
                            errno => errno_error(errno, "create", path),
                        })
                }
            });
        // This call created the temporary name exclusively, so it is ours to remove.
        // After a successful rename it no longer exists. After a failure, the failure
        // is the error to report, and a failed removal must not replace it.
        if placed.is_err() {
            return placed.and(
                rustix::fs::unlinkat(&parent, &temporary_name, AtFlags::empty())
                    .map_err(|errno| errno_error(errno, "remove the temporary file for", path)),
            );
        }
        if !replace {
            rustix::fs::unlinkat(&parent, &temporary_name, AtFlags::empty())
                .map_err(|errno| errno_error(errno, "remove the temporary file for", path))?;
        }
        // The new name is durable only once its directory is synced.
        rustix::fs::fsync(&parent)
            .map_err(|errno| errno_error(errno, "sync the directory of", path))
    }

    /// The directory holding `path`, opened, and the final name in it.
    fn parent<'a>(&self, path: &'a Path) -> Result<(Directory<'_>, &'a OsStr), FsError> {
        let (parent, name) = split(path)?;
        let directory = match parent {
            Some(parent) => self.directory(parent, false, path)?,
            None => Directory::Root(self.root.as_fd()),
        };
        Ok((directory, name))
    }

    /// Opens each directory in `directories` relative to the last, creating missing
    /// ones when `create` is set. Errors name `path`, the path the caller asked for.
    fn directory(
        &self,
        directories: &Path,
        create: bool,
        path: &Path,
    ) -> Result<Directory<'_>, FsError> {
        validate_location(directories)?;
        let mut directory = Directory::Root(self.root.as_fd());
        for part in directories.components() {
            let name = part.as_os_str();
            let flags = OFlags::RDONLY | OFlags::DIRECTORY;
            let child = match open_at(&directory, name, flags, path) {
                Ok(child) => child,
                Err(FsError::NotFound { .. }) if create => {
                    // mkdirat works relative to the pinned parent, so a swapped parent
                    // cannot redirect it. Another process may create it first.
                    match rustix::fs::mkdirat(&directory, name, Mode::from_raw_mode(0o755)) {
                        Ok(()) | Err(Errno::EXIST) => {}
                        Err(errno) => return Err(errno_error(errno, "create", path)),
                    }
                    open_at(&directory, name, flags, path)?
                }
                Err(error) => return Err(error),
            };
            directory = Directory::Opened(child);
        }
        Ok(directory)
    }
}

/// A directory that names are opened in: the pinned root, or one opened under it.
enum Directory<'root> {
    Root(BorrowedFd<'root>),
    Opened(OwnedFd),
}

impl AsFd for Directory<'_> {
    fn as_fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::Root(fd) => *fd,
            Self::Opened(fd) => fd.as_fd(),
        }
    }
}

/// An exclusive lock on a file, released when dropped.
#[derive(Debug)]
pub struct FileLock {
    _file: File,
}

/// Checks that `path` is a plain, relative, normalized path.
fn validate_location(path: &Path) -> Result<(), FsError> {
    let invalid = |reason| FsError::InvalidPath {
        path: path.to_path_buf(),
        reason,
    };
    let bytes = path.as_os_str().as_bytes();
    if bytes.is_empty() {
        return Err(invalid(
            "the path is empty; use a path relative to the repository root",
        ));
    }
    if bytes.contains(&b'\\') {
        return Err(invalid(
            "the path contains a backslash; separate directories with `/`",
        ));
    }
    if bytes.contains(&0) {
        return Err(invalid("the path contains a NUL byte; remove it"));
    }
    // Path::components drops `.` segments and repeated slashes, so the raw bytes are
    // checked too.
    if bytes
        .split(|byte| *byte == b'/')
        .any(|part| part.is_empty() || part == b"." || part == b"..")
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(invalid(
            "the path is absolute, or has an empty, `.`, or `..` segment; use a path relative to the repository root",
        ));
    }
    Ok(())
}

/// Splits a valid path into its parent directories, if it has any, and its final name.
fn split(path: &Path) -> Result<(Option<&Path>, &OsStr), FsError> {
    validate_location(path)?;
    let bytes = path.as_os_str().as_bytes();
    // A valid path has no empty segment, so both sides of the last slash are non-empty.
    Ok(match bytes.iter().rposition(|byte| *byte == b'/') {
        Some(slash) => {
            let (parent, name) = bytes.split_at(slash);
            (
                Some(Path::new(OsStr::from_bytes(parent))),
                OsStr::from_bytes(&name[1..]),
            )
        }
        None => (None, path.as_os_str()),
    })
}

/// Whether `path` is `.malefica/config` or under it, ignoring ASCII case.
fn names_settings(path: &Path) -> bool {
    let mut parts = path.components().map(|part| part.as_os_str().as_bytes());
    match (parts.next(), parts.next()) {
        (Some(first), Some(second)) => {
            first.eq_ignore_ascii_case(WORKSPACE_DIR.as_bytes())
                && second.eq_ignore_ascii_case(SETTINGS_NAME.as_bytes())
        }
        _ => false,
    }
}

/// Checks that Malefica may write `path`: under `.malefica/` and not `.malefica`
/// itself, with names made only of ASCII letters, digits, `.`, `_`, and `-`.
///
/// Malefica names everything it writes, so the narrow alphabet costs nothing, and it
/// keeps a file system that folds case or Unicode from mapping a name onto the
/// settings directory.
fn require_writable(path: &Path) -> Result<(), FsError> {
    RepositoryFs::validate_path(path)?;
    let mut parts = path.components();
    if parts.next() != Some(Component::Normal(OsStr::new(WORKSPACE_DIR))) || parts.next().is_none()
    {
        return Err(FsError::OutsideWorkspace {
            path: path.to_path_buf(),
        });
    }
    let portable = path
        .as_os_str()
        .as_bytes()
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'/'));
    if !portable {
        return Err(FsError::InvalidPath {
            path: path.to_path_buf(),
            reason: "Malefica names the files it writes with ASCII letters, digits, `.`, `_`, and `-` only; choose such a name",
        });
    }
    Ok(())
}

fn open_at(
    parent: &impl AsFd,
    name: &OsStr,
    flags: OFlags,
    path: &Path,
) -> Result<OwnedFd, FsError> {
    rustix::fs::openat(
        parent,
        name,
        flags | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o644),
    )
    .map_err(|errno| errno_error(errno, "open", path))
}

/// Opens `name` in `parent`, creating it when it is absent.
///
/// `openat` with `O_CREAT` cannot do this on macOS: when several threads or processes
/// create one name at once, it fails all but the first with `ENOENT` (measured on
/// Darwin 25.6: about three of four racing openers). Opening first, and creating with
/// `O_EXCL` only when the name is absent, never fails that way: a creation that loses
/// the race finds the name, and the next open finds the winner's file.
fn open_or_create(
    parent: &impl AsFd,
    name: &OsStr,
    flags: OFlags,
    path: &Path,
) -> Result<OwnedFd, FsError> {
    for _ in 0..CREATE_ATTEMPTS {
        match open_at(parent, name, flags, path) {
            Err(FsError::NotFound { .. }) => {}
            opened => return opened,
        }
        match rustix::fs::openat(
            parent,
            name,
            flags | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o644),
        ) {
            Ok(fd) => return Ok(fd),
            Err(Errno::EXIST) => {}
            Err(errno) => return Err(errno_error(errno, "create", path)),
        }
    }
    Err(FsError::Io {
        operation: "create",
        path: path.to_path_buf(),
        source: io::Error::other(format!(
            "another process removed it each time it was created, {CREATE_ATTEMPTS} times in a row"
        )),
    })
}

/// Maps an I/O error from `operation` on `path` to [`FsError::Io`].
fn io_error<'a>(operation: &'static str, path: &'a Path) -> impl Fn(io::Error) -> FsError + 'a {
    move |source| FsError::Io {
        operation,
        path: path.to_path_buf(),
        source,
    }
}

/// Checks that an opened file is a regular file.
fn require_regular(file: &File, path: &Path) -> Result<(), FsError> {
    if file
        .metadata()
        .map_err(io_error("inspect", path))?
        .is_file()
    {
        Ok(())
    } else {
        Err(FsError::NotRegular {
            path: path.to_path_buf(),
        })
    }
}

/// Checks that `name` in `parent` is a regular file, without following a link, or is
/// absent when `allow_absent` is set.
fn regular_target(
    parent: &impl AsFd,
    name: &OsStr,
    allow_absent: bool,
    path: &Path,
) -> Result<(), FsError> {
    match rustix::fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => Ok(()),
        Ok(_) => Err(FsError::NotRegular {
            path: path.to_path_buf(),
        }),
        Err(Errno::NOENT) if allow_absent => Ok(()),
        Err(errno) => Err(errno_error(errno, "inspect", path)),
    }
}

/// The sequence number of the next temporary file this process creates.
static TEMPORARY_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// The hidden name of this process's temporary file number `sequence`.
fn temporary_name(sequence: u64) -> OsString {
    OsString::from(format!(".malefica-{}-{sequence}.tmp", std::process::id()))
}

/// A new file in `parent` with a name no other call is using.
fn temporary_file(parent: &impl AsFd, path: &Path) -> Result<(File, OsString), FsError> {
    loop {
        let sequence = TEMPORARY_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let name = temporary_name(sequence);
        match rustix::fs::openat(
            parent,
            &name,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o644),
        ) {
            Ok(fd) => return Ok((File::from(fd), name)),
            // A file left by an earlier process with the same ID; try the next name.
            Err(Errno::EXIST) => {}
            Err(errno) => return Err(errno_error(errno, "create a temporary file for", path)),
        }
    }
}

fn errno_error(errno: Errno, operation: &'static str, path: &Path) -> FsError {
    let path = path.to_path_buf();
    match errno {
        Errno::LOOP | Errno::NOTDIR => FsError::Link { path },
        Errno::NOENT => FsError::NotFound { path },
        errno => FsError::Io {
            operation,
            path,
            source: errno.into(),
        },
    }
}

#[cfg(test)]
#[path = "fs_boundary_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "fs_boundary_prop_tests.rs"]
mod prop_tests;
