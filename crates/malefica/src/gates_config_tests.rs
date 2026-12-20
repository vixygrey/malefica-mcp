//! Unit tests for reading `gates.toml`.

use super::*;
use crate::file_class::{ClassKey, FileClass};

const MINIMAL: &str = r#"
version = 1

[[verify.command]]
name = "test"
run = "cargo test --locked"

[test]
template = "cargo test --locked {name}"
"#;

fn problems(text: &str) -> Vec<Problem> {
    match parse(text.as_bytes()) {
        Err(GatesError::Invalid { problems }) => problems,
        other => panic!("expected problems, got {other:?}"),
    }
}

fn keys(text: &str) -> Vec<(String, Option<usize>)> {
    problems(text)
        .into_iter()
        .map(|problem| (problem.key, problem.entry))
        .collect()
}

fn only_message(text: &str) -> String {
    let problems = problems(text);
    assert_eq!(problems.len(), 1, "{problems:?}");
    problems[0].message.clone()
}

#[test]
fn a_minimal_file_gets_every_default() {
    let config = parse(MINIMAL.as_bytes()).unwrap();
    assert_eq!(config.verify().len(), 1);
    assert_eq!(config.verify()[0].name(), "test");
    assert_eq!(config.verify()[0].run(), "cargo test --locked");
    assert_eq!(config.verify()[0].timeout(), DEFAULT_VERIFY_TIMEOUT);
    assert_eq!(config.test().template(), "cargo test --locked {name}");
    assert_eq!(config.test().timeout(), DEFAULT_TEST_TIMEOUT);
    assert_eq!(config.max_wait(), DEFAULT_MAX_WAIT);
    assert_eq!(config.files(), &FileClasses::defaults());
    assert_eq!(config.environment(), &GateEnvironment::defaults());
}

#[test]
fn the_example_from_adr_0007_reads_as_written() {
    let text = r#"
version = 1

[verify]
timeout = "10m"

[[verify.command]]
name = "test"
run = "cargo test --locked"

[[verify.command]]
name = "lint"
run = "cargo clippy --locked -- -D warnings"
timeout = "90s"

[test]
template = "cargo test --locked {name}"
timeout = "5m"

[files]
test = ["tests/**", "**/*_test.rs"]
build = ["Cargo.toml", "Cargo.lock", "build.rs"]
other = ["docs/**", "*.md"]

[environment]
allow = ["DATABASE_HOST"]

[queue]
max_wait = "15m"
"#;
    let config = parse(text.as_bytes()).unwrap();
    let names: Vec<&str> = config.verify().iter().map(VerifyCommand::name).collect();
    assert_eq!(names, ["test", "lint"]);
    assert_eq!(config.verify()[0].timeout(), Duration::from_secs(600));
    assert_eq!(config.verify()[1].timeout(), Duration::from_secs(90));
    assert_eq!(config.test().timeout(), Duration::from_secs(300));
    assert_eq!(config.max_wait(), Duration::from_secs(900));
    assert_eq!(config.files().patterns(ClassKey::Test).len(), 2);
    assert_eq!(
        config.files().classify("crates/a/src/x_test.rs").unwrap(),
        FileClass::Test
    );
    assert_eq!(
        config.files().classify("README.md").unwrap(),
        FileClass::Other
    );
    assert!(
        config
            .environment()
            .names()
            .contains(&"DATABASE_HOST".to_string())
    );
}

#[test]
fn verify_timeout_applies_to_commands_without_their_own() {
    let text = MINIMAL.replace("version = 1\n", "version = 1\n[verify]\ntimeout = \"2m\"\n");
    let config = parse(text.as_bytes()).unwrap();
    assert_eq!(config.verify()[0].timeout(), Duration::from_secs(120));
}

