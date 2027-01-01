//! Tests for the trusted command set and its digest.

use super::*;
use crate::gates_config::parse;

/// The example `docs/formats/record-v1.md` works through.
const EXAMPLE: &str = r#"
version = 1

[[verify.command]]
name = "test"
run = "cargo test --locked"

[[verify.command]]
name = "lint"
run = "cargo clippy --locked -- -D warnings"

[test]
template = "cargo test --locked {name}"
"#;

const EXAMPLE_CANONICAL: &str = r#"{"environment":["HOME","PATH","TEMP","TMP","TMPDIR"],"kind":"malefica.commands","test":"cargo test --locked {name}","verify":[{"name":"test","run":"cargo test --locked"},{"name":"lint","run":"cargo clippy --locked -- -D warnings"}],"version":1}"#;

/// Computed outside Malefica, with Python's `json` and `hashlib`.
const EXAMPLE_DIGEST: &str = "01fb6e01335391bf8068f8f5dcc355478dc632f6e4da2a93ce481f3afbdd0375";

fn set(text: &str) -> CommandSet {
    CommandSet::of(&parse(text.as_bytes()).unwrap())
}

fn digest(text: &str) -> String {
    set(text).digest().unwrap().as_str().to_string()
}

#[test]
fn the_worked_example_encodes_and_hashes_as_specified() {
    let set = set(EXAMPLE);
    assert_eq!(set.canonical().unwrap(), EXAMPLE_CANONICAL);
    assert_eq!(set.digest().unwrap().as_str(), EXAMPLE_DIGEST);
}

#[test]
fn the_specification_shows_the_same_example() {
    let spec = include_str!("../../../docs/formats/record-v1.md");
    let section = spec
        .split("### The command set digest\n")
        .nth(1)
        .and_then(|rest| rest.split("\n### ").next())
        .unwrap();
    assert!(
        section.contains(EXAMPLE.trim()),
        "the gates.toml example differs"
    );
    assert!(
        section.contains(EXAMPLE_CANONICAL),
        "the canonical JSON differs"
    );
    assert!(section.contains(EXAMPLE_DIGEST), "the digest differs");
}

#[test]
fn settings_that_run_nothing_leave_the_digest_alone() {
    let base = digest(EXAMPLE);
    let changed = EXAMPLE.replace(
        "[test]",
        "[queue]\nmax_wait = \"1m\"\n[test]\ntimeout = \"1m\"",
    ) + "[files]\nother = [\"*.md\"]\n";
    let changed = changed.replace(
        "version = 1\n",
        "version = 1\n# a comment\n[verify]\ntimeout = \"3m\"\n",
    );
    assert_eq!(digest(&changed), base);
}

#[test]
fn environment_names_count_once_in_any_order() {
    let one = digest(&(EXAMPLE.to_string() + "[environment]\nallow = [\"B_NAME\", \"A_NAME\"]\n"));
    let two = digest(
        &(EXAMPLE.to_string()
            + "[environment]\nallow = [\"A_NAME\", \"B_NAME\", \"A_NAME\", \"PATH\"]\n"),
    );
    assert_eq!(one, two);
    assert_ne!(one, digest(EXAMPLE));
    assert_eq!(
        set(&(EXAMPLE.to_string() + "[environment]\nallow = [\"B_NAME\", \"A_NAME\"]\n"))
            .environment(),
        ["A_NAME", "B_NAME", "HOME", "PATH", "TEMP", "TMP", "TMPDIR"]
    );
}

#[test]
fn every_part_that_decides_what_runs_changes_the_digest() {
    let base = digest(EXAMPLE);
    for changed in [
        EXAMPLE.replace("name = \"lint\"", "name = \"clippy\""),
        EXAMPLE.replace("cargo test --locked\"\n", "cargo test\"\n"),
        EXAMPLE.replace("cargo test --locked {name}", "cargo test {name}"),
        EXAMPLE.to_string() + "[environment]\nallow = [\"RUST_LOG\"]\n",
        // The same commands in another order.
        r#"
version = 1
[[verify.command]]
name = "lint"
run = "cargo clippy --locked -- -D warnings"
[[verify.command]]
name = "test"
run = "cargo test --locked"
[test]
template = "cargo test --locked {name}"
"#
        .to_string(),
    ] {
        assert_ne!(digest(&changed), base, "{changed}");
    }
}

#[test]
fn a_set_reads_back_from_its_canonical_json() {
    let set = set(EXAMPLE);
    let read: CommandSet = serde_json::from_str(&set.canonical().unwrap()).unwrap();
    assert_eq!(read, set);
    assert_eq!(read.verify()[1].name, "lint");
    assert_eq!(read.test(), "cargo test --locked {name}");
}

#[test]
fn stored_sets_of_another_kind_version_or_order_are_refused() {
    let cases = [
        (
            EXAMPLE_CANONICAL.replace("malefica.commands", "other"),
            "has kind `other` and version 1",
        ),
        (
            EXAMPLE_CANONICAL.replace("\"version\":1", "\"version\":2"),
            "version 2",
        ),
        (
            EXAMPLE_CANONICAL.replace("[\"HOME\",\"PATH\"", "[\"PATH\",\"HOME\""),
            "out of order or twice",
        ),
        (
            EXAMPLE_CANONICAL.replace("[\"HOME\",\"PATH\"", "[\"HOME\",\"HOME\""),
            "out of order or twice",
        ),
    ];
    for (json, reason) in cases {
        let error = serde_json::from_str::<CommandSet>(&json)
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{json}: {error}");
        assert!(error.contains("malefica trust"), "{error}");
    }
    let extra = EXAMPLE_CANONICAL.replace("\"version\":1", "\"version\":1,\"extra\":0");
    assert!(serde_json::from_str::<CommandSet>(&extra).is_err());
}
