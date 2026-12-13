//! Property tests for the strict parts of reading committed settings.

use proptest::prelude::*;

use super::*;

fn hex(len: usize) -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::sample::select(b"0123456789abcdef".to_vec()), len)
        .prop_map(|bytes| String::from_utf8(bytes).unwrap_or_default())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn full_lowercase_ids_are_accepted(id in prop_oneof![hex(40), hex(64)]) {
        prop_assert!(is_full_object_id(&id));
    }

    #[test]
    fn anything_else_is_not_an_id(text in ".{0,80}") {
        let valid = (text.len() == 40 || text.len() == 64)
            && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        prop_assert_eq!(is_full_object_id(&text), valid);
    }

    #[test]
    fn tree_listings_parse_back_to_their_entries(
        entries in proptest::collection::vec(
            (
                prop_oneof![Just("100644"), Just("100755"), Just("120000"), Just("160000")],
                hex(40),
                0u64..1_000_000,
                "[a-z0-9_]{1,8}(/[a-z0-9_]{1,8}){0,2}(\\.toml)?",
            ),
            0..20,
        ),
    ) {
        let mut output = Vec::new();
        let mut expected = Vec::new();
        for (mode, object, size, name) in &entries {
            let kind = if *mode == "160000" { "commit" } else { "blob" };
            let size_text = if kind == "blob" { format!("{size:>7}") } else { "      -".to_string() };
            let path = format!(".malefica/config/{name}");
            output.extend_from_slice(format!("{mode} {kind} {object} {size_text}\t{path}\0").as_bytes());
            expected.push(TreeEntry {
                mode: (*mode).to_string(),
                kind: kind.to_string(),
                object: object.clone(),
                size: (kind == "blob").then_some(*size),
                path,
            });
        }
        prop_assert_eq!(parse_ls_tree(&["ls-tree"], &output).unwrap(), expected);
    }
}