#[test]
fn required_settings_are_named_when_missing() {
    assert_eq!(
        keys("version = 1\n"),
        [("verify".to_string(), None), ("test".to_string(), None)]
    );
    let message = only_message("[test]\ntemplate = \"x {name}\"\n");
    assert_eq!(
        message,
        "`version` is missing; add `version = 1` at the top"
    );
    assert_eq!(
        keys("version = 1\n[verify]\n[test]\n"),
        [
            ("verify.command".to_string(), None),
            ("test.template".to_string(), None)
        ]
    );
    assert_eq!(
        keys("version = 1\n[[verify.command]]\n[test]\ntemplate = \"t {file}\"\n"),
        [
            ("verify.command.name".to_string(), Some(1)),
            ("verify.command.run".to_string(), Some(1))
        ]
    );
}

#[test]
fn another_version_stops_the_reading_there() {
    let text = MINIMAL.replace("version = 1", "version = 2\nnonsense = true");
    assert_eq!(
        only_message(&text),
        "`version` is 2, but this Malefica reads only version 1; upgrade Malefica, or write `version = 1`"
    );
    let text = MINIMAL.replace("version = 1", "version = \"1\"");
    assert_eq!(
        only_message(&text),
        "`version` must be the integer 1; write `version = 1`"
    );
}

#[test]
fn unknown_keys_are_named_with_their_full_key_at_every_level() {
    let text = MINIMAL.replace("version = 1\n", "version = 1\ncolour = true\n")
        + "[files]\ntests = []\n[environment]\nallowed = []\n[queue]\nmax = \"1m\"\n";
    let text = text.replace(
        "run = \"cargo test --locked\"",
        "run = \"cargo test --locked\"\nphase = \"x\"",
    );
    let text = text.replace("[test]\n", "[test]\nfile = \"x\"\n");
    assert_eq!(
        keys(&text),
        [
            ("colour".to_string(), None),
            ("verify.command.phase".to_string(), Some(1)),
            ("test.file".to_string(), None),
            ("files.tests".to_string(), None),
            ("environment.allowed".to_string(), None),
            ("queue.max".to_string(), None),
        ]
    );
    let message = problems(&text)[0].message.clone();
    assert_eq!(
        message,
        "`colour` is not a version 1 setting; remove it, or check its spelling (the settings at the top level are `version`, `verify`, `test`, `files`, `environment`, `queue`)"
    );
    let message = problems(&text)[1].message.clone();
    assert!(
        message.starts_with("`phase` in `verify.command` entry 1 is not a version 1 setting"),
        "{message}"
    );
}

#[test]
fn every_problem_is_reported_at_once_and_nothing_is_applied() {
    let text = r#"
version = 1
[verify]
timeout = "forever"
[[verify.command]]
name = "Test"
run = ""
[[verify.command]]
name = "lint"
run = "cargo clippy"
timeout = 5
[test]
template = "cargo test"
[files]
other = ["!docs/**"]
[environment]
allow = ["GITHUB_TOKEN"]
[queue]
max_wait = "0s"
"#;
    assert_eq!(
        keys(text),
        [
            ("verify.timeout".to_string(), None),
            ("verify.command.name".to_string(), Some(1)),
            ("verify.command.run".to_string(), Some(1)),
            ("verify.command.timeout".to_string(), Some(2)),
            ("test.template".to_string(), None),
            ("files.other".to_string(), Some(1)),
            ("environment.allow".to_string(), None),
            ("queue.max_wait".to_string(), None),
        ]
    );
    let error = parse(text.as_bytes()).unwrap_err();
    let shown = error.to_string();
    assert!(
        shown.starts_with("gates.toml has 8 problem(s), so Malefica applies none of it: `verify.timeout` is \"forever\""),
        "{shown}"
    );
}

