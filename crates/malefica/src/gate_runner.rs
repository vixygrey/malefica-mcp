//! Runs one gate command and observes how it ended (the evidence-record decision, the
//! gates-configuration decision).
//!
//! This is where Malefica observes an exit code itself, so an agent's "the tests
//! pass" is never the evidence. A gate command runs through `/bin/sh -c` in the
//! worktree root, with standard input closed, standard output discarded, an
//! environment holding only what [`GateEnvironment`](crate::gate_environment) selects,
//! and its own process group.
//!
//! - **The time limit covers the whole group.** When the command outlives its timeout,
//!   every process in its group is killed, so a background process cannot outlive the
//!   gate.
//! - **Nothing the command started keeps running after it ends.** When the command
//!   exits, any process left in its group is killed too, before the exit is reported.
//!   Such a process could otherwise change the worktree after its content was recorded,
//!   and would hold the error pipe open.
//! - **The group ID cannot be reused while it is signalled.** The command's first
//!   process leads the group. Malefica learns that it exited without reaping it
//!   (`waitid` with `WNOWAIT`), signals the group, and only then reaps it, so the ID
//!   still names this group when the signal is sent.
//! - **Standard error is kept for the agent, bounded.** The last
//!   [`MAX_STDERR_TAIL_BYTES`] are kept, and every inherited environment value is
//!   redacted from them. The evidence record never stores any of it (the
//!   evidence-record decision).
//!
//! Commands run through a shell, so this is not a sandbox: a command can read and write
//! anything the developer can. Trust decides which commands may run (the project-trust
//! decision).
//!
//! Every system call goes through `rustix` or the standard library, without `unsafe`.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, PipeReader, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rustix::io::Errno;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use thiserror::Error;

use crate::cancel::Cancel;

/// The most standard error kept from one run, from its end.
pub const MAX_STDERR_TAIL_BYTES: usize = 64 * 1024;

/// How long to keep reading standard error after the command's group is gone. Only a
/// process that left the group, such as a daemon, can still hold the pipe open then.
const STDERR_GRACE: Duration = Duration::from_secs(2);

/// What replaces an inherited environment value in standard error.
pub const REDACTED: &[u8] = b"[REDACTED_ENV]";

/// One gate command to run.
#[derive(Debug, Clone)]
pub struct GateCommand<'a> {
    /// The exact command, run through `/bin/sh -c`.
    pub command: &'a str,
    /// The directory it runs in: the worktree root.
    pub working_dir: &'a Path,
    /// How long it may run before its group is killed.
    pub timeout: Duration,
    /// The whole environment it gets, from [`crate::gate_environment::GateEnvironment::select`].
    pub environment: &'a [(String, OsString)],
    /// Raised to stop the run: its group is killed, and the run is an error.
    pub cancel: &'a Cancel,
}

/// How a gate command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// It exited with this code.
    Code(i32),
    /// A signal it did not cause Malefica to send ended it.
    Signal(i32),
    /// It outlived its timeout, and Malefica killed its group.
    TimedOut,
}

/// How reading standard error ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StderrEnd {
    /// The pipe closed, so the tail holds the end of everything written.
    Complete,
    /// A process outside the command's group still held the pipe open after the grace
    /// period, so later output is missing.
    HeldOpen,
    /// Reading failed, so later output is missing.
    ReadFailed(String),
}

/// The end of a run's standard error, redacted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stderr {
    /// The last bytes written, with every inherited environment value redacted.
    pub tail: Vec<u8>,
    /// How many bytes the command wrote in all, before redaction.
    pub total_bytes: u64,
    /// Whether the tail starts partway through the output, because the command wrote
    /// more than [`MAX_STDERR_TAIL_BYTES`].
    pub cut: bool,
    /// How reading ended.
    pub end: StderrEnd,
}

impl Stderr {
    /// Whether the tail is less than everything the command wrote.
    pub fn truncated(&self) -> bool {
        self.cut || self.end != StderrEnd::Complete
    }
}

/// What Malefica observed about one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    /// How the command ended.
    pub exit: Exit,
    /// From the start of the command to its exit or timeout.
    pub duration_ms: u64,
    /// The end of its standard error.
    pub stderr: Stderr,
}

