//! Tests for grouping keys, declared files, and coverage.

use super::*;
use crate::tdd::TddStep;

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

fn open(key: &str, files: &[&str], seq: u64) -> CycleState {
    CycleState {
        key: key.to_string(),
        step: TddStep::Red,
        seq,
        files: strings(files),
        red: Some(seq),
    }
}

#[test]
fn keys_are_bounded_plain_text() {
    for key in [
        "record",
        "TASK-12",
        "billing: discounts",
        &"k".repeat(MAX_KEY_CHARS),
        "é",
    ] {
        assert_eq!(CycleKey::parse(key).unwrap().as_str(), key);
    }
    for key in ["", "a\nb", "\t", &"k".repeat(MAX_KEY_CHARS + 1)] {
        let error = CycleKey::parse(key).unwrap_err();
        assert_eq!(error, CycleError::Key, "{key:?}");
        assert!(error.to_string().contains("pass the grouping key"));
    }
}

#[test]
fn declared_files_are_paths_or_patterns_with_literal_text() {
    let files =
        CycleFiles::parse(&strings(&["src/billing/invoice.rs", "src/tax/**", "*.sql"])).unwrap();
    assert_eq!(
        files.as_strings(),
        ["src/billing/invoice.rs", "src/tax/**", "*.sql"]
    );
    assert!(files.covers("src/billing/invoice.rs").unwrap());
    assert!(files.covers("src/tax/a/b.rs").unwrap());
    // Entries are anchored at the root, so `*.sql` is a root file.
    assert!(files.covers("schema.sql").unwrap());
    assert!(!files.covers("db/schema.sql").unwrap());
    assert!(!files.covers("src/billing/other.rs").unwrap());
    assert!(files.covers("./x").is_err());
}

#[test]
fn patterns_that_cover_everything_are_refused() {
    for (index, pattern) in ["**", "*", "**/*", "*/**", "?", "**/**/*"]
        .iter()
        .enumerate()
    {
        let list = strings(&["src/a.rs", pattern]);
        let error = CycleFiles::parse(&list).unwrap_err();
        assert_eq!(
            error,
            CycleError::TooBroad {
                index: 1,
                pattern: (*pattern).to_string()
            },
            "{index}: {pattern}"
        );
        assert!(error.to_string().starts_with(&format!(
            "`files` entry 2, `{pattern}`, has no literal text"
        )));
    }
}

#[test]
fn the_list_is_bounded_and_each_pattern_checked() {
    let error = CycleFiles::parse(&[]).unwrap_err();
    assert_eq!(error, CycleError::Count { count: 0 });
    assert!(error.to_string().contains("1 to 100 implementation files"));
    let most: Vec<String> = (0..MAX_FILES).map(|i| format!("src/{i}.rs")).collect();
    CycleFiles::parse(&most).unwrap();
    let too_many: Vec<String> = (0..=MAX_FILES).map(|i| format!("src/{i}.rs")).collect();
    assert_eq!(
        CycleFiles::parse(&too_many).unwrap_err(),
        CycleError::Count { count: 101 }
    );
    let error = CycleFiles::parse(&strings(&["src/a.rs", "!src/b.rs"])).unwrap_err();
    assert_eq!(
        error,
        CycleError::Pattern {
            index: 1,
            pattern: "!src/b.rs".to_string(),
            reason: PatternError::Reserved('!')
        }
    );
    assert!(
        error
            .to_string()
            .starts_with("`files` entry 2, `!src/b.rs`, contains `!`")
    );
}

#[test]
fn every_open_cycle_covering_a_file_is_found_whatever_its_key() {
    let cycles = [
        open("a", &["src/billing/**"], 1),
        open("b", &["src/billing/invoice.rs"], 2),
        open("c", &["src/tax.rs"], 3),
    ];
    let keys = |path| -> Vec<String> {
        covering(&cycles, path)
            .unwrap()
            .into_iter()
            .map(|c| c.key.clone())
            .collect()
    };
    assert_eq!(keys("src/billing/invoice.rs"), ["a", "b"]);
    assert_eq!(keys("src/billing/tax.rs"), ["a"]);
    assert!(keys("src/other.rs").is_empty());
    assert!(matches!(
        covering(&cycles, "/abs"),
        Err(CoverError::Path(_))
    ));
}

#[test]
fn a_recorded_cycle_with_files_malefica_would_refuse_is_an_error() {
    let cycles = [open("x", &["**"], 7)];
    let error = covering(&cycles, "src/a.rs").unwrap_err();
    assert!(
        matches!(&error, CoverError::Stored { key, seq: 7, .. } if key == "x"),
        "{error:?}"
    );
    assert!(
        error.to_string().ends_with("run `malefica record verify`"),
        "{error}"
    );
}

#[test]
fn a_bare_name_is_the_root_file_not_every_file_of_that_name() {
    let files = CycleFiles::parse(&strings(&["main.go"])).unwrap();
    assert!(files.covers("main.go").unwrap());
    assert!(!files.covers("cmd/tool/main.go").unwrap());
}
