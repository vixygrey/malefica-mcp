//! The evidence record on disk: appends, chain heads, and reading it back verified.
//!
//! The record is `.malefica/runtime/evidence.jsonl`, one entry per line (the
//! evidence-record decision). Every append takes `.malefica/runtime/evidence.lock`, so
//! any number of servers and hooks can append to one record (the many-agents decision),
//! writes whole lines, and syncs them before it returns. The first append creates the
//! record with its `opened` entry, so nothing else ever writes one.
//!
//! After every append, the chain head (chain ID, `seq`, and `hash`) is written to
//! `heads/<chain>.json` in the user state directory, outside the repository. A head
//! only ever moves forward: an append first checks that the record still holds the
//! entry the stored head names. If it does not, the record was cut short or rewritten,
//! and the append refuses rather than overwrite the head that shows it.
//!
//! A crash can leave a partial last line. The next append copies those bytes to
//! `.malefica/runtime/evidence.partial`, cuts the record back to its last complete
//! line, and continues the chain. Only bytes that never formed an entry are cut.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fs_boundary::{FsError, LockError, RepositoryFs};
use crate::record_entry::{
    Body, ChainId, Context, EntryError, RecordEntry, RootCommitError, Stamp, from_fields,
    root_commit, to_fields,
};
use crate::record_hash::{
    ChainError, ChainStart, EncodingError, Entry, LineError, Link, RandomError, Salt, SealError,
    Sha256Digest, verify_chain,
};
use crate::refusal_code::RefusalCode;
use crate::state_dir::{StateDir, StateDirError};

/// The directory that holds the record, its lock, and moved-aside partial lines.
pub const RUNTIME_DIR: &str = ".malefica/runtime";

/// The record.
pub const RECORD_PATH: &str = ".malefica/runtime/evidence.jsonl";

/// The file every append locks.
pub const LOCK_PATH: &str = ".malefica/runtime/evidence.lock";

/// Where an append moves a partial last line.
pub const PARTIAL_PATH: &str = ".malefica/runtime/evidence.partial";

/// The directory in the user state directory that holds chain heads.
pub const HEADS_DIR: &str = "heads";

/// How long an append waits for another append to finish.
pub const LOCK_WAIT: Duration = Duration::from_secs(30);

/// A failure to append to or read the record.
#[derive(Debug, Error)]
pub enum RecordError {
    /// The boundary refused a file operation, or it failed.
    #[error(transparent)]
    Fs(#[from] FsError),
    /// The record's lock could not be taken.
    #[error(transparent)]
    Lock(#[from] LockError),
    /// The user state directory could not be read or written.
    #[error(transparent)]
    State(#[from] StateDirError),
    /// No random bytes for a chain ID or a salt.
    #[error(transparent)]
    Random(#[from] RandomError),
    /// The repository's root commit could not be found.
    #[error(transparent)]
    Root(#[from] RootCommitError),
    /// An entry could not be encoded.
    #[error(transparent)]
    Entry(#[from] EntryError),
    /// A value breaks the record's encoding rules.
    #[error(transparent)]
    Encoding(#[from] EncodingError),
    /// Reading or writing the open record failed.
    #[error("cannot {operation} {RECORD_PATH}: {source}; check the permissions of {RUNTIME_DIR}/")]
    Io {
        operation: &'static str,
        #[source]
        source: io::Error,
    },
    /// A line of the record is not an entry.
    #[error(
        "line {line} of {RECORD_PATH} is not a record entry: {source}; Malefica stops adding to it, so move it aside for review, and the next run starts a new record"
    )]
    Unreadable {
        line: usize,
        #[source]
        source: LineError,
    },
    /// The record's first entry is not `opened`.
    #[error(
        "{RECORD_PATH} does not start with its `opened` entry; Malefica stops adding to it, so move it aside for review, and the next run starts a new record"
    )]
    NotOpened,
    /// The record no longer holds the entry its stored head names.
    #[error(
        "{RECORD_PATH} no longer matches its head in {}: entry {} was changed or removed; Malefica stops adding to it, so move it aside for review, and the next run starts a new record",
        state.display(),
        head.seq
    )]
    HeadMismatch { head: Head, state: PathBuf },
    /// The record's chain does not verify.
    #[error("{RECORD_PATH} does not verify: {source}")]
    Chain {
        #[from]
        source: ChainError,
    },
    /// A stored head that cannot be read.
    #[error(
        "the chain head in {} cannot be read: {detail}; it was edited outside Malefica, so keep it for review",
        path.display()
    )]
    HeadFile { path: PathBuf, detail: String },
    /// A caller tried to write an `opened` entry.
    #[error(
        "only the record writes its `opened` entry, when it creates the record; report this as a Malefica bug"
    )]
    OpenedByCaller,
}

