//! Unit tests for the version 1 file pattern syntax and its matching rules.

use super::*;

fn matches(pattern: &str, path: &str) -> bool {
    FilePattern::parse(pattern).unwrap().matches(path).unwrap()
}

#[test]
fn a_pattern_without_a_slash_matches_the_file_name_at_any_depth() {
    for path in ["README.md", "docs/README.md", "a/b/c/notes.md"] {
        assert!(matches("*.md", path), "{path}");
    }
    assert!(matches("Makefile", "tools/build/Makefile"));
    assert!(!matches("*.md", "docs.md/file.rs"));
}

#[test]
fn a_pattern_with_a_slash_is_anchored_at_the_root() {
    assert!(matches("docs/*.md", "docs/guide.md"));
    assert!(!matches("docs/*.md", "site/docs/guide.md"));
    assert!(!matches("docs/*.md", "docs/deep/guide.md"));
}

#[test]
fn a_leading_double_star_matches_zero_or_more_directories() {
    for path in ["tests/a.rs", "crates/core/tests/a.rs", "x/y/z/tests/a.rs"] {
        assert!(matches("**/tests/*.rs", path), "{path}");
    }
    assert!(!matches("**/tests/*.rs", "tests"));
}

#[test]
fn a_middle_double_star_matches_zero_or_more_directories() {
    for path in ["src/lib.rs", "src/a/lib.rs", "src/a/b/lib.rs"] {
        assert!(matches("src/**/lib.rs", path), "{path}");
    }
    assert!(!matches("src/**/lib.rs", "lib.rs"));
}

#[test]
fn a_trailing_double_star_matches_what_is_inside_and_never_the_name_itself() {
    assert!(matches("docs/**", "docs/a.md"));
    assert!(matches("docs/**", "docs/a/b/c.png"));
    assert!(!matches("docs/**", "docs"));
    assert!(!matches("docs/**", "docs.md"));
    assert!(!matches("**/tests/**", "src/tests"));
}

#[test]
fn a_lone_double_star_matches_every_path() {
    for path in ["a", "a/b", ".malefica/evidence/x.json"] {
        assert!(matches("**", path), "{path}");
    }
}

#[test]
fn star_stays_within_one_segment_and_matches_dotfiles() {
    assert!(matches("src/*", "src/lib.rs"));
    assert!(!matches("src/*", "src/a/lib.rs"));
    assert!(matches("*", ".gitignore"));
    assert!(matches(".*rc", ".npmrc"));
    assert!(matches("a*b", "ab"));
    assert!(matches("a*b*c", "aXbYbZc"));
    assert!(!matches("a*b*c", "aXbYbZ"));
}

#[test]
fn question_mark_matches_exactly_one_character_including_non_ascii() {
    assert!(matches("?.rs", "a.rs"));
    assert!(matches("?.rs", "é.rs"));
    assert!(!matches("?.rs", ".rs"));
    assert!(!matches("?.rs", "ab.rs"));
    assert!(!matches("a?b", "a/b"));
}

#[test]
fn matching_is_case_sensitive() {
    assert!(matches("**/Tests/**", "Tests/LoginTests.swift"));
    assert!(!matches("**/tests/**", "TESTS/login.rs"));
    assert!(!matches("*.md", "README.MD"));
}

#[test]
fn literal_characters_that_regexes_treat_specially_match_themselves() {
    assert!(matches("a+b(c).$^|", "a+b(c).$^|"));
    assert!(!matches("a.b", "aXb"));
    assert!(matches("my file.txt", "notes/my file.txt"));
}

#[test]
fn each_unsupported_form_is_rejected_with_its_reason() {
    let cases: &[(&str, PatternError)] = &[
        ("", PatternError::Empty),
        ("a\tb", PatternError::Control),
        (" *.md", PatternError::Whitespace),
        ("*.md ", PatternError::Whitespace),
        ("!tests/**", PatternError::Reserved('!')),
        ("[ab].rs", PatternError::Reserved('[')),
        ("a].rs", PatternError::Reserved(']')),
        ("*.{js,ts}", PatternError::Reserved('{')),
        ("a}.rs", PatternError::Reserved('}')),
        ("a\\*.rs", PatternError::Reserved('\\')),
        ("/src/**", PatternError::Absolute),
        ("docs/", PatternError::TrailingSlash),
        ("a//b", PatternError::EmptySegment),
        ("./src/**", PatternError::DotSegment),
        ("src/../lib.rs", PatternError::DotSegment),
        ("src**", PatternError::PartialRecursive),
        ("**.rs", PatternError::PartialRecursive),
        ("a/***/b", PatternError::PartialRecursive),
    ];
    for (pattern, expected) in cases {
        assert_eq!(
            FilePattern::parse(pattern).unwrap_err(),
            *expected,
            "{pattern:?}"
        );
    }
}

#[test]
fn length_is_bounded_in_characters() {
    let longest = "é".repeat(MAX_PATTERN_CHARS);
    FilePattern::parse(&longest).unwrap();
    assert_eq!(
        FilePattern::parse(&format!("{longest}a")).unwrap_err(),
        PatternError::TooLong
    );
}

#[test]
fn every_rejection_says_what_to_do_instead() {
    for pattern in ["", "a\u{7}", " a", "!a", "/a", "a/", "a//b", "./a", "a**"] {
        let message = FilePattern::parse(pattern).unwrap_err().to_string();
        assert!(message.contains(';'), "{pattern:?}: {message}");
    }
    let message = FilePattern::parse(&"a".repeat(MAX_PATTERN_CHARS + 1))
        .unwrap_err()
        .to_string();
    assert!(message.contains(';'), "{message}");
}

#[test]
fn paths_that_are_not_normalized_are_refused_not_guessed() {
    let pattern = FilePattern::parse("**").unwrap();
    for path in [
        "",
        "/src/lib.rs",
        "src/",
        "src//lib.rs",
        "./src/lib.rs",
        "src/../lib.rs",
    ] {
        let error = pattern.matches(path).unwrap_err();
        assert_eq!(error.path, path);
        assert!(error.to_string().contains("as git lists it"), "{error}");
    }
}

#[test]
fn the_source_is_kept_and_shown_in_debug_output() {
    let pattern = FilePattern::parse("docs/**").unwrap();
    assert_eq!(pattern.as_str(), "docs/**");
    assert_eq!(format!("{pattern:?}"), "FilePattern(\"docs/**\")");
}

#[test]
fn an_anchored_pattern_without_a_slash_matches_only_at_the_root() {
    let pattern = FilePattern::parse_anchored("*.md").unwrap();
    assert!(pattern.matches("README.md").unwrap());
    assert!(!pattern.matches("docs/README.md").unwrap());
    let nested = FilePattern::parse_anchored("docs/**").unwrap();
    assert!(nested.matches("docs/a/b.md").unwrap());
    assert_eq!(
        FilePattern::parse_anchored("!x").unwrap_err(),
        PatternError::Reserved('!')
    );
}
