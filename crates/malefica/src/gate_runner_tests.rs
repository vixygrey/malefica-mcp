//! Tests for the gate runner, against real processes.

use std::fs;
use std::time::Instant;

use tempfile::TempDir;

use super::*;

fn path_only() -> Vec<(String, OsString)> {
    vec![("PATH".to_string(), OsString::from("/usr/bin:/bin"))]
}

fn run_in(dir: &Path, command: &str, timeout: Duration) -> Observation {
    run(&GateCommand {
        command,
        working_dir: dir,
        timeout,
        environment: &path_only(),
        cancel: &crate::cancel::Cancel::new(),
    })
    .unwrap()
}

fn quick(command: &str) -> Observation {
    let dir = TempDir::new().unwrap();
    run_in(dir.path(), command, Duration::from_secs(30))
}

fn stderr_text(observation: &Observation) -> String {
    String::from_utf8(observation.stderr.tail.clone()).unwrap()
}

/// Whether a process is still alive, waiting up to a second for it to be gone.
fn alive_after_a_moment(pid: &str) -> bool {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let alive = Command::new("/bin/kill")
            .args(["-0", pid])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        if !alive || Instant::now() > deadline {
            return alive;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn exit_codes_are_observed() {
    assert_eq!(quick("exit 0").exit, Exit::Code(0));
    assert_eq!(quick("exit 3").exit, Exit::Code(3));
    assert_eq!(quick("malefica-no-such-command").exit, Exit::Code(127));
}

#[test]
fn a_signal_is_observed_as_a_signal() {
    assert_eq!(quick("kill -TERM $$").exit, Exit::Signal(15));
}

#[test]
fn standard_output_is_discarded_and_standard_error_kept() {
    let observation = quick("echo out; echo err >&2");
    assert_eq!(stderr_text(&observation), "err\n");
    assert_eq!(observation.stderr.total_bytes, 4);
    assert_eq!(observation.stderr.end, StderrEnd::Complete);
    assert!(!observation.stderr.truncated());
}

#[test]
fn standard_input_is_closed() {
    let observation = quick("read line; echo \"read=$?\" >&2");
    assert_eq!(stderr_text(&observation), "read=1\n");
}

#[test]
fn the_command_runs_in_the_working_directory() {
    let dir = TempDir::new().unwrap();
    let observation = run_in(dir.path(), "pwd -P >&2", Duration::from_secs(30));
    let expected = fs::canonicalize(dir.path()).unwrap();
    assert_eq!(
        stderr_text(&observation).trim_end(),
        expected.to_str().unwrap()
    );
}

#[test]
fn the_environment_holds_only_what_was_selected_with_values_redacted() {
    let dir = TempDir::new().unwrap();
    let environment = vec![
        ("PATH".to_string(), OsString::from("/usr/bin:/bin")),
        ("BUILD_PROFILE".to_string(), OsString::from("sekrit-value")),
    ];
    let observation = run(&GateCommand {
        command: "env >&2",
        working_dir: dir.path(),
        timeout: Duration::from_secs(30),
        environment: &environment,
        cancel: &crate::cancel::Cancel::new(),
    })
    .unwrap();
    let text = stderr_text(&observation);
    assert!(text.contains("BUILD_PROFILE=[REDACTED_ENV]\n"), "{text}");
    assert!(!text.contains("sekrit-value"), "{text}");
    // The shell adds only its own bookkeeping variables.
    for line in text.lines() {
        let name = line.split('=').next().unwrap();
        assert!(
            ["PATH", "BUILD_PROFILE", "PWD", "SHLVL", "_", "OLDPWD"].contains(&name),
            "unexpected variable {line}"
        );
    }
}

#[test]
fn a_command_that_outlives_its_timeout_is_killed() {
    let dir = TempDir::new().unwrap();
    let started = Instant::now();
    let observation = run_in(dir.path(), "sleep 30", Duration::from_millis(200));
    assert_eq!(observation.exit, Exit::TimedOut);
    assert!(
        observation.duration_ms >= 200,
        "{}",
        observation.duration_ms
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_timeout_kills_the_whole_process_group() {
    let dir = TempDir::new().unwrap();
    let observation = run_in(
        dir.path(),
        "sleep 30 & echo $! > child.pid; wait",
        Duration::from_millis(300),
    );
    assert_eq!(observation.exit, Exit::TimedOut);
    let pid = fs::read_to_string(dir.path().join("child.pid")).unwrap();
    assert!(
        !alive_after_a_moment(pid.trim()),
        "background process {pid} survived"
    );
}

#[test]
fn a_process_left_in_the_group_after_exit_is_killed_and_does_not_hold_the_run() {
    let dir = TempDir::new().unwrap();
    let started = Instant::now();
    let observation = run_in(
        dir.path(),
        "sleep 30 & echo $! > child.pid; echo done >&2; exit 0",
        Duration::from_secs(30),
    );
    assert_eq!(observation.exit, Exit::Code(0));
    assert_eq!(stderr_text(&observation), "done\n");
    assert_eq!(observation.stderr.end, StderrEnd::Complete);
    assert!(started.elapsed() < STDERR_GRACE);
    let pid = fs::read_to_string(dir.path().join("child.pid")).unwrap();
    assert!(
        !alive_after_a_moment(pid.trim()),
        "left-behind process {pid} survived"
    );
}

/// Set for the helper below, when the test binary runs as a gate command.
const DETACH_HELPER: &str = "MALEFICA_TEST_DETACH_HELPER";

/// Not a test of its own: when the test binary runs as a gate command with
/// [`DETACH_HELPER`] set, this starts a process in a new process group, outside the
/// gate's, that keeps the error pipe open, then returns. Run normally, it does nothing.
// The lint is wrong here: the helper exists to leave a process behind that outlives
// it, and the helper exits right away, so init adopts and reaps that process.
#[allow(clippy::zombie_processes)]
#[test]
fn helper_detaches_a_process_holding_the_error_pipe() {
    if std::env::var_os(DETACH_HELPER).is_some() {
        Command::new("/bin/sleep")
            .arg("6")
            .process_group(0)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
    }
}

#[test]
fn a_process_outside_the_group_holding_the_pipe_is_reported_not_waited_for() {
    let dir = TempDir::new().unwrap();
    let exe = std::env::current_exe().unwrap();
    let command = format!(
        "{} --exact gate_runner::tests::helper_detaches_a_process_holding_the_error_pipe --quiet; echo done >&2",
        crate::test_selector::shell_quote(exe.to_str().unwrap())
    );
    let environment = vec![
        ("PATH".to_string(), OsString::from("/usr/bin:/bin")),
        (DETACH_HELPER.to_string(), OsString::from("1")),
    ];
    let started = Instant::now();
    let observation = run(&GateCommand {
        command: &command,
        working_dir: dir.path(),
        timeout: Duration::from_secs(30),
        environment: &environment,
        cancel: &crate::cancel::Cancel::new(),
    })
    .unwrap();
    assert_eq!(observation.exit, Exit::Code(0));
    assert_eq!(observation.stderr.end, StderrEnd::HeldOpen);
    assert!(observation.stderr.truncated());
    assert!(
        stderr_text(&observation).ends_with("done\n"),
        "{}",
        stderr_text(&observation)
    );
    assert!(started.elapsed() < STDERR_GRACE + Duration::from_secs(4));
}

#[test]
fn large_error_output_is_drained_and_only_its_tail_kept() {
    let observation = quick("head -c 200000 /dev/zero | tr '\\0' a >&2; echo END >&2");
    assert_eq!(observation.exit, Exit::Code(0));
    assert_eq!(observation.stderr.total_bytes, 200_004);
    assert!(observation.stderr.cut);
    assert!(observation.stderr.truncated());
    assert_eq!(observation.stderr.end, StderrEnd::Complete);
    // The tail drops one byte less than the longest value, `/usr/bin:/bin`, from its
    // start, in case a value began before it.
    assert_eq!(
        observation.stderr.tail.len(),
        MAX_STDERR_TAIL_BYTES - ("/usr/bin:/bin".len() - 1)
    );
    assert!(stderr_text(&observation).ends_with("aaaEND\n"));
}

#[test]
fn a_missing_working_directory_is_an_error_naming_it() {
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("gone");
    let error = run(&GateCommand {
        command: "exit 0",
        working_dir: &missing,
        timeout: Duration::from_secs(30),
        environment: &path_only(),
        cancel: &crate::cancel::Cancel::new(),
    })
    .unwrap_err();
    assert!(matches!(error, RunError::Spawn { .. }), "{error:?}");
    let message = error.to_string();
    assert!(message.contains(missing.to_str().unwrap()), "{message}");
    assert!(message.contains("; check that"), "{message}");
}

#[test]
fn observe_errors_say_whether_the_command_was_stopped() {
    let stopped = RunError::Observe {
        step: "wait for the command",
        pid: 4242,
        source: io::Error::other("boom"),
        cleanup: None,
    };
    assert_eq!(
        stopped.to_string(),
        "cannot wait for the command while gate process 4242 runs: boom; the command was stopped; run the gate again"
    );
    let running = RunError::Observe {
        step: "wait for the command",
        pid: 4242,
        source: io::Error::other("boom"),
        cleanup: Some(io::Error::other("denied")),
    };
    assert!(
        running.to_string().ends_with(
            "stopping it also failed (denied), so process group 4242 may still be running; stop it with `kill -KILL -4242`, then run the gate again"
        ),
        "{running}"
    );
    let unknown = RunError::UnknownStatus { raw: 0x137f };
    assert!(unknown.to_string().contains("0x137f"), "{unknown}");
}

#[test]
fn redaction_replaces_each_run_of_hidden_bytes_with_one_marker() {
    assert_eq!(
        redact(b"a-secret-b", false, &[b"secret"]),
        b"a-[REDACTED_ENV]-b"
    );
    // Overlapping values leave nothing of either behind.
    assert_eq!(
        redact(b"xabcdy", false, &[b"abc", b"cd"]),
        b"x[REDACTED_ENV]y"
    );
    // Empty values are ignored rather than matching everywhere.
    assert_eq!(redact(b"plain", false, &[b""]), b"plain");
}

#[test]
fn a_cut_tail_drops_as_many_leading_bytes_as_the_longest_value() {
    // The tail starts inside "secret", so its visible end must not survive.
    assert_eq!(redact(b"cret tail", true, &[b"secret"]), b"tail");
    assert_eq!(redact(b"abc", true, &[b"longer-than-tail"]), b"");
    // A value that starts inside the dropped bytes is still found whole.
    assert_eq!(redact(b"xsecret!", true, &[b"secret"]), b"[REDACTED_ENV]!");
    assert_eq!(redact(b"cret tail", true, &[]), b"cret tail");
}

#[test]
fn the_waiter_answer_tells_an_exit_from_a_timeout_and_a_failure() {
    assert!(!waiter_answer(Ok(Ok(()))).unwrap());
    assert!(waiter_answer(Err(RecvTimeoutError::Timeout)).unwrap());
    let error = waiter_answer(Ok(Err(io::Error::other("waitid failed")))).unwrap_err();
    assert_eq!(error.to_string(), "waitid failed");
    let error = waiter_answer(Err(RecvTimeoutError::Disconnected)).unwrap_err();
    assert!(error.to_string().contains("without an answer"), "{error}");
}

#[test]
fn a_group_kill_answer_says_whether_the_leader_needs_killing_directly() {
    assert_eq!(group_kill(Ok(())).unwrap(), GroupKill::Done);
    assert_eq!(group_kill(Err(Errno::SRCH)).unwrap(), GroupKill::Done);
    assert_eq!(group_kill(Err(Errno::PERM)).unwrap(), GroupKill::KillLeader);
    let error = group_kill(Err(Errno::INVAL)).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(Errno::INVAL.raw_os_error()));
}

#[test]
fn the_reader_answer_says_how_reading_ended() {
    assert_eq!(stderr_end(Ok(Ok(()))), StderrEnd::Complete);
    assert_eq!(
        stderr_end(Err(RecvTimeoutError::Timeout)),
        StderrEnd::HeldOpen
    );
    assert_eq!(
        stderr_end(Ok(Err(io::Error::other("bad pipe")))),
        StderrEnd::ReadFailed("bad pipe".to_string())
    );
    assert!(matches!(
        stderr_end(Err(RecvTimeoutError::Disconnected)),
        StderrEnd::ReadFailed(_)
    ));
}

/// A reader that is interrupted once, returns `data`, then fails.
struct Flaky {
    calls: usize,
    data: &'static [u8],
}

impl Read for Flaky {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.calls += 1;
        match self.calls {
            1 => Err(io::Error::from(io::ErrorKind::Interrupted)),
            2 => {
                buf[..self.data.len()].copy_from_slice(self.data);
                Ok(self.data.len())
            }
            _ => Err(io::Error::other("read failed")),
        }
    }
}

#[test]
fn draining_retries_interruptions_and_reports_read_failures() {
    let tail = Mutex::new(Tail::default());
    let error = drain(
        Flaky {
            calls: 0,
            data: b"kept",
        },
        &tail,
    )
    .unwrap_err();
    assert_eq!(error.to_string(), "read failed");
    let tail = tail.into_inner().unwrap();
    assert_eq!(tail.total, 4);
    assert_eq!(Vec::from(tail.bytes), b"kept");
}

#[test]
fn wait_statuses_map_to_exits_and_a_stopped_status_is_an_error() {
    assert_eq!(
        exit_of(ExitStatus::from_raw(3 << 8)).unwrap(),
        Exit::Code(3)
    );
    assert_eq!(exit_of(ExitStatus::from_raw(9)).unwrap(), Exit::Signal(9));
    // 0x137f is "stopped by SIGSTOP", which has neither an exit code nor a signal.
    let error = exit_of(ExitStatus::from_raw(0x137f)).unwrap_err();
    assert!(
        matches!(error, RunError::UnknownStatus { raw: 0x137f }),
        "{error:?}"
    );
}

#[test]
fn a_failed_step_stops_and_reaps_the_command() {
    let mut child = Command::new("/bin/sh")
        .args(["-c", "sleep 30"])
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = child.id();
    let error = failed(&mut child, "wait for the command", io::Error::other("boom"));
    let RunError::Observe {
        pid: reported,
        cleanup,
        ..
    } = &error
    else {
        panic!("expected an observe error, got {error:?}");
    };
    assert_eq!(*reported, i32::try_from(pid).unwrap());
    assert!(cleanup.is_none(), "{cleanup:?}");
    // Reaped: the standard library already holds its status.
    assert!(child.try_wait().unwrap().is_some());
}

#[test]
fn a_cancelled_run_kills_its_group_and_is_an_error() {
    let dir = TempDir::new().unwrap();
    let cancel = crate::cancel::Cancel::new();
    let signal = cancel.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        signal.cancel();
    });
    let started = Instant::now();
    let error = run(&GateCommand {
        command: "sleep 30 & echo $! > child.pid; wait",
        working_dir: dir.path(),
        timeout: Duration::from_secs(30),
        environment: &path_only(),
        cancel: &cancel,
    })
    .unwrap_err();
    canceller.join().unwrap();
    assert!(matches!(error, RunError::Cancelled), "{error:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    let pid = fs::read_to_string(dir.path().join("child.pid")).unwrap();
    assert!(
        !alive_after_a_moment(pid.trim()),
        "background process {pid} survived"
    );
    assert!(
        error.to_string().contains("nothing was recorded"),
        "{error}"
    );
}

#[test]
fn a_run_cancelled_before_it_starts_runs_nothing() {
    let dir = TempDir::new().unwrap();
    let cancel = crate::cancel::Cancel::new();
    cancel.cancel();
    let error = run(&GateCommand {
        command: "touch ran",
        working_dir: dir.path(),
        timeout: Duration::from_secs(30),
        environment: &path_only(),
        cancel: &cancel,
    })
    .unwrap_err();
    assert!(matches!(error, RunError::Cancelled), "{error:?}");
    assert!(!dir.path().join("ran").exists());
}
