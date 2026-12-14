//! Property tests for redacting environment values from a gate's error output.
//!
//! Values are drawn from `a` and `b` and everything else from `x` and `y`, so every `a`
//! or `b` in the output would be part of a value that leaked, whole or in part.

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn no_part_of_any_value_survives_wherever_the_tail_starts(
        values in proptest::collection::vec("[ab]{1,6}", 1..4),
        pieces in proptest::collection::vec(("[xy]{0,5}", 0usize..4), 0..8),
        start in 0usize..64,
    ) {
        let mut stream = Vec::new();
        for (filler, which) in &pieces {
            stream.extend_from_slice(filler.as_bytes());
            stream.extend_from_slice(values[which % values.len()].as_bytes());
        }
        let start = start.min(stream.len());
        let tail = &stream[start..];
        let values: Vec<&[u8]> = values.iter().map(String::as_bytes).collect();
        let out = redact(tail, start > 0, &values);
        prop_assert!(!out.iter().any(|b| *b == b'a' || *b == b'b'), "{:?}", String::from_utf8_lossy(&out));
    }

    #[test]
    fn everything_else_is_kept_in_order(
        values in proptest::collection::vec("[ab]{1,6}", 1..4),
        pieces in proptest::collection::vec(("[xy]{0,5}", 0usize..4), 0..8),
    ) {
        let mut stream = Vec::new();
        for (filler, which) in &pieces {
            stream.extend_from_slice(filler.as_bytes());
            stream.extend_from_slice(values[which % values.len()].as_bytes());
        }
        let values: Vec<&[u8]> = values.iter().map(String::as_bytes).collect();
        let out = redact(&stream, false, &values);
        let text = String::from_utf8(out).unwrap().replace("[REDACTED_ENV]", "");
        let expected: String = String::from_utf8(stream).unwrap().chars().filter(|c| *c == 'x' || *c == 'y').collect();
        prop_assert_eq!(text, expected);
    }

    #[test]
    fn output_without_values_is_unchanged(tail in proptest::collection::vec(any::<u8>(), 0..200)) {
        prop_assert_eq!(redact(&tail, false, &[]), tail);
    }
}
