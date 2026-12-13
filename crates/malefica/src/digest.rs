//! SHA-256 digests and lowercase hexadecimal for receipts, the tamper checks, and the
//! evidence record.

use sha2::{Digest, Sha256};

/// Lowercase hexadecimal digits, indexed by a 4-bit value.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Returns the SHA-256 digest of `bytes` as 64 lowercase hexadecimal characters.
pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Returns `bytes` as lowercase hexadecimal, two characters per byte.
pub fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_digests_match_published_vectors() {
        // FIPS 180-2 test vectors for the empty string and "abc".
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn digests_cover_exact_bytes() {
        assert_ne!(sha256("é".as_bytes()), sha256("é\n".as_bytes()));
        assert_ne!(sha256(b"a"), sha256(b"A"));
    }
}

#[cfg(test)]
#[path = "digest_prop_tests.rs"]
mod prop_tests;
