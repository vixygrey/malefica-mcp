//! Property tests for [`covering_run`]: against a direct model of the evidence-record
//! decision's rule, it picks the latest passing run whose content matches, and never a
//! run that does not.
use std::collections::BTreeMap;
use std::convert::Infallible;

use proptest::prelude::*;

use super::*;
use crate::record_entry::{Context, GateExpectation, GateReceipt, Stamp};
use crate::record_hash::Sha256Digest;

const PATHS: [&str; 4] = ["a.rs", "b.rs", "c.rs", "d.rs"];

/// Content as each path's ID letter, or `None` when the path is absent.
type Content = BTreeMap<String, Option<char>>;

fn content() -> impl Strategy<Value = Content> {
    prop::collection::btree_map(
        prop::sample::select(PATHS.to_vec()).prop_map(str::to_string),
        proptest::option::of(prop::sample::select(vec!['a', 'b'])),
        0..4,
    )
}

#[derive(Debug, Clone)]
struct Run {
    kind: u8,
    passed: bool,
    held_still: bool,
    head: Option<u8>,
    tested: Content,
}

fn run() -> impl Strategy<Value = Run> {
    (
        0_u8..4,
        any::<bool>(),
        any::<bool>(),
        proptest::option::of(0_u8..2),
        content(),
    )
        .prop_map(|(kind, passed, held_still, head, tested)| Run {
            kind,
            passed,
            held_still,
            head,
            tested,
        })
}

/// Each `HEAD` tree: tree 0 holds every path as `a`, tree 1 holds every path as `b`
/// except `d.rs`.
fn head_content(head: u8, path: &str) -> Option<char> {
    match head {
        0 => Some('a'),
        _ => (path != "d.rs").then_some('b'),
    }
}

fn object(letter: char) -> ObjectId {
    let digit = if letter == 'a' { '1' } else { '2' };
    ObjectId::parse(&digit.to_string().repeat(40)).unwrap()
}

fn head_id(head: u8) -> ObjectId {
    ObjectId::parse(&format!("{head}").repeat(40)).unwrap()
}

fn to_entry(seq: u64, run: &Run) -> RecordEntry {
    let receipt = |status| GateReceipt {
        name: "t".to_string(),
        status,
        expectation: GateExpectation::Zero,
        exit_code: None,
        duration_ms: 0,
        waited_ms: 0,
        command: Sha256Digest::parse(&"c".repeat(64)).unwrap(),
    };
    let status = if run.passed {
        GateStatus::Pass
    } else {
        GateStatus::Failure
    };
    let tested: Vec<TestedFile> = run
        .tested
        .iter()
        .map(|(path, letter)| TestedFile {
            path: path.clone(),
            blob: letter.map(object),
        })
        .collect();
    let changed = if run.held_still {
        Vec::new()
    } else {
        vec!["a.rs".to_string()]
    };
    let head = run.head.map(head_id);
    let body = match run.kind {
        0 => Body::TddStep {
            step: TddStep::Red,
            key: "k".to_string(),
            files: Vec::new(),
            receipt: receipt(status),
            test_file: None,
            selector: None,
            markers: Vec::new(),
            head,
            tested_start: tested.clone(),
            tested_end: tested,
            changed,
        },
        1 | 2 => Body::TddStep {
            step: if run.kind == 1 {
                TddStep::Green
            } else {
                TddStep::Refactor
            },
            key: "k".to_string(),
            files: Vec::new(),
            receipt: receipt(status),
            test_file: None,
            selector: None,
            markers: Vec::new(),
            head,
            tested_start: tested.clone(),
            tested_end: tested,
            changed,
        },
        _ => Body::VerifyGate {
            receipts: vec![receipt(GateStatus::Pass), receipt(status)],
            head,
            tested_start: tested.clone(),
            tested_end: tested,
            changed,
        },
    };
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

/// The model: a run passes when it is green, refactor, or verify, passed, and held
/// still; it covers when, for each committed path, its tested content, or else its
/// head tree, gives the committed letter.
fn model(runs: &[Run], committed: &Content) -> Option<u64> {
    let seqs = 1_u64..;
    let covering: Vec<u64> = seqs
        .zip(runs)
        .filter(|(_, run)| run.kind != 0 && run.passed && run.held_still)
        .filter(|(_, run)| {
            committed.iter().all(|(path, letter)| {
                let observed = match run.tested.get(path) {
                    Some(tested) => *tested,
                    None => run.head.and_then(|head| head_content(head, path)),
                };
                observed == *letter
            })
        })
        .map(|(seq, _)| seq)
        .collect();
    covering.last().copied()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_covering_run_is_the_latest_matching_passing_run(
        runs in prop::collection::vec(run(), 0..6),
        committed in content(),
    ) {
        let entries: Vec<RecordEntry> =
            (1_u64..).zip(&runs).map(|(seq, run)| to_entry(seq, run)).collect();
        let committed_ids: BTreeMap<String, Option<ObjectId>> = committed
            .iter()
            .map(|(path, letter)| (path.clone(), letter.map(object)))
            .collect();
        let head_ids = |head: &ObjectId, paths: &BTreeSet<String>| {
            let head = u8::from(head != &head_id(0));
            Ok::<_, Infallible>(
                paths
                    .iter()
                    .filter_map(|path| head_content(head, path).map(|letter| (path.clone(), object(letter))))
                    .collect(),
            )
        };
        let found = covering_run(&entries, &committed_ids, head_ids).unwrap();
        match model(&runs, &committed) {
            Some(seq) => prop_assert_eq!(found, Coverage::Covered { seq }),
            None => {
                let refused = matches!(found, Coverage::NotCovered { .. });
                prop_assert!(refused, "{:?}", found);
            }
        }
    }
}
