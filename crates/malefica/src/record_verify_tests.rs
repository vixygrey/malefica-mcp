//! Tests for `record anchor` and `record verify`, with real records and real git.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use tempfile::TempDir;

use super::*;
use crate::record_entry::{Check, Context};
use crate::record_hash::Salt;
use crate::record_store::{RUNTIME_DIR, head_path};
use crate::test_git::{committed_repo, git, hermetic_git, write};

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

    /// Appends `count` refusals and returns the head after the last.
    fn append(&self, count: usize) -> Head {
        for index in 0..count {
            self.record()
                .append(
                    &context(),
                    &Body::Refused {
                        check: Check::Edit,
                        paths: vec![format!("src/{index}.rs")],
                        reason: "edit_outside_cycle".to_string(),
                    },
                )
                .unwrap();
        }
        anchor(&self.record()).unwrap().unwrap()
    }

    fn verify(&self, extra: &[Head]) -> VerifyReport {
        verify(self.repo.path(), &self.fs, &self.state, extra, hermetic_git).unwrap()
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
        fs::write(self.record_path(), lines.join("\n") + "\n").unwrap();
    }

    fn commit_with_trailer(&self, trailer: &str) {
        let root = self.repo.path();
        write(root, "notes.txt", trailer);
        git(root, &["add", "notes.txt"]);
        git(
            root,
            &["commit", "-q", "-m", &format!("chore: note\n\n{trailer}")],
        );
    }
}

fn context() -> Context {
    Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: None,
    }
}

fn other_chain(seq: u64) -> Head {
    Head {
        chain: ChainId::random().unwrap(),
        seq,
        hash: Sha256Digest::parse(&"e".repeat(64)).unwrap(),
    }
}

fn checks(report: &VerifyReport) -> Vec<(&HeadSource, &HeadCheck)> {
    report
        .heads
        .iter()
        .map(|checked| (&checked.source, &checked.check))
        .collect()
}

#[test]
fn an_intact_record_verifies_against_every_head() {
    let fixture = Fixture::new();
    let head = fixture.append(3);
    fixture.commit_with_trailer(&head.trailer());
    let report = fixture.verify(std::slice::from_ref(&head));
    assert!(!report.tampered(), "{}", report.render());
    assert_eq!(report.verified, 4);
    assert_eq!(report.last.as_ref(), Some(&head));
    assert_eq!(report.chain.as_ref(), Some(&head.chain));
    let sources: Vec<_> = checks(&report);
    assert_eq!(sources.len(), 3);
    assert!(matches!(
        sources[0],
        (HeadSource::StateDir, HeadCheck::Matches)
    ));
    assert!(matches!(
        sources[1],
        (HeadSource::CommandLine, HeadCheck::Matches)
    ));
    assert!(matches!(
        sources[2],
        (HeadSource::Commit(_), HeadCheck::Matches)
    ));
    let text = report.render();
    assert!(text.contains("4 entries verified"), "{text}");
    assert!(text.ends_with("Result: verified.\n"), "{text}");
}

#[test]
fn an_older_head_still_matches_a_longer_record() {
    let fixture = Fixture::new();
    let older = fixture.append(1);
    fixture.commit_with_trailer(&older.trailer());
    fixture.append(2);
    let report = fixture.verify(&[]);
    assert!(!report.tampered(), "{}", report.render());
    assert_eq!(report.heads.len(), 2);
}

#[test]
fn a_record_cut_short_is_shorter_than_its_heads() {
    let fixture = Fixture::new();
    let head = fixture.append(3);
    fixture.commit_with_trailer(&head.trailer());
    let lines = fixture.lines();
    fixture.write_lines(&lines[..2]);
    let report = fixture.verify(&[]);
    assert!(report.tampered());
    assert!(report.problems.is_empty());
    assert!(
        report
            .heads
            .iter()
            .all(|checked| checked.check == HeadCheck::Shorter)
    );
    assert!(
        report
            .render()
            .contains("TAMPERED: the record ends before that seq")
    );
}

