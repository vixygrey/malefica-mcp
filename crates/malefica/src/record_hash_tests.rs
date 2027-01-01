//! Tests for the record's canonical encoding, field digests, entry hashes, and chains.
use serde_json::json;

use super::*;

fn salt(byte: u8) -> Salt {
    Salt::from_bytes([byte; SALT_BYTES])
}

fn values(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_string(), value.clone()))
        .collect()
}

/// Seals an entry with salts 1, 2, 3, ... in field-name order.
fn sealed(seq: u64, prev: Option<Sha256Digest>, pairs: &[(&str, Value)]) -> Entry {
    let mut next = 0;
    Entry::seal(seq, prev, values(pairs), || {
        next += 1;
        Ok::<_, RandomError>(salt(next))
    })
    .unwrap()
}

fn chain(length: u64) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for seq in 0..length {
        let prev = entries.last().map(|entry| entry.hash().clone());
        entries.push(sealed(
            seq,
            prev,
            &[("kind", json!("tdd_step")), ("v", json!(1))],
        ));
    }
    entries
}

/// Replaces the first occurrence of `from` in an entry's line and reads it back.
fn edited(entry: &Entry, from: &str, to: &str) -> Result<Entry, LineError> {
    let line = entry.to_line().unwrap();
    assert!(line.contains(from), "{line} has no {from}");
    Entry::from_line(&line.replacen(from, to, 1))
}

#[test]
fn canonical_json_matches_the_rfc_8785_examples() {
    // RFC 8785, sections 3.2.2 and 3.2.3.
    let example: Value = serde_json::from_str(
        r#"{
          "numbers": [333333333.33333329, 1E30, 4.50, 2e-3, 0.000000000000000000000000001],
          "string": "\u20ac$\u000F\u000aA'\u0042\u0022\u005c\\\"\/",
          "literals": [null, true, false]
        }"#,
    )
    .unwrap();
    assert_eq!(
        canonical(&example).unwrap(),
        "{\"literals\":[null,true,false],\"numbers\":[333333333.3333333,1e+30,4.5,0.002,1e-27],\"string\":\"\u{20ac}$\\u000f\\nA'B\\\"\\\\\\\\\\\"/\"}"
    );
    let sorting: Value = serde_json::from_str(
        r#"{
          "\u20ac": "Euro Sign",
          "\r": "Carriage Return",
          "\ufb33": "Hebrew Letter Dalet With Dagesh",
          "1": "One",
          "\ud83d\ude00": "Emoji: Grinning Face",
          "\u0080": "Control",
          "\u00f6": "Latin Small Letter O With Diaeresis"
        }"#,
    )
    .unwrap();
    assert_eq!(
        canonical(&sorting).unwrap(),
        "{\"\\r\":\"Carriage Return\",\"1\":\"One\",\"\u{80}\":\"Control\",\"\u{f6}\":\"Latin Small Letter O With Diaeresis\",\"\u{20ac}\":\"Euro Sign\",\"\u{1f600}\":\"Emoji: Grinning Face\",\"\u{fb33}\":\"Hebrew Letter Dalet With Dagesh\"}"
    );
}

#[test]
fn a_field_digest_is_the_sha256_of_salt_name_and_value() {
    let digest = field_digest(salt(0xab), "kind", &json!("opened")).unwrap();
    let preimage = format!("[\"{}\",\"kind\",\"opened\"]", "ab".repeat(SALT_BYTES));
    assert_eq!(digest.as_str(), sha256(preimage.as_bytes()));
}

#[test]
fn an_entry_hash_covers_the_digests_prev_and_seq() {
    let entry = sealed(0, None, &[("kind", json!("opened"))]);
    let digest = field_digest(salt(1), "kind", &json!("opened")).unwrap();
    let preimage = format!("{{\"digests\":{{\"kind\":\"{digest}\"}},\"prev\":null,\"seq\":0}}");
    assert_eq!(entry.hash().as_str(), sha256(preimage.as_bytes()));
    let next = sealed(1, Some(entry.hash().clone()), &[("kind", json!("opened"))]);
    let preimage = format!(
        "{{\"digests\":{{\"kind\":\"{digest}\"}},\"prev\":\"{}\",\"seq\":1}}",
        entry.hash()
    );
    assert_eq!(next.hash().as_str(), sha256(preimage.as_bytes()));
}

