//! Tests for appending to the record, its heads, partial lines, and reading it back.
use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::thread;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::record_entry::{Check, ObjectId};
use crate::test_git::{committed_repo, git_output, hermetic_git};

struct Fixture {
    repo: TempDir,
    home: TempDir,
    fs: RepositoryFs,
    state: StateDir,
}

impl Fixture {
    fn new() -> Self {
        let repo = committed_repo(&[("src/lib.rs", "fn a() {}\n")]);
        let home = TempDir::new().unwrap();
        let fs = RepositoryFs::open(repo.path()).unwrap();
        let state = StateDir::at(home.path().join("malefica"));
        Self {
            repo,
            home,
            fs,
            state,
        }
    }

    fn record(&self) -> Record<'_, fn() -> Command> {
        Record::new(self.repo.path(), &self.fs, &self.state, hermetic_git)
    }

    fn record_path(&self) -> PathBuf {
        self.repo.path().join(RECORD_PATH)
    }

    fn lines(&self) -> Vec<String> {
        fs::read_to_string(self.record_path())
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn write_lines(&self, lines: &[String]) {
        let mut text = lines.join("\n");
        text.push('\n');
        fs::write(self.record_path(), text).unwrap();
    }

    fn chain(&self) -> ChainId {
        match &self.record().read().unwrap()[0].body {
            Body::Opened { chain, .. } => chain.clone(),
            other => panic!("expected opened, got {other:?}"),
        }
    }
}

fn context() -> Context {
    Context {
        config: None,
        commands: None,
        base: None,
        session: Some("session-1".to_string()),
        client: Some("example-client".to_string()),
    }
}

fn refused(reason: &str) -> Body {
    Body::Refused {
        check: Check::Edit,
        paths: vec!["src/lib.rs".to_string()],
        reason: reason.to_string(),
    }
}

#[test]
fn the_first_append_opens_the_record() {
    let fixture = Fixture::new();
    let link = fixture
        .record()
        .append(&context(), &refused("first"))
        .unwrap();
    assert_eq!(link.seq, 1);
    let entries = fixture.record().read().unwrap();
    assert_eq!(entries.len(), 2);
    let root = git_output(fixture.repo.path(), &["rev-parse", "HEAD"]);
    match &entries[0].body {
        Body::Opened {
            runtime,
            root: found,
            ..
        } => {
            assert_eq!(runtime, env!("CARGO_PKG_VERSION"));
            assert_eq!(found, &ObjectId::parse(&root));
        }
        other => panic!("expected opened, got {other:?}"),
    }
    assert_eq!(entries[1].body, refused("first"));
    assert_eq!(entries[1].context, context());
    assert_eq!(entries[1].hash, link.hash);
    assert_eq!(entries[0].context, context());
}

