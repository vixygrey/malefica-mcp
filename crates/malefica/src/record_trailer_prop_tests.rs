//! Property tests for trailer values: every head reads back from its value, and a
//! value has exactly one spelling.
use proptest::prelude::*;

use super::*;

fn head() -> impl Strategy<Value = Head> {
    ("[0-9a-f]{32}", any::<u64>(), "[0-9a-f]{64}").prop_map(|(chain, seq, hash)| Head {
        chain: ChainId::parse(&chain).unwrap(),
        seq,
        hash: Sha256Digest::parse(&hash).unwrap(),
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn every_head_reads_back_from_its_value(head in head()) {
        prop_assert_eq!(Head::from_value(&head.to_value()), Some(head.clone()));
        let trailer = head.trailer();
        let value = trailer.strip_prefix("Malefica-Record: ").unwrap();
        prop_assert_eq!(Head::from_value(value), Some(head));
    }

    #[test]
    fn a_value_reads_only_in_its_one_spelling(head in head(), text in "[ -~]{0,120}") {
        if let Some(read) = Head::from_value(&text) {
            prop_assert_eq!(read.to_value(), text);
        }
        let padded = format!("{} ", head.to_value());
        prop_assert_eq!(Head::from_value(&padded), None);
    }
}
