//! Tests for reading `rules.toml`.

use super::*;

const SIGNERS: &str = "keys/allowed_signers";

/// Whether `path` is a file at the commit: only the allowed-signers file is.
fn signers_only(path: &str) -> bool {
    path == SIGNERS
}

fn read(text: &str) -> Result<RulesConfig, RulesError> {
    parse(text.as_bytes(), signers_only)
}

/// The problems `text` has, by message.
fn problems(text: &str) -> Vec<String> {
    match read(text) {
        Err(RulesError::Invalid { problems }) => problems
            .into_iter()
            .map(|problem| problem.message)
            .collect(),
        other => panic!("expected problems, got {other:?}"),
    }
}

const FULL: &str = r##"version = 1

[evidence]
share = "none"
time = "full"
refusals = "check-only"
commit_trailer = false

[settings]
signed_by = ".malefica/config/keys/allowed_signers"

[commits]
require_reference = true
reference_pattern = "(?i)ticket-[0-9]+"
"##;

#[test]
fn a_file_with_only_its_version_is_every_default() {
    let rules = read("version = 1\n").unwrap();
    assert_eq!(rules, RulesConfig::default());
    assert_eq!(
        *rules.evidence(),
        Evidence {
            share: Share::Commit,
            time: Time::Date,
            refusals: Refusals::Reasons,
            commit_trailer: true,
        }
    );
    assert_eq!(rules.signed_by(), None);
    assert!(!rules.commits().require_reference());
    assert_eq!(
        rules.commits().reference_pattern().as_str(),
        DEFAULT_REFERENCE_PATTERN
    );
}

#[test]
fn every_setting_reads_as_written() {
    let rules = read(FULL).unwrap();
    assert_eq!(
        *rules.evidence(),
        Evidence {
            share: Share::None,
            time: Time::Full,
            refusals: Refusals::CheckOnly,
            commit_trailer: false,
        }
    );
    assert_eq!(
        rules.signed_by(),
        Some(".malefica/config/keys/allowed_signers")
    );
    assert!(rules.commits().require_reference());
    assert!(
        rules
            .commits()
            .reference_pattern()
            .is_match("fixes TICKET-12")
    );
}

#[test]
fn empty_tables_and_absent_keys_take_the_defaults() {
    let rules = read("version = 1\n[evidence]\ntime = \"none\"\n[settings]\n[commits]\n").unwrap();
    assert_eq!(rules.evidence().time, Time::None);
    assert_eq!(rules.evidence().share, Share::Commit);
    assert_eq!(rules.signed_by(), None);
    assert_eq!(*rules.commits(), Commits::default());
}

#[test]
fn the_default_pattern_matches_issues_and_tickets_only() {
    let pattern = Commits::default().reference_pattern().clone();
    for message in ["fix totals (#12)", "PROJ-7: add the total", "see AB1-30"] {
        assert!(pattern.is_match(message), "{message}");
    }
    for message in ["fix totals", "# heading", "proj-7", "A-"] {
        assert!(!pattern.is_match(message), "{message}");
    }
}

#[test]
fn the_version_is_required_and_another_version_is_reported_alone() {
    assert_eq!(
        problems(""),
        ["`version` is missing; add `version = 1` at the top"]
    );
    assert_eq!(
        problems("version = 2\ncolour = 1\n"),
        [
            "`version` is 2, but this Malefica reads only version 1; upgrade Malefica, or write `version = 1`"
        ]
    );
    assert_eq!(
        problems("version = \"1\"\n"),
        ["`version` must be the integer 1; write `version = 1`"]
    );
}

#[test]
fn unknown_tables_and_keys_are_reported_with_the_known_ones() {
    assert_eq!(
        problems("version = 1\ncolour = 1\n[evidence]\nshar = \"none\"\n"),
        [
            "`colour` is not a version 1 setting; remove it, or check its spelling (the settings at the top level are `version`, `evidence`, `settings`, `commits`)",
            "`evidence.shar` is not a version 1 setting; remove it, or check its spelling (the settings in `evidence` are `share`, `time`, `refusals`, `commit_trailer`)",
        ]
    );
    assert_eq!(
        problems("version = 1\n[signing]\nmode = \"kms\"\n").len(),
        1,
        "the pull-request-check decision's signing keys wait for #44"
    );
}