#[test]
fn appends_extend_the_chain_and_move_the_head_forward() {
    let fixture = Fixture::new();
    let record = fixture.record();
    let mut links = Vec::new();
    for reason in ["a", "b", "c"] {
        links.push(record.append(&context(), &refused(reason)).unwrap());
    }
    assert_eq!(
        links.iter().map(|link| link.seq).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let chain = fixture.chain();
    let head = record.stored_head(&chain).unwrap().unwrap();
    assert_eq!((head.seq, &head.hash), (3, &links[2].hash));
    let head_file = fixture.home.path().join("malefica").join(head_path(&chain));
    assert_eq!(
        fs::read_to_string(head_file).unwrap(),
        head.to_line().unwrap()
    );
    for line in fixture.lines() {
        assert_eq!(Entry::from_line(&line).unwrap().to_line().unwrap(), line);
    }
    assert_eq!(record.read().unwrap().len(), 4);
}

#[test]
fn every_field_of_every_entry_gets_its_own_salt() {
    let fixture = Fixture::new();
    let record = fixture.record();
    for index in 0..4 {
        let body = Body::Refused {
            check: Check::Commit,
            paths: (0..3).map(|n| format!("src/{index}_{n}.rs")).collect(),
            reason: "same reason".to_string(),
        };
        record.append(&context(), &body).unwrap();
    }
    let mut salts = Vec::new();
    for line in fixture.lines() {
        let entry: Value = serde_json::from_str(&line).unwrap();
        for (name, field) in entry["fields"].as_object().unwrap() {
            let salt = field["salt"].as_str().unwrap().to_string();
            // 128 bits, as 32 lowercase hexadecimal characters.
            assert_eq!(salt.len(), 32, "{name}: {salt}");
            assert!(
                salt.bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')),
                "{name}: {salt}"
            );
            salts.push(salt);
        }
    }
    // The opened entry and four refusals, each with the nine shared fields, plus
    // three paths, a check, and a reason; the opened entry adds three of its own.
    assert_eq!(salts.len(), 9 + 3 + 4 * (9 + 3 + 2));
    let distinct: std::collections::BTreeSet<&String> = salts.iter().collect();
    assert_eq!(distinct.len(), salts.len(), "a salt was reused");
}

#[test]
fn a_repository_without_commits_opens_a_record_with_no_root() {
    let repo = TempDir::new().unwrap();
    crate::test_git::git(repo.path(), &["init", "-q", "-b", "main"]);
    let home = TempDir::new().unwrap();
    let fs = RepositoryFs::open(repo.path()).unwrap();
    let state = StateDir::at(home.path().join("malefica"));
    let record = Record::new(repo.path(), &fs, &state, hermetic_git);
    record.append(&context(), &refused("x")).unwrap();
    assert!(matches!(
        &record.read().unwrap()[0].body,
        Body::Opened { root: None, .. }
    ));
}

#[test]
fn only_the_record_writes_an_opened_entry() {
    let fixture = Fixture::new();
    let opened = Body::Opened {
        chain: ChainId::random().unwrap(),
        runtime: "0".to_string(),
        root: None,
    };
    assert!(matches!(
        fixture.record().append(&context(), &opened),
        Err(RecordError::OpenedByCaller)
    ));
    assert!(!fixture.record_path().exists());
}

#[test]
fn a_missing_record_reads_as_empty() {
    let fixture = Fixture::new();
    assert_eq!(fixture.record().read().unwrap(), Vec::new());
}

#[test]
fn a_partial_last_line_is_moved_aside_and_the_chain_continues() {
    let fixture = Fixture::new();
    let record = fixture.record();
    record.append(&context(), &refused("a")).unwrap();
    let mut text = fs::read_to_string(fixture.record_path()).unwrap();
    text.push_str("{\"fields\":{\"kind\"");
    fs::write(fixture.record_path(), &text).unwrap();
    assert_eq!(record.read().unwrap().len(), 2);
    let link = record.append(&context(), &refused("b")).unwrap();
    assert_eq!(link.seq, 2);
    assert_eq!(
        fs::read_to_string(fixture.repo.path().join(PARTIAL_PATH)).unwrap(),
        "{\"fields\":{\"kind\"\n"
    );
    let entries = record.read().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[2].body, refused("b"));
}

#[test]
fn a_partial_first_line_starts_a_new_record() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.repo.path().join(RUNTIME_DIR)).unwrap();
    fs::write(fixture.record_path(), "{\"fie").unwrap();
    fixture.record().append(&context(), &refused("a")).unwrap();
    assert_eq!(fixture.record().read().unwrap().len(), 2);
    assert_eq!(
        fs::read_to_string(fixture.repo.path().join(PARTIAL_PATH)).unwrap(),
        "{\"fie\n"
    );
}

#[test]
fn a_record_cut_short_is_refused_against_its_head() {
    let fixture = Fixture::new();
    let record = fixture.record();
    for reason in ["a", "b", "c"] {
        record.append(&context(), &refused(reason)).unwrap();
    }
    let lines = fixture.lines();
    fixture.write_lines(&lines[..3]);
    assert!(matches!(
        record.read(),
        Err(RecordError::HeadMismatch { ref head, .. }) if head.seq == 3
    ));
    assert!(matches!(
        record.append(&context(), &refused("d")),
        Err(RecordError::HeadMismatch { .. })
    ));
    assert_eq!(fixture.lines(), lines[..3]);
}

