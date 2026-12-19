//! `record anchor` and `record verify`: the record's current head, and a full check
//! of the record against every head Malefica can find.
//!
//! The evidence-record decision: verification recomputes the chain and checks it
//! against the head in the user state directory, heads passed on the command line, and
//! heads named in commit trailers reachable from `HEAD`. A chain shorter than a head,
//! or one that disagrees with a head, is tampered, and the report names the first entry
//! that fails.
//!
//! Each worktree has its own record, and other clones and other developers write
//! their own, so trailers often name other chains. Those are counted, not checked. A
//! head passed on the command line is one the person asked about, so one that names
//! another chain is a failure.

use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::fs_boundary::{FsError, RepositoryFs};
use crate::record_entry::{Body, ChainId, ObjectId, from_fields};
use crate::record_hash::{ChainError, ChainStart, Entry, Sha256Digest, verify_chain};
use crate::record_store::{Head, PARTIAL_PATH, RECORD_PATH, Record, RecordError};
use crate::record_trailer::{TrailerError, heads_in_history};
use crate::state_dir::StateDir;

/// A failure that stops verification before it can report.
#[derive(Debug, Error)]
pub enum VerifyError {
    /// The record could not be read.
    #[error(transparent)]
    Fs(#[from] FsError),
    /// The record or its stored head could not be read.
    #[error(transparent)]
    Record(#[from] RecordError),
    /// The trailers could not be read.
    #[error(transparent)]
    Trailer(#[from] TrailerError),
}

/// Where a head came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadSource {
    /// The user state directory.
    StateDir,
    /// `--head` on the command line.
    CommandLine,
    /// A `Malefica-Record` trailer in this commit.
    Commit(ObjectId),
}

/// What checking one head against the record found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadCheck {
    /// The record holds the entry the head names, with that hash.
    Matches,
    /// The record's entry at the head's `seq` has another hash.
    Disagrees { found: Sha256Digest },
    /// The record ends before the head's `seq`.
    Shorter,
    /// The chain breaks before the head's `seq`, so the entry it names cannot be
    /// trusted.
    AfterBreak,
    /// The head names a chain this record is not.
    OtherRecord,
}

/// One head and what checking it found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedHead {
    pub source: HeadSource,
    pub head: Head,
    pub check: HeadCheck,
}

/// A problem verification found that is not a head check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The chain breaks at this line: the first entry that fails, and why.
    Chain { line: usize, reason: String },
    /// The head file in the user state directory cannot be read.
    StateHead { reason: String },
    /// A commit's `Malefica-Record` trailer is not a head.
    Trailer { commit: ObjectId, text: String },
}

/// Everything `record verify` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    /// The record's chain ID, when its first entry is a readable `opened` entry.
    pub chain: Option<ChainId>,
    /// The number of entries that verified, from the first.
    pub verified: usize,
    /// The last verified entry's head.
    pub last: Option<Head>,
    /// Every head checked against the record.
    pub heads: Vec<CheckedHead>,
    /// Problems other than head checks.
    pub problems: Vec<Problem>,
    /// Trailer heads that name other chains, which were not checked.
    pub other_chains: usize,
    /// Whether a crash left partial lines in [`PARTIAL_PATH`].
    pub partial_lines: bool,
}

impl VerifyReport {
    /// Whether verification found anything wrong.
    pub fn tampered(&self) -> bool {
        !self.problems.is_empty()
            || self
                .heads
                .iter()
                .any(|head| head.check != HeadCheck::Matches)
    }

