//! Property test for merging slices: the result is independent of order.

use proptest::prelude::*;

use super::*;
use crate::record_hash::Field;
use crate::slice::prop_tests::{body, evidence, record, slice};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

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