#[test]
fn a_rewritten_chain_is_refused_against_its_head() {
    let fixture = Fixture::new();
    let record = fixture.record();
    record.append(&context(), &refused("a")).unwrap();
    record.append(&context(), &refused("b")).unwrap();
    // Rebuild the last entry with another body and a valid hash.
    let mut lines = fixture.lines();
    let last = Entry::from_line(&lines[2]).unwrap();
    let mut fields: BTreeMap<String, Value> = last
        .fields()
        .keys()
        .map(|name| (name.clone(), last.value(name).unwrap().clone()))
        .collect();
    fields.insert("reason".to_string(), json!("forged"));
    let forged = Entry::seal(2, last.prev().cloned(), fields, Salt::random).unwrap();
    lines[2] = forged.to_line().unwrap();
    fixture.write_lines(&lines);
    assert!(matches!(
        record.read(),
        Err(RecordError::HeadMismatch { .. })
    ));
    assert!(matches!(
        record.append(&context(), &refused("c")),
        Err(RecordError::HeadMismatch { .. })
    ));
}

#[test]
fn an_edited_entry_fails_verification() {
    let fixture = Fixture::new();
    let record = fixture.record();
    record.append(&context(), &refused("a")).unwrap();
    record.append(&context(), &refused("b")).unwrap();
    let mut lines = fixture.lines();
    lines[1] = lines[1].replacen("\"value\":\"a\"", "\"value\":\"z\"", 1);
    fixture.write_lines(&lines);
    assert!(matches!(
        record.read(),
        Err(RecordError::Chain {
            source: ChainError::Hash { seq: 1 }
        })
    ));
}

#[test]
fn unreadable_lines_and_a_record_without_opened_are_refused() {
    let fixture = Fixture::new();
    let record = fixture.record();
    record.append(&context(), &refused("a")).unwrap();
    let mut lines = fixture.lines();
    lines.push("not json".to_string());
    fixture.write_lines(&lines);
    assert!(matches!(
        record.read(),
        Err(RecordError::Unreadable { line: 3, .. })
    ));
    assert!(matches!(
        record.append(&context(), &refused("b")),
        Err(RecordError::Unreadable { line: 3, .. })
    ));
    fs::write(fixture.record_path(), [0xff, b'\n']).unwrap();
    assert!(matches!(
        record.read(),
        Err(RecordError::Unreadable { line: 1, .. })
    ));
    // A chain whose first entry is not `opened`.
    let fields = to_fields(&Stamp::now(), &context(), &refused("x")).unwrap();
    let first = Entry::seal(0, None, fields, Salt::random).unwrap();
    fixture.write_lines(&[first.to_line().unwrap()]);
    assert!(matches!(record.read(), Err(RecordError::NotOpened)));
    assert!(matches!(
        record.append(&context(), &refused("b")),
        Err(RecordError::NotOpened)
    ));
}

#[test]
fn damaged_head_files_are_refused() {
    let fixture = Fixture::new();
    let record = fixture.record();
    record.append(&context(), &refused("a")).unwrap();
    let chain = fixture.chain();
    let head = record.stored_head(&chain).unwrap().unwrap();
    let file = fixture.home.path().join("malefica").join(head_path(&chain));
    let other = Head {
        chain: ChainId::random().unwrap(),
        ..head.clone()
    };
    for text in [
        "not json".to_string(),
        head.to_line().unwrap().replace('\n', " \n"),
        other.to_line().unwrap(),
        String::from_utf8_lossy(&[0xff]).into_owned(),
    ] {
        fs::write(&file, &text).unwrap();
        assert!(
            matches!(record.read(), Err(RecordError::HeadFile { .. })),
            "{text}"
        );
    }
    fs::write(&file, [0xff]).unwrap();
    assert!(matches!(
        record.stored_head(&chain),
        Err(RecordError::HeadFile { .. })
    ));
}