impl RecordError {
    /// The code a reader refuses the record's bytes with, as the "Refusal codes" table
    /// of `docs/formats/record-v1.md` lists it, or `None` when the error is not a
    /// refusal of those bytes: a file, lock, random source, or state directory
    /// failure, a stored head that no longer matches, or a bug.
    pub const fn refusal_code(&self) -> Option<RefusalCode> {
        match self {
            Self::Unreadable { source, .. } => source.refusal_code(),
            Self::Chain { source } => source.refusal_code(),
            Self::Entry(error) => error.refusal_code(),
            Self::NotOpened => Some(RefusalCode::NotOpened),
            Self::Fs(_)
            | Self::Lock(_)
            | Self::State(_)
            | Self::Random(_)
            | Self::Root(_)
            | Self::Encoding(_)
            | Self::Io { .. }
            | Self::HeadMismatch { .. }
            | Self::HeadFile { .. }
            | Self::OpenedByCaller => None,
        }
    }
}

/// A record's chain head: its chain ID and its last entry's `seq` and `hash`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Head {
    pub chain: ChainId,
    pub seq: u64,
    pub hash: Sha256Digest,
}

impl Head {
    /// The head as its file holds it: canonical JSON and a newline.
    ///
    /// # Errors
    ///
    /// Returns [`EncodingError::Canonical`] when the encoder fails.
    pub fn to_line(&self) -> Result<String, EncodingError> {
        serde_json_canonicalizer::to_string(self)
            .map(|line| line + "\n")
            .map_err(|error| EncodingError::Canonical {
                detail: error.to_string(),
            })
    }
}

/// The evidence record of one worktree.
pub struct Record<'a, G> {
    repo_root: &'a Path,
    fs: &'a RepositoryFs,
    state: &'a StateDir,
    git: G,
}

impl<'a, G: Fn() -> Command> Record<'a, G> {
    /// The record of the worktree at `repo_root`, opened through `fs`, with its heads
    /// in `state`. `git` builds the `git` command used to find the root commit when the
    /// record is created.
    pub fn new(repo_root: &'a Path, fs: &'a RepositoryFs, state: &'a StateDir, git: G) -> Self {
        Self {
            repo_root,
            fs,
            state,
            git,
        }
    }

    /// Appends an entry, creating the record with its `opened` entry first when there
    /// is none, and returns the new entry's link.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError`] when `body` is `opened`, the lock cannot be taken, the
    /// record or its head cannot be read or written, or the record no longer matches
    /// its stored head.
    pub fn append(&self, context: &Context, body: &Body) -> Result<Link, RecordError> {
        if matches!(body, Body::Opened { .. }) {
            return Err(RecordError::OpenedByCaller);
        }
        self.fs.create_dir_all(Path::new(RUNTIME_DIR))?;
        let _lock = self.fs.lock(Path::new(LOCK_PATH), LOCK_WAIT)?;
        let mut file = self.fs.open_append(Path::new(RECORD_PATH))?;
        let bytes = self.complete_lines(&mut file)?;
        let stamp = Stamp::now();
        let (chain, last, mut text) = if bytes.is_empty() {
            let chain = ChainId::random()?;
            let opened = Body::Opened {
                chain: chain.clone(),
                runtime: env!("CARGO_PKG_VERSION").to_string(),
                root: root_commit(self.repo_root, &self.git)?,
            };
            let entry = seal(0, None, &stamp, context, &opened)?;
            let text = entry.to_line()? + "\n";
            (chain, entry.link(), text)
        } else {
            let (chain, last) = self.check_tail(&bytes)?;
            (chain, last, String::new())
        };
        let entry = seal(last.seq + 1, Some(last.hash), &stamp, context, body)?;
        text.push_str(&entry.to_line()?);
        text.push('\n');
        file.write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(io_error("append to"))?;
        let link = entry.link();
        let head = Head {
            chain,
            seq: link.seq,
            hash: link.hash.clone(),
        };
        self.state
            .write_atomic(&head_path(&head.chain), head.to_line()?.as_bytes())?;
        Ok(link)
    }

