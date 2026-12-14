//! Property tests for `gates.toml`: every valid file reads back exactly, any one bad
//! value rejects the whole file, and no accepted test template lets the selector run
//! as shell code.

use std::process::Command;

use proptest::prelude::*;
use tempfile::TempDir;

use super::*;
use crate::test_selector::TestSelector;

fn duration() -> impl Strategy<Value = (String, Duration)> {
    prop_oneof![
        (1u64..=86_400).prop_map(|n| (format!("{n}s"), Duration::from_secs(n))),
        (1u64..=1_440).prop_map(|n| (format!("{n}m"), Duration::from_secs(n * 60))),
        (1u64..=24).prop_map(|n| (format!("{n}h"), Duration::from_secs(n * 3600))),
    ]
}

fn command_text() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9 ./=-]{0,40}"
}

prop_compose! {
    fn verify_command()(
        run in command_text(),
        timeout in proptest::option::of(duration()),
    ) -> (String, Option<(String, Duration)>) {
        (run, timeout)
    }
}

prop_compose! {
    fn valid_file()(
        commands in proptest::collection::vec(verify_command(), 1..5),
        verify_timeout in proptest::option::of(duration()),
        test_timeout in proptest::option::of(duration()),
        max_wait in proptest::option::of(duration()),
    ) -> (String, Vec<(String, String, Duration)>, Duration, Duration) {
        let mut text = String::from("version = 1\n");
        if let Some((written, _)) = &verify_timeout {
            text.push_str(&format!("[verify]\ntimeout = \"{written}\"\n"));
        }
        let default = verify_timeout.as_ref().map_or(DEFAULT_VERIFY_TIMEOUT, |(_, d)| *d);
        let mut expected = Vec::new();
        for (index, (run, timeout)) in commands.iter().enumerate() {
            let name = format!("c{index}");
            text.push_str(&format!("[[verify.command]]\nname = \"{name}\"\nrun = \"{run}\"\n"));
            if let Some((written, _)) = timeout {
                text.push_str(&format!("timeout = \"{written}\"\n"));
            }
            expected.push((name, run.clone(), timeout.as_ref().map_or(default, |(_, d)| *d)));
        }
        text.push_str("[test]\ntemplate = \"cargo test {name}\"\n");
        if let Some((written, _)) = &test_timeout {
            text.push_str(&format!("timeout = \"{written}\"\n"));
        }
        if let Some((written, _)) = &max_wait {
            text.push_str(&format!("[queue]\nmax_wait = \"{written}\"\n"));
        }
        let test = test_timeout.map_or(DEFAULT_TEST_TIMEOUT, |(_, d)| d);
        let wait = max_wait.map_or(DEFAULT_MAX_WAIT, |(_, d)| d);
        (text, expected, test, wait)
    }
}

/// A piece of a test template, from shell syntax that changes quoting.
fn template_piece() -> impl Strategy<Value = &'static str> {
    proptest::sample::select(vec![
        " ", "printf", "%s", "x", "'", "\"", "`", "\\", "$", "#", ";", "(", ")", "{name}",
        "{file}", "=", "&&", "|", "$(", "${", "}",
    ])
}

/// Values that would create the marker file if they reached the shell as code.
const INJECTIONS: [&str; 5] = [
    "$(touch pwned)",
    "`touch pwned`",
    "x; touch pwned",
    "'; touch pwned; '",
    "\"; touch pwned; \"",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_valid_file_reads_back_exactly((text, expected, test, wait) in valid_file()) {
        let config = parse(text.as_bytes()).unwrap();
        let read: Vec<(String, String, Duration)> = config
            .verify()
            .iter()
            .map(|c| (c.name().to_string(), c.run().to_string(), c.timeout()))
            .collect();
        prop_assert_eq!(read, expected);
        prop_assert_eq!(config.test().timeout(), test);
        prop_assert_eq!(config.max_wait(), wait);
    }

    #[test]
    fn one_bad_value_anywhere_rejects_the_whole_file(
        (text, _, _, _) in valid_file(),
        which in 0usize..5,
    ) {
        let broken = match which {
            0 => text.replacen("name = \"c0\"", "name = \"C0\"", 1),
            1 => text.replacen("run = \"", "run = \"\\n", 1),
            2 => text.replace("cargo test {name}", "cargo test"),
            3 => format!("{text}[files]\nother = [\"[x]\"]\n"),
            _ => format!("{text}unknown = 1\n"),
        };
        let rejected = matches!(parse(broken.as_bytes()), Err(GatesError::Invalid { .. }));
        prop_assert!(rejected, "{}", broken);
    }

    #[test]
    fn a_duration_reads_as_its_number_of_units((written, duration) in duration()) {
        prop_assert_eq!(parse_duration(&written).unwrap(), duration);
    }

}

