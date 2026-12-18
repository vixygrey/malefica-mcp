//! Tests for the file boundary: link refusal, the write scope, atomic writes, and locks.
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::symlink;
use std::process::Command;
use std::sync::mpsc;
use std::thread;

use tempfile::{TempDir, tempdir};

use super::*;

fn repository() -> (TempDir, RepositoryFs) {
    let root = tempdir().unwrap();
    let filesystem = RepositoryFs::open(root.path()).unwrap();
    (root, filesystem)
}

fn names(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[test]
fn regular_reads_and_directory_names_survive_a_symlinked_repository_root() {
    let root = tempdir().unwrap();
    let repo = root.path().join("repo");
    fs::create_dir_all(repo.join("docs/decisions")).unwrap();
    fs::write(repo.join("docs/decisions/0001.md"), "decision").unwrap();
    fs::write(repo.join("docs/decisions/0002.md"), "another").unwrap();
    let alias = root.path().join("alias");
    symlink(&repo, &alias).unwrap();
    let filesystem = RepositoryFs::open(&alias).unwrap();
    assert_eq!(
        filesystem
            .read(Path::new("docs/decisions/0001.md"))
            .unwrap(),
        b"decision"
    );
    assert_eq!(
        filesystem
            .read_dir_names(Path::new("docs/decisions"))
            .unwrap(),
        names(&["0001.md", "0002.md"])
    );
}

#[test]
fn a_root_that_cannot_be_opened_is_an_io_error() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("file"), "x").unwrap();
    for target in [root.path().join("missing"), root.path().join("file")] {
        assert!(matches!(
            RepositoryFs::open(&target),
            Err(FsError::Io { .. })
        ));
    }
}

#[test]
fn malformed_paths_are_rejected_before_opening() {
    let nul = PathBuf::from(OsStr::from_bytes(b"a\0b"));
    for path in [
        Path::new(""),
        Path::new("."),
        Path::new("../outside"),
        Path::new("/outside"),
        Path::new("a/../outside"),
        Path::new("a/./b"),
        Path::new("a//b"),
        Path::new("a/"),
        Path::new("a\\outside"),
        &nul,
    ] {
        assert!(
            matches!(
                RepositoryFs::validate_path(path),
                Err(FsError::InvalidPath { .. })
            ),
            "{}",
            path.display()
        );
    }
}

#[test]
fn secret_paths_are_rejected_before_opening() {
    for path in [".env", ".env/data", "key.pem", "credentials/data"] {
        assert!(
            matches!(
                RepositoryFs::validate_path(Path::new(path)),
                Err(FsError::Secret { .. })
            ),
            "{path}"
        );
    }
}

#[test]
fn the_settings_directory_is_rejected_in_any_ascii_case() {
    for path in [
        ".malefica/config",
        ".malefica/config/gates.toml",
        ".malefica/Config/gates.toml",
        ".MALEFICA/CONFIG/rules.toml",
    ] {
        assert!(
            matches!(
                RepositoryFs::validate_path(Path::new(path)),
                Err(FsError::Settings { .. })
            ),
            "{path}"
        );
    }
}

#[test]
fn plain_paths_near_the_settings_directory_are_accepted() {
    assert_eq!(format!("{WORKSPACE_DIR}/{SETTINGS_NAME}"), CONFIG_DIR);
    for path in [
        "src/lib.rs",
        ".malefica",
        ".malefica/runtime/record",
        ".malefica/configuration/notes",
        "config/gates.toml",
    ] {
        assert!(
            RepositoryFs::validate_path(Path::new(path)).is_ok(),
            "{path}"
        );
    }
}

