//! Unit tests for the gate environment allowlist.

use super::*;

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

#[test]
fn the_defaults_are_minimal_and_exact() {
    assert_eq!(
        GateEnvironment::defaults().names(),
        ["PATH", "HOME", "TMPDIR", "TMP", "TEMP"]
    );
    assert_eq!(
        GateEnvironment::new(&[]).unwrap(),
        GateEnvironment::defaults()
    );
}

#[test]
fn configured_names_follow_the_defaults_sorted_and_without_duplicates() {
    let environment =
        GateEnvironment::new(&strings(&["JAVA_HOME", "CARGO_HOME", "JAVA_HOME", "PATH"])).unwrap();
    assert_eq!(
        environment.names(),
        [
            "PATH",
            "HOME",
            "TMPDIR",
            "TMP",
            "TEMP",
            "CARGO_HOME",
            "JAVA_HOME"
        ]
    );
}

#[test]
fn names_are_not_trimmed_or_split() {
    let error = GateEnvironment::new(&strings(&[" JAVA_HOME", "A,B", ""])).unwrap_err();
    assert_eq!(
        error,
        EnvironmentError::Names {
            invalid: strings(&["", " JAVA_HOME", "A,B"]),
            refused: Vec::new(),
        }
    );
}

#[test]
fn invalid_names_are_rejected_together() {
    let error = GateEnvironment::new(&strings(&["GOOD", "bad-name", "9START", "é"])).unwrap_err();
    let EnvironmentError::Names { invalid, refused } = &error else {
        panic!("expected a names error, got {error:?}");
    };
    assert_eq!(invalid, &strings(&["9START", "bad-name", "é"]));
    assert!(refused.is_empty());
    assert!(!error.to_string().contains("GOOD"), "{error}");
}

#[test]
fn common_credential_classes_and_the_reserved_prefix_are_refused() {
    for name in [
        "GITHUB_TOKEN",
        "NPM_TOKEN",
        "AWS_ACCESS_KEY_ID",
        "AWS_SECRET_ACCESS_KEY",
        "CI_JOB_TOKEN",
        "SSH_AUTH_SOCK",
        "SSH_AGENT_PID",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "DOCKER_AUTH_CONFIG",
        "DATABASE_URL",
        "DB_PASSWORD",
        "SESSION_JWT",
        "OPENAI_API_KEY",
        "SIGNING_PRIVATE_KEY",
        "github_token",
        "MALEFICA_STATE_DIR",
        "malefica_anything",
    ] {
        let error = GateEnvironment::new(&strings(&[name])).unwrap_err();
        assert_eq!(
            error,
            EnvironmentError::Names {
                invalid: Vec::new(),
                refused: strings(&[name]),
            },
            "{name}"
        );
    }
}

#[test]
fn ordinary_names_that_contain_a_marker_inside_a_word_are_allowed() {
    // Segments are compared whole, so these hold no credential marker.
    GateEnvironment::new(&strings(&[
        "AUTHOR_NAME",
        "TOKENIZER_PATH",
        "SECRETARY",
        "DATABASE_HOST",
    ]))
    .unwrap();
}

#[test]
fn every_bad_name_is_reported_in_one_message_that_says_what_to_do() {
    let error =
        GateEnvironment::new(&strings(&["PROJECT_TOKEN", "bad-name", "DATABASE_URL"])).unwrap_err();
    assert_eq!(
        error.to_string(),
        "`environment.allow` in .malefica/config/gates.toml has invalid names: `bad-name`, and has credential-like or reserved names: `DATABASE_URL`, `PROJECT_TOKEN`; list only portable names (ASCII letters, digits, and `_`, not starting with a digit, at most 128 bytes) that hold no credential"
    );
}

#[test]
fn control_characters_in_a_name_are_escaped_in_the_message() {
    let error = GateEnvironment::new(&strings(&["A\nB"])).unwrap_err();
    assert!(error.to_string().contains("`A\\nB`"), "{error}");
}

#[test]
fn the_list_and_each_name_are_bounded() {
    let longest = "A".repeat(MAX_NAME_BYTES);
    GateEnvironment::new(std::slice::from_ref(&longest)).unwrap();
    let error = GateEnvironment::new(&[format!("{longest}A")]).unwrap_err();
    assert!(matches!(error, EnvironmentError::Names { .. }), "{error:?}");

    let most: Vec<String> = (0..MAX_NAMES).map(|i| format!("V{i}")).collect();
    GateEnvironment::new(&most).unwrap();
    let too_many: Vec<String> = (0..=MAX_NAMES).map(|i| format!("V{i}")).collect();
    let error = GateEnvironment::new(&too_many).unwrap_err();
    assert_eq!(
        error,
        EnvironmentError::TooMany {
            count: MAX_NAMES + 1
        }
    );
    assert!(
        error.to_string().contains("list only the variables"),
        "{error}"
    );
}

#[test]
fn select_takes_only_listed_names_that_have_values() {
    let environment = GateEnvironment::new(&strings(&["BUILD_PROFILE", "UNSET_NAME"])).unwrap();
    let lookup = |name: &str| match name {
        "PATH" => Some(OsString::from("/usr/bin")),
        "BUILD_PROFILE" => Some(OsString::from("release")),
        "USER" => Some(OsString::from("someone")),
        _ => None,
    };
    assert_eq!(
        environment.select(lookup),
        [
            ("PATH".to_string(), OsString::from("/usr/bin")),
            ("BUILD_PROFILE".to_string(), OsString::from("release")),
        ]
    );
}