/// A run Malefica could not start or observe to its end.
///
/// None of these is an observation: no exit was seen, so nothing may be recorded as
/// though the command ran.
#[derive(Debug, Error)]
pub enum RunError {
    #[error(
        "cannot start /bin/sh in {}: {source}; check that the worktree exists and /bin/sh is installed",
        working_dir.display()
    )]
    Spawn {
        working_dir: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "the run was cancelled, so its command was stopped and nothing was recorded; run it again when you want a result"
    )]
    Cancelled,
    #[error(
        "the gate command's wait status {raw:#x} is neither an exit nor a signal; this is a bug in Malefica, so report it with your platform and run the gate again"
    )]
    UnknownStatus { raw: i32 },
    #[error(
        "cannot {step} while gate process {pid} runs: {source}; {}",
        cleanup_advice(*pid, cleanup.as_ref())
    )]
    Observe {
        step: &'static str,
        pid: i32,
        #[source]
        source: io::Error,
        /// Why stopping the command afterwards also failed, if it did.
        cleanup: Option<io::Error>,
    },
}

fn cleanup_advice(pid: i32, cleanup: Option<&io::Error>) -> String {
    match cleanup {
        None => "the command was stopped; run the gate again".to_string(),
        Some(error) => format!(
            "stopping it also failed ({error}), so process group {pid} may still be running; stop it with `kill -KILL -{pid}`, then run the gate again"
        ),
    }
}

/// Runs `gate` and observes how it ended.
///
/// # Errors
///
/// Returns [`RunError`] when the command cannot start, or when Malefica cannot wait
/// for it, signal its group, or reap it. Whenever the command did start, it is stopped
/// and reaped before this returns, unless the error says that failed too.
pub fn run(gate: &GateCommand<'_>) -> Result<Observation, RunError> {
    if gate.cancel.is_cancelled() {
        return Err(RunError::Cancelled);
    }
    let spawn_error = |source| RunError::Spawn {
        working_dir: gate.working_dir.to_path_buf(),
        source,
    };
    let (stderr, stderr_writer) = io::pipe().map_err(spawn_error)?;
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(gate.command)
        .current_dir(gate.working_dir)
        .env_clear()
        .envs(gate.environment.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr_writer)
        .process_group(0);
    let started = Instant::now();
    let spawned = command.spawn();
    // The command holds the pipe's write end; drop it, so the pipe closes when the
    // command's processes do.
    drop(command);
    let mut child = spawned.map_err(spawn_error)?;
    let pid = Pid::from_child(&child);

    let reader = match StderrReader::start(stderr) {
        Ok(reader) => reader,
        Err(source) => return Err(failed(&mut child, "start the error output reader", source)),
    };
    let (exited_tx, exited_rx) = mpsc::channel();
    let waiter = thread::Builder::new()
        .name("malefica-gate-wait".to_string())
        .spawn(move || {
            // Wait until the leader exits, without reaping it, so its ID keeps naming
            // the group until the group is signalled.
            let result = retry(|| {
                waitid(
                    WaitId::Pid(pid),
                    WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
                )
                .map(|_| ())
                .map_err(io::Error::from)
            });
            // The receiver is gone only when `run` has already returned an error.
            exited_tx.send(result).is_ok()
        });
    if let Err(source) = waiter {
        return Err(failed(&mut child, "start the exit waiter", source));
    }

    // Wait for the exit, the timeout, or a cancel, looking at the signal between
    // short waits.
    let deadline = started + gate.timeout;
    let ending = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break Ending::TimedOut;
        }
        match exited_rx.recv_timeout(left.min(CANCEL_POLL)) {
            Err(RecvTimeoutError::Timeout) if gate.cancel.is_cancelled() => {
                break Ending::Cancelled;
            }
            Err(RecvTimeoutError::Timeout) => {}
            answer => match waiter_answer(answer) {
                Ok(_) => break Ending::Exited,
                Err(source) => return Err(failed(&mut child, "wait for the command", source)),
            },
        }
    };
    let timed_out = ending != Ending::Exited;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    // Kill whatever is left in the group: everything, on a timeout, or any process the
    // command left behind, after it exited. The leader is not reaped yet.
    if let Err(source) = kill_group(&mut child, pid) {
        return Err(failed(
            &mut child,
            "kill the command's process group",
            source,
        ));
    }
    if timed_out {
        // The leader is dead now, so the waiter's `waitid` returns. Its answer is the
        // only sign that it no longer waits on the leader, so it is awaited before the
        // leader is reaped.
        let answer = exited_rx.recv().map_err(|_| RecvTimeoutError::Disconnected);
        if let Err(source) = waiter_answer(answer) {
            return Err(failed(&mut child, "wait for the command", source));
        }
    }
    let status = match child.wait() {
        Ok(status) => status,
        Err(source) => return Err(failed(&mut child, "reap the command", source)),
    };

    // The leader is reaped now, so its group ID may name another group: nothing below
    // signals it.
    if ending == Ending::Cancelled {
        return Err(RunError::Cancelled);
    }
    let exit = if timed_out {
        Exit::TimedOut
    } else {
        exit_of(status)?
    };
    let values: Vec<&[u8]> = gate
        .environment
        .iter()
        .map(|(_, value)| value.as_bytes())
        .collect();
    Ok(Observation {
        exit,
        duration_ms,
        stderr: reader.finish(&values),
    })
}

