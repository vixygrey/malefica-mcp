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

/// The keys each table holds, and the values each key accepts.
const KEYS: &[(&str, &[(&str, Accepts)])] = &[
    (
        "evidence",
        &[
            ("share", Accepts::OneOf(&["commit", "none"])),
            ("time", Accepts::OneOf(&["date", "full", "none"])),
            ("refusals", Accepts::OneOf(&["reasons", "check-only"])),
            ("commit_trailer", Accepts::Boolean),
        ],
    ),
    ("settings", &[("signed_by", Accepts::String)]),
    (
        "commits",
        &[
            ("require_reference", Accepts::Boolean),
            ("reference_pattern", Accepts::String),
        ],
    ),
];

#[derive(Debug, Clone, Copy)]
enum Accepts {
    OneOf(&'static [&'static str]),
    Boolean,
    String,
}

/// A value of any TOML type JSON can also hold.
fn any_value() -> impl Strategy<Value = toml::Value> {
    let leaf = prop_oneof![
        "[a-z-]{0,8}".prop_map(toml::Value::String),
        any::<i64>().prop_map(toml::Value::Integer),
        (-1.0e6..1.0e6_f64).prop_map(toml::Value::Float),
        any::<bool>().prop_map(toml::Value::Boolean),
    ];
    leaf.prop_recursive(2, 6, 3, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..3).prop_map(toml::Value::Array),
            proptest::collection::btree_map("[a-z]{1,4}", inner, 0..3)
                .prop_map(|map| toml::Value::Table(map.into_iter().collect())),
        ]
    })
}

/// Whether `value` is one a key that accepts `accepts` takes, by type and by set.
fn fits(accepts: Accepts, value: &toml::Value) -> bool {
    match (accepts, value) {
        (Accepts::OneOf(words), toml::Value::String(text)) => words.contains(&text.as_str()),
        (Accepts::Boolean, toml::Value::Boolean(_)) | (Accepts::String, toml::Value::String(_)) => {
            true
        }
        _ => false,
    }
}

/// A structural mistake: a change to a file's shape, not to what a value means.
#[derive(Debug, Clone)]
enum Mistake {
    /// A key no table of version 1 has, at the top or in a table.
    UnknownKey {
        table: Option<usize>,
        name: String,
        value: toml::Value,
    },
    /// A known key with a value of another type, or a word outside its set.
    WrongValue {
        table: usize,
        key: usize,
        value: toml::Value,
    },
    /// A known table that is not a table.
    NotATable { table: usize, value: toml::Value },
    /// No version, or a version other than the integer 1.
    Version(Option<toml::Value>),
}

fn mistake() -> impl Strategy<Value = Mistake> {
    let known = |table: Option<usize>, name: &str| match table {
        None => name == "version" || KEYS.iter().any(|(t, _)| *t == name),
        Some(table) => KEYS[table].1.iter().any(|(key, _)| *key == name),
    };
    prop_oneof![
        (
            proptest::option::of(0..KEYS.len()),
            "[a-z_]{1,12}",
            any_value()
        )
            .prop_filter("the key is known", move |(table, name, _)| !known(
                *table, name
            ))
            .prop_map(|(table, name, value)| Mistake::UnknownKey { table, name, value }),
        (0..KEYS.len())
            .prop_flat_map(|table| (Just(table), 0..KEYS[table].1.len(), any_value()))
            .prop_filter("the value fits", |(table, key, value)| {
                !fits(KEYS[*table].1[*key].1, value)
            })
            .prop_map(|(table, key, value)| Mistake::WrongValue { table, key, value }),
        (0..KEYS.len(), any_value())
            .prop_filter("the value is a table", |(_, value)| !value.is_table())
            .prop_map(|(table, value)| Mistake::NotATable { table, value }),
        // A float equal to 1 is left out: JSON has one kind of number, so no schema
        // can tell it from the version, as docs/formats/rules.md says and
        // `the_schema_cannot_tell_a_whole_float_from_the_version` pins.
        proptest::option::of(prop_oneof![
            4 => any_value(),
            1 => Just(toml::Value::Integer(0)),
            1 => Just(toml::Value::Integer(2)),
            1 => Just(toml::Value::String("1".to_string())),
        ])
        .prop_filter("the version is 1", |value| {
            value.as_ref().and_then(|value| match value {
                toml::Value::Integer(number) => Some(*number as f64),
                toml::Value::Float(number) => Some(*number),
                _ => None,
            }) != Some(1.0)
        })
        .prop_map(Mistake::Version),
    ]
}

/// `text` with `mistake` made in it.
fn with_mistake(text: &str, mistake: &Mistake) -> String {
    let mut file: toml::Table = text.parse().unwrap();
    let table = |index: usize, file: &mut toml::Table| {
        let name = KEYS[index].0.to_string();
        let entry = file
            .entry(name)
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        entry.as_table_mut().unwrap().clone()
    };
    match mistake {
        Mistake::UnknownKey {
            table: None,
            name,
            value,
        } => {
            file.insert(name.clone(), value.clone());
        }
        Mistake::UnknownKey {
            table: Some(index),
            name,
            value,
        } => {
            let mut inner = table(*index, &mut file);
            inner.insert(name.clone(), value.clone());
            file.insert(KEYS[*index].0.to_string(), toml::Value::Table(inner));
        }
        Mistake::WrongValue {
            table: index,
            key,
            value,
        } => {
            let mut inner = table(*index, &mut file);
            inner.insert(KEYS[*index].1[*key].0.to_string(), value.clone());
            file.insert(KEYS[*index].0.to_string(), toml::Value::Table(inner));
        }
        Mistake::NotATable {
            table: index,
            value,
        } => {
            file.insert(KEYS[*index].0.to_string(), value.clone());
        }
        Mistake::Version(None) => {
            file.remove("version");
        }
        Mistake::Version(Some(value)) => {
            file.insert("version".to_string(), value.clone());
        }
    }
    toml::to_string(&file).unwrap()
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
    fn the_schema_rejects_every_structural_mistake_malefica_rejects(
        (text, _) in valid_file(),
        mistake in mistake(),
    ) {
        let file = with_mistake(&text, &mistake);
        prop_assert!(parse(file.as_bytes(), |path| path == SIGNERS).is_err(), "{}", file);
        prop_assert!(!schema_accepts(&schema(), &file), "{}", file);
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
