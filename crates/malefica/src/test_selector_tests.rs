//! Tests for test selector checks and template filling, from TrueNorth's
//! `test_selector_tests.rs` (vixygrey/truenorth-mcp at 24e28f7).

use std::fs;

use tempfile::TempDir;

use super::*;

fn repo_with(files: &[&str]) -> TempDir {
    let repo = TempDir::new().unwrap();
    for file in files {
        let path = repo.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "test\n").unwrap();
    }
    repo
}

#[test]
fn a_repository_test_file_and_name_are_accepted() {
    let repo = repo_with(&["tests/users_test.rs"]);
    let selector = TestSelector::validate(
        repo.path(),
        "tests/users_test.rs",
        Some("users::pagination"),
    )
    .unwrap();
    assert_eq!(selector.file, "tests/users_test.rs");
    assert_eq!(selector.name.as_deref(), Some("users::pagination"));
}

#[test]
fn the_test_file_must_exist_inside_the_repository() {
    let repo = repo_with(&["tests/a.rs"]);
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("b.rs"), "x\n").unwrap();
    for file in [
        "",
        "tests/missing.rs",
        "tests",
        "/etc/passwd",
        "../b.rs",
        "tests/../../b.rs",
    ] {
        assert!(
            TestSelector::validate(repo.path(), file, None).is_err(),
            "{file:?} must be rejected"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_symlink_that_leaves_the_repository_is_rejected() {
    let repo = repo_with(&[]);
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("b.rs"), "x\n").unwrap();
    std::os::unix::fs::symlink(outside.path().join("b.rs"), repo.path().join("link.rs")).unwrap();
    assert!(TestSelector::validate(repo.path(), "link.rs", None).is_err());
}

#[test]
fn a_secret_path_is_rejected() {
    let repo = repo_with(&[".env"]);
    assert!(TestSelector::validate(repo.path(), ".env", None).is_err());
}

#[test]
fn control_characters_and_long_values_are_rejected() {
    let repo = repo_with(&["t.rs"]);
    assert!(TestSelector::validate(repo.path(), "t.rs", Some("a\nb")).is_err());
    assert!(TestSelector::validate(repo.path(), "t.rs", Some("a\u{7}b")).is_err());
    assert!(TestSelector::validate(repo.path(), "t.rs", Some("")).is_err());
    let long = "x".repeat(MAX_TEST_NAME + 1);
    assert!(TestSelector::validate(repo.path(), "t.rs", Some(&long)).is_err());
}

#[test]
fn the_longest_test_name_is_accepted() {
    let repo = repo_with(&["t.rs"]);
    let name = "x".repeat(MAX_TEST_NAME);
    assert!(TestSelector::validate(repo.path(), "t.rs", Some(&name)).is_ok());
}

#[test]
fn an_empty_or_long_test_file_is_rejected() {
    let repo = repo_with(&["t.rs"]);
    for file in [String::new(), "x".repeat(MAX_TEST_FILE + 1)] {
        let error = TestSelector::validate(repo.path(), &file, None).unwrap_err();
        assert!(matches!(error, SelectorError::FileLength), "{error}");
    }
}

#[test]
fn rendering_substitutes_shell_quoted_values() {
    let selector = TestSelector {
        file: "tests/a b.py".to_string(),
        name: Some("it's $(touch pwned)".to_string()),
    };
    let rendered = selector.render("pytest {file}::{name} -q").unwrap();
    assert_eq!(
        rendered,
        "pytest 'tests/a b.py'::'it'\\''s $(touch pwned)' -q"
    );
}

#[test]
fn a_template_needs_a_placeholder_and_the_values_it_uses() {
    let file_only = TestSelector {
        file: "t.rs".to_string(),
        name: None,
    };
    assert!(file_only.render("cargo test").is_err(), "no placeholder");
    assert!(
        file_only.render("cargo test {name}").is_err(),
        "the template needs a test name"
    );
    assert_eq!(file_only.render("node {file}").unwrap(), "node 't.rs'");
}

#[cfg(unix)]
#[test]
fn a_rendered_command_runs_metacharacters_as_literal_arguments() {
    // The proof: a selector that tries to create a marker file must not create it.
    let repo = repo_with(&["probe.sh"]);
    let marker = repo.path().join("pwned");
    let selector = TestSelector {
        file: "probe.sh".to_string(),
        name: Some(format!("x; touch {}", marker.display())),
    };
    let rendered = selector.render("printf %s {name}").unwrap();
    let status = std::process::Command::new("/bin/sh")
        .args(["-c", &rendered])
        .current_dir(repo.path())
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert!(!marker.exists(), "the selector must not run as shell code");
}

#[test]
fn the_file_digest_is_the_sha256_of_its_bytes() {
    let repo = repo_with(&["t.rs"]);
    let selector = TestSelector::validate(repo.path(), "t.rs", None).unwrap();
    assert_eq!(
        selector.file_sha256(repo.path()).unwrap(),
        crate::digest::sha256(b"test\n")
    );
}

#[cfg(unix)]
#[test]
fn a_link_to_a_secret_inside_the_repository_is_rejected() {
    let repo = repo_with(&[".env"]);
    std::os::unix::fs::symlink(repo.path().join(".env"), repo.path().join("probe_test.rs"))
        .unwrap();
    let error = TestSelector::validate(repo.path(), "probe_test.rs", None).unwrap_err();
    assert!(matches!(error, SelectorError::FileSecret { .. }), "{error}");
}

#[test]
fn each_refusal_names_the_value_and_what_to_do() {
    let repo = repo_with(&["tests/a.rs"]);
    let cases: Vec<(SelectorError, &str)> = vec![
        (
            TestSelector::validate(repo.path(), "", None).unwrap_err(),
            "pass the path",
        ),
        (
            TestSelector::validate(repo.path(), "a\tb", None).unwrap_err(),
            "plain text",
        ),
        (
            TestSelector::validate(repo.path(), "../x.rs", None).unwrap_err(),
            "relative to the repository root",
        ),
        (
            TestSelector::validate(repo.path(), "tests/nope.rs", None).unwrap_err(),
            "create the test first",
        ),
        (
            TestSelector::validate(repo.path(), "tests", None).unwrap_err(),
            "not a directory",
        ),
        (
            TestSelector::validate(repo.path(), "tests/a.rs", Some("")).unwrap_err(),
            "leave it out",
        ),
        (
            TestSelector::validate(repo.path(), ".env", None).unwrap_err(),
            "not a secret",
        ),
        (
            TestSelector::validate(repo.path(), "tests/a.rs", Some("a\nb")).unwrap_err(),
            "plain text",
        ),
        (
            TestSelector {
                file: "tests/a.rs".to_string(),
                name: None,
            }
            .render("cargo test {name}")
            .unwrap_err(),
            "pass the name",
        ),
    ];
    for (error, next) in cases {
        assert!(error.to_string().contains(next), "{error}");
        let parameter = if matches!(
            error,
            SelectorError::NameLength
                | SelectorError::NameControl
                | SelectorError::TemplateNeedsName
        ) {
            "`test_name`"
        } else {
            "`test_file`"
        };
        assert!(error.to_string().contains(parameter), "{error}");
    }
    let selector = TestSelector {
        file: "t.rs".to_string(),
        name: None,
    };
    let error = selector.render("cargo test").unwrap_err();
    assert!(
        error.to_string().contains(".malefica/config/gates.toml"),
        "{error}"
    );
    let error = selector.file_sha256(repo.path()).unwrap_err();
    assert!(matches!(error, SelectorError::Read { .. }), "{error}");
}