#[test]
fn the_documented_example_line_verifies() {
    let document = include_str!("../../../docs/formats/record-v1.md");
    let example = document.find("## Example").unwrap();
    let fence = "```text\n";
    let start = example + document[example..].find(fence).unwrap() + fence.len();
    let line = document[start..].lines().next().unwrap();
    let entry = Entry::from_line(line).unwrap();
    entry.verify().unwrap();
    assert!(document.contains(entry.hash().as_str()));
    let mut hidden = entry.clone();
    hidden.hide("client").unwrap();
    let hidden_line = hidden.to_line().unwrap();
    assert!(document.contains(&hidden_line), "{hidden_line}");
}

#[test]
fn a_sealed_entry_verifies_and_reads_back_from_its_line() {
    let entry = sealed(
        0,
        None,
        &[
            ("kind", json!("opened")),
            ("v", json!(1)),
            (
                "tested_start.0",
                json!({"path": "src/lib.rs", "blob": "e69de29"}),
            ),
            ("base", Value::Null),
        ],
    );
    entry.verify().unwrap();
    let line = entry.to_line().unwrap();
    assert!(!line.contains('\n'));
    assert_eq!(Entry::from_line(&line).unwrap(), entry);
    assert_eq!(entry.value("kind"), Some(&json!("opened")));
    assert_eq!(entry.value("missing"), None);
    assert_eq!(entry.prev(), None);
    assert_eq!(entry.fields().len(), 4);
}

#[test]
fn hiding_a_field_keeps_the_hash_and_the_line_readable() {
    let mut entry = sealed(
        3,
        Some(Sha256Digest::parse(&"0".repeat(64)).unwrap()),
        &[("kind", json!("refused")), ("paths.0", json!("src/a.rs"))],
    );
    let hash = entry.hash().clone();
    entry.hide("paths.0").unwrap();
    entry.hide("paths.0").unwrap();
    entry.hide("absent").unwrap();
    assert_eq!(entry.hash(), &hash);
    entry.verify().unwrap();
    assert_eq!(entry.value("paths.0"), None);
    let line = entry.to_line().unwrap();
    assert!(!line.contains("src/a.rs"));
    let read = Entry::from_line(&line).unwrap();
    read.verify().unwrap();
    assert!(matches!(
        read.fields().get("paths.0"),
        Some(Field::Hidden { .. })
    ));
}

#[test]
fn the_salt_changes_every_digest() {
    let value = json!("src/secret_free.rs");
    assert_ne!(
        field_digest(salt(1), "path", &value).unwrap(),
        field_digest(salt(2), "path", &value).unwrap()
    );
    assert_ne!(Salt::random().unwrap(), Salt::random().unwrap());
}

#[test]
fn edited_values_seq_prev_and_hash_are_detected() {
    let entries = chain(2);
    let entry = &entries[1];
    assert_eq!(
        edited(entry, "\"tdd_step\"", "\"verify_gate\"")
            .unwrap()
            .verify(),
        Err(ChainError::Hash { seq: 1 })
    );
    assert_eq!(
        edited(entry, "\"seq\":1", "\"seq\":2").unwrap().verify(),
        Err(ChainError::Hash { seq: 2 })
    );
    let prev = entry.prev().unwrap().as_str().to_string();
    let other_prev = "f".repeat(64);
    assert_eq!(
        edited(entry, &prev, &other_prev).unwrap().verify(),
        Err(ChainError::Hash { seq: 1 })
    );
    let hash = entry.hash().as_str().to_string();
    assert_eq!(
        edited(entry, &hash, &"0".repeat(64)).unwrap().verify(),
        Err(ChainError::Hash { seq: 1 })
    );
}

#[test]
fn lines_that_are_not_canonical_are_refused() {
    let line = chain(1)[0].to_line().unwrap();
    for variant in [
        format!(" {line}"),
        format!("{line}\n"),
        line.replacen("{\"fields\"", "{ \"fields\"", 1),
        line.replacen("tdd_step", "tdd\\u005fstep", 1),
        line.replacen("\"seq\":0", "\"seq\":0.0", 1),
        // The same keys in another order.
        {
            let (body, tail) = line.split_once(",\"hash\"").unwrap();
            format!("{{\"hash\"{},{}}}", &tail[..tail.len() - 1], &body[1..])
        },
    ] {
        assert!(
            matches!(
                Entry::from_line(&variant),
                Err(LineError::NotCanonical | LineError::Malformed { .. })
            ),
            "{variant}"
        );
    }
}

