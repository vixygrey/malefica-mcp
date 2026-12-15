//! Tests for finding the run that covers a commit, a key's TDD state, and tree IDs.
use std::cell::Cell;
use std::convert::Infallible;

use super::*;
use crate::record_entry::{Context, GateExpectation, GateReceipt, Stamp};
use crate::record_hash::Sha256Digest;
use crate::test_git::{committed_repo, git, git_output, hermetic_git, write};

/// A distinct object ID for each letter.
fn id(letter: char) -> ObjectId {
    ObjectId::parse(&format!("{:02x}", u32::from(letter)).repeat(20)).unwrap()
}

fn receipt(status: GateStatus) -> GateReceipt {
    GateReceipt {
        name: "test".to_string(),
        status,
        expectation: GateExpectation::Zero,
        exit_code: Some(0),
        duration_ms: 1,
        waited_ms: 0,
        command: Sha256Digest::parse(&"c".repeat(64)).unwrap(),
    }
}

fn tested(files: &[(&str, Option<char>)]) -> Vec<TestedFile> {
    files
        .iter()
        .map(|(path, blob)| TestedFile {
            path: (*path).to_string(),
            blob: blob.map(id),
        })
        .collect()
}

fn entry(seq: u64, body: Body) -> RecordEntry {
    RecordEntry {
        seq,
        hash: Sha256Digest::parse(&"0".repeat(64)).unwrap(),
        stamp: Stamp::now(),
        context: Context {
            config: None,
            commands: None,
            base: None,
            session: None,
            client: None,
        },
        body,
    }
}

fn step(
    seq: u64,
    step: TddStep,
    status: GateStatus,
    files: &[(&str, Option<char>)],
) -> RecordEntry {
    entry(
        seq,
        Body::TddStep {
            step,
            key: "record".to_string(),
            files: vec!["src/a.rs".to_string()],
            receipt: receipt(status),
            test_file: None,
            selector: None,
            markers: Vec::new(),
            head: Some(id('h')),
            tested_start: tested(files),
            tested_end: tested(files),
            changed: Vec::new(),
        },
    )
}

fn verify(seq: u64, statuses: &[GateStatus], files: &[(&str, Option<char>)]) -> RecordEntry {
    entry(
        seq,
        Body::VerifyGate {
            receipts: statuses.iter().map(|status| receipt(*status)).collect(),
            head: Some(id('h')),
            tested_start: tested(files),
            tested_end: tested(files),
            changed: Vec::new(),
        },
    )
}

fn committed(files: &[(&str, Option<char>)]) -> BTreeMap<String, Option<ObjectId>> {
    files
        .iter()
        .map(|(path, blob)| ((*path).to_string(), blob.map(id)))
        .collect()
}

/// A `HEAD` tree that holds `src/same.rs` as `s`, counting lookups.
fn head_tree(
    calls: &Cell<usize>,
) -> impl FnMut(&ObjectId, &BTreeSet<String>) -> Result<BTreeMap<String, ObjectId>, Infallible> + '_
{
    move |_, paths| {
        calls.set(calls.get() + 1);
        Ok(paths
            .iter()
            .filter(|path| *path == "src/same.rs")
            .map(|path| (path.clone(), id('s')))
            .collect())
    }
}

fn cover(entries: &[RecordEntry], files: &[(&str, Option<char>)]) -> Coverage {
    let calls = Cell::new(0);
    covering_run(entries, &committed(files), head_tree(&calls)).unwrap()
}

#[test]
fn a_green_run_with_the_committed_content_covers_it() {
    let entries = [step(
        1,
        TddStep::Green,
        GateStatus::Pass,
        &[("src/a.rs", Some('a'))],
    )];
    assert_eq!(
        cover(&entries, &[("src/a.rs", Some('a'))]),
        Coverage::Covered { seq: 1 }
    );
}

#[test]
fn content_edited_after_the_run_is_not_covered() {
    let entries = [step(
        1,
        TddStep::Refactor,
        GateStatus::Pass,
        &[("src/a.rs", Some('a'))],
    )];
    assert_eq!(
        cover(
            &entries,
            &[("src/a.rs", Some('b')), ("src/same.rs", Some('s'))]
        ),
        Coverage::NotCovered {
            latest: Some(Mismatch {
                seq: 1,
                differing: vec!["src/a.rs".to_string()],
            })
        }
    );
}

