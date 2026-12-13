//! Property tests for the record's hashing: sealed chains verify, any edit is
//! detected, and hiding fields never breaks verification.
use proptest::prelude::*;
use serde_json::json;

use super::*;

/// A field name that follows the naming rule.
fn name() -> impl Strategy<Value = String> {
    ("[a-z][a-z0-9_]{0,10}", proptest::option::of(0_u32..40)).prop_map(|(base, position)| {
        match position {
            Some(position) => format!("{base}.{position}"),
            None => base,
        }
    })
}

/// A record value: safe integers, strings, booleans, null, and nested lists and maps.
fn value() -> impl Strategy<Value = Value> {
    let safe = i64::try_from(MAX_SAFE_INTEGER).unwrap_or(i64::MAX);
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        (-safe..=safe).prop_map(|number| json!(number)),
        any::<String>().prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            prop::collection::btree_map(any::<String>(), inner, 0..4)
                .prop_map(|members| Value::Object(members.into_iter().collect())),
        ]
    })
}

fn fields() -> impl Strategy<Value = BTreeMap<String, Value>> {
    prop::collection::btree_map(name(), value(), 1..6)
}

fn salts() -> impl Strategy<Value = Vec<[u8; SALT_BYTES]>> {
    prop::collection::vec(any::<[u8; SALT_BYTES]>(), 6)
}

/// Seals a chain of entries, one per field map, taking salts from `salts` in turn.
fn seal_chain(maps: Vec<BTreeMap<String, Value>>, salts: &[[u8; SALT_BYTES]]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut next = salts.iter().cycle();
    for (seq, values) in (0_u64..).zip(maps) {
        let prev = entries.last().map(|entry| entry.hash().clone());
        let entry = Entry::seal(seq, prev, values, || {
            next.next()
                .map(|bytes| Salt::from_bytes(*bytes))
                .ok_or("no salts")
        })
        .unwrap();
        entries.push(entry);
    }
    entries
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn sealed_chains_verify_and_read_back_from_their_lines(
        maps in prop::collection::vec(fields(), 1..5),
        salts in salts(),
    ) {
        let entries = seal_chain(maps, &salts);
        let last = verify_chain(&entries, ChainStart::Genesis).unwrap();
        prop_assert_eq!(last, entries.last().map(Entry::link));
        for entry in &entries {
            let line = entry.to_line().unwrap();
            prop_assert!(!line.contains('\n'));
            prop_assert_eq!(&Entry::from_line(&line).unwrap(), entry);
        }
    }

    #[test]
    fn changing_any_field_value_is_detected(
        values in fields(),
        salts in salts(),
        pick in any::<prop::sample::Index>(),
        replacement in value(),
    ) {
        let entry = seal_chain(vec![values], &salts).remove(0);
        let names: Vec<String> = entry.fields().keys().cloned().collect();
        let name = pick.get(&names);
        prop_assume!(entry.value(name) != Some(&replacement));
        let mut forged = entry.clone();
        if let Some(Field::Disclosed { value, .. }) = forged.fields.get_mut(name) {
            *value = replacement;
        }
        prop_assert_eq!(forged.verify(), Err(ChainError::Hash { seq: 0 }));
    }

    #[test]
    fn changing_any_byte_of_a_line_is_detected(
        values in fields(),
        salts in salts(),
        at in any::<prop::sample::Index>(),
        byte in 0x20_u8..0x7f,
    ) {
        let entry = seal_chain(vec![values], &salts).remove(0);
        let line = entry.to_line().unwrap();
        let mut bytes = line.clone().into_bytes();
        let index = at.index(bytes.len());
        prop_assume!(bytes[index] != byte && bytes[index].is_ascii());
        bytes[index] = byte;
        // A change can break UTF-8 only next to multi-byte characters, which the
        // assumption above leaves alone.
        let edited = String::from_utf8(bytes).unwrap();
        let detected = Entry::from_line(&edited).map_or(true, |read| read.verify().is_err());
        prop_assert!(detected, "{} -> {}", line, edited);
    }

    #[test]
    fn hiding_any_fields_keeps_the_entry_verifiable(
        values in fields(),
        salts in salts(),
        hide in prop::collection::vec(any::<bool>(), 6),
    ) {
        let mut entry = seal_chain(vec![values], &salts).remove(0);
        let hash = entry.hash().clone();
        let names: Vec<String> = entry.fields().keys().cloned().collect();
        for (name, hidden) in names.iter().zip(&hide) {
            if *hidden {
                entry.hide(name).unwrap();
                prop_assert_eq!(entry.value(name), None);
            }
        }
        prop_assert_eq!(entry.hash(), &hash);
        entry.verify().unwrap();
        let read = Entry::from_line(&entry.to_line().unwrap()).unwrap();
        prop_assert_eq!(&read, &entry);
        read.verify().unwrap();
    }

    #[test]
    fn removing_or_swapping_entries_breaks_the_chain(
        maps in prop::collection::vec(fields(), 3..6),
        salts in salts(),
        first in any::<prop::sample::Index>(),
        second in any::<prop::sample::Index>(),
    ) {
        let entries = seal_chain(maps, &salts);
        let removed = first.index(entries.len() - 1);
        let mut shorter = entries.clone();
        shorter.remove(removed);
        prop_assert!(verify_chain(&shorter, ChainStart::Genesis).is_err());
        let (left, right) = (first.index(entries.len()), second.index(entries.len()));
        prop_assume!(left != right);
        let mut swapped = entries.clone();
        swapped.swap(left, right);
        prop_assert!(verify_chain(&swapped, ChainStart::Genesis).is_err());
    }

    #[test]
    fn different_salts_give_different_digests(
        name in name(),
        value in value(),
        left in any::<[u8; SALT_BYTES]>(),
        right in any::<[u8; SALT_BYTES]>(),
    ) {
        prop_assume!(left != right);
        prop_assert_ne!(
            field_digest(Salt::from_bytes(left), &name, &value).unwrap(),
            field_digest(Salt::from_bytes(right), &name, &value).unwrap()
        );
    }

    #[test]
    fn integers_outside_the_safe_range_are_refused(excess in 1_u64..=u64::MAX - MAX_SAFE_INTEGER) {
        let number = MAX_SAFE_INTEGER + excess;
        let refused = matches!(
            check_value("n", &json!(number)),
            Err(EncodingError::Number { .. })
        );
        prop_assert!(refused);
    }
}