    /// Reads every entry, after checking the whole chain and that it reaches the head
    /// stored for it. A partial last line, left by a crash, is not an entry and is
    /// skipped; the next append moves it aside.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError`] when the record cannot be read, a line is not an entry,
    /// the chain does not verify, or the record does not reach its stored head.
    pub fn read(&self) -> Result<Vec<RecordEntry>, RecordError> {
        Ok(self
            .read_entries()?
            .into_iter()
            .map(|(_, record)| record)
            .collect())
    }

    /// Reads every entry as [`Record::read`] does, each both as stored, with every
    /// field's salt, and in typed form. Evidence slices are cut from the stored form.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError`] as [`Record::read`] does.
    pub fn read_entries(&self) -> Result<Vec<(Entry, RecordEntry)>, RecordError> {
        let bytes = match self.fs.read(Path::new(RECORD_PATH)) {
            Ok(bytes) => bytes,
            Err(FsError::NotFound { .. }) => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let entries = parse_record(&bytes)?;
        let Some((_, first)) = entries.first() else {
            return Ok(entries);
        };
        let Body::Opened { chain, .. } = &first.body else {
            return Err(RecordError::NotOpened);
        };
        if let Some(head) = self.stored_head(chain)? {
            let reached = entries
                .get(usize::try_from(head.seq).unwrap_or(usize::MAX))
                .is_some_and(|(entry, _)| entry.hash() == &head.hash);
            if !reached {
                return Err(self.mismatch(head));
            }
        }
        Ok(entries)
    }

    /// The head stored for `chain`, when there is one.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError`] when the head file cannot be read or parsed.
    pub fn stored_head(&self, chain: &ChainId) -> Result<Option<Head>, RecordError> {
        let relative = head_path(chain);
        let Some(bytes) = self.state.read(&relative)? else {
            return Ok(None);
        };
        let path = self.state.path().join(&relative);
        let invalid = |detail: String| RecordError::HeadFile {
            path: path.clone(),
            detail,
        };
        let text = std::str::from_utf8(&bytes).map_err(|error| invalid(error.to_string()))?;
        let head: Head = serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
        if head.to_line()? != text {
            return Err(invalid("it is not in canonical form".to_string()));
        }
        if &head.chain != chain {
            return Err(invalid(format!("it names chain {}", head.chain)));
        }
        Ok(Some(head))
    }

    /// The record's bytes up to its last complete line. A partial last line is copied
    /// to [`PARTIAL_PATH`] and cut from the record.
    fn complete_lines(&self, file: &mut File) -> Result<Vec<u8>, RecordError> {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(io_error("read"))?;
        let complete = bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |last| last + 1);
        if complete < bytes.len() {
            let mut partial = self.fs.open_append(Path::new(PARTIAL_PATH))?;
            partial
                .write_all(&bytes[complete..])
                .and_then(|()| partial.write_all(b"\n"))
                .and_then(|()| partial.sync_all())
                .map_err(io_error("move a partial line out of"))?;
            // A length that fits in memory always fits in a u64 on supported platforms.
            let length = u64::try_from(complete)
                .map_err(|error| io::Error::other(error.to_string()))
                .and_then(|length| file.set_len(length))
                .and_then(|()| file.sync_all());
            length.map_err(io_error("cut a partial line from"))?;
            bytes.truncate(complete);
        }
        Ok(bytes)
    }

