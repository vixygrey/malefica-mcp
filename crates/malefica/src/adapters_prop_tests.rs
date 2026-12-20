//! Property tests for merging Malefica's hook entry into a shared settings file: for
//! any settings of the shape a host reads, however they are formatted, the merge adds
//! exactly Malefica's entry, last, and keeps every other byte. Both shared shapes are
//! covered: Claude Code's `hooks.PreToolUse` list, and Antigravity's map of hook names.

use proptest::prelude::*;

use super::*;

/// A JSON value of a few levels, with strings that hold JSON's own punctuation.
fn json_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i32>().prop_map(Value::from),
        "[a-z \\[\\]{}:,\"\\\\]{0,8}".prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 16, 4, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            proptest::collection::btree_map("[a-z\"\\\\ ]{1,6}", inner, 0..4)
                .prop_map(|map| Value::Object(map.into_iter().collect())),
        ]
    })
}

/// Settings a host reads: other keys, and maybe `hooks`, maybe holding other events
/// and maybe a `PreToolUse` list of other tools' entries.
fn settings() -> impl Strategy<Value = Value> {
    (
        proptest::collection::btree_map("[a-gi-z][a-z]{0,5}", json_value(), 0..4),
        proptest::option::of((
            proptest::collection::btree_map("[A-OQ-Z][a-z]{0,5}", json_value(), 0..3),
            proptest::option::of(proptest::collection::vec(json_value(), 0..3)),
        )),
    )
        .prop_map(|(others, hooks)| {
            let mut root: serde_json::Map<String, Value> = others.into_iter().collect();
            if let Some((events, pre_tool_use)) = hooks {
                let mut hooks: serde_json::Map<String, Value> = events.into_iter().collect();
                if let Some(entries) = pre_tool_use {
                    hooks.insert("PreToolUse".to_string(), Value::Array(entries));
                }
                root.insert("hooks".to_string(), Value::Object(hooks));
            }
            Value::Object(root)
        })
}

/// `value` written compactly, or pretty with `indent`.
fn formatted(value: &Value, pretty: Option<&str>) -> String {
    match pretty {
        None => value.to_string(),
        Some(indent) => {
            let mut out = Vec::new();
            let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
            let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
            serde::Serialize::serialize(value, &mut serializer).unwrap();
            String::from_utf8(out).unwrap()
        }
    }
}

/// An Antigravity hooks file: other tools' hooks under their own names.
fn named_hooks() -> impl Strategy<Value = Value> {
    proptest::collection::btree_map("[a-z][a-z-]{0,12}", json_value(), 0..5)
        .prop_map(|hooks| Value::Object(hooks.into_iter().collect()))
}

/// Whether `merged` is `text` with one insertion: what comes before it and after it is
/// the original text, byte for byte.
fn is_one_insertion(text: &str, merged: &str) -> bool {
    let prefix = text
        .bytes()
        .zip(merged.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = text
        .bytes()
        .rev()
        .zip(merged.bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    prefix + suffix >= text.len()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn the_entry_is_added_last_and_nothing_else_changes(
        settings in settings(),
        pretty in proptest::option::of(prop_oneof![Just("  "), Just("    "), Just("\t")]),
        trailing_newline in any::<bool>(),
    ) {
        let mut text = formatted(&settings, pretty);
        if trailing_newline {
            text.push('\n');
        }
        let adapter = adapter(Host::ClaudeCode).contents;
        let merged = merged(Shared::PreToolUse, Host::ClaudeCode, text.as_bytes(), adapter);
        // `merged` refuses any result that does not read back as the settings with
        // exactly the entry added, so success is the property.
        let merged = merged.map_err(|reason| TestCaseError::fail(format!("{reason}: {text}")))?;
        let merged = merged.ok_or_else(|| TestCaseError::fail("nothing to add"))?;
        prop_assert!(is_one_insertion(&text, &merged), "{}\n---\n{}", text, merged);
        let read: Value = serde_json::from_str(&merged).unwrap();
        let entries = read["hooks"]["PreToolUse"].as_array().unwrap();
        prop_assert!(runs_check_edit(entries.last().unwrap()), "{}", merged);
        prop_assert_eq!(merged.ends_with('\n'), trailing_newline);
        // Merging again changes nothing.
        prop_assert_eq!(
            super::merged(Shared::PreToolUse, Host::ClaudeCode, merged.as_bytes(), adapter),
            Ok(None)
        );
    }

    #[test]
    fn the_named_hook_is_added_last_and_nothing_else_changes(
        hooks in named_hooks(),
        pretty in proptest::option::of(prop_oneof![Just("  "), Just("    "), Just("\t")]),
        trailing_newline in any::<bool>(),
    ) {
        let mut text = formatted(&hooks, pretty);
        if trailing_newline {
            text.push('\n');
        }
        let adapter = adapter(Host::Antigravity).contents;
        let merged = merged(Shared::Named, Host::Antigravity, text.as_bytes(), adapter);
        // As above, success means the result read back as the hooks plus Malefica's.
        let merged = merged.map_err(|reason| TestCaseError::fail(format!("{reason}: {text}")))?;
        let merged = merged.ok_or_else(|| TestCaseError::fail("nothing to add"))?;
        prop_assert!(is_one_insertion(&text, &merged), "{}\n---\n{}", text, merged);
        let ours: Value = serde_json::from_str(adapter).unwrap();
        let read: Value = serde_json::from_str(&merged).unwrap();
        prop_assert_eq!(&read["malefica-check-edit"], &ours["malefica-check-edit"]);
        prop_assert_eq!(merged.ends_with('\n'), trailing_newline);
        prop_assert_eq!(
            super::merged(Shared::Named, Host::Antigravity, merged.as_bytes(), adapter),
            Ok(None)
        );
    }
}
