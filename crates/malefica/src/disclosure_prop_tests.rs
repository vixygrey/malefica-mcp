//! Property test for what a slice discloses: nothing about an unpublished path ever
//! appears. The record and slice strategies are the slice property tests'.

use proptest::prelude::*;

use crate::slice::prop_tests::{UNPUBLISHED_BLOB, body, evidence, record, slice};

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
}
