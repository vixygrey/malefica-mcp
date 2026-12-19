//! Property tests for slices: nothing about an unpublished path ever appears, every
//! slice reads back as written and verifies against the record, any change to an
//! entry line is refused, and merging is independent of order.

use proptest::prelude::*;

use super::*;
use crate::record_entry::{Context, GateExpectation, GateStatus, Stamp, to_fields};
use crate::record_hash::Salt;

/// Paths a slice may disclose, and paths it must never show. Each unpublished path
/// holds a marker no published value contains, and its blob is all `9`s.
const PUBLISHED: [&str; 3] = ["src/a.rs", "src/b.rs", "tests/a.rs"];
const UNPUBLISHED: [&str; 3] = ["scratch/zq1.rs", "zq2.txt", "src/zq3/x.rs"];
const UNPUBLISHED_BLOB: &str = "9999999999999999999999999999999999999999";

fn blob_of(path: &str) -> ObjectId {
    let letter = if UNPUBLISHED.contains(&path) {
        '9'
    } else {
        'a'
    };
    ObjectId::parse(&letter.to_string().repeat(40)).unwrap()
}

fn path() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        proptest::sample::select(&PUBLISHED[..]),
        proptest::sample::select(&UNPUBLISHED[..]),
    ]
}

fn paths() -> impl Strategy<Value = Vec<&'static str>> {
    proptest::collection::btree_set(path(), 0..4).prop_map(|set| set.into_iter().collect())
}

fn tested(paths: &[&str]) -> Vec<TestedFile> {
    paths
        .iter()
        .map(|path| TestedFile {
            path: (*path).to_string(),
            blob: Some(blob_of(path)),
        })
        .collect()
}

fn receipt() -> GateReceipt {
    GateReceipt {
        name: "test".to_string(),
        status: GateStatus::Pass,
        expectation: GateExpectation::Zero,
        exit_code: Some(0),
        duration_ms: 1,
        waited_ms: 0,
        command: Sha256Digest::parse(&"e".repeat(64)).unwrap(),
    }
}

fn body() -> impl Strategy<Value = Body> {
    prop_oneof![
        (paths(), path(), proptest::sample::select(&["a", "b"][..])).prop_map(
            |(paths, test, key)| {
                Body::TddStep {
                    step: TddStep::Red,
                    key: key.to_string(),
                    files: vec![test.to_string(), "src/**".to_string()],
                    receipt: receipt(),
                    test_file: Some(Box::new(TestFileEvidence::compare(
                        test,
                        &"0".repeat(64),
                        Some(3),
                        None,
                    ))),
                    selector: Some(Box::new(RedSelector::of(test, None, blob_of(test), 3))),
                    markers: vec![MarkerCount {
                        path: test.to_string(),
                        count: 1,
                    }],
                    head: Some(ObjectId::parse(&"f".repeat(40)).unwrap()),
                    tested_start: tested(&paths),
                    tested_end: tested(&paths),
                    changed: paths.iter().map(|path| (*path).to_string()).collect(),
                }
            }
        ),
        paths().prop_map(|paths| Body::VerifyGate {
            receipts: vec![receipt()],
            head: None,
            tested_start: tested(&paths),
            tested_end: tested(&paths),
            changed: Vec::new(),
        }),
        paths().prop_map(|paths| Body::Refused {
            check: Check::Edit,
            paths: paths.iter().map(|path| (*path).to_string()).collect(),
            reason: "outside_cycle".to_string(),
        }),
        proptest::sample::select(&["a", "b"][..]).prop_map(|key| Body::Task {
            name: "task".to_string(),
            key: key.to_string(),
            tracker: None,
            requirements: Vec::new(),
        }),
        (0..6u64).prop_map(|red| Body::Bug {
            bug: "#1".to_string(),
            link: None,
            red,
        }),
    ]
}

/// A record of `bodies` after an `opened` entry, built in memory as the store builds
/// one.
fn record(bodies: &[Body]) -> Vec<(Entry, RecordEntry)> {
    let context = Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: None,
    };
    let opened = Body::Opened {
        chain: ChainId::parse(&"1".repeat(32)).unwrap(),
        runtime: "0.0.0".to_string(),
        root: Some(ObjectId::parse(&"2".repeat(40)).unwrap()),
    };
    let stamp = Stamp::at(jiff::Timestamp::from_second(1_800_000_000).unwrap());
    let mut entries: Vec<(Entry, RecordEntry)> = Vec::new();
    for (seq, body) in std::iter::once(&opened).chain(bodies).enumerate() {
        let seq = seq as u64;
        let prev = entries.last().map(|(entry, _)| entry.hash().clone());
        let fields = to_fields(&stamp, &context, body).unwrap();
        let entry = Entry::seal(seq, prev, fields, || {
            Ok::<_, std::convert::Infallible>(Salt::random().unwrap())
        })
        .unwrap();
        let typed = RecordEntry {
            seq,
            hash: entry.hash().clone(),
            stamp: stamp.clone(),
            context: context.clone(),
            body: body.clone(),
        };
        entries.push((entry, typed));
    }
    entries
}

