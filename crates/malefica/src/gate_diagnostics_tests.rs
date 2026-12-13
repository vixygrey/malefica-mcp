//! Tests for gate diagnostic excerpts.
//!
//! The first four come from TrueNorth's gate runner tests (vixygrey/truenorth-mcp at
//! 24e28f7), rewritten to call [`diagnostic_excerpt`] directly, since the gate runner
//! is ported later (#8).

use super::*;

#[test]
fn short_stderr_is_returned_complete() {
    let diagnostic = diagnostic_excerpt(b"error: test `foo` failed\n");
    assert!(!diagnostic.truncated);
    assert_eq!(diagnostic.text, "error: test `foo` failed\n");
    assert_eq!(diagnostic.captured_bytes, diagnostic.returned_bytes);
}

#[test]
fn long_stderr_is_bounded_and_labeled() {
    let stderr = format!("error: broken\n{}", "x".repeat(10 * 1024));
    let diagnostic = diagnostic_excerpt(stderr.as_bytes());
    assert!(diagnostic.truncated);
    assert!(diagnostic.returned_bytes <= MAX_DIAGNOSTIC_EXCERPT_BYTES);
    assert!(diagnostic.text.contains("stderr excerpt truncated"));
    assert!(diagnostic.text.contains("line truncated"));
}

#[test]
fn cargo_style_failure_keeps_the_actionable_error_and_the_summary() {
    let compiler_invocation = format!("rustc {}", "--extern dependency=crate.rlib ".repeat(200));
    let stderr = format!(
        "error[E0308]: mismatched types\n --> src/lib.rs:12:5\n{compiler_invocation}\nerror: could not compile `example`\n"
    );
    let diagnostic = diagnostic_excerpt(stderr.as_bytes());
    assert!(diagnostic.truncated);
    assert!(diagnostic.captured_bytes > diagnostic.returned_bytes);
    assert!(
        diagnostic
            .text
            .starts_with("error[E0308]: mismatched types\n")
    );
    assert!(diagnostic.text.contains("stderr excerpt truncated"));
    assert!(
        diagnostic
            .text
            .ends_with("error: could not compile `example`\n")
    );
}

#[test]
fn truncation_keeps_utf8_boundaries() {
    let stderr = format!("error[E0308]: bad type\n{}", "é".repeat(2_000));
    let diagnostic = diagnostic_excerpt(stderr.as_bytes());
    assert!(diagnostic.truncated);
    assert!(diagnostic.returned_bytes <= MAX_DIAGNOSTIC_EXCERPT_BYTES);
    assert!(std::str::from_utf8(diagnostic.text.as_bytes()).is_ok());
}

#[test]
fn the_last_actionable_line_starts_the_excerpt() {
    let diagnostic =
        diagnostic_excerpt(b"compiling\nerror: first\nnoise\nerror[E0425]: second\ntail\n");
    assert_eq!(diagnostic.text, "error[E0425]: second\ntail\n");
}

#[test]
fn compiler_summaries_are_not_actionable() {
    let diagnostic = diagnostic_excerpt(
        b"error: real problem\nerror: aborting due to 1 previous error\nerror: could not compile `x`\n",
    );
    assert!(diagnostic.text.starts_with("error: real problem\n"));
}

#[test]
fn fatal_errors_are_actionable() {
    let diagnostic = diagnostic_excerpt(b"cc noise\n  fatal error: missing.h\nend\n");
    assert_eq!(diagnostic.text, "  fatal error: missing.h\nend\n");
}

#[test]
fn without_an_actionable_line_the_excerpt_starts_at_the_top() {
    let diagnostic = diagnostic_excerpt(b"first\nsecond\n");
    assert_eq!(diagnostic.text, "first\nsecond\n");
}

#[test]
fn empty_stderr_gives_an_empty_excerpt() {
    let diagnostic = diagnostic_excerpt(b"");
    assert_eq!(
        diagnostic,
        DiagnosticExcerpt {
            text: String::new(),
            truncated: false,
            captured_bytes: 0,
            returned_bytes: 0,
        }
    );
}

#[test]
fn invalid_utf8_is_replaced_not_rejected() {
    let diagnostic = diagnostic_excerpt(b"error: bad \xff byte\n");
    assert_eq!(diagnostic.text, "error: bad \u{fffd} byte\n");
    assert_eq!(diagnostic.captured_bytes, 18);
}

#[test]
fn many_short_lines_after_a_long_one_stay_within_the_bound() {
    // TrueNorth checked each kept line against the first line alone, so many short
    // lines could each pass and together exceed the bound.
    let stderr = format!(
        "error: broken\n{}\n{}",
        "x".repeat(600),
        "short line\n".repeat(2_000)
    );
    let diagnostic = diagnostic_excerpt(stderr.as_bytes());
    assert!(diagnostic.truncated);
    assert!(
        diagnostic.returned_bytes <= MAX_DIAGNOSTIC_EXCERPT_BYTES,
        "{} bytes",
        diagnostic.returned_bytes
    );
    assert!(diagnostic.text.starts_with("error: broken\n"));
    assert!(diagnostic.text.ends_with("short line\n"));
}
