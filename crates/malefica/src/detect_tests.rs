//! Tests for detection, on real directories.

use std::fs;
use std::os::unix::fs::symlink;

use tempfile::{TempDir, tempdir};

use super::*;

fn project(files: &[(&str, &str)]) -> (TempDir, Detected) {
    let root = tempdir().unwrap();
    for (path, body) in files {
        fs::write(root.path().join(path), body).unwrap();
    }
    let detected = detect(&RepositoryFs::open(root.path()).unwrap());
    (root, detected)
}

fn languages(detected: &Detected) -> Vec<Language> {
    detected.found.iter().map(|found| found.language).collect()
}

#[test]
fn a_rust_project_gets_its_tests_its_lints_and_its_template() {
    let (_root, detected) = project(&[("Cargo.toml", "[package]\nname = \"a\"\n")]);
    assert_eq!(
        detected.verify(),
        [
            ("rust-test", "cargo test --locked"),
            ("rust-lint", "cargo clippy --locked -- -D warnings")
        ]
    );
    assert_eq!(detected.template(), Some("cargo test --locked {name}"));
    assert_eq!(detected.found[0].file, "Cargo.toml");
    assert!(detected.notes.is_empty());
}

#[test]
fn several_languages_add_their_commands_in_order_and_the_first_gives_the_template() {
    let (_root, detected) = project(&[
        ("package.json", r#"{"scripts": {"test": "vitest run"}}"#),
        ("go.mod", "module example.com/a\n"),
        ("pytest.ini", "[pytest]\n"),
    ]);
    assert_eq!(
        languages(&detected),
        [Language::Go, Language::Python, Language::JavaScript]
    );
    assert_eq!(
        detected.verify(),
        [
            ("go-test", "go test ./..."),
            ("python-test", "python3 -m pytest"),
            ("javascript-test", "npm test")
        ]
    );
    assert_eq!(detected.template(), Some("go test ./... -run {name}"));
}

#[test]
fn nothing_found_gives_no_commands_and_no_template() {
    let (_root, detected) = project(&[("README.md", "hello\n")]);
    assert!(detected.found.is_empty());
    assert!(detected.verify().is_empty());
    assert_eq!(detected.template(), None);
}

#[test]
fn each_pytest_configuration_file_shows_python() {
    for (file, body) in [
        ("pytest.ini", ""),
        (
            "pyproject.toml",
            "[tool.pytest.ini_options]\naddopts = \"-q\"\n",
        ),
        ("setup.cfg", "[metadata]\nname = a\n\n[tool:pytest]\n"),
        ("tox.ini", "[tox]\n  [pytest]  \n"),
        ("conftest.py", "import pytest\n"),
    ] {
        let (_root, detected) = project(&[(file, body)]);
        assert_eq!(languages(&detected), [Language::Python], "{file}");
        assert_eq!(detected.found[0].file, file);
        assert_eq!(
            detected.template(),
            Some("python3 -m pytest {file}::{name}")
        );
    }
}

#[test]
fn python_files_without_pytest_show_nothing() {
    let (_root, detected) = project(&[
        ("pyproject.toml", "[tool.ruff]\nline-length = 100\n"),
        ("setup.cfg", "[metadata]\nname = a\n# [tool:pytest]\n"),
        ("tox.ini", "[tox]\nenvlist = py3\n"),
        ("requirements.txt", "pytest\n"),
    ]);
    assert!(detected.found.is_empty(), "{detected:?}");
    assert!(detected.notes.is_empty());
}

#[test]
fn only_a_real_npm_test_script_shows_javascript() {
    for package in [
        r#"{"name": "a"}"#.to_string(),
        r#"{"scripts": {"build": "tsc"}}"#.to_string(),
        r#"{"scripts": {"test": "  "}}"#.to_string(),
        r#"{"scripts": {"test": 3}}"#.to_string(),
        serde_json::json!({"scripts": {"test": NPM_PLACEHOLDER}}).to_string(),
    ] {
        let (_root, detected) = project(&[("package.json", &package)]);
        assert!(detected.found.is_empty(), "{package}");
    }
    let (_root, detected) = project(&[("package.json", r#"{"scripts": {"test": "jest"}}"#)]);
    assert_eq!(languages(&detected), [Language::JavaScript]);
    assert_eq!(detected.template(), Some("npm test -- {file}"));
}

#[test]
fn files_that_cannot_be_read_or_parsed_are_noted_and_skipped() {
    let (root, _) = project(&[]);
    let elsewhere = tempdir().unwrap();
    fs::write(elsewhere.path().join("Cargo.toml"), "[package]\n").unwrap();
    symlink(
        elsewhere.path().join("Cargo.toml"),
        root.path().join("Cargo.toml"),
    )
    .unwrap();
    fs::write(root.path().join("package.json"), "{ not json").unwrap();
    fs::write(root.path().join("pyproject.toml"), "[tool.pytest").unwrap();
    let detected = detect(&RepositoryFs::open(root.path()).unwrap());
    assert!(detected.found.is_empty(), "{detected:?}");
    assert_eq!(detected.notes.len(), 3, "{:?}", detected.notes);
    assert!(detected.notes[0].starts_with("`Cargo.toml` was not read: "));
    assert!(
        detected.notes[1].starts_with("`pyproject.toml` is not valid TOML (")
            && detected.notes[1].ends_with("), so it was not read for a pytest configuration"),
        "{}",
        detected.notes[1]
    );
    assert!(detected.notes[2].starts_with("`package.json` is not valid JSON ("));
}

#[test]
fn every_language_has_its_names_and_a_template_malefica_accepts() {
    for language in Language::ALL {
        assert!(!language.title().is_empty());
        for (name, _) in language.verify() {
            assert!(name.starts_with(&format!("{}-", language.name())), "{name}");
        }
        let gates = format!(
            "version = 1\n[[verify.command]]\nname = \"{}\"\nrun = \"{}\"\n[test]\ntemplate = \"{}\"\n",
            language.verify()[0].0,
            language.verify()[0].1,
            language.template()
        );
        crate::gates_config::parse(gates.as_bytes()).unwrap();
    }
}
