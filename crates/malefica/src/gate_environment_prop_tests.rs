//! Property tests for the gate environment: no credential-like name gets through, and
//! a gate inherits exactly the listed names that have values.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;

/// A portable name with no credential marker: letters only, never a whole marker word.
fn plain_name() -> impl Strategy<Value = String> {
    "[A-Z][A-Z0-9]{0,6}(_[A-Z0-9]{1,6}){0,2}"
        .prop_filter("no credential marker", |name| !is_refused(name))
}

fn marker() -> impl Strategy<Value = &'static str> {
    proptest::sample::select(vec![
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "CREDENTIAL",
        "CREDENTIALS",
        "JWT",
        "AUTH",
    ])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_credential_marker_in_any_segment_is_refused(
        before in "([A-Z][A-Z0-9]{0,4}_){0,2}",
        marker in marker(),
        after in "(_[A-Z0-9]{1,4}){0,2}",
        lower in any::<bool>(),
        others in proptest::collection::vec(plain_name(), 0..3),
    ) {
        let mut name = format!("{before}{marker}{after}");
        if lower {
            name = name.to_ascii_lowercase();
        }
        let mut allow = others;
        allow.push(name.clone());
        let error = GateEnvironment::new(&allow).unwrap_err();
        let refused_it = matches!(&error, EnvironmentError::Names { refused, .. } if refused.contains(&name));
        prop_assert!(refused_it, "{:?}", error);
    }

    #[test]
    fn the_reserved_prefix_is_refused_in_any_case(rest in "[A-Za-z0-9_]{0,10}", lower in any::<bool>()) {
        let prefix = if lower { "malefica_" } else { "MALEFICA_" };
        let name = format!("{prefix}{rest}");
        prop_assert!(GateEnvironment::new(&[name]).is_err());
    }

    #[test]
    fn a_gate_inherits_exactly_the_listed_names_that_have_values(
        allow in proptest::collection::vec(plain_name(), 0..6),
        set in proptest::collection::btree_map(plain_name(), "[a-z/]{0,8}", 0..8),
    ) {
        let environment = GateEnvironment::new(&allow).unwrap();
        let listed: BTreeSet<&str> = DEFAULT_NAMES.iter().copied().chain(allow.iter().map(String::as_str)).collect();
        prop_assert_eq!(environment.names().len(), listed.len());
        let selected = environment.select(|name| set.get(name).map(OsString::from));
        for (name, value) in &selected {
            prop_assert!(listed.contains(name.as_str()));
            prop_assert_eq!(Some(value.clone()), set.get(name).map(OsString::from));
        }
        let expected = listed.iter().filter(|name| set.contains_key(**name)).count();
        prop_assert_eq!(selected.len(), expected);
    }
}