#[test]
fn a_hard_linked_record_is_never_written() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.repo.path().join(RUNTIME_DIR)).unwrap();
    fs::hard_link(
        fixture.repo.path().join("src/lib.rs"),
        fixture.record_path(),
    )
    .unwrap();
    assert!(matches!(
        fixture.record().append(&context(), &refused("a")),
        Err(RecordError::Fs(FsError::HardLinked { .. }))
    ));
    assert_eq!(
        fs::read_to_string(fixture.repo.path().join("src/lib.rs")).unwrap(),
        "fn a() {}\n"
    );
}

#[test]
fn concurrent_appends_keep_every_entry_whole() {
    let fixture = Arc::new(Fixture::new());
    let threads: Vec<_> = (0..4)
        .map(|thread| {
            let fixture = Arc::clone(&fixture);
            thread::spawn(move || {
                // Each thread opens the repository on its own, as another process would.
                let fs = RepositoryFs::open(fixture.repo.path()).unwrap();
                let record = Record::new(fixture.repo.path(), &fs, &fixture.state, hermetic_git);
                for index in 0..5 {
                    record
                        .append(&context(), &refused(&format!("t{thread}_{index}")))
                        .unwrap();
                }
            })
        })
        .collect();
    for handle in threads {
        handle.join().unwrap();
    }
    let entries = fixture.record().read().unwrap();
    assert_eq!(entries.len(), 21);
    let opened = entries
        .iter()
        .filter(|entry| matches!(entry.body, Body::Opened { .. }))
        .count();
    assert_eq!(opened, 1);
    let head = fixture
        .record()
        .stored_head(&fixture.chain())
        .unwrap()
        .unwrap();
    assert_eq!(head.seq, 20);
}

#[test]
fn a_record_whose_head_was_lost_still_reads_and_extends() {
    let fixture = Fixture::new();
    let record = fixture.record();
    record.append(&context(), &refused("a")).unwrap();
    let chain = fixture.chain();
    fs::remove_file(fixture.home.path().join("malefica").join(head_path(&chain))).unwrap();
    assert_eq!(record.read().unwrap().len(), 2);
    // With no head to compare, even a record cut back to `opened` continues.
    let lines = fixture.lines();
    fixture.write_lines(&lines[..1]);
    assert_eq!(record.append(&context(), &refused("b")).unwrap().seq, 1);
    assert_eq!(record.stored_head(&chain).unwrap().unwrap().seq, 1);
}

#[test]
fn a_record_holding_only_a_partial_line_reads_as_empty() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.repo.path().join(RUNTIME_DIR)).unwrap();
    fs::write(fixture.record_path(), "{\"fields\"").unwrap();
    assert_eq!(fixture.record().read().unwrap(), Vec::new());
}

#[test]
fn a_record_path_that_is_not_a_file_is_refused() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.record_path()).unwrap();
    assert!(matches!(
        fixture.record().read(),
        Err(RecordError::Fs(FsError::NotRegular { .. }))
    ));
    assert!(matches!(
        fixture.record().append(&context(), &refused("a")),
        Err(RecordError::Fs(FsError::NotRegular { .. }))
    ));
}

#[test]
fn every_error_says_what_to_do() {
    let head = Head {
        chain: ChainId::random().unwrap(),
        seq: 3,
        hash: Sha256Digest::parse(&"a".repeat(64)).unwrap(),
    };
    let errors = [
        RecordError::Io {
            operation: "read",
            source: io::Error::other("x"),
        },
        RecordError::Unreadable {
            line: 2,
            source: LineError::NotCanonical,
        },
        RecordError::NotOpened,
        RecordError::HeadMismatch {
            head,
            state: PathBuf::from("/state/heads/x.json"),
        },
        RecordError::Chain {
            source: ChainError::Hash { seq: 1 },
        },
        RecordError::HeadFile {
            path: PathBuf::from("x"),
            detail: "x".to_string(),
        },
        RecordError::OpenedByCaller,
    ];
    for error in errors {
        assert!(error.to_string().contains("; "), "{error}");
    }
}
