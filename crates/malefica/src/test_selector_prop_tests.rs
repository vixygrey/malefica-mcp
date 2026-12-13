//! Property tests for the selector's injection safety: whatever text the agent sends,
//! the shell sees exactly one literal word, and paths that leave the repository are
//! refused.

use std::process::Command;

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[cfg(unix)]
    #[test]
    fn a_quoted_value_reaches_the_command_as_exactly_one_literal_word(value in "[^\\x00]{0,60}") {
        let selector = TestSelector { file: "t.rs".to_string(), name: Some(value.clone()) };
        let rendered = selector.render("printf '%s\\n' {name} | wc -l; printf '%s' {name}").unwrap();
        let output = Command::new("/bin/sh").args(["-c", &rendered]).output().unwrap();
        prop_assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        let (lines, printed) = stdout.split_once('\n').unwrap();
        // One word printed with a newline per word: as many lines as the value has, plus one.
        prop_assert_eq!(lines.trim(), (value.matches('\n').count() + 1).to_string());
        prop_assert_eq!(printed, value.as_str());
    }

    #[test]
    fn paths_that_leave_the_repository_are_refused(
        before in proptest::collection::vec("[a-z]{1,6}", 0..3),
        after in proptest::collection::vec("[a-z]{1,6}", 0..3),
        absolute in any::<bool>(),
    ) {
        let repo = tempfile::TempDir::new().unwrap();
        let file = if absolute {
            // An absolute path, wherever it points.
            format!("/{}", [before, after].concat().join("/"))
        } else {
            // A `..` segment anywhere in a relative path.
            [before, vec!["..".to_string()], after].concat().join("/")
        };
        let result = TestSelector::validate(repo.path(), &file, None);
        let refused_as_outside = matches!(result, Err(SelectorError::FileOutside { .. }));
        prop_assert!(refused_as_outside, "{:?} gave {:?}", file, result.map(|s| s.file));
    }
}
