//! Property tests for declared files: no accepted list covers every path, and a plain
//! path covers exactly itself.

use proptest::prelude::*;

use super::*;

fn segment() -> impl Strategy<Value = String> {
    prop_oneof![
        1 => Just("**".to_string()),
        6 => "[ab*?]{1,3}".prop_filter("valid", |s| !s.contains("**")),
    ]
}

fn pattern() -> impl Strategy<Value = String> {
    proptest::collection::vec(segment(), 1..4).prop_map(|parts| parts.join("/"))
}

fn plain_path() -> impl Strategy<Value = String> {
    proptest::collection::vec("[a-c]{1,3}", 1..4).prop_map(|parts| parts.join("/"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn an_accepted_pattern_never_covers_every_name(pattern in pattern()) {
        prop_assume!(CycleFiles::parse(std::slice::from_ref(&pattern)).is_ok());
        let files = CycleFiles::parse(std::slice::from_ref(&pattern)).unwrap();
        // A name built only from characters the pattern's literal text lacks.
        let literal: Vec<char> = pattern.chars().filter(|c| !matches!(c, '*' | '?' | '/')).collect();
        let other = ['x', 'y'].into_iter().find(|c| !literal.contains(c)).unwrap();
        let name: String = std::iter::repeat_n(other, 4).collect();
        prop_assert!(!files.covers(&name).unwrap(), "{} covers {}", pattern, name);
    }

    #[test]
    fn a_plain_path_covers_exactly_itself(declared in plain_path(), other in plain_path()) {
        let files = CycleFiles::parse(std::slice::from_ref(&declared)).unwrap();
        prop_assert!(files.covers(&declared).unwrap());
        prop_assert_eq!(files.covers(&other).unwrap(), other == declared);
    }
}