proptest! {
    // Most random templates are rejected, correctly, so this test needs more room for
    // rejections than the default to reach its 256 accepted cases.
    #![proptest_config(ProptestConfig {
        cases: 256,
        max_global_rejects: 20_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn no_accepted_template_lets_the_selector_run_as_code(
        pieces in proptest::collection::vec(template_piece(), 1..10),
        injection in proptest::sample::select(INJECTIONS.to_vec()),
    ) {
        let template = format!("printf %s {}", pieces.concat());
        prop_assume!(template_problem(&template).is_none());
        let dir = TempDir::new().unwrap();
        let selector = TestSelector {
            file: format!("t{injection}.rs"),
            name: Some(injection.to_string()),
        };
        let Ok(rendered) = selector.render(&template) else {
            return Ok(());
        };
        let status = Command::new("/bin/sh")
            .args(["-c", &rendered])
            .current_dir(dir.path())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        prop_assert!(status.code().is_some());
        prop_assert!(!dir.path().join("pwned").exists(), "{} ran the selector: {}", template, rendered);
    }
}

/// A pattern built from valid segments, including spaces, dots, and non-ASCII text.
fn file_pattern_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            1 => Just("**".to_string()),
            6 => "[ab.*?é ]{1,4}".prop_filter("valid segment", |s| {
                s != "." && s != ".." && !s.contains("**")
            }),
        ],
        1..4,
    )
    .prop_map(|segments| segments.join("/"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_schema_accepts_every_file_malefica_accepts((text, _, _, _) in valid_file()) {
        let validator = super::tests::schema();
        prop_assert!(super::tests::schema_accepts(&validator, &text), "{}", text);
    }

    #[test]
    fn the_schema_never_rejects_a_pattern_malefica_accepts(pattern in file_pattern_text()) {
        prop_assume!(crate::file_pattern::FilePattern::parse(&pattern).is_ok());
        let validator = super::tests::schema();
        let text = format!(
            "version = 1\n[[verify.command]]\nname = \"t\"\nrun = \"t\"\n[test]\ntemplate = \"t {{name}}\"\n[files]\nother = [{}]\n",
            serde_json::to_string(&pattern).unwrap()
        );
        parse(text.as_bytes()).unwrap();
        prop_assert!(super::tests::schema_accepts(&validator, &text), "{:?}", pattern);
    }

    #[test]
    fn the_schema_rejects_every_pattern_with_a_reserved_character(
        before in "[ab/*]{0,4}",
        reserved in proptest::sample::select(vec!['!', '[', ']', '{', '}', '\\']),
        after in "[ab/*]{0,4}",
    ) {
        let pattern = format!("{before}{reserved}{after}");
        let validator = super::tests::schema();
        let text = format!(
            "version = 1\n[[verify.command]]\nname = \"t\"\nrun = \"t\"\n[test]\ntemplate = \"t {{name}}\"\n[files]\nother = [{}]\n",
            serde_json::to_string(&pattern).unwrap()
        );
        prop_assert!(!super::tests::schema_accepts(&validator, &text), "{:?}", pattern);
    }

    #[test]
    fn the_schema_never_rejects_a_command_malefica_accepts(run in "[ -~é\u{a0}\u{feff}]{1,30}") {
        let text = format!(
            "version = 1\n[[verify.command]]\nname = \"t\"\nrun = {}\n[test]\ntemplate = \"t {{name}}\"\n",
            serde_json::to_string(&run).unwrap()
        );
        prop_assume!(parse(text.as_bytes()).is_ok());
        let validator = super::tests::schema();
        prop_assert!(super::tests::schema_accepts(&validator, &text), "{:?}", run);
    }
}
