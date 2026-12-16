//! Tests for the gate queue, with real files and locks.

use std::sync::{Arc, Barrier, Mutex};
use std::thread;

use tempfile::TempDir;

use super::*;

fn worktree() -> (TempDir, RepositoryFs) {
    let dir = TempDir::new().unwrap();
    let fs = RepositoryFs::open(dir.path()).unwrap();
    (dir, fs)
}

fn tickets(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join(QUEUE_DIR))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(TICKET_SUFFIX))
        .collect();
    names.sort();
    names
}

#[test]
fn an_empty_queue_gives_the_turn_at_once() {
    let (dir, fs) = worktree();
    let turn = wait_turn(
        &fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    assert!(turn.waited_ms() < 1000);
    assert_eq!(tickets(dir.path()), ["00000000000000000000.ticket"]);
}

#[test]
fn a_second_run_waits_until_the_first_ends_and_records_the_wait() {
    let (dir, fs) = worktree();
    let first = wait_turn(
        &fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    let root = dir.path().to_path_buf();
    let second = thread::spawn(move || {
        let fs = RepositoryFs::open(&root).unwrap();
        wait_turn(
            &fs,
            Duration::from_secs(10),
            &crate::cancel::Cancel::new(),
            &crate::progress::Progress::none(),
        )
        .map(|turn| turn.waited_ms())
    });
    thread::sleep(Duration::from_millis(300));
    drop(first);
    let waited = second.join().unwrap().unwrap();
    assert!(waited >= 250, "waited {waited} ms");
}

/// A progress that keeps every stage it is given, as text.
fn recording() -> (crate::progress::Progress, Arc<Mutex<Vec<String>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let progress =
        crate::progress::Progress::new(move |stage| sink.lock().unwrap().push(stage.to_string()));
    (progress, seen)
}

#[test]
fn a_waiting_run_reports_how_many_runs_are_ahead_and_a_free_turn_reports_nothing() {
    let (dir, fs) = worktree();
    let (progress, seen) = recording();
    let first = wait_turn(
        &fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &progress,
    )
    .unwrap();
    assert!(seen.lock().unwrap().is_empty());
    let root = dir.path().to_path_buf();
    let waiter_progress = progress.clone();
    let second = thread::spawn(move || {
        let fs = RepositoryFs::open(&root).unwrap();
        wait_turn(
            &fs,
            Duration::from_secs(10),
            &crate::cancel::Cancel::new(),
            &waiter_progress,
        )
        .map(|turn| turn.waited_ms())
    });
    thread::sleep(Duration::from_millis(300));
    drop(first);
    second.join().unwrap().unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        ["waiting for 1 other run in this worktree to finish"]
    );
}

#[test]
fn a_run_that_waits_too_long_gives_up_and_leaves_no_ticket() {
    let (dir, fs) = worktree();
    let _first = wait_turn(
        &fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    let error = wait_turn(
        &fs,
        Duration::from_millis(150),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap_err();
    let QueueError::Busy { waited, ahead } = &error else {
        panic!("expected busy, got {error:?}");
    };
    assert!(*waited >= Duration::from_millis(150));
    assert_eq!(*ahead, 1);
    assert!(error.to_string().contains("`queue.max_wait`"), "{error}");
    assert!(
        error.to_string().ends_with("then run this one again"),
        "{error}"
    );
    assert_eq!(tickets(dir.path()), ["00000000000000000000.ticket"]);
}

#[test]
fn runs_take_their_turns_in_arrival_order() {
    let (dir, fs) = worktree();
    let first = wait_turn(
        &fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut waiters = Vec::new();
    for index in 0..5 {
        let root = dir.path().to_path_buf();
        let order = Arc::clone(&order);
        let arrived = Arc::new(Barrier::new(2));
        let signal = Arc::clone(&arrived);
        waiters.push(thread::spawn(move || {
            let fs = RepositoryFs::open(&root).unwrap();
            // Take a ticket, then tell the test this run has arrived, once the queue
            // holds its ticket: the first run's, the earlier waiters', and this one.
            let waiting = thread::spawn(move || {
                wait_turn(
                    &fs,
                    Duration::from_secs(30),
                    &crate::cancel::Cancel::new(),
                    &crate::progress::Progress::none(),
                )
            });
            while tickets(&root).len() < index + 2 {
                thread::sleep(Duration::from_millis(5));
            }
            signal.wait();
            let turn = waiting.join().unwrap().unwrap();
            order.lock().unwrap().push(index);
            thread::sleep(Duration::from_millis(30));
            drop(turn);
        }));
        arrived.wait();
    }
    drop(first);
    for waiter in waiters {
        waiter.join().unwrap();
    }
    assert_eq!(*order.lock().unwrap(), [0, 1, 2, 3, 4]);
}

#[test]
fn at_most_one_run_holds_a_turn_at_a_time() {
    let (dir, _fs) = worktree();
    let running = Arc::new(Mutex::new(0usize));
    let most = Arc::new(Mutex::new(0usize));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let root = dir.path().to_path_buf();
            let running = Arc::clone(&running);
            let most = Arc::clone(&most);
            thread::spawn(move || {
                let fs = RepositoryFs::open(&root).unwrap();
                for _ in 0..3 {
                    let turn = wait_turn(
                        &fs,
                        Duration::from_secs(30),
                        &crate::cancel::Cancel::new(),
                        &crate::progress::Progress::none(),
                    )
                    .unwrap();
                    let now = {
                        let mut running = running.lock().unwrap();
                        *running += 1;
                        *running
                    };
                    let mut most = most.lock().unwrap();
                    *most = (*most).max(now);
                    drop(most);
                    thread::sleep(Duration::from_millis(5));
                    *running.lock().unwrap() -= 1;
                    drop(turn);
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(*most.lock().unwrap(), 1);
}

#[test]
fn an_abandoned_ticket_does_not_block_and_is_removed() {
    let (dir, fs) = worktree();
    fs.create_dir_all(Path::new(QUEUE_DIR)).unwrap();
    // A run that died left its ticket behind, unlocked.
    std::fs::write(dir.path().join(ticket_path(7)), b"").unwrap();
    let turn = wait_turn(
        &fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    assert!(turn.waited_ms() < 1000);
    assert_eq!(tickets(dir.path()), ["00000000000000000000.ticket"]);
}

#[test]
fn numbers_follow_the_highest_ticket_still_held() {
    let (dir, fs) = worktree();
    fs.create_dir_all(Path::new(QUEUE_DIR)).unwrap();
    let held = fs.lock(&ticket_path(41), Duration::ZERO).unwrap();
    let root = dir.path().to_path_buf();
    let waiter = thread::spawn(move || {
        let fs = RepositoryFs::open(&root).unwrap();
        wait_turn(
            &fs,
            Duration::from_secs(10),
            &crate::cancel::Cancel::new(),
            &crate::progress::Progress::none(),
        )
        .map(|turn| turn.waited_ms())
    });
    thread::sleep(Duration::from_millis(200));
    assert_eq!(
        tickets(dir.path()),
        ["00000000000000000041.ticket", "00000000000000000042.ticket"]
    );
    drop(held);
    waiter.join().unwrap().unwrap();
}

#[test]
fn held_counts_only_tickets_a_run_still_holds_and_changes_nothing() {
    let (dir, fs) = worktree();
    assert_eq!(held(&fs).unwrap(), 0);
    fs.create_dir_all(Path::new(QUEUE_DIR)).unwrap();
    let _first = fs.lock(&ticket_path(3), Duration::ZERO).unwrap();
    let _second = fs.lock(&ticket_path(5), Duration::ZERO).unwrap();
    std::fs::write(dir.path().join(ticket_path(4)), b"").unwrap();
    std::fs::write(dir.path().join(QUEUE_DIR).join("notes.txt"), b"").unwrap();
    assert_eq!(held(&fs).unwrap(), 2);
    assert_eq!(
        tickets(dir.path()),
        [
            "00000000000000000003.ticket",
            "00000000000000000004.ticket",
            "00000000000000000005.ticket"
        ]
    );
}

#[test]
fn held_refuses_a_ticket_that_is_a_link() {
    let (dir, fs) = worktree();
    fs.create_dir_all(Path::new(QUEUE_DIR)).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", dir.path().join(ticket_path(3))).unwrap();
    let error = held(&fs).unwrap_err();
    assert!(matches!(error, QueueError::Fs(_)), "{error:?}");
}

#[test]
fn other_files_in_the_queue_are_left_alone() {
    let (dir, fs) = worktree();
    fs.create_dir_all(Path::new(QUEUE_DIR)).unwrap();
    for name in ["notes.txt", "1.ticket", "0000000000000000000x.ticket"] {
        std::fs::write(dir.path().join(QUEUE_DIR).join(name), b"").unwrap();
    }
    wait_turn(
        &fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    assert!(dir.path().join(QUEUE_DIR).join("notes.txt").exists());
    assert!(dir.path().join(QUEUE_DIR).join("1.ticket").exists());
}

#[test]
fn the_largest_ticket_number_cannot_be_followed() {
    let (_dir, fs) = worktree();
    fs.create_dir_all(Path::new(QUEUE_DIR)).unwrap();
    let _held = fs.lock(&ticket_path(u64::MAX), Duration::ZERO).unwrap();
    let error = wait_turn(
        &fs,
        Duration::from_secs(1),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap_err();
    assert!(
        matches!(error, QueueError::Exhausted { number: u64::MAX }),
        "{error:?}"
    );
    assert!(
        error.to_string().contains("18446744073709551615.ticket"),
        "{error}"
    );
}

#[test]
fn a_ticket_that_is_a_link_is_refused() {
    let (dir, fs) = worktree();
    fs.create_dir_all(Path::new(QUEUE_DIR)).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", dir.path().join(ticket_path(3))).unwrap();
    let error = wait_turn(
        &fs,
        Duration::from_secs(1),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap_err();
    assert!(matches!(error, QueueError::Fs(_)), "{error:?}");
}

#[test]
fn a_busy_lock_on_the_number_lock_is_reported_as_busy() {
    let error = QueueError::from(LockError::Busy {
        path: PathBuf::from(NEXT_LOCK),
        waited: Duration::from_secs(2),
    });
    assert!(
        matches!(error, QueueError::Busy { ahead: 0, .. }),
        "{error:?}"
    );
}

#[test]
fn ticket_names_hold_exactly_twenty_digits() {
    assert_eq!(
        ticket_number(&OsString::from("00000000000000000042.ticket")),
        Some(42)
    );
    for name in [
        "42.ticket",
        "000000000000000000042.ticket",
        "0000000000000000004x.ticket",
        "00000000000000000042.tick",
        "99999999999999999999.ticket",
    ] {
        assert_eq!(ticket_number(&OsString::from(name)), None, "{name}");
    }
}

#[test]
fn a_run_cancelled_while_it_waits_gives_up_its_ticket() {
    let (dir, fs) = worktree();
    let _first = wait_turn(
        &fs,
        Duration::from_secs(5),
        &crate::cancel::Cancel::new(),
        &crate::progress::Progress::none(),
    )
    .unwrap();
    let cancel = crate::cancel::Cancel::new();
    let signal = cancel.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        signal.cancel();
    });
    let error = wait_turn(
        &fs,
        Duration::from_secs(30),
        &cancel,
        &crate::progress::Progress::none(),
    )
    .unwrap_err();
    canceller.join().unwrap();
    assert!(matches!(error, QueueError::Cancelled), "{error:?}");
    assert!(error.to_string().contains("nothing ran"), "{error}");
    assert_eq!(tickets(dir.path()), ["00000000000000000000.ticket"]);
}