    /// The report as plain text for the command line.
    pub fn render(&self) -> String {
        let mut text = String::new();
        let line = |text: &mut String, line: String| {
            text.push_str(&line);
            text.push('\n');
        };
        match (&self.chain, &self.last) {
            (Some(chain), Some(last)) => line(
                &mut text,
                format!(
                    "Record {RECORD_PATH}: chain {chain}, {} entries verified, last seq {} hash {}",
                    self.verified, last.seq, last.hash
                ),
            ),
            _ => line(
                &mut text,
                format!("Record {RECORD_PATH}: no verified entries"),
            ),
        }
        for problem in &self.problems {
            line(
                &mut text,
                match problem {
                    Problem::Chain { line, reason } => {
                        format!("TAMPERED: the chain breaks at line {line}: {reason}")
                    }
                    Problem::StateHead { reason } => {
                        format!("TAMPERED: the head in the user state directory: {reason}")
                    }
                    Problem::Trailer { commit, text } => format!(
                        "TAMPERED: commit {commit} has a Malefica-Record trailer that is not a head: {text:?}"
                    ),
                },
            );
        }
        for checked in &self.heads {
            let source = match &checked.source {
                HeadSource::StateDir => "user state directory".to_string(),
                HeadSource::CommandLine => "--head".to_string(),
                HeadSource::Commit(commit) => format!("commit {commit}"),
            };
            let verdict = match &checked.check {
                HeadCheck::Matches => "ok".to_string(),
                HeadCheck::Disagrees { found } => {
                    format!("TAMPERED: the record has hash {found} at that seq")
                }
                HeadCheck::Shorter => "TAMPERED: the record ends before that seq".to_string(),
                HeadCheck::AfterBreak => "TAMPERED: the chain breaks before that seq".to_string(),
                HeadCheck::OtherRecord => "TAMPERED: it names another record".to_string(),
            };
            line(
                &mut text,
                format!(
                    "Head from {source}: seq {} hash {}: {verdict}",
                    checked.head.seq, checked.head.hash
                ),
            );
        }
        if self.other_chains > 0 {
            line(
                &mut text,
                format!(
                    "{} trailer heads name other records, from other worktrees or clones, and were not checked",
                    self.other_chains
                ),
            );
        }
        if self.partial_lines {
            line(
                &mut text,
                format!(
                    "Note: {PARTIAL_PATH} holds partial lines that a crash left; they never formed entries"
                ),
            );
        }
        text.push_str(if self.tampered() {
            "Result: tampered. Keep the record and the heads above for review; once the record is moved aside, the next run starts a new one.\n"
        } else if self.last.is_none() {
            "Result: nothing to verify, because there is no record yet.\n"
        } else {
            "Result: verified.\n"
        });
        text
    }
}

/// The record's current head, after checking the record against its stored head, or
/// `None` when there is no record yet.
///
/// # Errors
///
/// Returns [`RecordError`] when the record cannot be read or does not verify.
pub fn anchor(record: &Record<'_, impl Fn() -> Command>) -> Result<Option<Head>, RecordError> {
    let entries = record.read()?;
    let (Some(first), Some(last)) = (entries.first(), entries.last()) else {
        return Ok(None);
    };
    let Body::Opened { chain, .. } = &first.body else {
        return Err(RecordError::NotOpened);
    };
    Ok(Some(Head {
        chain: chain.clone(),
        seq: last.seq,
        hash: last.hash.clone(),
    }))
}