#[test]
fn settings_cannot_be_read_from_the_working_tree() {
    let (root, filesystem) = repository();
    fs::create_dir_all(root.path().join(".malefica/config")).unwrap();
    fs::write(
        root.path().join(".malefica/config/gates.toml"),
        "version = 1\n",
    )
    .unwrap();
    assert!(matches!(
        filesystem.read(Path::new(".malefica/config/gates.toml")),
        Err(FsError::Settings { .. })
    ));
    assert!(matches!(
        filesystem.read_dir_names(Path::new(".malefica/config")),
        Err(FsError::Settings { .. })
    ));
    assert_eq!(
        filesystem.read_dir_names(Path::new(".malefica")).unwrap(),
        names(&["config"])
    );
}

#[test]
fn symlink_files_and_parents_cannot_be_read_or_enumerated() {
    let (root, filesystem) = repository();
    let outside = tempdir().unwrap();
    fs::write(outside.path().join("canary"), "private canary").unwrap();
    symlink(outside.path(), root.path().join("alias")).unwrap();
    symlink(outside.path().join("canary"), root.path().join("note.md")).unwrap();
    assert!(matches!(
        filesystem.open_read(Path::new("note.md")),
        Err(FsError::Link { .. })
    ));
    assert!(matches!(
        filesystem.open_read(Path::new("alias/canary")),
        Err(FsError::Link { .. })
    ));
    assert!(matches!(
        filesystem.read_dir_names(Path::new("alias")),
        Err(FsError::Link { .. })
    ));
}

#[test]
fn a_file_in_the_middle_of_a_path_is_refused() {
    let (root, filesystem) = repository();
    fs::write(root.path().join("file"), "x").unwrap();
    assert!(matches!(
        filesystem.read(Path::new("file/inner")),
        Err(FsError::Link { .. })
    ));
    assert!(matches!(
        filesystem.read_dir_names(Path::new("file")),
        Err(FsError::Link { .. })
    ));
}

#[test]
fn opened_handle_does_not_follow_a_later_symlink_substitution() {
    let (root, filesystem) = repository();
    let outside = tempdir().unwrap();
    fs::write(root.path().join("note.md"), "original").unwrap();
    fs::write(outside.path().join("canary"), "private").unwrap();
    let mut file = filesystem.open_read(Path::new("note.md")).unwrap();
    fs::remove_file(root.path().join("note.md")).unwrap();
    symlink(outside.path().join("canary"), root.path().join("note.md")).unwrap();
    let mut content = String::new();
    file.read_to_string(&mut content).unwrap();
    assert_eq!(content, "original");
    assert!(matches!(
        filesystem.read(Path::new("note.md")),
        Err(FsError::Link { .. })
    ));
}

#[test]
fn nonregular_files_are_rejected_without_opening_a_blocking_reader() {
    let (root, filesystem) = repository();
    fs::create_dir(root.path().join("directory")).unwrap();
    assert!(matches!(
        filesystem.open_read(Path::new("directory")),
        Err(FsError::NotRegular { .. })
    ));
    let status = Command::new("mkfifo")
        .arg(root.path().join("pipe"))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(matches!(
        filesystem.open_read(Path::new("pipe")),
        Err(FsError::NotRegular { .. })
    ));
}

#[test]
fn missing_files_are_not_found() {
    let (_root, filesystem) = repository();
    assert!(matches!(
        filesystem.read(Path::new("missing")),
        Err(FsError::NotFound { .. })
    ));
    assert!(matches!(
        filesystem.read_dir_names(Path::new("missing")),
        Err(FsError::NotFound { .. })
    ));
    assert!(matches!(
        filesystem.remove_file(Path::new(".malefica/missing")),
        Err(FsError::NotFound { .. })
    ));
}

