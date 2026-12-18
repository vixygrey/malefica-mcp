//! Tests for the entry kinds, their fields, the `config` digest, and the root commit.
use std::process::Command;

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::record_hash::{Salt, SealError};
use crate::test_git::{committed_repo, git, git_output, hermetic_git, script_git, write};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const BLOB: &str = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391";

fn digest(byte: char) -> Sha256Digest {
    Sha256Digest::parse(&byte.to_string().repeat(64)).unwrap()
}

fn object(text: &str) -> ObjectId {
    ObjectId::parse(text).unwrap()
}

fn context() -> Context {
    Context {
        config: Some(digest('a')),
        commands: Some(digest('b')),
        base: Some(object(COMMIT)),
        session: Some("0f".repeat(16)),
        client: Some("example-client".to_string()),
    }
}

fn stamp() -> Stamp {
    Stamp {
        date: "2026-12-13".to_string(),
        time: "23:07:53Z".to_string(),
    }
}

fn receipt(name: &str) -> GateReceipt {
    GateReceipt {
        name: name.to_string(),
        status: GateStatus::Pass,
        expectation: GateExpectation::Zero,
        exit_code: Some(0),
        duration_ms: 1234,
        waited_ms: 5,
        command: digest('c'),
    }
}

fn tested(path: &str, blob: Option<&str>) -> TestedFile {
    TestedFile {
        path: path.to_string(),
        blob: blob.map(object),
    }
}

/// One body of every kind.
fn bodies() -> Vec<Body> {
    vec![
        Body::Opened {
            chain: ChainId::parse(&"1".repeat(32)).unwrap(),
            runtime: "0.0.0".to_string(),
            root: Some(object(COMMIT)),
        },
        Body::TddStep {
            step: TddStep::Green,
            key: "record".to_string(),
            files: vec!["src/a.rs".to_string(), "src/b.rs".to_string()],
            receipt: receipt("test"),
            test_file: Some(Box::new(TestFileEvidence {
                path: "tests/a.rs".to_string(),
                exists: true,
                changed: false,
                shrank: false,
                red_bytes: Some(10),
                current_bytes: Some(10),
            })),
            selector: None,
            markers: Vec::new(),
            head: Some(object(COMMIT)),
            tested_start: vec![tested("src/a.rs", Some(BLOB)), tested("old.rs", None)],
            tested_end: vec![tested("src/a.rs", Some(BLOB))],
            changed: vec!["old.rs".to_string()],
        },
        Body::VerifyGate {
            receipts: vec![receipt("lint"), receipt("test")],
            head: None,
            tested_start: Vec::new(),
            tested_end: Vec::new(),
            changed: Vec::new(),
        },
        Body::Refused {
            check: Check::Commit,
            paths: vec!["src/a.rs".to_string()],
            reason: "content_not_tested".to_string(),
        },
        Body::Task {
            name: "Write the record".to_string(),
            key: "record".to_string(),
            tracker: Some("#7".to_string()),
            requirements: vec!["REQ-1".to_string(), "REQ-2".to_string()],
        },
        Body::Bug {
            bug: "B-1".to_string(),
            link: None,
            red: 12,
        },
        Body::Trusted {
            granted: digest('d'),
            source: TrustSource::Init,
        },
        Body::Detected {
            verify: vec![
                DetectedCommand {
                    name: "rust-test".to_string(),
                    command: digest('a'),
                },
                DetectedCommand {
                    name: "rust-lint".to_string(),
                    command: digest('b'),
                },
            ],
            test: Some(digest('c')),
        },
        Body::Detected {
            verify: Vec::new(),
            test: None,
        },
        Body::TddStep {
            step: TddStep::Red,
            key: "record".to_string(),
            files: vec!["src/a.rs".to_string()],
            receipt: receipt("test"),
            test_file: None,
            selector: Some(Box::new(RedSelector::of(
                "tests/a.rs",
                Some("adds_numbers"),
                object(BLOB),
                120,
            ))),
            markers: vec![
                MarkerCount {
                    path: "src/a.rs".to_string(),
                    count: 0,
                },
                MarkerCount {
                    path: "tests/a.rs".to_string(),
                    count: 1,
                },
            ],
            head: Some(object(COMMIT)),
            tested_start: Vec::new(),
            tested_end: Vec::new(),
            changed: Vec::new(),
        },
    ]
}

