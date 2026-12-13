//! Property tests for [`super::diagnostic_excerpt`]. The excerpt is what a failed gate
//! returns of its output, so its bounds limit how much command output leaves the gate.

use proptest::prelude::*;

use super::*;

/// One line of plausible gate output, ASCII so byte prefixes stay on char boundaries.
fn line() -> impl Strategy<Value = String> {
    prop_oneof![
        "[ -~]{0,80}".prop_map(|text| format!("error[E0001]: {text}")),
        "[ -~]{0,80}".prop_map(|text| format!("error: {text}")),
        Just("error: could not compile `example`".to_string()),
        Just("error: aborting due to 1 previous error".to_string()),
        "[ -~]{0,80}".prop_map(|text| format!("fatal error: {text}")),
        "[ -~]{0,1500}",
    ]
}

/// Lines joined with newlines, sometimes ending without one.
fn stderr_text() -> impl Strategy<Value = String> {
    (proptest::collection::vec(line(), 0..40), any::<bool>()).prop_map(|(lines, newline)| {
        let mut text = lines.join("\n");
        if newline {
            text.push('\n');
        }
        text
    })
}

fn is_actionable(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("error[")
        || (line.starts_with("error:")
            && !line.starts_with("error: could not compile")
            && !line.starts_with("error: aborting due to"))
        || line.starts_with("fatal error:")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn excerpt_is_bounded_and_its_counts_are_exact(bytes in proptest::collection::vec(any::<u8>(), 0..16 * 1024)) {
        let diagnostic = diagnostic_excerpt(&bytes);
        prop_assert!(diagnostic.returned_bytes <= MAX_DIAGNOSTIC_EXCERPT_BYTES);
        prop_assert_eq!(diagnostic.returned_bytes, diagnostic.text.len());
        prop_assert_eq!(diagnostic.captured_bytes, bytes.len());
    }

    #[test]
    fn an_untruncated_excerpt_is_the_tail_of_the_output(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let diagnostic = diagnostic_excerpt(&bytes);
        if !diagnostic.truncated {
            prop_assert!(String::from_utf8_lossy(&bytes).ends_with(&diagnostic.text));
        }
    }

    #[test]
    fn a_truncated_excerpt_says_so(text in stderr_text()) {
        let diagnostic = diagnostic_excerpt(text.as_bytes());
        if diagnostic.truncated {
            prop_assert!(diagnostic.text.contains("stderr excerpt truncated"));
        } else {
            prop_assert!(!diagnostic.text.contains("stderr excerpt truncated"));
        }
    }

    #[test]
    fn no_returned_line_is_longer_than_the_line_limit(text in stderr_text()) {
        let diagnostic = diagnostic_excerpt(text.as_bytes());
        for returned in diagnostic.text.split_inclusive('\n') {
            prop_assert!(returned.len() <= MAX_DIAGNOSTIC_LINE_BYTES, "{} bytes", returned.len());
        }
    }

    #[test]
    fn the_excerpt_starts_with_the_last_actionable_line(text in stderr_text()) {
        let diagnostic = diagnostic_excerpt(text.as_bytes());
        if let Some(last) = text.split_inclusive('\n').rfind(|line| is_actionable(line)) {
            let prefix = &last[..last.len().min(100)];
            prop_assert!(diagnostic.text.starts_with(prefix), "{:?} does not start with {:?}", diagnostic.text, prefix);
        }
    }
}