/// Verifies the record of the worktree at `repo_root` against its head in `state`,
/// `extra` heads, and every trailer reachable from `HEAD`.
///
/// # Errors
///
/// Returns [`VerifyError`] when the record, the stored head, or the trailers cannot be
/// read at all. Everything wrong with what was read is in the report.
pub fn verify(
    repo_root: &Path,
    fs: &RepositoryFs,
    state: &StateDir,
    extra: &[Head],
    git: impl Fn() -> Command,
) -> Result<VerifyReport, VerifyError> {
    let record = Record::new(repo_root, fs, state, &git);
    let bytes = match fs.read(Path::new(RECORD_PATH)) {
        Ok(bytes) => bytes,
        Err(FsError::NotFound { .. }) => Vec::new(),
        Err(error) => return Err(error.into()),
    };
    let mut problems = Vec::new();
    let entries = verified_prefix(&bytes, &mut problems);
    let chain = entries.first().and_then(|entry| match from_fields(entry) {
        Ok(read) => match read.body {
            Body::Opened { chain, .. } => Some(chain),
            _ => None,
        },
        Err(_) => None,
    });
    let mut heads = Vec::new();
    let broken = !problems.is_empty();
    let check = |head: &Head| -> HeadCheck {
        if chain.as_ref() != Some(&head.chain) {
            return HeadCheck::OtherRecord;
        }
        match usize::try_from(head.seq)
            .ok()
            .and_then(|index| entries.get(index))
        {
            Some(entry) if entry.hash() == &head.hash => HeadCheck::Matches,
            Some(entry) => HeadCheck::Disagrees {
                found: entry.hash().clone(),
            },
            None if broken => HeadCheck::AfterBreak,
            None => HeadCheck::Shorter,
        }
    };
    if let Some(chain) = &chain {
        match record.stored_head(chain) {
            Ok(Some(head)) => heads.push(CheckedHead {
                source: HeadSource::StateDir,
                check: check(&head),
                head,
            }),
            Ok(None) => {}
            Err(RecordError::HeadFile { detail, .. }) => {
                problems.push(Problem::StateHead { reason: detail });
            }
            Err(error) => return Err(error.into()),
        }
    }
    for head in extra {
        heads.push(CheckedHead {
            source: HeadSource::CommandLine,
            check: check(head),
            head: head.clone(),
        });
    }
    let mut other_chains = 0;
    for trailer in heads_in_history(repo_root, &git)? {
        match trailer.head {
            Ok(head) if chain.as_ref() == Some(&head.chain) => heads.push(CheckedHead {
                source: HeadSource::Commit(trailer.commit),
                check: check(&head),
                head,
            }),
            Ok(_) => other_chains += 1,
            Err(text) => problems.push(Problem::Trailer {
                commit: trailer.commit,
                text,
            }),
        }
    }
    let last = chain
        .as_ref()
        .zip(entries.last())
        .map(|(chain, entry)| Head {
            chain: chain.clone(),
            seq: entry.seq(),
            hash: entry.hash().clone(),
        });
    let partial_lines = match fs.read(Path::new(PARTIAL_PATH)) {
        Ok(bytes) => !bytes.is_empty(),
        Err(FsError::NotFound { .. }) => false,
        Err(error) => return Err(error.into()),
    };
    Ok(VerifyReport {
        chain,
        verified: entries.len(),
        last,
        heads,
        problems,
        other_chains,
        partial_lines,
    })
}

/// The entries from the first that verify, in order, adding the first failure, if
/// any, to `problems`. A partial last line, which a crash leaves, is not an entry.
fn verified_prefix(bytes: &[u8], problems: &mut Vec<Problem>) -> Vec<Entry> {
    let complete = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |last| last + 1);
    let mut entries = Vec::new();
    if complete == 0 {
        return entries;
    }
    for (index, line) in bytes[..complete - 1]
        .split(|byte| *byte == b'\n')
        .enumerate()
    {
        let parsed = std::str::from_utf8(line)
            .map_err(|error| error.to_string())
            .and_then(|text| Entry::from_line(text).map_err(|error| error.to_string()));
        match parsed {
            Ok(entry) => entries.push(entry),
            Err(reason) => {
                problems.push(Problem::Chain {
                    line: index + 1,
                    reason,
                });
                break;
            }
        }
    }
    if let Err(error) = verify_chain(&entries, ChainStart::Genesis) {
        let position = failing_position(&error);
        problems.retain(|problem| !matches!(problem, Problem::Chain { .. }));
        problems.push(Problem::Chain {
            line: position + 1,
            reason: error.to_string(),
        });
        entries.truncate(position);
    }
    for (index, entry) in entries.iter().enumerate() {
        let reason = match from_fields(entry) {
            Ok(read) if index == 0 && !matches!(read.body, Body::Opened { .. }) => {
                Some(RecordError::NotOpened.to_string())
            }
            Ok(_) => None,
            Err(error) => Some(error.to_string()),
        };
        if let Some(reason) = reason {
            problems.retain(|problem| !matches!(problem, Problem::Chain { .. }));
            problems.push(Problem::Chain {
                line: index + 1,
                reason,
            });
            entries.truncate(index);
            break;
        }
    }
    entries
}

/// The position of the entry a chain error names. Each entry's `seq` is checked
/// before anything else about it, so an error naming a `seq` names the entry at that
/// position.
fn failing_position(error: &ChainError) -> usize {
    let seq = match error {
        ChainError::Seq { position, .. } => return *position,
        ChainError::Prev { seq }
        | ChainError::Hash { seq }
        | ChainError::Conflict { seq }
        | ChainError::Encoding { seq, .. } => *seq,
    };
    usize::try_from(seq).unwrap_or(usize::MAX)
}

#[cfg(test)]
#[path = "record_verify_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "record_verify_prop_tests.rs"]
mod prop_tests;
