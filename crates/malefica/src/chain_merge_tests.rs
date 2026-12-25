//! Tests for merging slices, with a real record. The record and slice helpers are
//! the slice tests'.

use super::*;
use crate::rules_config::Evidence;
use crate::slice::tests::*;
use crate::slice::*;

// ---------------------------------------------------------------------------
// Merging
// ---------------------------------------------------------------------------

#[test]
fn overlapping_slices_merge_with_the_disclosed_copy_winning() {
    let (_project, entries) =
        record_of(&[red("invoice", &["src/a.rs"]), red("report", &["src/b.rs"])]);
    let evidence = Evidence::default();
    let a = only(slices_of(&entries, 0, &published(&["src/a.rs"]), &evidence));
    let b = only(slices_of(&entries, 1, &published(&["src/b.rs"]), &evidence));
    let merged = merge([&a, &b]).unwrap();
    let chain = &merged[&a.header().chain];
    assert_eq!(chain.entries.len(), 3);
    assert!(chain.entries.values().all(|entry| !is_stub(entry)));
    for (seq, entry) in &chain.entries {
        let (stored, _) = &entries[usize::try_from(*seq).unwrap()];
        assert_eq!(entry.hash(), stored.hash());
    }
    assert_eq!(merge([&b, &a]).unwrap(), merged);
}

#[test]
fn slices_with_gaps_merge_and_disagreeing_copies_do_not() {
    let (_project, entries) = record_of(&[
        verify(&["src/a.rs"]),
        verify(&["src/a.rs"]),
        verify(&["src/a.rs"]),
    ]);
    let evidence = Evidence::default();
    let paths = published(&["src/a.rs"]);
    let all = only(slices_of(&entries, 0, &paths, &evidence));
    let early = Slice {
        header: Header {
            to: 1,
            ..all.header().clone()
        },
        entries: all.entries()[..2].to_vec(),
    };
    let late = Slice {
        header: Header {
            from: 3,
            ..all.header().clone()
        },
        entries: all.entries()[3..].to_vec(),
    };
    let merged = merge([&early, &late]).unwrap();
    let keys: Vec<u64> = merged[&all.header().chain]
        .entries
        .keys()
        .copied()
        .collect();
    assert_eq!(keys, [0, 1, 3]);

    let (_other, rewritten) = record_of(&[verify(&["src/a.rs"])]);
    let mut forged = only(slices_of(&rewritten, 0, &paths, &evidence));
    forged.header.chain = all.header().chain.clone();
    forged.header.root = all.header().root.clone();
    let error = merge([&all, &forged]).unwrap_err().to_string();
    assert!(error.contains("disagree"), "{error}");

    let mut elsewhere = early.clone();
    elsewhere.header.root = Some(id('7'));
    assert!(matches!(
        merge([&early, &elsewhere]),
        Err(SliceError::Root { .. })
    ));
}

#[test]
fn neighbouring_entries_from_different_slices_must_chain() {
    let (_project, entries) = record_of(&[verify(&["src/a.rs"]), verify(&["src/a.rs"])]);
    let paths = published(&["src/a.rs"]);
    let all = only(slices_of(&entries, 0, &paths, &Evidence::default()));
    let (_other, other_entries) = record_of(&[verify(&["src/a.rs"]), verify(&["src/a.rs"])]);
    let other = only(slices_of(&other_entries, 0, &paths, &Evidence::default()));
    let first = Slice {
        header: Header {
            to: 1,
            ..all.header().clone()
        },
        entries: all.entries()[..2].to_vec(),
    };
    let second = Slice {
        header: Header {
            from: 2,
            ..all.header().clone()
        },
        entries: other.entries()[2..].to_vec(),
    };
    let error = merge([&first, &second]).unwrap_err().to_string();
    assert!(
        error.contains("does not point to the entry before it"),
        "{error}"
    );
}