#[test]
fn an_edited_entry_breaks_the_chain_at_its_line() {
    let fixture = Fixture::new();
    fixture.append(3);
    let mut lines = fixture.lines();
    lines[2] = lines[2].replacen("src/1.rs", "src/9.rs", 1);
    fixture.write_lines(&lines);
    let report = fixture.verify(&[]);
    assert_eq!(report.verified, 2);
    assert!(matches!(
        report.problems.as_slice(),
        [Problem::Chain { line: 3, .. }]
    ));
    assert_eq!(
        checks(&report),
        [(&HeadSource::StateDir, &HeadCheck::AfterBreak)]
    );
    assert!(
        report
            .render()
            .contains("TAMPERED: the chain breaks at line 3")
    );
}

#[test]
fn a_rewritten_entry_with_a_valid_hash_disagrees_with_its_head() {
    let fixture = Fixture::new();
    fixture.append(2);
    let mut lines = fixture.lines();
    let last = Entry::from_line(&lines[2]).unwrap();
    let mut fields: BTreeMap<String, Value> = last
        .fields()
        .keys()
        .map(|name| (name.clone(), last.value(name).unwrap().clone()))
        .collect();
    fields.insert("reason".to_string(), Value::from("forged"));
    let forged = Entry::seal(2, last.prev().cloned(), fields, Salt::random).unwrap();
    lines[2] = forged.to_line().unwrap();
    fixture.write_lines(&lines);
    let report = fixture.verify(&[]);
    assert!(report.problems.is_empty());
    assert_eq!(
        checks(&report),
        [(
            &HeadSource::StateDir,
            &HeadCheck::Disagrees {
                found: forged.hash().clone()
            }
        )]
    );
    assert!(report.render().contains("TAMPERED: the record has hash"));
}

#[test]
fn unreadable_lines_and_a_missing_opened_entry_break_the_chain() {
    let fixture = Fixture::new();
    fixture.append(2);
    let mut lines = fixture.lines();
    lines.insert(2, "not json".to_string());
    fixture.write_lines(&lines);
    let report = fixture.verify(&[]);
    assert_eq!(report.verified, 2);
    assert!(matches!(
        report.problems.as_slice(),
        [Problem::Chain { line: 3, .. }]
    ));
    fs::write(fixture.record_path(), [0xff, b'\n']).unwrap();
    assert!(matches!(
        fixture.verify(&[]).problems.as_slice(),
        [Problem::Chain { line: 1, .. }]
    ));
    // A valid chain whose first entry is not `opened` names no chain.
    let lines = fixture_lines_without_opened();
    fixture.write_lines(&lines);
    let report = fixture.verify(&[other_chain(0)]);
    assert_eq!(report.chain, None);
    assert_eq!(report.verified, 0);
    assert!(matches!(
        report.problems.as_slice(),
        [Problem::Chain { line: 1, .. }]
    ));
    assert_eq!(
        checks(&report),
        [(&HeadSource::CommandLine, &HeadCheck::OtherRecord)]
    );
}

/// A one-entry chain whose first entry is a refusal, not `opened`.
fn fixture_lines_without_opened() -> Vec<String> {
    let fields = crate::record_entry::to_fields(
        &crate::record_entry::Stamp::now(),
        &context(),
        &Body::Refused {
            check: Check::Commit,
            paths: Vec::new(),
            reason: "x".to_string(),
        },
    )
    .unwrap();
    vec![
        Entry::seal(0, None, fields, Salt::random)
            .unwrap()
            .to_line()
            .unwrap(),
    ]
}

#[test]
fn trailers_for_other_records_are_counted_and_bad_ones_reported() {
    let fixture = Fixture::new();
    fixture.append(1);
    fixture.commit_with_trailer(&other_chain(4).trailer());
    fixture.commit_with_trailer("Malefica-Record: garbage");
    let report = fixture.verify(&[]);
    assert_eq!(report.other_chains, 1);
    assert!(matches!(
        report.problems.as_slice(),
        [Problem::Trailer { text, .. }] if text == "garbage"
    ));
    let text = report.render();
    assert!(
        text.contains("1 trailer heads name other records"),
        "{text}"
    );
    assert!(text.contains("is not a head: \"garbage\""), "{text}");
    assert!(text.contains("Result: tampered."), "{text}");
}