#[test]
fn values_of_the_wrong_type_say_how_to_write_them() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "verify",
            "verify = 1\n[test]\ntemplate = \"t {name}\"",
            "`verify` must be a table; write it as `[verify]`",
        ),
        (
            "verify.command",
            "[verify]\ncommand = \"x\"\n[test]\ntemplate = \"t {name}\"",
            "`verify.command` must be an array of tables; write each command as `[[verify.command]]`",
        ),
        (
            "verify.command",
            "[verify]\ncommand = [1]\n[test]\ntemplate = \"t {name}\"",
            "`verify.command` entry 1 must be a table with a `name` and a `run`; write it as `[[verify.command]]`",
        ),
        (
            "verify.command.run",
            "[[verify.command]]\nname = \"t\"\nrun = 1\n[test]\ntemplate = \"t {name}\"",
            "`run` in `verify.command` entry 1 must be a string; put the value in double quotes",
        ),
        (
            "files.test",
            "[[verify.command]]\nname = \"t\"\nrun = \"t\"\n[test]\ntemplate = \"t {name}\"\n[files]\ntest = \"tests/**\"",
            "`files.test` must be an array of strings, such as `[\"a\", \"b\"]`",
        ),
        (
            "files.test",
            "[[verify.command]]\nname = \"t\"\nrun = \"t\"\n[test]\ntemplate = \"t {name}\"\n[files]\ntest = [1]",
            "`files.test` entry 1 must be a string; put it in double quotes",
        ),
        (
            "files",
            "files = []\n[[verify.command]]\nname = \"t\"\nrun = \"t\"\n[test]\ntemplate = \"t {name}\"",
            "`files` must be a table; write it as `[files]`",
        ),
        (
            "queue",
            "queue = 1\n[[verify.command]]\nname = \"t\"\nrun = \"t\"\n[test]\ntemplate = \"t {name}\"",
            "`queue` must be a table; write it as `[queue]`",
        ),
        (
            "environment",
            "environment = 1\n[[verify.command]]\nname = \"t\"\nrun = \"t\"\n[test]\ntemplate = \"t {name}\"",
            "`environment` must be a table; write it as `[environment]`",
        ),
        (
            "test.timeout",
            "[[verify.command]]\nname = \"t\"\nrun = \"t\"\n[test]\ntemplate = \"t {name}\"\ntimeout = 60",
            "`test.timeout` must be a duration string such as \"90s\", \"10m\", or \"1h\"",
        ),
    ];
    for (key, body, message) in cases {
        let problems = problems(&format!("version = 1\n{body}\n"));
        assert_eq!(problems.len(), 1, "{key}: {problems:?}");
        assert_eq!(problems[0].key, *key);
        assert_eq!(problems[0].message, *message);
    }
}

#[test]
fn verify_commands_are_bounded_and_named_once_each() {
    let none = "version = 1\n[verify]\ncommand = []\n[test]\ntemplate = \"t {name}\"\n";
    assert_eq!(
        only_message(none),
        "`verify.command` lists 0 commands; list 1 to 20"
    );
    let mut many = String::from("version = 1\n[test]\ntemplate = \"t {name}\"\n");
    for index in 0..=MAX_VERIFY_COMMANDS {
        many.push_str(&format!(
            "[[verify.command]]\nname = \"c{index}\"\nrun = \"true\"\n"
        ));
    }
    assert_eq!(
        only_message(&many),
        "`verify.command` lists 21 commands; list 1 to 20"
    );
    let twice = MINIMAL.replace(
        "[test]",
        "[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]",
    );
    assert_eq!(
        only_message(&twice),
        "`name` in `verify.command` entry 2 is `test`, which another verify command already uses; give each command its own name"
    );
}

#[test]
fn command_names_are_plain_identifiers() {
    for good in [
        "test",
        "lint",
        "type-check",
        "a1",
        "security_scan",
        &"a".repeat(MAX_NAME_CHARS),
    ] {
        let text = MINIMAL.replace("name = \"test\"", &format!("name = \"{good}\""));
        parse(text.as_bytes()).unwrap();
    }
    for bad in [
        "",
        "Test",
        "1test",
        "-x",
        "a b",
        "tést",
        &"a".repeat(MAX_NAME_CHARS + 1),
    ] {
        let text = MINIMAL.replace("name = \"test\"", &format!("name = \"{bad}\""));
        let message = only_message(&text);
        assert!(
            message.contains("lowercase ASCII letters"),
            "{bad:?}: {message}"
        );
    }
}