#[test]
fn atomic_replacement_and_no_clobber_creation_preserve_existing_bytes() {
    let (_root, filesystem) = repository();
    filesystem
        .create_dir_all(Path::new(".malefica/runtime"))
        .unwrap();
    let path = Path::new(".malefica/runtime/state.json");
    filesystem.write_new(path, b"before").unwrap();
    assert!(matches!(
        filesystem.write_new(path, b"clobber"),
        Err(FsError::AlreadyExists { .. })
    ));
    assert_eq!(filesystem.read(path).unwrap(), b"before");
    filesystem.write_atomic(path, b"after").unwrap();
    assert_eq!(filesystem.read(path).unwrap(), b"after");
    assert_eq!(
        filesystem
            .read_dir_names(Path::new(".malefica/runtime"))
            .unwrap(),
        names(&["state.json"])
    );
    filesystem.remove_file(path).unwrap();
    assert!(matches!(
        filesystem.read(path),
        Err(FsError::NotFound { .. })
    ));
}

#[test]
fn atomic_writes_create_missing_files_but_not_missing_directories() {
    let (_root, filesystem) = repository();
    let path = Path::new(".malefica/runtime/state.json");
    assert!(matches!(
        filesystem.write_atomic(path, b"x"),
        Err(FsError::NotFound { .. })
    ));
    filesystem
        .create_dir_all(Path::new(".malefica/runtime"))
        .unwrap();
    filesystem.write_atomic(path, b"x").unwrap();
    assert_eq!(filesystem.read(path).unwrap(), b"x");
}

#[test]
fn a_leftover_temporary_file_is_never_overwritten() {
    let (root, filesystem) = repository();
    let runtime = root.path().join(".malefica/runtime");
    fs::create_dir_all(&runtime).unwrap();
    // Leave files under the next temporary names, as a crashed earlier process with
    // the same process ID would. Other tests may take some of these numbers first.
    let next = TEMPORARY_SEQUENCE.load(Ordering::Relaxed);
    let leftovers: Vec<OsString> = (next..next + 64).map(temporary_name).collect();
    for name in &leftovers {
        fs::write(runtime.join(name), "leftover").unwrap();
    }
    let path = Path::new(".malefica/runtime/state.json");
    filesystem.write_new(path, b"new").unwrap();
    filesystem.write_atomic(path, b"newer").unwrap();
    assert_eq!(filesystem.read(path).unwrap(), b"newer");
    for name in &leftovers {
        assert_eq!(fs::read(runtime.join(name)).unwrap(), b"leftover");
    }
    assert_eq!(fs::read_dir(&runtime).unwrap().count(), leftovers.len() + 1);
}

#[test]
fn an_operating_system_refusal_is_an_io_error_naming_the_path() {
    let (root, filesystem) = repository();
    fs::create_dir(root.path().join(".malefica")).unwrap();
    // No file system used here accepts a 300-byte name.
    let long = format!(".malefica/{}", "a".repeat(300));
    let path = Path::new(&long);
    for result in [
        filesystem.write_atomic(path, b"x"),
        filesystem.remove_file(path),
        filesystem.read(path).map(drop),
    ] {
        match result {
            Err(error @ FsError::Io { .. }) => assert!(error.to_string().contains(&long)),
            other => panic!("expected an I/O error, got {other:?}"),
        }
    }
}

#[test]
fn creating_directories_twice_keeps_their_contents() {
    let (_root, filesystem) = repository();
    let directory = Path::new(".malefica/runtime/slices");
    filesystem.create_dir_all(directory).unwrap();
    filesystem
        .write_new(Path::new(".malefica/runtime/slices/a"), b"a")
        .unwrap();
    filesystem.create_dir_all(directory).unwrap();
    assert_eq!(filesystem.read_dir_names(directory).unwrap(), names(&["a"]));
}

#[test]
fn writes_and_removals_refuse_a_directory_target() {
    let (root, filesystem) = repository();
    fs::create_dir_all(root.path().join(".malefica/runtime/inner")).unwrap();
    let path = Path::new(".malefica/runtime/inner");
    assert!(matches!(
        filesystem.write_atomic(path, b"x"),
        Err(FsError::NotRegular { .. })
    ));
    assert!(matches!(
        filesystem.remove_file(path),
        Err(FsError::NotRegular { .. })
    ));
    assert!(matches!(
        filesystem.lock(path, Duration::ZERO),
        Err(LockError::Fs(FsError::NotRegular { .. }))
    ));
    assert!(root.path().join(".malefica/runtime/inner").is_dir());
}