/// How waiting for a command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    Exited,
    TimedOut,
    Cancelled,
}

/// How often a running command's cancel signal is looked at.
const CANCEL_POLL: Duration = Duration::from_millis(25);

/// The error for a failed step while the command runs, after stopping the command.
fn failed(child: &mut Child, step: &'static str, source: io::Error) -> RunError {
    RunError::Observe {
        step,
        pid: Pid::from_child(child).as_raw_nonzero().get(),
        source,
        cleanup: stop(child).err(),
    }
}

/// Whether the exit waiter's answer means a timeout: `Ok(false)` when the leader
/// exited, `Ok(true)` when the time ran out, and an error when waiting failed.
fn waiter_answer(answer: Result<io::Result<()>, RecvTimeoutError>) -> io::Result<bool> {
    match answer {
        Ok(Ok(())) => Ok(false),
        Ok(Err(error)) => Err(error),
        Err(RecvTimeoutError::Timeout) => Ok(true),
        Err(RecvTimeoutError::Disconnected) => Err(io::Error::other(
            "the exit waiter stopped without an answer",
        )),
    }
}

/// Runs `call` again while it is interrupted by a signal.
fn retry<T>(mut call: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    loop {
        match call() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            other => return other,
        }
    }
}

fn exit_of(status: ExitStatus) -> Result<Exit, RunError> {
    match (status.code(), status.signal()) {
        (Some(code), _) => Ok(Exit::Code(code)),
        (None, Some(signal)) => Ok(Exit::Signal(signal)),
        // Only a stopped or continued child has neither, and `wait` never reports one.
        (None, None) => Err(RunError::UnknownStatus {
            raw: status.into_raw(),
        }),
    }
}

/// What to do after signalling a process group.
#[derive(Debug, PartialEq, Eq)]
enum GroupKill {
    /// Nothing in the group is left to kill.
    Done,
    /// Some member could not be signalled, so kill the leader directly.
    KillLeader,
}

/// Reads the answer to `kill(-pgid, SIGKILL)` for a group whose leader is not reaped.
///
/// The leader is unreaped, so its ID cannot name another group. The kernel can still
/// answer that there is nothing to kill: `ESRCH` when the group is empty, and on macOS
/// `EPERM` when its only member is the exited leader. `EPERM` can also mean a member
/// Malefica may not signal, so the leader is then killed directly, which never leaves
/// it running.
fn group_kill(answer: Result<(), Errno>) -> io::Result<GroupKill> {
    match answer {
        Ok(()) | Err(Errno::SRCH) => Ok(GroupKill::Done),
        Err(Errno::PERM) => Ok(GroupKill::KillLeader),
        Err(errno) => Err(errno.into()),
    }
}

/// Sends `SIGKILL` to the group `child` leads, whose leader is not reaped yet.
fn kill_group(child: &mut Child, pid: Pid) -> io::Result<()> {
    match group_kill(kill_process_group(pid, Signal::KILL))? {
        GroupKill::Done => Ok(()),
        GroupKill::KillLeader => child.kill(),
    }
}

/// Stops a command after an error: kills its group and reaps it.
fn stop(child: &mut Child) -> io::Result<()> {
    kill_group(child, Pid::from_child(child))?;
    child.wait().map(|_| ())
}