#[test]
fn commands_are_single_lines_of_bounded_plain_text() {
    let cases = [
        ("", "is empty; write the command to run"),
        ("   ", "is empty; write the command to run"),
        ("cargo test\\nrm -rf /", "contains a control character"),
        ("cargo\\ttest", "contains a control character"),
        ("echo \\u001b[2Jcleared", "contains a control character"),
    ];
    for (run, reason) in cases {
        let text = MINIMAL.replace("run = \"cargo test --locked\"", &format!("run = \"{run}\""));
        let message = only_message(&text);
        assert!(message.contains(reason), "{run:?}: {message}");
    }
    let long = "x".repeat(MAX_COMMAND_BYTES + 1);
    let text = MINIMAL.replace(
        "run = \"cargo test --locked\"",
        &format!("run = \"{long}\""),
    );
    assert!(only_message(&text).contains("move the steps into a script"));
    let longest = "x".repeat(MAX_COMMAND_BYTES);
    let text = MINIMAL.replace(
        "run = \"cargo test --locked\"",
        &format!("run = \"{longest}\""),
    );
    parse(text.as_bytes()).unwrap();
}

#[test]
fn durations_are_whole_numbers_of_one_unit() {
    for (text, seconds) in [
        ("1s", 1),
        ("90s", 90),
        ("10m", 600),
        ("1h", 3600),
        ("24h", 86_400),
        ("1440m", 86_400),
    ] {
        assert_eq!(
            parse_duration(text).unwrap(),
            Duration::from_secs(seconds),
            "{text}"
        );
    }
    for text in [
        "", "s", "0s", "010m", "10", "1.5m", "1d", "-1m", "1 m", "1m30s", "1M", "9999999s", "1h\n",
    ] {
        let reason = parse_duration(text).unwrap_err();
        assert!(reason.contains("not a duration"), "{text:?}: {reason}");
    }
    for text in ["25h", "86401s", "1441m"] {
        let reason = parse_duration(text).unwrap_err();
        assert!(
            reason.contains("longer than the 24 hours allowed"),
            "{text}: {reason}"
        );
    }
}

#[test]
fn file_class_and_environment_problems_keep_their_key_and_entry() {
    let text = MINIMAL.to_string()
        + "[files]\nbuild = [\"*.toml\", \"a//b\"]\n[environment]\nallow = [\"bad-name\"]\n";
    let problems = problems(&text);
    assert_eq!(problems[0].key, "files.build");
    assert_eq!(problems[0].entry, Some(2));
    assert_eq!(
        problems[0].message,
        "`files.build` entry 2, `a//b`, contains an empty segment (`//`); separate segments with a single `/`"
    );
    assert_eq!(problems[1].key, "environment.allow");
    assert!(
        problems[1]
            .message
            .starts_with("`environment.allow` has invalid names: `bad-name`")
    );
    let many: Vec<String> = (0..=crate::file_class::MAX_PATTERNS)
        .map(|i| format!("\"f{i}\""))
        .collect();
    let text = MINIMAL.to_string() + &format!("[files]\nother = [{}]\n", many.join(", "));
    assert_eq!(keys(&text), [("files.other".to_string(), None)]);
}

#[test]
fn present_lists_replace_defaults_and_missing_lists_keep_them() {
    let text = MINIMAL.to_string() + "[files]\nother = []\n[environment]\n";
    let config = parse(text.as_bytes()).unwrap();
    assert!(config.files().patterns(ClassKey::Other).is_empty());
    assert_eq!(
        config.files().patterns(ClassKey::Test).len(),
        crate::file_class::DEFAULT_TEST.len()
    );
    assert_eq!(config.environment(), &GateEnvironment::defaults());
}