#[test]
fn mutations_cannot_follow_symlinks_or_leave_the_workspace() {
    let (root, filesystem) = repository();
    let outside = tempdir().unwrap();
    fs::write(outside.path().join("canary"), "private").unwrap();
    fs::create_dir(root.path().join(".malefica")).unwrap();
    symlink(outside.path(), root.path().join(".malefica/runtime")).unwrap();
    symlink(
        outside.path().join("canary"),
        root.path().join(".malefica/note"),
    )
    .unwrap();
    for path in [
        ".malefica/runtime/canary",
        ".malefica/note",
        "docs/adr.md",
        "../canary",
    ] {
        let path = Path::new(path);
        assert!(filesystem.write_atomic(path, b"changed").is_err());
        assert!(filesystem.write_new(path, b"changed").is_err());
        assert!(filesystem.remove_file(path).is_err());
        assert!(filesystem.lock(path, Duration::ZERO).is_err());
    }
    assert!(matches!(
        filesystem.create_dir_all(Path::new(".malefica/runtime/new")),
        Err(FsError::Link { .. })
    ));
    assert!(!outside.path().join("new").exists());
    assert_eq!(fs::read(outside.path().join("canary")).unwrap(), b"private");
    assert!(
        fs::symlink_metadata(root.path().join(".malefica/note"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn a_symlinked_workspace_directory_is_never_written_through() {
    let (root, filesystem) = repository();
    let outside = tempdir().unwrap();
    symlink(outside.path(), root.path().join(".malefica")).unwrap();
    for path in [".malefica/state.json", ".malefica/runtime/state.json"] {
        assert!(matches!(
            filesystem.write_atomic(Path::new(path), b"x"),
            Err(FsError::Link { .. })
        ));
    }
    assert!(matches!(
        filesystem.create_dir_all(Path::new(".malefica/runtime")),
        Err(FsError::Link { .. })
    ));
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn writes_stay_inside_the_workspace() {
    let (root, filesystem) = repository();
    for path in [".malefica", "src/lib.rs", "notes", ".Malefica/state.json"] {
        let path = Path::new(path);
        assert!(
            matches!(
                filesystem.write_atomic(path, b"x"),
                Err(FsError::OutsideWorkspace { .. })
            ),
            "{}",
            path.display()
        );
        assert!(matches!(
            filesystem.create_dir_all(path),
            Err(FsError::OutsideWorkspace { .. })
        ));
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn writes_need_portable_names() {
    let (root, filesystem) = repository();
    fs::create_dir(root.path().join(".malefica")).unwrap();
    for path in [".malefica/caf\u{e9}", ".malefica/a b", ".malefica/a:b"] {
        assert!(
            matches!(
                filesystem.write_atomic(Path::new(path), b"x"),
                Err(FsError::InvalidPath { .. })
            ),
            "{path}"
        );
    }
    assert_eq!(
        fs::read_dir(root.path().join(".malefica")).unwrap().count(),
        0
    );
}

#[test]
fn writes_never_reach_the_settings_directory() {
    let (root, filesystem) = repository();
    fs::create_dir_all(root.path().join(".malefica/config")).unwrap();
    fs::write(
        root.path().join(".malefica/config/gates.toml"),
        "version = 1\n",
    )
    .unwrap();
    for path in [
        ".malefica/config",
        ".malefica/config/gates.toml",
        ".malefica/config/new.toml",
        ".malefica/Config/gates.toml",
        ".malefica/CONFIG/sub/new.toml",
    ] {
        let path = Path::new(path);
        let settings =
            |result: Result<(), FsError>| matches!(result, Err(FsError::Settings { .. }));
        assert!(
            settings(filesystem.write_atomic(path, b"x")),
            "{}",
            path.display()
        );
        assert!(settings(filesystem.write_new(path, b"x")));
        assert!(settings(filesystem.remove_file(path)));
        assert!(settings(filesystem.create_dir_all(path)));
        assert!(matches!(
            filesystem.lock(path, Duration::ZERO),
            Err(LockError::Fs(FsError::Settings { .. }))
        ));
    }
    assert_eq!(
        fs::read(root.path().join(".malefica/config/gates.toml")).unwrap(),
        b"version = 1\n"
    );
    assert_eq!(
        fs::read_dir(root.path().join(".malefica/config"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn a_lock_is_exclusive_until_dropped() {
    let (_root, filesystem) = repository();
    filesystem
        .create_dir_all(Path::new(".malefica/runtime"))
        .unwrap();
    let path = Path::new(".malefica/runtime/record.lock");
    let held = filesystem.lock(path, Duration::ZERO).unwrap();
    let wait = Duration::from_millis(60);
    match filesystem.lock(path, wait) {
        Err(LockError::Busy { path: busy, waited }) => {
            assert_eq!(busy, path);
            assert!(waited >= wait);
        }
        other => panic!("expected a busy lock, got {other:?}"),
    }
    drop(held);
    // A child process another test forks shares the lock until it execs, so the
    // released lock gets a short wait rather than none.
    filesystem.lock(path, Duration::from_secs(5)).unwrap();
}

#[test]
fn a_lock_waits_for_its_holder_to_release_it() {
    let (root, filesystem) = repository();
    filesystem
        .create_dir_all(Path::new(".malefica/runtime"))
        .unwrap();
    let path = Path::new(".malefica/runtime/queue.lock");
    let held = filesystem.lock(path, Duration::ZERO).unwrap();
    let (locked, wait_for_lock) = mpsc::channel();
    let root_path = root.path().to_path_buf();
    let waiter = thread::spawn(move || {
        let filesystem = RepositoryFs::open(&root_path).unwrap();
        locked.send(()).unwrap();
        filesystem
            .lock(
                Path::new(".malefica/runtime/queue.lock"),
                Duration::from_secs(30),
            )
            .map(drop)
    });
    wait_for_lock.recv().unwrap();
    thread::sleep(Duration::from_millis(50));
    drop(held);
    waiter.join().unwrap().unwrap();
}

#[test]
fn racing_threads_all_create_one_lock_file_and_one_appended_file() {
    // On macOS, openat with O_CREAT fails racing creators with ENOENT, so this test
    // fails if either file is created that way.
    for round in 0..20 {
        let (root, filesystem) = repository();
        filesystem
            .create_dir_all(Path::new(".malefica/runtime"))
            .unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let root = root.path().to_path_buf();
                let barrier = std::sync::Arc::clone(&barrier);
                thread::spawn(move || {
                    let filesystem = RepositoryFs::open(&root).unwrap();
                    barrier.wait();
                    filesystem
                        .lock(
                            Path::new(".malefica/runtime/queue.lock"),
                            Duration::from_secs(30),
                        )
                        .map(drop)?;
                    filesystem
                        .open_append(Path::new(".malefica/runtime/record.jsonl"))
                        .map(drop)
                        .map_err(LockError::from)
                })
            })
            .collect();
        for handle in threads {
            handle
                .join()
                .unwrap()
                .unwrap_or_else(|error| panic!("round {round}: {error}"));
        }
    }
}

#[test]
fn locking_never_changes_the_lock_file() {
    let (root, filesystem) = repository();
    fs::create_dir_all(root.path().join(".malefica/runtime")).unwrap();
    let lock_file = root.path().join(".malefica/runtime/record.lock");
    fs::write(&lock_file, "kept bytes").unwrap();
    let held = filesystem
        .lock(Path::new(".malefica/runtime/record.lock"), Duration::ZERO)
        .unwrap();
    drop(held);
    assert_eq!(fs::read(&lock_file).unwrap(), b"kept bytes");
}

#[test]
fn locking_needs_an_existing_directory() {
    let (_root, filesystem) = repository();
    assert!(matches!(
        filesystem.lock(Path::new(".malefica/runtime/a.lock"), Duration::ZERO),
        Err(LockError::Fs(FsError::NotFound { .. }))
    ));
}

#[test]
fn appends_go_to_the_end_and_create_the_file() {
    let (root, filesystem) = repository();
    fs::create_dir_all(root.path().join(".malefica/runtime")).unwrap();
    let path = Path::new(".malefica/runtime/record.jsonl");
    let mut file = filesystem.open_append(path).unwrap();
    file.write_all(b"one\n").unwrap();
    drop(file);
    let mut file = filesystem.open_append(path).unwrap();
    file.write_all(b"two\n").unwrap();
    let mut read_back = String::new();
    file.read_to_string(&mut read_back).unwrap();
    assert_eq!(read_back, "");
    file.set_len(4).unwrap();
    file.write_all(b"three\n").unwrap();
    assert_eq!(fs::read(root.path().join(path)).unwrap(), b"one\nthree\n");
}

#[test]
fn appends_refuse_links_hard_links_and_the_settings() {
    let (root, filesystem) = repository();
    let outside = tempdir().unwrap();
    let runtime = root.path().join(".malefica/runtime");
    fs::create_dir_all(&runtime).unwrap();
    fs::create_dir_all(root.path().join(".malefica/config")).unwrap();
    fs::write(root.path().join("src.rs"), "fn main() {}\n").unwrap();
    fs::hard_link(root.path().join("src.rs"), runtime.join("linked.jsonl")).unwrap();
    fs::write(outside.path().join("canary"), "private").unwrap();
    symlink(
        outside.path().join("canary"),
        runtime.join("symlinked.jsonl"),
    )
    .unwrap();
    assert!(matches!(
        filesystem.open_append(Path::new(".malefica/runtime/linked.jsonl")),
        Err(FsError::HardLinked { .. })
    ));
    assert!(matches!(
        filesystem.open_append(Path::new(".malefica/runtime/symlinked.jsonl")),
        Err(FsError::NotRegular { .. })
    ));
    assert!(matches!(
        filesystem.open_append(Path::new(".malefica/config/gates.toml")),
        Err(FsError::Settings { .. })
    ));
    assert!(matches!(
        filesystem.open_append(Path::new("src.rs")),
        Err(FsError::OutsideWorkspace { .. })
    ));
    assert!(matches!(
        filesystem.open_append(Path::new(".malefica/runtime")),
        Err(FsError::NotRegular { .. })
    ));
    assert_eq!(
        fs::read(root.path().join("src.rs")).unwrap(),
        b"fn main() {}\n"
    );
    assert_eq!(fs::read(outside.path().join("canary")).unwrap(), b"private");
    assert!(!root.path().join(".malefica/config/gates.toml").exists());
}

#[test]
fn every_refusal_says_what_to_do_next() {
    let path = PathBuf::from("p");
    let refusals = [
        FsError::InvalidPath {
            path: path.clone(),
            reason: "the path is empty; use a path relative to the repository root",
        },
        FsError::Secret { path: path.clone() },
        FsError::Settings { path: path.clone() },
        FsError::OutsideWorkspace { path: path.clone() },
        FsError::Link { path: path.clone() },
        FsError::NotRegular { path: path.clone() },
        FsError::HardLinked { path: path.clone() },
        FsError::AlreadyExists { path: path.clone() },
        FsError::NotFound { path: path.clone() },
        FsError::Io {
            operation: "open",
            path: path.clone(),
            source: io::Error::other("denied"),
        },
    ];
    for refusal in refusals {
        assert!(refusal.to_string().contains("; "), "{refusal}");
    }
    let busy = LockError::Busy {
        path,
        waited: Duration::from_millis(5),
    };
    assert!(busy.to_string().contains("; "));
    assert!(busy.to_string().contains("5 ms"));
}

#[test]
fn a_new_setting_is_written_once_and_never_replaced() {
    let (root, filesystem) = repository();
    filesystem
        .write_new_setting("gates.toml", b"version = 1\n")
        .unwrap();
    assert_eq!(
        fs::read(root.path().join(".malefica/config/gates.toml")).unwrap(),
        b"version = 1\n"
    );
    assert!(matches!(
        filesystem.write_new_setting("gates.toml", b"version = 2\n"),
        Err(FsError::AlreadyExists { .. })
    ));
    assert_eq!(
        fs::read(root.path().join(".malefica/config/gates.toml")).unwrap(),
        b"version = 1\n"
    );
}

#[test]
fn a_setting_is_never_written_through_a_link_or_under_another_name() {
    let (root, filesystem) = repository();
    let elsewhere = tempdir().unwrap();
    fs::create_dir_all(root.path().join(".malefica")).unwrap();
    symlink(elsewhere.path(), root.path().join(".malefica/config")).unwrap();
    assert!(matches!(
        filesystem.write_new_setting("gates.toml", b"version = 1\n"),
        Err(FsError::Link { .. })
    ));
    assert!(fs::read_dir(elsewhere.path()).unwrap().next().is_none());
    for name in [
        "",
        "../gates.toml",
        "keys/allowed_signers",
        ".hidden",
        "gätes.toml",
    ] {
        assert!(
            matches!(
                filesystem.write_new_setting(name, b""),
                Err(FsError::InvalidPath { .. })
            ),
            "{name}"
        );
    }
}

#[test]
fn the_ignore_rule_is_appended_on_a_line_of_its_own() {
    let (root, filesystem) = repository();
    let ignore = root.path().join(".gitignore");
    assert!(filesystem.append_root_ignore(".malefica/runtime/").unwrap());
    assert_eq!(fs::read_to_string(&ignore).unwrap(), ".malefica/runtime/\n");
    fs::write(&ignore, "target/").unwrap();
    assert!(!filesystem.append_root_ignore(".malefica/runtime/").unwrap());
    assert_eq!(
        fs::read_to_string(&ignore).unwrap(),
        "target/\n.malefica/runtime/\n"
    );
    fs::write(&ignore, "target/\n").unwrap();
    filesystem.append_root_ignore(".malefica/runtime/").unwrap();
    assert_eq!(
        fs::read_to_string(&ignore).unwrap(),
        "target/\n.malefica/runtime/\n"
    );
}

#[test]
fn the_ignore_rule_is_never_appended_through_a_link_or_a_second_name() {
    let (root, filesystem) = repository();
    let elsewhere = tempdir().unwrap();
    let outside = elsewhere.path().join("outside");
    fs::write(&outside, "keep\n").unwrap();
    let ignore = root.path().join(".gitignore");
    symlink(&outside, &ignore).unwrap();
    assert!(matches!(
        filesystem.append_root_ignore(".malefica/runtime/"),
        Err(FsError::NotRegular { .. })
    ));
    fs::remove_file(&ignore).unwrap();
    fs::hard_link(&outside, &ignore).unwrap();
    assert!(matches!(
        filesystem.append_root_ignore(".malefica/runtime/"),
        Err(FsError::HardLinked { .. })
    ));
    fs::remove_file(&ignore).unwrap();
    fs::create_dir(&ignore).unwrap();
    assert!(matches!(
        filesystem.append_root_ignore(".malefica/runtime/"),
        Err(FsError::NotRegular { .. })
    ));
    assert_eq!(fs::read_to_string(&outside).unwrap(), "keep\n");
}