#[test]
fn lines_outside_the_entry_shape_are_malformed() {
    let line = chain(1)[0].to_line().unwrap();
    let digest = "0".repeat(64);
    for variant in [
        String::new(),
        "{}".to_string(),
        "[]".to_string(),
        line.replacen("\"seq\":0", "\"seq\":0,\"extra\":1", 1),
        line.replacen("\"seq\":0", "\"seq\":-1", 1),
        line.replacen(
            "{\"salt\"",
            &format!("{{\"digest\":\"{digest}\",\"salt\""),
            1,
        ),
        line.replacen(",\"value\":\"tdd_step\"", "", 1),
    ] {
        assert!(
            matches!(Entry::from_line(&variant), Err(LineError::Malformed { .. })),
            "{variant}"
        );
    }
}

#[test]
fn lines_with_bad_salts_digests_or_seq_break_the_encoding() {
    let prev = chain(1)[0].hash().clone();
    let entry = Entry::seal(
        1,
        Some(prev),
        values(&[("kind", json!("tdd_step")), ("v", json!(1))]),
        || Ok::<_, RandomError>(salt(0xab)),
    )
    .unwrap();
    let salt_hex = "ab".repeat(SALT_BYTES);
    let prev = entry.prev().unwrap().as_str().to_string();
    let cases = [
        (salt_hex.clone(), salt_hex.to_uppercase()),
        (salt_hex.clone(), "ab".to_string()),
        (salt_hex.clone(), format!("{}zz", &salt_hex[2..])),
        (prev.clone(), prev.to_uppercase()),
        (prev.clone(), prev[1..].to_string()),
        (
            "\"seq\":1".to_string(),
            format!("\"seq\":{}", MAX_SAFE_INTEGER + 1),
        ),
        ("\"kind\"".to_string(), "\"Kind\"".to_string()),
        ("\"value\":1".to_string(), "\"value\":1.5".to_string()),
    ];
    for (from, to) in cases {
        assert!(
            matches!(edited(&entry, &from, &to), Err(LineError::Encoding(_))),
            "{from} -> {to}"
        );
    }
}

#[test]
fn field_names_follow_the_naming_rule() {
    for name in [
        "v",
        "kind",
        "tested_start",
        "tested_start.0",
        "a1_b.10",
        "x.9",
    ] {
        assert_eq!(check_name(name), Ok(()), "{name}");
    }
    for name in [
        "", "Kind", "1kind", "_kind", "kind-x", "kind.", "kind.01", "kind.a", "a.0.1", ".0",
        "kind x", "k\u{e9}",
    ] {
        assert!(check_name(name).is_err(), "{name}");
    }
}

#[test]
fn only_safe_integers_are_record_values() {
    let safe = MAX_SAFE_INTEGER;
    for value in [
        json!(0),
        json!(safe),
        json!(-i64::try_from(safe).unwrap()),
        json!([1, {"a": [true, null, "x"]}]),
    ] {
        assert_eq!(check_value("n", &value), Ok(()), "{value}");
    }
    for value in [
        json!(safe + 1),
        json!(-i64::try_from(safe).unwrap() - 1),
        json!(u64::MAX),
        json!(1.5),
        json!(1.0),
        json!([0, [2.5]]),
        json!({"a": {"b": 9_007_199_254_740_993_u64}}),
    ] {
        assert!(
            matches!(check_value("n", &value), Err(EncodingError::Number { .. })),
            "{value}"
        );
    }
}

#[test]
fn sealing_refuses_what_the_encoding_cannot_keep() {
    let no_salt = || Ok::<_, RandomError>(salt(1));
    assert!(matches!(
        Entry::seal(MAX_SAFE_INTEGER + 1, None, BTreeMap::new(), no_salt),
        Err(SealError::Encoding(EncodingError::Seq { .. }))
    ));
    assert!(matches!(
        Entry::seal(0, None, values(&[("Bad", json!(1))]), no_salt),
        Err(SealError::Encoding(EncodingError::FieldName { .. }))
    ));
    assert!(matches!(
        Entry::seal(0, None, values(&[("n", json!(0.5))]), no_salt),
        Err(SealError::Encoding(EncodingError::Number { .. }))
    ));
    let failing = || Err::<Salt, _>("no randomness");
    assert!(matches!(
        Entry::seal(0, None, values(&[("n", json!(1))]), failing),
        Err(SealError::Salt("no randomness"))
    ));
}