#[test]
fn syntax_errors_give_the_line_and_column() {
    let error = parse(b"version = 1\n[verify\n").unwrap_err();
    let GatesError::Syntax { line, column, .. } = &error else {
        panic!("expected a syntax error, got {error:?}");
    };
    assert_eq!((*line, *column), (2, 8));
    assert!(
        error
            .to_string()
            .starts_with("gates.toml is not valid TOML at line 2, column 8: "),
        "{error}"
    );
    assert!(error.to_string().ends_with("; fix the syntax"), "{error}");
}

#[test]
fn bytes_that_are_not_utf8_are_refused() {
    assert_eq!(
        parse(b"version = 1\n\xff").unwrap_err(),
        GatesError::NotUtf8
    );
    assert!(GatesError::NotUtf8.to_string().contains("save it as UTF-8"));
}

#[test]
fn line_and_column_count_characters_from_one() {
    assert_eq!(line_and_column("abc", 0), (1, 1));
    assert_eq!(line_and_column("ab\ncdé\nf", 8), (3, 1));
    assert_eq!(line_and_column("ab\ncdé", 7), (2, 4));
    assert_eq!(line_and_column("ab", 99), (1, 3));
}

#[test]
fn templates_that_quote_the_selector_safely_are_accepted() {
    for template in [
        "cargo test --locked {name}",
        "cargo test --locked -- --exact {name}",
        "pytest {file}::{name} -q",
        "go test -run {name} ./...",
        "npm test -- {file}",
        "env RUST_LOG=debug cargo test {name}",
        "cd crates/core && cargo test {name}",
        "(cd web; npx vitest run {file})",
        "echo 'running' && pytest {file}",
        "printf \"%s\" ok; pytest {file}",
        "bundle exec rspec {file}#{name}",
        "x={name}",
    ] {
        assert_eq!(template_problem(template), None, "{template}");
    }
}

#[test]
fn templates_that_would_break_the_selector_quoting_are_refused() {
    for (template, reason) in [
        ("cargo test", "has neither `{file}` nor `{name}`"),
        ("pytest -k \"{name}\"", "puts `{name}` inside double quotes"),
        ("pytest -k '{name}'", "puts `{name}` inside single quotes"),
        ("echo `cat {file}`", "puts `{file}` inside backquotes"),
        ("cargo test \\{name}", "puts `{name}` right after `\\`"),
        ("echo ${name}", "puts `{name}` right after `$`"),
        ("cargo test # {name}", "puts `{name}` inside a comment"),
        (
            "pytest {file} -k \"x {name}\"",
            "puts `{name}` inside double quotes",
        ),
        ("echo \"a\\\"{name}\"", "puts `{name}` inside double quotes"),
    ] {
        let problem = template_problem(template).unwrap_or_default();
        assert!(problem.contains(reason), "{template}: {problem}");
    }
    let problem = template_problem("pytest -k '{name}'").unwrap();
    assert!(
        problem.ends_with("because Malefica quotes the value itself"),
        "{problem}"
    );
}

#[test]
fn a_hash_inside_a_word_is_not_a_comment() {
    assert_eq!(template_problem("rspec spec/a_spec.rb#{name}"), None);
    assert_eq!(template_problem("a#b {name}"), None);
    assert!(template_problem("a #b {name}").is_some());
    assert!(template_problem("a;#b {name}").is_some());
}

#[test]
fn a_template_problem_is_reported_under_its_key() {
    let text = MINIMAL.replace("cargo test --locked {name}", "pytest -k '{name}'");
    let problems = problems(&text);
    assert_eq!(problems[0].key, "test.template");
    assert!(
        problems[0]
            .message
            .starts_with("`test.template` puts `{name}` inside single quotes")
    );
}

#[test]
fn problems_display_as_their_message() {
    let problem = Problem {
        key: "queue.max_wait".to_string(),
        entry: None,
        message: "`queue.max_wait` is wrong".to_string(),
    };
    assert_eq!(problem.to_string(), "`queue.max_wait` is wrong");
}

