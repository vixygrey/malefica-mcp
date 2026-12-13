//! Property tests for [`super::sha256`] and [`super::hex`]: every digest is 64 lowercase
//! hexadecimal characters that decode to exactly the bytes `sha2` computes for the
//! input, and hex always decodes back to the bytes it encodes.

use proptest::prelude::*;
use sha2::{Digest, Sha256};

use super::{hex, sha256};

/// Decodes lowercase hexadecimal, or returns `None` for any other character.
fn decode_lowercase_hex(text: &str) -> Option<Vec<u8>> {
    let nibble = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    text.as_bytes()
        .chunks(2)
        .map(|pair| match pair {
            [high, low] => Some((nibble(*high)? << 4) | nibble(*low)?),
            _ => None,
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn digest_is_lowercase_hex_of_the_sha256_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let digest = sha256(&bytes);
        prop_assert_eq!(digest.len(), 64);
        let decoded = decode_lowercase_hex(&digest);
        let expected = Sha256::digest(&bytes);
        prop_assert_eq!(decoded.as_deref(), Some(expected.as_slice()));
    }

    #[test]
    fn digest_is_deterministic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
        prop_assert_eq!(sha256(&bytes), sha256(&bytes.clone()));
    }

    #[test]
    fn appending_a_byte_changes_the_digest(bytes in proptest::collection::vec(any::<u8>(), 0..1024), extra in any::<u8>()) {
        let mut longer = bytes.clone();
        longer.push(extra);
        prop_assert_ne!(sha256(&bytes), sha256(&longer));
    }

    #[test]
    fn hex_decodes_back_to_its_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let text = hex(&bytes);
        prop_assert_eq!(text.len(), bytes.len() * 2);
        prop_assert_eq!(decode_lowercase_hex(&text), Some(bytes));
    }
}