#[test]
fn heads_given_on_the_command_line_must_name_this_record() {
    let fixture = Fixture::new();
    let head = fixture.append(1);
    let beyond = Head {
        seq: head.seq + 5,
        ..head.clone()
    };
    let report = fixture.verify(&[other_chain(1), beyond]);
    assert_eq!(
        checks(&report)[1..],
        [
            (&HeadSource::CommandLine, &HeadCheck::OtherRecord),
            (&HeadSource::CommandLine, &HeadCheck::Shorter),
        ]
    );
    let text = report.render();
    assert!(text.contains("Head from --head"), "{text}");
    assert!(text.contains("TAMPERED: it names another record"), "{text}");
}

#[test]
fn a_damaged_state_head_is_a_problem() {
    let fixture = Fixture::new();
    let head = fixture.append(1);
    let file = fixture
        .home
        .path()
        .join("malefica")
        .join(head_path(&head.chain));
    fs::write(file, "not json").unwrap();
    let report = fixture.verify(&[]);
    assert!(matches!(
        report.problems.as_slice(),
        [Problem::StateHead { .. }]
    ));
    assert!(
        report
            .render()
            .contains("the head in the user state directory")
    );
}

#[test]
fn partial_lines_are_a_note_not_tampering() {
    let fixture = Fixture::new();
    fixture.append(1);
    let mut bytes = fs::read(fixture.record_path()).unwrap();
    bytes.extend_from_slice(b"{\"fie");
    fs::write(fixture.record_path(), &bytes).unwrap();
    let report = fixture.verify(&[]);
    assert!(!report.tampered(), "{}", report.render());
    assert!(!report.partial_lines);
    fixture.append(1);
    let report = fixture.verify(&[]);
    assert!(report.partial_lines);
    assert!(!report.tampered());
    assert!(
        report
            .render()
            .contains("holds partial lines that a crash left")
    );
}

#[test]
fn without_a_record_only_heads_given_by_hand_fail() {
    let fixture = Fixture::new();
    fixture.commit_with_trailer(&other_chain(2).trailer());
    let report = fixture.verify(&[]);
    assert!(!report.tampered(), "{}", report.render());
    assert_eq!(report.other_chains, 1);
    let text = report.render();
    assert!(text.starts_with("Record .malefica/runtime/evidence.jsonl: no verified entries"));
    assert!(text.ends_with("Result: nothing to verify, because there is no record yet.\n"));
    assert!(fixture.verify(&[other_chain(0)]).tampered());
    assert_eq!(anchor(&fixture.record()).unwrap(), None);
}

#[test]
fn anchor_refuses_a_record_that_does_not_verify() {
    let fixture = Fixture::new();
    fixture.append(2);
    let lines = fixture.lines();
    fixture.write_lines(&lines[..2]);
    assert!(matches!(
        anchor(&fixture.record()),
        Err(RecordError::HeadMismatch { .. })
    ));
}

#[test]
fn failures_to_read_are_errors_not_reports() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.record_path()).unwrap();
    assert!(matches!(
        verify(
            fixture.repo.path(),
            &fixture.fs,
            &fixture.state,
            &[],
            hermetic_git
        ),
        Err(VerifyError::Fs(FsError::NotRegular { .. }))
    ));
    let fixture = Fixture::new();
    fixture.append(1);
    assert!(matches!(
        verify(
            fixture.repo.path(),
            &fixture.fs,
            &fixture.state,
            &[],
            || { Command::new("malefica-no-such-git") }
        ),
        Err(VerifyError::Trailer(_))
    ));
    fs::create_dir_all(fixture.repo.path().join(PARTIAL_PATH)).unwrap();
    assert!(matches!(
        fixture_verify_result(&fixture),
        Err(VerifyError::Fs(FsError::NotRegular { .. }))
    ));
    let runtime = fixture.repo.path().join(RUNTIME_DIR);
    assert!(runtime.is_dir());
}

fn fixture_verify_result(fixture: &Fixture) -> Result<VerifyReport, VerifyError> {
    verify(
        fixture.repo.path(),
        &fixture.fs,
        &fixture.state,
        &[],
        hermetic_git,
    )
}