#[test]
fn a_whole_chain_verifies_from_genesis() {
    let entries = chain(4);
    assert_eq!(
        verify_chain(&entries, ChainStart::Genesis).unwrap(),
        Some(entries[3].link())
    );
    assert_eq!(verify_chain(&[], ChainStart::Genesis).unwrap(), None);
}

#[test]
fn removed_reordered_and_relinked_entries_break_the_chain() {
    let entries = chain(4);
    let without_middle = [&entries[0], &entries[2], &entries[3]];
    assert_eq!(
        verify_chain(without_middle, ChainStart::Genesis),
        Err(ChainError::Seq {
            position: 1,
            expected: 1,
            found: 2
        })
    );
    let swapped = [&entries[0], &entries[2], &entries[1]];
    assert!(matches!(
        verify_chain(swapped, ChainStart::Genesis),
        Err(ChainError::Seq { position: 1, .. })
    ));
    assert_eq!(
        verify_chain(&entries[1..], ChainStart::Genesis),
        Err(ChainError::Seq {
            position: 0,
            expected: 0,
            found: 1
        })
    );
    // An entry rebuilt with the right seq but another prev.
    let mut relinked = entries.clone();
    relinked[2] = sealed(2, None, &[("kind", json!("tdd_step"))]);
    assert_eq!(
        verify_chain(&relinked, ChainStart::Genesis),
        Err(ChainError::Prev { seq: 2 })
    );
    let mut forged = entries.clone();
    forged[1] = edited(&entries[1], "\"tdd_step\"", "\"verify_gate\"").unwrap();
    assert_eq!(
        verify_chain(&forged, ChainStart::Genesis),
        Err(ChainError::Hash { seq: 1 })
    );
}

#[test]
fn part_of_a_chain_verifies_from_anywhere() {
    let entries = chain(5);
    assert_eq!(
        verify_chain(&entries[2..], ChainStart::Anywhere).unwrap(),
        Some(entries[4].link())
    );
    let first_without_prev = sealed(2, None, &[("kind", json!("tdd_step"))]);
    assert_eq!(
        verify_chain([&first_without_prev], ChainStart::Anywhere),
        Err(ChainError::Prev { seq: 2 })
    );
    let genesis_with_prev = sealed(0, Some(entries[0].hash().clone()), &[]);
    assert_eq!(
        verify_chain([&genesis_with_prev], ChainStart::Anywhere),
        Err(ChainError::Prev { seq: 0 })
    );
}

#[test]
fn every_error_says_what_to_do() {
    let errors: Vec<String> = vec![
        EncodingError::FieldName { name: "X".into() }.to_string(),
        EncodingError::Number {
            name: "n".into(),
            number: "1.5".into(),
        }
        .to_string(),
        EncodingError::Seq { seq: u64::MAX }.to_string(),
        EncodingError::Salt {
            name: "n".into(),
            salt: "x".into(),
        }
        .to_string(),
        EncodingError::Digest { value: "x".into() }.to_string(),
        EncodingError::Canonical { detail: "x".into() }.to_string(),
        LineError::Malformed { detail: "x".into() }.to_string(),
        LineError::NotCanonical.to_string(),
        ChainError::Seq {
            position: 0,
            expected: 0,
            found: 1,
        }
        .to_string(),
        ChainError::Prev { seq: 1 }.to_string(),
        ChainError::Hash { seq: 1 }.to_string(),
        RandomError { detail: "x".into() }.to_string(),
    ];
    for error in errors {
        assert!(error.contains("; "), "{error}");
    }
    let encoding = ChainError::Encoding {
        seq: 4,
        source: EncodingError::Seq { seq: u64::MAX },
    };
    assert!(
        encoding
            .to_string()
            .starts_with("entry 4 breaks the record format")
    );
    assert_eq!(
        format!("{:?}", salt(0xab)),
        format!("Salt({})", "ab".repeat(SALT_BYTES))
    );
}

#[test]
fn verifying_an_entry_that_breaks_the_encoding_names_its_seq() {
    let mut entry = chain(1).remove(0);
    assert_eq!(entry.seq(), 0);
    let digest = entry.hash().clone();
    assert_eq!(format!("{digest:?}"), format!("Sha256Digest({digest})"));
    entry
        .fields
        .insert("Bad".to_string(), Field::Hidden { digest });
    assert!(matches!(
        entry.verify(),
        Err(ChainError::Encoding {
            seq: 0,
            source: EncodingError::FieldName { .. }
        })
    ));
}