/// The published schema, compiled.
pub(super) fn schema() -> jsonschema::Validator {
    let text = include_str!("../../../docs/gates.schema.json");
    let schema: serde_json::Value = serde_json::from_str(text).unwrap();
    jsonschema::validator_for(&schema).unwrap()
}

/// Whether the published schema accepts `text`, read as TOML.
pub(super) fn schema_accepts(validator: &jsonschema::Validator, text: &str) -> bool {
    let table: toml::Table = text.parse().unwrap();
    validator.is_valid(&serde_json::to_value(table).unwrap())
}

#[test]
fn the_schema_cannot_tell_a_whole_float_from_the_version() {
    // JSON has one kind of number, so `1.0` read as JSON equals the version `1`;
    // docs/formats/gates.md names it as a mistake only Malefica catches.
    let text = MINIMAL.replace("version = 1\n", "version = 1.0\n");
    assert_eq!(
        only_message(&text),
        "`version` must be the integer 1; write `version = 1`"
    );
    assert!(schema_accepts(&schema(), &text));
}

#[test]
fn the_schema_accepts_the_examples_malefica_accepts() {
    let validator = schema();
    assert!(schema_accepts(&validator, MINIMAL));
    let full = MINIMAL.to_string()
        + "[files]\ntest = [\"tests/**\"]\nbuild = []\nother = [\"*.md\", \"app/?id?/page.tsx\"]\n[environment]\nallow = [\"DATABASE_HOST\"]\n[queue]\nmax_wait = \"15m\"\n";
    parse(full.as_bytes()).unwrap();
    assert!(schema_accepts(&validator, &full));
    let defaults = crate::file_class::DEFAULT_TEST
        .iter()
        .chain(crate::file_class::DEFAULT_BUILD)
        .chain(crate::file_class::DEFAULT_OTHER)
        .map(|p| format!("{p:?}"))
        .collect::<Vec<_>>();
    for chunk in defaults.chunks(150) {
        let text = MINIMAL.to_string() + &format!("[files]\nother = [{}]\n", chunk.join(", "));
        parse(text.as_bytes()).unwrap();
        assert!(schema_accepts(&validator, &text));
    }
}

#[test]
fn the_schema_rejects_the_structural_mistakes_malefica_rejects() {
    let validator = schema();
    for text in [
        MINIMAL.replace("version = 1", "version = 2"),
        MINIMAL.replace("version = 1\n", ""),
        MINIMAL.replace("version = 1\n", "version = 1\ncolour = 1\n"),
        MINIMAL.replace("run = \"cargo test --locked\"", ""),
        MINIMAL.replace("name = \"test\"", "name = \"Test\""),
        MINIMAL.replace("cargo test --locked {name}", "cargo test"),
        MINIMAL.to_string() + "timeout = \"10\"\n",
        MINIMAL.to_string() + "[files]\nother = [\"!docs/**\"]\n",
        MINIMAL.to_string() + "[files]\nother = [\"src**\"]\n",
        MINIMAL.to_string() + "[files]\nother = [\"./a\"]\n",
        MINIMAL.to_string() + "[environment]\nallow = [\"bad-name\"]\n",
        MINIMAL.to_string() + "[queue]\nmax_wait = \"0s\"\n",
        "version = 1\n[test]\ntemplate = \"t {name}\"\n".to_string(),
    ] {
        assert!(parse(text.as_bytes()).is_err(), "{text}");
        assert!(
            !schema_accepts(&validator, &text),
            "the schema accepts:\n{text}"
        );
    }
}

#[test]
fn the_example_in_the_specification_is_valid() {
    let spec = include_str!("../../../docs/formats/gates.md");
    let section = spec.split("## The file\n").nth(1).unwrap();
    let example = section
        .split("```toml\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .unwrap();
    let config = parse(example.as_bytes()).unwrap();
    assert_eq!(config.verify().len(), 2);
    assert_eq!(config.verify()[1].timeout(), Duration::from_secs(20 * 60));
    assert!(schema_accepts(&schema(), example));
}
