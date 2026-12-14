//! Property tests for entry fields: lists of any length round-trip one item per
//! field, and no item can be hidden or dropped without the entry being refused.
use proptest::prelude::*;

use super::*;
use crate::record_hash::Salt;

fn path() -> impl Strategy<Value = String> {
    "[a-z0-9_/.-]{1,24}"
}

fn tested_file() -> impl Strategy<Value = TestedFile> {
    (path(), proptest::option::of("[0-9a-f]{40}")).prop_map(|(path, blob)| TestedFile {
        path,
        blob: blob.and_then(|blob| ObjectId::parse(&blob)),
    })
}

fn refused() -> impl Strategy<Value = Body> {
    (prop::collection::vec(path(), 0..12), "[a-z_]{1,20}").prop_map(|(paths, reason)| {
        Body::Refused {
            check: Check::Edit,
            paths,
            reason,
        }
    })
}

fn verify_gate() -> impl Strategy<Value = Body> {
    (
        prop::collection::vec(tested_file(), 0..12),
        prop::collection::vec(tested_file(), 0..12),
        prop::collection::vec(path(), 0..4),
    )
        .prop_map(|(tested_start, tested_end, changed)| Body::VerifyGate {
            receipts: Vec::new(),
            head: None,
            tested_start,
            tested_end,
            changed,
        })
}

fn context() -> Context {
    Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: None,
    }
}

fn seal(fields: BTreeMap<String, Value>) -> Entry {
    Entry::seal(9, None, fields, || {
        Ok::<_, RandomError>(Salt::from_bytes([3; 16]))
    })
    .unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn lists_round_trip_one_item_per_field(body in prop_oneof![refused(), verify_gate()]) {
        let stamp = Stamp::now();
        let fields = to_fields(&stamp, &context(), &body).unwrap();
        prop_assert!(fields.values().all(|value| !value.is_array()));
        let read = from_fields(&seal(fields)).unwrap();
        prop_assert_eq!(read.body, body);
    }

    #[test]
    fn hiding_or_dropping_any_list_item_is_refused(
        body in verify_gate(),
        pick in any::<prop::sample::Index>(),
    ) {
        let fields = to_fields(&Stamp::now(), &context(), &body).unwrap();
        let items: Vec<String> = fields.keys().filter(|name| name.contains('.')).cloned().collect();
        prop_assume!(!items.is_empty());
        let name = pick.get(&items).clone();

        let mut hidden = seal(fields.clone());
        hidden.hide(&name).unwrap();
        let refused = matches!(from_fields(&hidden), Err(EntryError::Hidden { .. }));
        prop_assert!(refused);

        // Dropping the last item of a list shortens it, which the hash and the chain
        // catch. Dropping any other item leaves a gap, which reading catches here.
        let (base, position) = name.split_once('.').unwrap();
        let last = !fields.contains_key(&format!("{base}.{}", position.parse::<usize>().unwrap() + 1));
        let mut dropped = fields;
        dropped.remove(&name);
        let read = from_fields(&seal(dropped));
        if last {
            prop_assert!(read.is_ok());
        } else {
            let refused = matches!(read, Err(EntryError::List { .. }));
            prop_assert!(refused);
        }
    }
}