#[test]
fn files_the_run_did_not_change_come_from_its_head() {
    let entries = [verify(
        2,
        &[GateStatus::Pass, GateStatus::Pass],
        &[("src/a.rs", Some('a'))],
    )];
    assert_eq!(
        cover(
            &entries,
            &[("src/a.rs", Some('a')), ("src/same.rs", Some('s'))]
        ),
        Coverage::Covered { seq: 2 }
    );
    assert_eq!(
        cover(&entries, &[("src/other.rs", Some('o'))]),
        Coverage::NotCovered {
            latest: Some(Mismatch {
                seq: 2,
                differing: vec!["src/other.rs".to_string()],
            })
        }
    );
}

#[test]
fn deletions_match_only_absent_content() {
    let entries = [step(
        1,
        TddStep::Green,
        GateStatus::Pass,
        &[("src/gone.rs", None), ("src/kept.rs", Some('k'))],
    )];
    assert_eq!(
        cover(&entries, &[("src/gone.rs", None), ("src/never.rs", None)]),
        Coverage::Covered { seq: 1 }
    );
    assert!(matches!(
        cover(&entries, &[("src/kept.rs", None)]),
        Coverage::NotCovered { .. }
    ));
    assert!(matches!(
        cover(&entries, &[("src/same.rs", None)]),
        Coverage::NotCovered { .. }
    ));
}

#[test]
fn only_passing_green_refactor_and_verify_runs_count() {
    let files = [("src/a.rs", Some('a'))];
    let mut changed_during = step(5, TddStep::Green, GateStatus::Pass, &files);
    if let Body::TddStep { changed, .. } = &mut changed_during.body {
        changed.push("src/a.rs".to_string());
    }
    let entries = [
        step(1, TddStep::Red, GateStatus::Pass, &files),
        step(2, TddStep::Green, GateStatus::Failure, &files),
        verify(3, &[GateStatus::Pass, GateStatus::Timeout], &files),
        verify(4, &[], &files),
        changed_during,
        entry(
            6,
            Body::Refused {
                check: crate::record_entry::Check::Edit,
                paths: Vec::new(),
                reason: "x".to_string(),
            },
        ),
    ];
    assert_eq!(
        cover(&entries, &files),
        Coverage::NotCovered { latest: None }
    );
}

#[test]
fn an_older_matching_run_covers_when_a_newer_one_does_not() {
    let entries = [
        step(
            1,
            TddStep::Green,
            GateStatus::Pass,
            &[("src/a.rs", Some('a'))],
        ),
        step(
            2,
            TddStep::Refactor,
            GateStatus::Pass,
            &[("src/a.rs", Some('b'))],
        ),
    ];
    assert_eq!(
        cover(&entries, &[("src/a.rs", Some('a'))]),
        Coverage::Covered { seq: 1 }
    );
    assert_eq!(
        cover(&entries, &[("src/a.rs", Some('z'))]),
        Coverage::NotCovered {
            latest: Some(Mismatch {
                seq: 2,
                differing: vec!["src/a.rs".to_string()],
            })
        }
    );
}