fn seal(seq: u64, fields: BTreeMap<String, Value>) -> Entry {
    Entry::seal(seq, None, fields, || {
        Ok::<_, RandomError>(Salt::from_bytes([7; 16]))
    })
    .unwrap()
}

fn sealed(body: &Body) -> Entry {
    seal(0, to_fields(&stamp(), &context(), body).unwrap())
}

/// The fields of a green step, with `change` applied, sealed and read back.
fn read_changed(
    change: impl FnOnce(&mut BTreeMap<String, Value>),
) -> Result<RecordEntry, EntryError> {
    let mut fields = to_fields(&stamp(), &context(), &bodies()[1]).unwrap();
    change(&mut fields);
    from_fields(&seal(4, fields))
}

#[test]
fn every_kind_reads_back_as_it_was_written() {
    for body in bodies() {
        let entry = sealed(&body);
        let read = from_fields(&entry).unwrap();
        assert_eq!(read.body, body, "{}", body.kind());
        assert_eq!(read.context, context());
        assert_eq!(read.stamp, stamp());
        assert_eq!(read.seq, 0);
        assert_eq!(&read.hash, entry.hash());
        assert_eq!(entry.value("kind"), Some(&json!(body.kind())));
        assert_eq!(entry.value("v"), Some(&json!(SCHEMA_VERSION)));
    }
}

#[test]
fn lists_become_one_field_per_item_and_empty_lists_none() {
    let fields = to_fields(&stamp(), &context(), &bodies()[1]).unwrap();
    assert_eq!(fields["files.0"], json!("src/a.rs"));
    assert_eq!(fields["files.1"], json!("src/b.rs"));
    assert_eq!(
        fields["tested_start.1"],
        json!({"path": "old.rs", "blob": null})
    );
    assert!(!fields.contains_key("files"));
    let verify = to_fields(&stamp(), &context(), &bodies()[2]).unwrap();
    assert!(verify.keys().all(|name| !name.starts_with("tested_start")));
    assert_eq!(verify["receipts.1"]["name"], json!("test"));
}

#[test]
fn every_entry_has_the_shared_fields() {
    for body in bodies() {
        let fields = to_fields(&stamp(), &context(), &body).unwrap();
        for name in ["v", "kind"].into_iter().chain(SHARED_FIELDS) {
            assert!(fields.contains_key(name), "{} lacks {name}", body.kind());
        }
    }
    let empty = Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: None,
    };
    let fields = to_fields(&stamp(), &empty, &bodies()[0]).unwrap();
    assert_eq!(fields["base"], Value::Null);
    assert_eq!(fields["config"], Value::Null);
}

#[test]
fn hidden_fields_cannot_be_read_as_a_local_entry() {
    let mut entry = sealed(&bodies()[3]);
    entry.hide("paths.0").unwrap();
    assert_eq!(
        from_fields(&entry),
        Err(EntryError::Hidden {
            seq: 0,
            name: "paths.0".to_string()
        })
    );
}

#[test]
fn other_versions_and_a_missing_version_are_refused() {
    for version in [Some(json!(2)), Some(json!("1")), None] {
        let result = read_changed(|fields| match &version {
            Some(value) => {
                fields.insert("v".to_string(), value.clone());
            }
            None => {
                fields.remove("v");
            }
        });
        assert!(
            matches!(result, Err(EntryError::Version { seq: 4, .. })),
            "{version:?}"
        );
    }
}

