//! The per-worktree gate queue (the many-agents decision).
//!
//! At most one verify gate or TDD step runs in a worktree at a time, and others wait
//! in arrival order. A lock alone cannot keep that order, because whichever waiter
//! retries first wins, so the queue hands out tickets:
//!
//! - Each run takes a ticket, a file under `.malefica/runtime/queue/` named by a
//!   sequence number one higher than every ticket still held, and holds an exclusive
//!   lock on it for as long as it waits and runs.
//! - A run's turn comes when no ticket with a lower number is still locked.
//! - A ticket nobody holds a lock on belongs to a run that ended, or a process that
//!   died, so it is removed. Nothing has to clean up after a crash.
//!
//! Numbers are given out, and tickets created and locked, under a short lock on
//! `.malefica/runtime/queue/next.lock`. Every lower ticket was therefore already
//! locked when a run took its own, and a ticket that is being created always has a
//! higher number than the run looking at the queue, which never waits for it.
//!
//! A run that waits longer than `queue.max_wait` gives up and says so, so a hung suite
//! cannot block every agent forever. The wait does not count against any timeout.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::cancel::Cancel;
use crate::fs_boundary::{FileLock, FsError, LockError, RepositoryFs};
use crate::progress::{Progress, Stage};

/// The queue's directory.
pub const QUEUE_DIR: &str = ".malefica/runtime/queue";

/// The lock held while a ticket is given out.
const NEXT_LOCK: &str = ".malefica/runtime/queue/next.lock";

/// The suffix of a ticket's file name.
const TICKET_SUFFIX: &str = ".ticket";

/// How often a waiting run looks at the queue again.
const POLL: Duration = Duration::from_millis(25);

/// A run's turn to use the worktree. The next run's turn comes when this is dropped.
#[derive(Debug)]
pub struct GateTurn {
    waited: Duration,
    _ticket: FileLock,
}

impl GateTurn {
    /// How long the run waited for its turn, which its receipts record.
    pub fn waited_ms(&self) -> u64 {
        u64::try_from(self.waited.as_millis()).unwrap_or(u64::MAX)
    }
}

/// A turn Malefica could not get.
#[derive(Debug, Error)]
pub enum QueueError {
    #[error(
        "another verify gate or TDD step is still running in this worktree after {}s, the most `queue.max_wait` in gates.toml allows ({ahead} run(s) ahead); wait for it to finish, then run this one again",
        waited.as_secs()
    )]
    Busy {
        waited: Duration,
        /// How many runs were still ahead.
        ahead: usize,
    },
    #[error(
        "the gate queue holds a ticket numbered {number}, the largest possible, so no later ticket can be given out; stop the run holding {QUEUE_DIR}/{number:020}{TICKET_SUFFIX}, then try again"
    )]
    Exhausted { number: u64 },
    #[error(
        "the run was cancelled while it waited for the gate queue, so nothing ran and nothing was recorded"
    )]
    Cancelled,
    #[error("{0}")]
    Fs(#[from] FsError),
}

impl From<LockError> for QueueError {
    fn from(error: LockError) -> Self {
        match error {
            LockError::Busy { waited, .. } => Self::Busy { waited, ahead: 0 },
            LockError::Fs(error) => Self::Fs(error),
        }
    }
}

/// Waits up to `max_wait` for this run's turn in the worktree `fs` is rooted at.
///
/// # Errors
///
/// Returns [`QueueError::Busy`] when the turn did not come within `max_wait`, and
/// [`QueueError::Fs`] when the queue's files cannot be read, created, or locked. A run
/// that gives up leaves the queue as it found it.
pub fn wait_turn(
    fs: &RepositoryFs,
    max_wait: Duration,
    cancel: &Cancel,
    progress: &Progress,
) -> Result<GateTurn, QueueError> {
    let started = Instant::now();
    fs.create_dir_all(Path::new(QUEUE_DIR))?;
    let (number, ticket) = {
        let _next = fs.lock(Path::new(NEXT_LOCK), max_wait)?;
        let held = held_tickets(fs, None)?;
        let number = match held.iter().max() {
            None => 0,
            Some(&highest) => highest
                .checked_add(1)
                .ok_or(QueueError::Exhausted { number: highest })?,
        };
        // The number is higher than every ticket held, so nothing else holds it.
        (number, fs.lock(&ticket_path(number), Duration::ZERO)?)
    };
    let mut reported = 0;
    loop {
        let ahead = held_tickets(fs, Some(number))?.len();
        if ahead != reported && ahead > 0 {
            progress.report(&Stage::Queued { ahead });
            reported = ahead;
        }
        if ahead == 0 {
            return Ok(GateTurn {
                waited: started.elapsed(),
                _ticket: ticket,
            });
        }
        let waited = started.elapsed();
        if cancel.is_cancelled() {
            drop(ticket);
            remove_ticket(fs, &ticket_path(number))?;
            return Err(QueueError::Cancelled);
        }
        if waited >= max_wait {
            drop(ticket);
            remove_ticket(fs, &ticket_path(number))?;
            return Err(QueueError::Busy { waited, ahead });
        }
        std::thread::sleep((max_wait - waited).min(POLL));
    }
}

/// How many runs hold a ticket in the worktree's gate queue: the one whose turn it is,
/// if any, and those waiting. Reading only: an abandoned ticket is counted out, not
/// removed.
///
/// # Errors
///
/// Returns [`QueueError::Fs`] when the queue's files cannot be read or locked.
pub fn held(fs: &RepositoryFs) -> Result<usize, QueueError> {
    let names = match fs.read_dir_names(Path::new(QUEUE_DIR)) {
        Ok(names) => names,
        Err(FsError::NotFound { .. }) => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let mut count = 0;
    for name in names {
        let Some(number) = ticket_number(&name) else {
            continue;
        };
        match fs.lock(&ticket_path(number), Duration::ZERO) {
            Ok(_abandoned) => {}
            Err(LockError::Busy { .. }) => count += 1,
            Err(LockError::Fs(FsError::NotFound { .. })) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(count)
}

fn ticket_path(number: u64) -> PathBuf {
    Path::new(QUEUE_DIR).join(format!("{number:020}{TICKET_SUFFIX}"))
}

/// The number a ticket file's name holds, if it is a ticket.
fn ticket_number(name: &OsString) -> Option<u64> {
    let digits = name.to_str()?.strip_suffix(TICKET_SUFFIX)?;
    if digits.len() != 20 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The numbers of tickets another run still holds, below `below` when it is given.
/// Tickets no one holds are removed on the way.
fn held_tickets(fs: &RepositoryFs, below: Option<u64>) -> Result<Vec<u64>, QueueError> {
    let mut held = Vec::new();
    for name in fs.read_dir_names(Path::new(QUEUE_DIR))? {
        let Some(number) = ticket_number(&name) else {
            continue;
        };
        if below.is_some_and(|below| number >= below) {
            continue;
        }
        let path = ticket_path(number);
        match fs.lock(&path, Duration::ZERO) {
            Ok(abandoned) => {
                // Remove it while holding its lock, so its owner, if any, is gone.
                remove_ticket(fs, &path)?;
                drop(abandoned);
            }
            Err(LockError::Busy { .. }) => held.push(number),
            // Another run removed it first.
            Err(LockError::Fs(FsError::NotFound { .. })) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(held)
}

/// Removes a ticket file that another run may already have removed.
fn remove_ticket(fs: &RepositoryFs, path: &Path) -> Result<(), QueueError> {
    match fs.remove_file(path) {
        Ok(()) | Err(FsError::NotFound { .. }) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
#[path = "gate_queue_tests.rs"]
mod tests;