/// Reads a command's standard error on its own thread, keeping only the tail, so a
/// command that writes more than the pipe holds never blocks.
struct StderrReader {
    shared: Arc<Mutex<Tail>>,
    done: mpsc::Receiver<io::Result<()>>,
}

#[derive(Default)]
struct Tail {
    bytes: VecDeque<u8>,
    total: u64,
}

impl StderrReader {
    fn start(pipe: PipeReader) -> io::Result<Self> {
        let shared = Arc::new(Mutex::new(Tail::default()));
        let (done_tx, done) = mpsc::channel();
        let writer = Arc::clone(&shared);
        thread::Builder::new()
            .name("malefica-gate-stderr".to_string())
            .spawn(move || {
                let result = drain(pipe, &writer);
                // The receiver is gone only when `run` stopped waiting for the pipe.
                done_tx.send(result).is_ok()
            })?;
        Ok(Self { shared, done })
    }

    /// Waits a short grace period for the pipe to close, then redacts what was kept.
    /// The reader thread is not joined: if a process outside the group holds the pipe,
    /// it ends when that process closes it.
    fn finish(self, values: &[&[u8]]) -> Stderr {
        let end = stderr_end(self.done.recv_timeout(STDERR_GRACE));
        let mut tail = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        let total = tail.total;
        let kept: Vec<u8> = tail.bytes.make_contiguous().to_vec();
        drop(tail);
        let cut = total > kept.len() as u64;
        Stderr {
            tail: redact(&kept, cut, values),
            total_bytes: total,
            cut,
            end,
        }
    }
}

/// Reads `source` to its end into `tail`.
fn drain(mut source: impl Read, tail: &Mutex<Tail>) -> io::Result<()> {
    let mut chunk = [0u8; 8192];
    loop {
        let read = retry(|| source.read(&mut chunk))?;
        if read == 0 {
            return Ok(());
        }
        tail.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(&chunk[..read]);
    }
}

/// How reading ended, from the reader's answer within the grace period.
fn stderr_end(answer: Result<io::Result<()>, RecvTimeoutError>) -> StderrEnd {
    match answer {
        Ok(Ok(())) => StderrEnd::Complete,
        Ok(Err(error)) => StderrEnd::ReadFailed(error.to_string()),
        Err(RecvTimeoutError::Timeout) => StderrEnd::HeldOpen,
        Err(RecvTimeoutError::Disconnected) => {
            StderrEnd::ReadFailed("the error output reader stopped unexpectedly".to_string())
        }
    }
}

impl Tail {
    fn push(&mut self, chunk: &[u8]) {
        self.total = self.total.saturating_add(chunk.len() as u64);
        self.bytes.extend(chunk);
        let excess = self.bytes.len().saturating_sub(MAX_STDERR_TAIL_BYTES);
        self.bytes.drain(..excess);
    }
}

/// Removes every occurrence of every value from `tail`.
///
/// Every byte inside any occurrence is removed, and each run of removed bytes becomes
/// one [`REDACTED`] marker, so overlapping values cannot leave part of one behind. When
/// `cut` says the tail starts partway through the output, an occurrence may also start
/// before the tail, leaving only its end, at most one byte shorter than the longest
/// value, inside it. So occurrences are found in the whole tail first, and then that
/// many bytes are dropped from its start.
pub(crate) fn redact(tail: &[u8], cut: bool, values: &[&[u8]]) -> Vec<u8> {
    let mut hidden = vec![false; tail.len()];
    let mut longest = 0;
    for value in values.iter().filter(|value| !value.is_empty()) {
        longest = longest.max(value.len());
        if value.len() > tail.len() {
            continue;
        }
        for start in 0..=tail.len() - value.len() {
            if tail[start..].starts_with(value) {
                hidden[start..start + value.len()].fill(true);
            }
        }
    }
    let skip = if cut {
        longest.saturating_sub(1).min(tail.len())
    } else {
        0
    };
    let mut out = Vec::with_capacity(tail.len() - skip);
    let mut index = skip;
    while index < tail.len() {
        if hidden[index] {
            out.extend_from_slice(REDACTED);
            while index < tail.len() && hidden[index] {
                index += 1;
            }
        } else {
            out.push(tail[index]);
            index += 1;
        }
    }
    out
}

#[cfg(test)]
#[path = "gate_runner_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "gate_runner_prop_tests.rs"]
mod prop_tests;