#[test]
fn broken_lists_are_refused() {
    let gap = read_changed(|fields| {
        let item = fields.remove("files.1").unwrap();
        fields.insert("files.2".to_string(), item);
    });
    let unexploded = read_changed(|fields| {
        fields.insert("requirements".to_string(), json!(["REQ-1"]));
    });
    let both = read_changed(|fields| {
        fields.insert("files".to_string(), json!("src/a.rs"));
    });
    let overflow = read_changed(|fields| {
        fields.insert(format!("files.{}0", usize::MAX), json!("src/c.rs"));
    });
    for result in [gap, unexploded, both, overflow] {
        assert!(
            matches!(result, Err(EntryError::List { seq: 4, .. })),
            "{result:?}"
        );
    }
}

#[test]
fn fields_outside_the_kind_are_refused() {
    let unknown = read_changed(|fields| {
        fields.insert("extra".to_string(), json!(1));
    });
    let missing_shared = read_changed(|fields| {
        fields.remove("session");
    });
    let wrong_type = read_changed(|fields| {
        fields.insert("date".to_string(), json!(20261213));
    });
    let bad_commit = read_changed(|fields| {
        fields.insert("head".to_string(), json!("not-a-commit"));
    });
    let bad_kind = read_changed(|fields| {
        fields.insert("kind".to_string(), json!("deleted_everything"));
    });
    let bad_digest = read_changed(|fields| {
        fields.insert("config".to_string(), json!("ABC"));
    });
    for result in [
        unknown,
        missing_shared,
        wrong_type,
        bad_commit,
        bad_kind,
        bad_digest,
    ] {
        assert!(
            matches!(result, Err(EntryError::Shape { seq: 4, .. })),
            "{result:?}"
        );
    }
}

#[test]
fn a_kind_written_by_hand_with_unsafe_numbers_cannot_be_sealed() {
    let mut fields = to_fields(&stamp(), &context(), &bodies()[5]).unwrap();
    fields.insert("red".to_string(), json!(u64::MAX));
    assert!(matches!(
        Entry::seal(0, None, fields, || Ok::<_, RandomError>(Salt::from_bytes(
            [7; 16]
        ))),
        Err(SealError::Encoding(_))
    ));
}

#[test]
fn stamps_are_utc_dates_and_times_to_the_second() {
    let instant: jiff::Timestamp = "2026-12-13T23:07:53.987654Z".parse().unwrap();
    assert_eq!(Stamp::at(instant), stamp());
    let now = Stamp::now();
    assert_eq!(now.date.len(), 10);
    assert_eq!(now.time.len(), 9);
    assert!(now.time.ends_with('Z'));
}

#[test]
fn ids_are_checked_when_parsed() {
    assert!(ObjectId::parse(COMMIT).is_some());
    assert!(ObjectId::parse(&"a".repeat(64)).is_some());
    for text in ["", "abc", &COMMIT.to_uppercase(), &format!("{COMMIT}0")] {
        assert!(ObjectId::parse(text).is_none(), "{text}");
    }
    let chain = ChainId::random().unwrap();
    assert!(ChainId::parse(chain.as_str()).is_some());
    assert_ne!(chain, ChainId::random().unwrap());
    for text in ["", &"1".repeat(31), &"A".repeat(32), &"g".repeat(32)] {
        assert!(ChainId::parse(text).is_none(), "{text}");
    }
    assert_eq!(object(COMMIT).to_string(), COMMIT);
    assert_eq!(object(COMMIT).as_str(), COMMIT);
    assert_eq!(chain.to_string(), chain.as_str());
}

#[test]
fn the_config_digest_covers_every_settings_file_and_its_bytes() {
    assert_eq!(config_digest(None).unwrap(), None);
    let settings = |gates: &[u8]| CommittedConfig {
        commit: COMMIT.to_string(),
        tree: COMMIT.to_string(),
        files: BTreeMap::from([
            ("gates.toml".to_string(), gates.to_vec()),
            ("rules.toml".to_string(), b"[evidence]\n".to_vec()),
        ]),
    };
    let expected = sha256(
        format!(
            "{{\"gates.toml\":\"{}\",\"rules.toml\":\"{}\"}}",
            sha256(b"version = 1\n"),
            sha256(b"[evidence]\n")
        )
        .as_bytes(),
    );
    let digest = config_digest(Some(&settings(b"version = 1\n")))
        .unwrap()
        .unwrap();
    assert_eq!(digest.as_str(), expected);
    assert_ne!(
        config_digest(Some(&settings(b"version = 2\n"))).unwrap(),
        Some(digest)
    );
}