#[test]
fn every_problem_in_the_file_is_reported_at_once() {
    let text = "version = 1\n[evidence]\nshare = \"all\"\ntime = 3\ncommit_trailer = \"yes\"\n[commits]\nrequire_reference = 1\nreference_pattern = \"(\"\n[settings]\nsigned_by = \"keys/allowed_signers\"\n";
    let found = problems(text);
    assert_eq!(found.len(), 6, "{found:?}");
    assert!(
        found.contains(
            &"`evidence.share` is \"all\"; write one of \"commit\", \"none\"".to_string()
        )
    );
    assert!(found.contains(
        &"`evidence.time` must be a string; write one of \"date\", \"full\", \"none\"".to_string()
    ));
    assert!(found.contains(
        &"`evidence.commit_trailer` must be `true` or `false`, without quotes".to_string()
    ));
    assert!(found.contains(
        &"`commits.require_reference` must be `true` or `false`, without quotes".to_string()
    ));
    assert!(found.iter().any(|message| {
        message.starts_with("`commits.reference_pattern` is not a valid regular expression (")
    }));
    assert!(found.iter().any(|message| message.starts_with(
        "`settings.signed_by` is `keys/allowed_signers`, which is not under .malefica/config/"
    )));
}

#[test]
fn a_table_written_as_a_value_is_reported() {
    assert_eq!(
        problems("version = 1\nevidence = \"none\"\n"),
        ["`evidence` must be a table; write it as `[evidence]`"]
    );
}

#[test]
fn the_signers_file_must_be_a_plain_path_to_a_file_under_the_settings() {
    let cases = [
        ("", "is empty;"),
        (
            "/etc/allowed_signers",
            "which is not under .malefica/config/",
        ),
        (
            ".malefica/allowed_signers",
            "which is not under .malefica/config/",
        ),
        (
            ".Malefica/config/keys/allowed_signers",
            "which is not under .malefica/config/",
        ),
        (
            ".malefica/config/../keys",
            "has an empty, `.`, or `..` segment",
        ),
        (
            ".malefica/config/keys//allowed_signers",
            "has an empty, `.`, or `..` segment",
        ),
        (
            ".malefica/config/./keys/allowed_signers",
            "has an empty, `.`, or `..` segment",
        ),
        (".malefica/config/", "has an empty, `.`, or `..` segment"),
        (
            ".malefica/config\\keys",
            "holds a control character or a backslash",
        ),
        (
            ".malefica/config/keys\u{7}",
            "holds a control character or a backslash",
        ),
        (".malefica/config/gates.toml", "which is a settings file"),
        (".malefica/config/rules.toml", "which is a settings file"),
        (
            ".malefica/config/keys/missing",
            "which is not a file at the same commit",
        ),
    ];
    for (path, reason) in cases {
        let text = format!(
            "version = 1\n[settings]\nsigned_by = {}\n",
            toml::Value::String(path.to_string())
        );
        let found = problems(&text);
        assert_eq!(found.len(), 1, "{path:?}: {found:?}");
        assert!(found[0].starts_with("`settings.signed_by` "), "{found:?}");
        assert!(found[0].contains(reason), "{path:?}: {found:?}");
    }
    assert_eq!(
        problems("version = 1\n[settings]\nsigned_by = true\n"),
        [
            "`settings.signed_by` must be a string naming the allowed-signers file, such as \".malefica/config/keys/allowed_signers\""
        ]
    );
}

#[test]
fn a_pattern_that_can_match_nothing_or_never_match_is_refused() {
    for pattern in [".*", "x?", "(#[0-9]+)?", "\\b", "^", "a|"] {
        let text = format!(
            "version = 1\n[commits]\nreference_pattern = {}\n",
            toml::Value::String(pattern.to_string())
        );
        let found = problems(&text);
        assert!(
            found[0].contains("can match zero characters"),
            "{pattern}: {found:?}"
        );
    }
    let found = problems("version = 1\n[commits]\nreference_pattern = \"[^\\\\s\\\\S]\"\n");
    assert!(found[0].contains("can never match anything"), "{found:?}");
}

