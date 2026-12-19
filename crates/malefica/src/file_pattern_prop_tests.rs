//! Property tests for the file pattern matcher.
//!
//! The matcher is checked three ways: against a reference model that states the
//! rules in `docs/formats/gates.md` as directly as possible, against `globset` on the
//! syntax both share, and for the syntax check itself, against an independent
//! statement of which patterns version 1 accepts.

use globset::GlobBuilder;
use proptest::prelude::*;

use super::*;

/// The matching rules, stated directly and recursively, for small inputs.
fn model(pattern: &str, path: &str) -> bool {
    let pattern = if pattern.contains('/') {
        pattern.to_string()
    } else {
        format!("**/{pattern}")
    };
    let pattern: Vec<Vec<char>> = pattern.split('/').map(|s| s.chars().collect()).collect();
    let path: Vec<Vec<char>> = path.split('/').map(|s| s.chars().collect()).collect();
    model_segments(&pattern, &path)
}

fn model_segments(pattern: &[Vec<char>], path: &[Vec<char>]) -> bool {
    let Some((first, rest)) = pattern.split_first() else {
        return path.is_empty();
    };
    if first.as_slice() == ['*', '*'] {
        if rest.is_empty() {
            return !path.is_empty();
        }
        return (0..=path.len()).any(|skip| model_segments(rest, &path[skip..]));
    }
    match path.split_first() {
        Some((name, path_rest)) => model_name(first, name) && model_segments(rest, path_rest),
        None => false,
    }
}

fn model_name(pattern: &[char], name: &[char]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some(('*', rest)) => (0..=name.len()).any(|skip| model_name(rest, &name[skip..])),
        Some(('?', rest)) => !name.is_empty() && model_name(rest, &name[1..]),
        Some((c, rest)) => name.first() == Some(c) && model_name(rest, &name[1..]),
    }
}

/// Which patterns version 1 accepts, stated independently of the parser.
fn accepted(pattern: &str) -> bool {
    !pattern.is_empty()
        && pattern.chars().count() <= MAX_PATTERN_CHARS
        && !pattern.chars().any(char::is_control)
        && pattern.trim() == pattern
        && !pattern.chars().any(|c| "![]{}\\".contains(c))
        && pattern
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && (s == "**" || !s.contains("**")))
}

/// A valid pattern segment over a small alphabet, so matches are common.
fn pattern_segment() -> impl Strategy<Value = String> {
    prop_oneof![
        1 => Just("**".to_string()),
        6 => "[ab.*?]{1,4}".prop_filter("valid segment", |s| {
            s != "." && s != ".." && !s.contains("**")
        }),
    ]
}

fn pattern() -> impl Strategy<Value = String> {
    proptest::collection::vec(pattern_segment(), 1..4).prop_map(|segments| segments.join("/"))
}

fn path() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        "[ab.]{1,3}".prop_filter("normalized segment", |s| s != "." && s != ".."),
        1..5,
    )
    .prop_map(|segments| segments.join("/"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn matching_agrees_with_the_reference_model(pattern in pattern(), path in path()) {
        let parsed = FilePattern::parse(&pattern).unwrap();
        prop_assert_eq!(parsed.matches(&path).unwrap(), model(&pattern, &path), "{} vs {}", pattern, path);
    }

    #[test]
    fn matching_agrees_with_globset_on_the_shared_syntax(pattern in pattern(), path in path()) {
        let parsed = FilePattern::parse(&pattern).unwrap();
        let anchored = if pattern.contains('/') { pattern.clone() } else { format!("**/{pattern}") };
        let glob = GlobBuilder::new(&anchored)
            .literal_separator(true)
            .backslash_escape(true)
            .build()
            .unwrap()
            .compile_matcher();
        prop_assert_eq!(parsed.matches(&path).unwrap(), glob.is_match(&path), "{} vs {}", pattern, path);
    }

    #[test]
    fn the_parser_accepts_exactly_the_version_1_syntax(pattern in "[ab./*? !\\[\\]{}\\\\\t]{0,8}") {
        prop_assert_eq!(FilePattern::parse(&pattern).is_ok(), accepted(&pattern), "{:?}", pattern);
    }

    #[test]
    fn a_reserved_character_anywhere_is_rejected(
        before in "[ab/*]{0,4}",
        reserved in proptest::sample::select(vec!['!', '[', ']', '{', '}', '\\']),
        after in "[ab/*]{0,4}",
    ) {
        let pattern = format!("{before}{reserved}{after}");
        prop_assert!(FilePattern::parse(&pattern).is_err(), "{:?}", pattern);
    }

    #[test]
    fn a_name_pattern_matches_the_same_file_name_in_every_directory(
        name in "[ab.*?]{1,4}".prop_filter("valid", |s| s != "." && s != ".." && !s.contains("**")),
        file in "[ab.]{1,3}".prop_filter("normalized", |s| s != "." && s != ".."),
        dirs in proptest::collection::vec("[ab]{1,3}", 0..4),
    ) {
        let parsed = FilePattern::parse(&name).unwrap();
        let at_root = parsed.matches(&file).unwrap();
        let nested = [dirs, vec![file.clone()]].concat().join("/");
        prop_assert_eq!(parsed.matches(&nested).unwrap(), at_root);
    }
}
