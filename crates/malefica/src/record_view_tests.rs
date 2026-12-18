//! Tests for reading the record a page at a time.

use proptest::prelude::*;

use super::*;
use crate::record_entry::{Check, Context, Stamp};
use crate::record_hash::Sha256Digest;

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

fn task(seq: u64, key: &str) -> RecordEntry {
    entry(
        seq,
        Body::Task {
            name: format!("task {seq}"),
            key: key.to_string(),
            tracker: None,
            requirements: Vec::new(),
        },
    )
}

fn refused(seq: u64) -> RecordEntry {
    entry(
        seq,
        Body::Refused {
            check: Check::Edit,
            paths: Vec::new(),
            reason: "outside_cycle".to_string(),
        },
    )
}

fn bug(seq: u64) -> RecordEntry {
    entry(
        seq,
        Body::Bug {
            bug: format!("#{seq}"),
            link: None,
            red: 0,
        },
    )
}

fn seqs(page: &Page<'_>) -> Vec<u64> {
    page.entries.iter().map(|entry| entry.seq).collect()
}

fn records(count: u64) -> Vec<RecordEntry> {
    (0..count)
        .map(|seq| match seq % 3 {
            0 => task(seq, if seq % 2 == 0 { "even" } else { "odd" }),
            1 => refused(seq),
            _ => bug(seq),
        })
        .collect()
}

#[test]
fn an_empty_query_reads_the_first_fifty_entries_and_where_to_go_next() {
    let entries = records(120);
    let first = page(&entries, &Query::default()).unwrap();
    assert_eq!(seqs(&first), (0..50).collect::<Vec<_>>());
    assert_eq!(first.next_seq, Some(50));
    let last = page(
        &entries,
        &Query {
            from_seq: Some(100),
            ..Query::default()
        },
    )
    .unwrap();
    assert_eq!(seqs(&last), (100..120).collect::<Vec<_>>());
    assert_eq!(last.next_seq, None);
}

#[test]
fn filters_combine() {
    let entries = records(30);
    let tasks = page(
        &entries,
        &Query {
            kind: Some("task".to_string()),
            key: Some("even".to_string()),
            from_seq: Some(1),
            to_seq: Some(24),
            limit: Some(2),
        },
    )
    .unwrap();
    assert_eq!(seqs(&tasks), vec![6, 12]);
    assert_eq!(tasks.next_seq, Some(18));
}

#[test]
fn a_key_matches_only_entries_that_carry_one() {
    let entries = vec![task(0, "1"), refused(1), bug(2), task(3, "2")];
    let keyed = page(
        &entries,
        &Query {
            key: Some("1".to_string()),
            ..Query::default()
        },
    )
    .unwrap();
    assert_eq!(seqs(&keyed), vec![0]);
}

#[test]
fn an_unknown_kind_lists_the_kinds() {
    let error = page(
        &records(3),
        &Query {
            kind: Some("charge".to_string()),
            ..Query::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        error,
        QueryError::Kind {
            kind: "charge".to_string()
        }
    );
    assert!(
        error.to_string().ends_with(
            "use one of opened, tdd_step, verify_gate, refused, task, bug, trusted, detected"
        ),
        "{error}"
    );
}

#[test]
fn a_limit_out_of_range_or_a_reversed_range_is_refused() {
    let entries = records(3);
    for limit in [0, MAX_LIMIT + 1] {
        let query = Query {
            limit: Some(limit),
            ..Query::default()
        };
        assert_eq!(page(&entries, &query).unwrap_err(), QueryError::Limit);
    }
    let largest = Query {
        limit: Some(MAX_LIMIT),
        ..Query::default()
    };
    assert!(page(&entries, &largest).is_ok());
    let reversed = Query {
        from_seq: Some(2),
        to_seq: Some(1),
        ..Query::default()
    };
    assert_eq!(page(&entries, &reversed).unwrap_err(), QueryError::Range);
}

#[test]
fn every_kind_a_body_writes_can_be_filtered_on() {
    let bodies = [
        task(0, "k").body,
        refused(1).body,
        bug(2).body,
        Body::Detected {
            verify: Vec::new(),
            test: None,
        },
    ];
    for body in &bodies {
        assert!(KINDS.contains(&body.kind()), "{}", body.kind());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Following `next_seq` from the first page reads every matching entry exactly
    /// once, in order, with no page larger than the limit.
    #[test]
    fn paging_reads_each_matching_entry_once_in_order(
        count in 0..400u64,
        limit in 1..=MAX_LIMIT,
        kind in prop_oneof![Just(None), Just(Some("task")), Just(Some("bug"))],
    ) {
        let entries = records(count);
        let mut query = Query {
            kind: kind.map(str::to_string),
            limit: Some(limit),
            ..Query::default()
        };
        let mut read = Vec::new();
        loop {
            let page = page(&entries, &query).unwrap();
            prop_assert!(page.entries.len() <= limit);
            read.extend(seqs(&page));
            match page.next_seq {
                Some(next) => query.from_seq = Some(next),
                None => break,
            }
        }
        let expected: Vec<u64> = entries
            .iter()
            .filter(|entry| kind.is_none_or(|kind| entry.body.kind() == kind))
            .map(|entry| entry.seq)
            .collect();
        prop_assert_eq!(read, expected);
    }
}