#[test]
fn a_pattern_has_limits_on_its_length_characters_and_size() {
    let long = "a".repeat(MAX_PATTERN_CHARS + 1);
    let longest = "a".repeat(MAX_PATTERN_CHARS);
    for (pattern, reason) in [
        ("", "must be 1 to 256 characters"),
        (long.as_str(), "must be 1 to 256 characters"),
        ("#\t[0-9]+", "holds a control character"),
        ("(\\w{100}){100}", "is too complex to compile"),
    ] {
        let text = format!(
            "version = 1\n[commits]\nreference_pattern = {}\n",
            toml::Value::String(pattern.to_string())
        );
        let found = problems(&text);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains(reason), "{pattern:?}: {found:?}");
    }
    let text = format!("version = 1\n[commits]\nreference_pattern = \"{longest}\"\n");
    assert!(read(&text).is_ok());
    assert_eq!(
        problems("version = 1\n[commits]\nreference_pattern = [\"#[0-9]+\"]\n"),
        [
            "`commits.reference_pattern` must be a string holding a regular expression, such as \"#[0-9]+|[A-Z][A-Z0-9]+-[0-9]+\""
        ]
    );
}

#[test]
fn bytes_that_are_not_utf8_or_not_toml_are_refused_with_where() {
    assert_eq!(parse(&[0xff, 0xfe], signers_only), Err(RulesError::NotUtf8));
    let error = read("version = 1\n[evidence\n").unwrap_err();
    assert!(
        matches!(error, RulesError::Syntax { line: 2, .. }),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .starts_with("rules.toml is not valid TOML at line 2")
    );
    assert!(error.to_string().ends_with("; fix the syntax"));
}

#[test]
fn invalid_files_name_the_count_and_every_problem() {
    let error = read("version = 1\ncolour = 1\nshade = 2\n").unwrap_err();
    let message = error.to_string();
    assert!(
        message
            .starts_with("rules.toml has 2 problem(s), so Malefica applies none of it: `colour`"),
        "{message}"
    );
    assert!(message.contains(" | `shade`"), "{message}");
}

/// The published schema, compiled.
pub(super) fn schema() -> jsonschema::Validator {
    let text = include_str!("../../../docs/rules.schema.json");
    let schema: serde_json::Value = serde_json::from_str(text).unwrap();
    jsonschema::validator_for(&schema).unwrap()
}

/// Whether the published schema accepts `text`, read as TOML.
pub(super) fn schema_accepts(validator: &jsonschema::Validator, text: &str) -> bool {
    let table: toml::Table = text.parse().unwrap();
    validator.is_valid(&serde_json::to_value(table).unwrap())
}

#[test]
fn the_schema_accepts_the_files_malefica_accepts() {
    let validator = schema();
    for text in [
        "version = 1\n",
        FULL,
        "version = 1\n[evidence]\n[settings]\n[commits]\n",
    ] {
        read(text).unwrap();
        assert!(schema_accepts(&validator, text), "{text}");
    }
}

#[test]
fn the_schema_cannot_tell_a_whole_float_from_the_version() {
    // JSON has one kind of number, so `1.0` read as JSON equals the version `1`;
    // docs/formats/rules.md names it as a mistake only Malefica catches.
    let text = "version = 1.0\n";
    assert!(read(text).is_err());
    assert!(schema_accepts(&schema(), text));
}

#[test]
fn the_schema_rejects_the_structural_mistakes_malefica_rejects() {
    let validator = schema();
    for text in [
        "",
        "version = 2\n",
        "version = 1\ncolour = 1\n",
        "version = 1\n[evidence]\nshare = \"all\"\n",
        "version = 1\n[evidence]\ntime = 3\n",
        "version = 1\n[evidence]\ncommit_trailer = \"yes\"\n",
        "version = 1\n[evidence]\nshar = \"none\"\n",
        "version = 1\n[settings]\nsigned_by = \"keys/allowed_signers\"\n",
        "version = 1\n[settings]\nsigned_by = \".malefica/config/gates.toml\"\n",
        "version = 1\n[settings]\nsigned_by = \".malefica/config\\\\keys\"\n",
        "version = 1\n[commits]\nreference_pattern = \"\"\n",
        "version = 1\n[commits]\nrequire_reference = 1\n",
        "version = 1\n[signing]\nmode = \"kms\"\n",
    ] {
        assert!(read(text).is_err(), "{text}");
        assert!(!schema_accepts(&validator, text), "{text}");
    }
}