#[test]
fn a_cached_head_tree_answers_every_run_on_that_head() {
    // The newest run reads `HEAD` first and needs only `src/a.rs` from it. The older
    // run needs `src/same.rs` from the same tree, which holds it, so its content has
    // the file and does not match a commit that deletes it.
    let entries = [
        step(1, TddStep::Green, GateStatus::Pass, &[]),
        step(
            2,
            TddStep::Green,
            GateStatus::Pass,
            &[("src/same.rs", Some('x'))],
        ),
    ];
    let calls = Cell::new(0);
    let files = committed(&[("src/a.rs", None), ("src/same.rs", None)]);
    let found = covering_run(&entries, &files, head_tree(&calls)).unwrap();
    assert!(matches!(found, Coverage::NotCovered { .. }), "{found:?}");
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_run_before_the_first_commit_has_only_its_tested_content() {
    let mut run = step(
        1,
        TddStep::Green,
        GateStatus::Pass,
        &[("src/a.rs", Some('a'))],
    );
    if let Body::TddStep { head, .. } = &mut run.body {
        *head = None;
    }
    let calls = Cell::new(0);
    let files = committed(&[("src/a.rs", Some('a')), ("src/same.rs", Some('s'))]);
    let found = covering_run(&[run], &files, head_tree(&calls)).unwrap();
    assert!(matches!(found, Coverage::NotCovered { .. }));
    assert_eq!(calls.get(), 0);
}

#[test]
fn each_head_tree_is_read_once() {
    let files = [("src/a.rs", Some('a'))];
    let entries = [
        step(1, TddStep::Green, GateStatus::Pass, &files),
        step(2, TddStep::Green, GateStatus::Pass, &files),
        step(3, TddStep::Green, GateStatus::Pass, &files),
    ];
    let calls = Cell::new(0);
    let wanted = committed(&[("src/other.rs", Some('o'))]);
    covering_run(&entries, &wanted, head_tree(&calls)).unwrap();
    assert_eq!(calls.get(), 1);
    let failing =
        |_: &ObjectId, _: &BTreeSet<String>| Err::<BTreeMap<String, ObjectId>, _>("no git");
    assert_eq!(covering_run(&entries, &wanted, failing), Err("no git"));
    assert_eq!(
        covering_run(&entries, &BTreeMap::new(), failing),
        Ok(Coverage::Covered { seq: 3 })
    );
}

#[test]
fn the_cycle_state_is_the_latest_passing_step_for_the_key() {
    let files = [("src/a.rs", Some('a'))];
    let mut other_key = step(4, TddStep::Refactor, GateStatus::Pass, &files);
    if let Body::TddStep { key, .. } = &mut other_key.body {
        *key = "other".to_string();
    }
    let entries = [
        step(1, TddStep::Red, GateStatus::Pass, &files),
        step(2, TddStep::Green, GateStatus::Pass, &files),
        step(3, TddStep::Refactor, GateStatus::Failure, &files),
        other_key,
    ];
    assert_eq!(
        cycle_state(&entries, "record"),
        Some(CycleState {
            key: "record".to_string(),
            step: TddStep::Green,
            seq: 2,
            files: vec!["src/a.rs".to_string()],
            red: Some(1),
        })
    );
    assert_eq!(
        cycle_state(&entries, "other").map(|state| state.seq),
        Some(4)
    );
    assert_eq!(cycle_state(&entries, "missing"), None);
    assert_eq!(cycle_state(&entries[2..3], "record"), None);
}

#[test]
fn tree_ids_read_the_requested_paths_from_a_commit() {
    let repo = committed_repo(&[
        ("src/a.rs", "fn a() {}\n"),
        ("src/*.rs", "fn star() {}\n"),
        ("with space.rs", "fn s() {}\n"),
    ]);
    let root = repo.path();
    let head = ObjectId::parse(&git_output(root, &["rev-parse", "HEAD"])).unwrap();
    let wanted: BTreeSet<String> = ["src/a.rs", "src/*.rs", "with space.rs", "missing.rs"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let ids = tree_ids(root, &head, &wanted, hermetic_git).unwrap();
    assert_eq!(ids.len(), 3);
    for path in ["src/a.rs", "src/*.rs", "with space.rs"] {
        let expected = git_output(root, &["rev-parse", &format!("HEAD:{path}")]);
        assert_eq!(ids[path].as_str(), expected, "{path}");
    }
}

#[test]
fn tree_ids_give_a_submodule_its_commit() {
    let repo = committed_repo(&[("a.rs", "fn a() {}\n")]);
    let root = repo.path();
    let inner = root.join("inner");
    std::fs::create_dir(&inner).unwrap();
    git(&inner, &["init", "-q", "-b", "main"]);
    write(&inner, "x.rs", "fn x() {}\n");
    git(&inner, &["add", "x.rs"]);
    git(&inner, &["commit", "-q", "-m", "inner"]);
    git(root, &["add", "inner"]);
    git(root, &["commit", "-q", "-m", "add inner"]);
    let head = ObjectId::parse(&git_output(root, &["rev-parse", "HEAD"])).unwrap();
    let wanted = BTreeSet::from(["inner".to_string()]);
    let ids = tree_ids(root, &head, &wanted, hermetic_git).unwrap();
    assert_eq!(
        ids["inner"].as_str(),
        git_output(&inner, &["rev-parse", "HEAD"])
    );
}

#[test]
fn tree_id_failures_are_errors() {
    let repo = committed_repo(&[("a.rs", "fn a() {}\n")]);
    let wanted = BTreeSet::from(["a.rs".to_string()]);
    let unknown = id('1');
    assert!(matches!(
        tree_ids(repo.path(), &unknown, &wanted, hermetic_git),
        Err(ContentError::Git { .. })
    ));
    assert!(matches!(
        tree_ids(repo.path(), &unknown, &wanted, || Command::new(
            "malefica-no-such-git"
        )),
        Err(ContentError::Spawn { .. })
    ));
    for output in [
        "printf 'no tab\\0'",
        "printf '100644 blob nothex\\ta.rs\\0'",
    ] {
        let script = repo.path().join("fake-git");
        std::fs::write(&script, format!("#!/bin/sh\n{output}\n")).unwrap();
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        assert!(
            matches!(
                tree_ids(repo.path(), &unknown, &wanted, || Command::new(&script)),
                Err(ContentError::Git { .. })
            ),
            "{output}"
        );
    }
}

fn keyed(mut entry: RecordEntry, name: &str) -> RecordEntry {
    if let Body::TddStep { key, .. } = &mut entry.body {
        *key = name.to_string();
    }
    entry
}

#[test]
fn a_step_whose_content_changed_does_not_move_the_cycle() {
    let files = [("src/a.rs", Some('a'))];
    let mut changed_red = step(3, TddStep::Red, GateStatus::Pass, &files);
    if let Body::TddStep { changed, .. } = &mut changed_red.body {
        *changed = vec!["tests/a.rs".to_string()];
    }
    let entries = [
        step(1, TddStep::Red, GateStatus::Pass, &files),
        step(2, TddStep::Green, GateStatus::Pass, &files),
        step(3, TddStep::Refactor, GateStatus::Pass, &files),
        changed_red,
    ];
    let state = cycle_state(&entries, "record").unwrap();
    assert_eq!((state.step, state.seq), (TddStep::Refactor, 3));
    assert!(!state.is_open());
    // Before the refactor, the cycle opened by red 1 is open at green.
    let state = cycle_state(&entries[..2], "record").unwrap();
    assert_eq!((state.step, state.red), (TddStep::Green, Some(1)));
    assert!(state.is_open());
    // A cycle at red is opened by that red.
    assert_eq!(cycle_state(&entries[..1], "record").unwrap().red, Some(1));
    // Only a changed red: nothing moved.
    assert_eq!(cycle_state(&entries[3..], "record"), None);
}

#[test]
fn the_red_of_the_current_cycle_is_the_latest_one() {
    let files = [("src/a.rs", Some('a'))];
    let entries = [
        step(1, TddStep::Red, GateStatus::Pass, &files),
        step(2, TddStep::Green, GateStatus::Pass, &files),
        step(3, TddStep::Refactor, GateStatus::Pass, &files),
        step(4, TddStep::Red, GateStatus::Pass, &files),
        step(5, TddStep::Red, GateStatus::Failure, &files),
        step(6, TddStep::Green, GateStatus::Pass, &files),
    ];
    let state = cycle_state(&entries, "record").unwrap();
    assert_eq!(
        (state.step, state.seq, state.red),
        (TddStep::Green, 6, Some(4))
    );
}

#[test]
fn open_cycles_are_those_at_red_or_green_whatever_their_key() {
    let files = [("src/a.rs", Some('a'))];
    let entries = [
        keyed(step(1, TddStep::Red, GateStatus::Pass, &files), "b"),
        keyed(step(2, TddStep::Red, GateStatus::Pass, &files), "a"),
        keyed(step(3, TddStep::Green, GateStatus::Pass, &files), "a"),
        keyed(step(4, TddStep::Red, GateStatus::Pass, &files), "c"),
        keyed(step(5, TddStep::Green, GateStatus::Pass, &files), "c"),
        keyed(step(6, TddStep::Refactor, GateStatus::Pass, &files), "c"),
        keyed(step(7, TddStep::Red, GateStatus::Failure, &files), "d"),
    ];
    let open: Vec<(String, TddStep)> = open_cycles(&entries)
        .into_iter()
        .map(|state| (state.key, state.step))
        .collect();
    assert_eq!(
        open,
        [
            ("a".to_string(), TddStep::Green),
            ("b".to_string(), TddStep::Red)
        ]
    );
    assert!(open_cycles(&[]).is_empty());
}
