//! Property tests for `rules.toml`: valid files read back exactly, one bad value
//! rejects the whole file, the published schema never rejects a file Malefica accepts,
//! and no accepted reference pattern lets an empty message through.

use proptest::prelude::*;

use super::tests::{schema, schema_accepts};
use super::*;

const SIGNERS: &str = "keys/allowed_signers";

fn quoted(text: &str) -> String {
    toml::Value::String(text.to_string()).to_string()
}

/// A valid file, with what it should read as.
fn valid_file() -> impl Strategy<Value = (String, RulesConfig)> {
    (
        proptest::option::of(prop_oneof![Just(Share::Commit), Just(Share::None)]),
        proptest::option::of(prop_oneof![
            Just(Time::Date),
            Just(Time::Full),
            Just(Time::None)
        ]),
        proptest::option::of(prop_oneof![
            Just(Refusals::Reasons),
            Just(Refusals::CheckOnly)
        ]),
        proptest::option::of(any::<bool>()),
        any::<bool>(),
        proptest::option::of(any::<bool>()),
        proptest::option::of(prop_oneof![
            Just("#[0-9]+"),
            Just("[A-Z]+-[0-9]+"),
            Just("(?i)gh-[0-9]{1,6}"),
            Just(DEFAULT_REFERENCE_PATTERN),
        ]),
    )
        .prop_map(
            |(share, time, refusals, trailer, signed, require, pattern)| {
                let mut text = String::from("version = 1\n");
                let mut expected = RulesConfig::default();
                if share.is_some() || time.is_some() || refusals.is_some() || trailer.is_some() {
                    text.push_str("[evidence]\n");
                }
                if let Some(share) = share {
                    let word = match share {
                        Share::Commit => "commit",
                        Share::None => "none",
                    };
                    text.push_str(&format!("share = \"{word}\"\n"));
                    expected.evidence.share = share;
                }
                if let Some(time) = time {
                    let word = match time {
                        Time::Date => "date",
                        Time::Full => "full",
                        Time::None => "none",
                    };
                    text.push_str(&format!("time = \"{word}\"\n"));
                    expected.evidence.time = time;
                }
                if let Some(refusals) = refusals {
                    let word = match refusals {
                        Refusals::Reasons => "reasons",
                        Refusals::CheckOnly => "check-only",
                    };
                    text.push_str(&format!("refusals = \"{word}\"\n"));
                    expected.evidence.refusals = refusals;
                }
                if let Some(trailer) = trailer {
                    text.push_str(&format!("commit_trailer = {trailer}\n"));
                    expected.evidence.commit_trailer = trailer;
                }
                if signed {
                    text.push_str(&format!(
                        "[settings]\nsigned_by = \".malefica/config/{SIGNERS}\"\n"
                    ));
                    expected.signed_by = Some(format!(".malefica/config/{SIGNERS}"));
                }
                if require.is_some() || pattern.is_some() {
                    text.push_str("[commits]\n");
                }
                if let Some(require) = require {
                    text.push_str(&format!("require_reference = {require}\n"));
                    expected.commits.require_reference = require;
                }
                if let Some(pattern) = pattern {
                    text.push_str(&format!("reference_pattern = {}\n", quoted(pattern)));
                    expected.commits.reference_pattern = Regex::new(pattern).unwrap();
                }
                (text, expected)
            },
        )
}

/// A line that breaks the file, under the table it belongs in.
fn bad_line() -> impl Strategy<Value = (&'static str, String)> {
    prop_oneof![
        Just(("evidence", "share = \"everything\"".to_string())),
        Just(("evidence", "time = true".to_string())),
        Just(("evidence", "refusals = \"all\"".to_string())),
        Just(("evidence", "commit_trailer = \"true\"".to_string())),
        Just(("evidence", "colour = 1".to_string())),
        Just(("settings", "signed_by = \"\"".to_string())),
        Just((
            "settings",
            "signed_by = \".malefica/config/../x\"".to_string()
        )),
        Just(("commits", "require_reference = \"no\"".to_string())),
        Just(("commits", "reference_pattern = \".*\"".to_string())),
        Just(("commits", "reference_pattern = \"[\"".to_string())),
    ]
}

/// Paths from an alphabet that includes every character the rules care about.
fn signers_path() -> impl Strategy<Value = String> {
    let segment = prop_oneof![
        4 => "[a-z_]{1,6}",
        1 => Just(String::new()),
        1 => Just(".".to_string()),
        1 => Just("..".to_string()),
        1 => Just("gates.toml".to_string()),
        1 => "[a-z]\\\\[a-z]",
        1 => "[a-z]\u{7}",
    ];
    (
        prop_oneof![
            6 => Just(".malefica/config/".to_string()),
            1 => Just(".malefica/".to_string()),
            1 => Just("/".to_string()),
            1 => Just(String::new()),
        ],
        proptest::collection::vec(segment, 0..4),
    )
        .prop_map(|(prefix, segments)| prefix + &segments.join("/"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_valid_file_reads_back_exactly((text, expected) in valid_file()) {
        let rules = parse(text.as_bytes(), |path| path == SIGNERS).unwrap();
        prop_assert_eq!(rules, expected);
    }

    #[test]
    fn the_schema_accepts_every_file_malefica_accepts((text, _) in valid_file()) {
        prop_assert!(schema_accepts(&schema(), &text), "{}", text);
    }

    #[test]
    fn one_bad_value_anywhere_rejects_the_whole_file(
        (text, _) in valid_file(),
        (table, line) in bad_line(),
    ) {
        let file = if text.contains(&format!("[{table}]\n")) {
            text.replace(&format!("[{table}]\n"), &format!("[{table}]\n{line}\n"))
        } else {
            format!("{text}[{table}]\n{line}\n")
        };
        // A key written twice is invalid TOML, which is also a rejection.
        let result = parse(file.as_bytes(), |path| path == SIGNERS);
        prop_assert!(result.is_err(), "{}", file);
    }

    #[test]
    fn a_signers_path_is_accepted_exactly_when_it_is_a_plain_file_under_the_settings(
        path in signers_path(),
    ) {
        let text = format!("version = 1\n[settings]\nsigned_by = {}\n", quoted(&path));
        let accepted = parse(text.as_bytes(), |_| true).is_ok();
        let expected = path.strip_prefix(".malefica/config/").is_some_and(|below| {
            !below.split('/').any(|s| s.is_empty() || s == "." || s == "..")
                && below != "gates.toml"
                && below != "rules.toml"
                && !path.contains('\\')
                && !path.chars().any(char::is_control)
        });
        prop_assert_eq!(accepted, expected, "{:?}", path);
        if accepted {
            prop_assert!(schema_accepts(&schema(), &text), "{:?}", path);
        }
    }

    #[test]
    fn no_accepted_pattern_fits_an_empty_message(
        pattern in "[#A-Za-z0-9\\[\\]\\-+*?|().^$\\\\]{1,12}",
    ) {
        if let Ok(regex) = compile_pattern(&pattern) {
            prop_assert!(!regex.is_match(""), "{:?}", pattern);
            let text = format!("version = 1\n[commits]\nreference_pattern = {}\n", quoted(&pattern));
            prop_assert!(schema_accepts(&schema(), &text), "{:?}", pattern);
        }
    }
}