    /// The chain ID and last link of a record's complete lines, after checking that the
    /// record still holds the entry its stored head names.
    fn check_tail(&self, bytes: &[u8]) -> Result<(ChainId, Link), RecordError> {
        let lines: Vec<&[u8]> = bytes
            .strip_suffix(b"\n")
            .unwrap_or(bytes)
            .split(|byte| *byte == b'\n')
            .collect();
        let first = parse_line(lines.first().copied().unwrap_or_default(), 1)?;
        let Body::Opened { chain, .. } = from_fields(&first)?.body else {
            return Err(RecordError::NotOpened);
        };
        let last = match lines.last() {
            Some(line) if lines.len() > 1 => parse_line(line, lines.len())?,
            _ => first,
        };
        if let Some(head) = self.stored_head(&chain)? {
            let held = usize::try_from(head.seq)
                .ok()
                .and_then(|index| lines.get(index))
                .map(|line| parse_line(line, 0))
                .is_some_and(|entry| {
                    entry.is_ok_and(|entry| {
                        entry.seq() == head.seq
                            && entry.hash() == &head.hash
                            && entry.verify().is_ok()
                    })
                });
            if !held {
                return Err(self.mismatch(head));
            }
        }
        Ok((chain, last.link()))
    }

    fn mismatch(&self, head: Head) -> RecordError {
        RecordError::HeadMismatch {
            state: self.state.path().join(head_path(&head.chain)),
            head,
        }
    }
}

/// Maps an I/O error from `operation` on the record to [`RecordError::Io`].
fn io_error(operation: &'static str) -> impl Fn(io::Error) -> RecordError {
    move |source| RecordError::Io { operation, source }
}

/// The path of a chain's head inside the user state directory.
pub fn head_path(chain: &ChainId) -> PathBuf {
    Path::new(HEADS_DIR).join(format!("{chain}.json"))
}

fn seal(
    seq: u64,
    prev: Option<Sha256Digest>,
    stamp: &Stamp,
    context: &Context,
    body: &Body,
) -> Result<Entry, RecordError> {
    let fields = to_fields(stamp, context, body)?;
    Entry::seal(seq, prev, fields, Salt::random).map_err(|error| match error {
        SealError::Salt(error) => RecordError::Random(error),
        SealError::Encoding(error) => RecordError::Encoding(error),
    })
}

/// Reads a whole record from its bytes, strictly: each complete line canonical, the
/// entries one chain from `seq` 0, each a known kind with every field disclosed, and
/// the first an `opened` entry. Bytes after the last newline are a partial line a
/// crash left, which the next append moves aside, so they are not read.
///
/// The record's stored head is outside the file, so [`Record::read_entries`] checks it.
///
/// # Errors
///
/// Returns [`RecordError::Unreadable`], [`RecordError::Chain`],
/// [`RecordError::Entry`], or [`RecordError::NotOpened`] for the first rule the
/// record breaks; [`RecordError::refusal_code`] gives its code.
pub fn parse_record(bytes: &[u8]) -> Result<Vec<(Entry, RecordEntry)>, RecordError> {
    let complete = &bytes[..bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |last| last + 1)];
    let entries = parse_lines(complete)?;
    verify_chain(&entries, ChainStart::Genesis)?;
    let records = entries
        .iter()
        .map(from_fields)
        .collect::<Result<Vec<_>, _>>()?;
    if records
        .first()
        .is_some_and(|first| !matches!(first.body, Body::Opened { .. }))
    {
        return Err(RecordError::NotOpened);
    }
    Ok(entries.into_iter().zip(records).collect())
}

fn parse_lines(bytes: &[u8]) -> Result<Vec<Entry>, RecordError> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    bytes
        .strip_suffix(b"\n")
        .unwrap_or(bytes)
        .split(|byte| *byte == b'\n')
        .enumerate()
        .map(|(index, line)| parse_line(line, index + 1))
        .collect()
}

/// Parses one line; `number` is its 1-based line number, for the error.
fn parse_line(line: &[u8], number: usize) -> Result<Entry, RecordError> {
    let unreadable = |source| RecordError::Unreadable {
        line: number,
        source,
    };
    let text = std::str::from_utf8(line).map_err(|error| {
        unreadable(LineError::Malformed {
            detail: error.to_string(),
        })
    })?;
    Entry::from_line(text).map_err(unreadable)
}

#[cfg(test)]
#[path = "record_store_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "record_store_prop_tests.rs"]
mod prop_tests;