#[test]
fn a_repository_without_commits_has_no_root() {
    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    assert_eq!(root_commit(repo.path(), hermetic_git).unwrap(), None);
}

#[test]
fn the_root_is_found_by_following_first_parents() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let root = git_output(repo.path(), &["rev-parse", "HEAD"]);
    write(repo.path(), "a.txt", "b\n");
    git(repo.path(), &["commit", "-q", "-am", "second"]);
    assert_eq!(
        root_commit(repo.path(), hermetic_git).unwrap(),
        ObjectId::parse(&root)
    );
    // Merge in an unrelated history: its root is not on the first-parent line.
    git(repo.path(), &["checkout", "-q", "--orphan", "other"]);
    git(repo.path(), &["rm", "-rfq", "."]);
    write(repo.path(), "b.txt", "other\n");
    git(repo.path(), &["add", "b.txt"]);
    git(repo.path(), &["commit", "-q", "-m", "other root"]);
    git(repo.path(), &["checkout", "-q", "main"]);
    git(
        repo.path(),
        &[
            "merge",
            "-q",
            "--allow-unrelated-histories",
            "-m",
            "merge",
            "other",
        ],
    );
    assert_eq!(
        root_commit(repo.path(), hermetic_git).unwrap(),
        ObjectId::parse(&root)
    );
}

#[test]
fn git_failures_are_errors_not_a_missing_root() {
    let outside = TempDir::new().unwrap();
    assert!(matches!(
        root_commit(outside.path(), || {
            let mut command = hermetic_git();
            command.env("GIT_CEILING_DIRECTORIES", outside.path());
            command
        }),
        Err(RootCommitError::Git { .. })
    ));
    assert!(matches!(
        root_commit(outside.path(), || Command::new("malefica-no-such-git")),
        Err(RootCommitError::Spawn { .. })
    ));
    // A git that finds HEAD but prints no root.
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let script = repo.path().join("fake-git");
    std::fs::write(
        &script,
        "#!/bin/sh\ncase \"$1\" in rev-parse) exit 0;; *) exit 0;; esac\n",
    )
    .unwrap();
    assert!(matches!(
        root_commit(repo.path(), script_git(&script)),
        Err(RootCommitError::Git { .. })
    ));
    let failing = repo.path().join("failing-git");
    std::fs::write(
        &failing,
        "#!/bin/sh\ncase \"$1\" in rev-parse) exit 0;; *) echo broken >&2; exit 1;; esac\n",
    )
    .unwrap();
    assert!(matches!(
        root_commit(repo.path(), script_git(&failing)),
        Err(RootCommitError::Git { .. })
    ));
}

#[test]
fn every_error_says_what_to_do() {
    let errors = [
        EntryError::Hidden {
            seq: 1,
            name: "x".into(),
        }
        .to_string(),
        EntryError::Version {
            seq: 1,
            found: "2".into(),
        }
        .to_string(),
        EntryError::List {
            seq: 1,
            name: "x".into(),
        }
        .to_string(),
        EntryError::Encode { detail: "x".into() }.to_string(),
        EntryError::Shape {
            seq: 1,
            detail: "x".into(),
        }
        .to_string(),
        RootCommitError::Git {
            dir: "d".into(),
            detail: "x".into(),
        }
        .to_string(),
        RootCommitError::Spawn {
            dir: "d".into(),
            source: std::io::Error::other("x"),
        }
        .to_string(),
    ];
    for error in errors {
        assert!(error.contains("; "), "{error}");
    }
}