fn evidence() -> impl Strategy<Value = Evidence> {
    (
        prop_oneof![Just(Time::Date), Just(Time::Full), Just(Time::None)],
        prop_oneof![Just(Refusals::Reasons), Just(Refusals::CheckOnly)],
    )
        .prop_map(|(time, refusals)| Evidence {
            time,
            refusals,
            ..Evidence::default()
        })
}

fn slice(entries: &[(Entry, RecordEntry)], from: u64, evidence: &Evidence) -> Vec<Slice> {
    let published: BTreeSet<String> = PUBLISHED.iter().map(|path| (*path).to_string()).collect();
    cut(
        entries,
        &Cut {
            from,
            config: None,
            published: &published,
            history: &BTreeSet::new(),
            evidence,
        },
    )
    .unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The privacy rule (the evidence-slices decision, the slice-disclosure decision):
    /// no path, name, or blob ID of an unpublished file appears anywhere in a slice.
    #[test]
    fn nothing_about_an_unpublished_path_appears_in_a_slice(
        bodies in proptest::collection::vec(body(), 1..12),
        evidence in evidence(),
    ) {
        let entries = record(&bodies);
        for slice in slice(&entries, 0, &evidence) {
            let text = String::from_utf8(slice.to_bytes().unwrap()).unwrap();
            prop_assert!(!text.contains("zq"), "{}", text);
            prop_assert!(!text.contains(UNPUBLISHED_BLOB), "{}", text);
        }
    }

    /// Every slice reads back as written, holds the record's hashes, and merges into a
    /// chain that verifies.
    #[test]
    fn a_slice_reads_back_and_matches_the_record(
        bodies in proptest::collection::vec(body(), 1..12),
        evidence in evidence(),
        from in 0..4u64,
    ) {
        let entries = record(&bodies);
        let slices = slice(&entries, from.min(entries.len() as u64), &evidence);
        for slice in &slices {
            let read = parse(&slice.file_name(), &slice.to_bytes().unwrap()).unwrap();
            prop_assert_eq!(&read, slice);
            for entry in slice.entries() {
                let (stored, _) = &entries[usize::try_from(entry.seq()).unwrap()];
                prop_assert_eq!(entry.hash(), stored.hash());
            }
        }
        let merged = merge(&slices).unwrap();
        if let Some(chain) = merged.values().next() {
            let entries: Vec<Entry> = chain.entries.values().cloned().collect();
            prop_assert!(verify_chain(&entries, ChainStart::Anywhere).is_ok());
        }
    }

    /// A tamper check: changing any byte of any entry line makes the slice unreadable.
    #[test]
    fn any_change_to_an_entry_line_is_refused(
        bodies in proptest::collection::vec(body(), 1..6),
        position in any::<proptest::sample::Index>(),
        replacement in any::<u8>(),
    ) {
        let entries = record(&bodies);
        let slice = slice(&entries, 0, &Evidence::default()).remove(0);
        let mut bytes = slice.to_bytes().unwrap();
        let header_end = bytes.iter().position(|byte| *byte == b'\n').unwrap() + 1;
        let body = bytes.len() - 1 - header_end;
        let index = header_end + position.index(body);
        prop_assume!(bytes[index] != replacement);
        bytes[index] = replacement;
        prop_assert!(parse(&slice.file_name(), &bytes).is_err());
    }

    /// Merging slices that overlap gives the same result in any order, and discloses
    /// every field any of them discloses.
    #[test]
    fn merging_is_independent_of_order(
        bodies in proptest::collection::vec(body(), 2..10),
        split in 1..8u64,
        evidence in evidence(),
    ) {
        let entries = record(&bodies);
        let whole = slice(&entries, 0, &evidence);
        let tail = slice(&entries, split.min(entries.len() as u64 - 1), &evidence);
        let forward = merge(whole.iter().chain(&tail)).unwrap();
        let backward = merge(tail.iter().chain(&whole)).unwrap();
        prop_assert_eq!(&forward, &backward);
        let merged = forward.values().next().unwrap();
        for entry in &whole[0].entries {
            let held = &merged.entries[&entry.seq()];
            for (name, field) in entry.fields() {
                if matches!(field, Field::Disclosed { .. }) {
                    let disclosed = matches!(held.fields()[name], Field::Disclosed { .. });
                    prop_assert!(disclosed, "{}", name);
                }
            }
        }
    }
}