fn observation(exit: crate::gate_runner::Exit) -> crate::gate_runner::Observation {
    crate::gate_runner::Observation {
        exit,
        duration_ms: 1234,
        stderr: crate::gate_runner::Stderr {
            tail: Vec::new(),
            total_bytes: 0,
            cut: false,
            end: crate::gate_runner::StderrEnd::Complete,
        },
    }
}

#[test]
fn an_observed_receipt_passes_only_on_the_exit_the_gate_requires() {
    use crate::gate_runner::Exit;
    let cases = [
        (
            GateExpectation::Zero,
            Exit::Code(0),
            GateStatus::Pass,
            Some(0),
        ),
        (
            GateExpectation::Zero,
            Exit::Code(1),
            GateStatus::Failure,
            Some(1),
        ),
        (
            GateExpectation::Nonzero,
            Exit::Code(101),
            GateStatus::Pass,
            Some(101),
        ),
        (
            GateExpectation::Nonzero,
            Exit::Code(0),
            GateStatus::Failure,
            Some(0),
        ),
        // A command that could not run saw no test fail.
        (
            GateExpectation::Nonzero,
            Exit::Code(126),
            GateStatus::Failure,
            Some(126),
        ),
        (
            GateExpectation::Nonzero,
            Exit::Code(127),
            GateStatus::Failure,
            Some(127),
        ),
        // A crash or a kill is not a test that ran and failed.
        (
            GateExpectation::Zero,
            Exit::Signal(9),
            GateStatus::Failure,
            None,
        ),
        (
            GateExpectation::Nonzero,
            Exit::Signal(6),
            GateStatus::Failure,
            None,
        ),
        (
            GateExpectation::Zero,
            Exit::TimedOut,
            GateStatus::Timeout,
            None,
        ),
        (
            GateExpectation::Nonzero,
            Exit::TimedOut,
            GateStatus::Timeout,
            None,
        ),
    ];
    for (expectation, exit, status, exit_code) in cases {
        let receipt =
            GateReceipt::observed("test", expectation, "cargo test", &observation(exit), 77);
        assert_eq!(receipt.status, status, "{expectation:?} {exit:?}");
        assert_eq!(receipt.exit_code, exit_code, "{expectation:?} {exit:?}");
        assert_eq!(receipt.expectation, expectation);
    }
}

#[test]
fn an_observed_receipt_keeps_the_command_digest_and_the_timings() {
    let receipt = GateReceipt::observed(
        "lint",
        GateExpectation::Zero,
        "cargo clippy -- -D warnings",
        &observation(crate::gate_runner::Exit::Code(0)),
        77,
    );
    assert_eq!(receipt.name, "lint");
    assert_eq!(receipt.duration_ms, 1234);
    assert_eq!(receipt.waited_ms, 77);
    assert_eq!(
        receipt.command.as_str(),
        crate::digest::sha256(b"cargo clippy -- -D warnings")
    );
}

#[test]
fn a_red_selector_keeps_the_name_only_as_a_digest_and_matches_exactly() {
    let selector = RedSelector::of("tests/a.rs", Some("adds_numbers"), object(BLOB), 120);
    assert_eq!(selector.file, "tests/a.rs");
    assert_eq!(
        selector.name.as_ref().unwrap().as_str(),
        crate::digest::sha256(b"adds_numbers")
    );
    assert!(selector.matches("tests/a.rs", Some("adds_numbers")));
    assert!(!selector.matches("tests/a.rs", Some("adds_number")));
    assert!(!selector.matches("tests/a.rs", None));
    assert!(!selector.matches("tests/b.rs", Some("adds_numbers")));
    let unnamed = RedSelector::of("tests/a.rs", None, object(BLOB), 0);
    assert_eq!(unnamed.name, None);
    assert!(unnamed.matches("tests/a.rs", None));
    let json = serde_json::to_string(&selector).unwrap();
    assert!(!json.contains("adds_numbers"), "{json}");
}
