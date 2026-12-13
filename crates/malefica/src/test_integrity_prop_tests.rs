//! Property tests for the tamper check's skip-marker counting and test file evidence.

use proptest::prelude::*;

use super::*;

/// A line of code that cannot form a skip marker in any language: no `#`, `[`, `.`,
/// `(`, or `@`, which every marker pattern needs.
fn plain_line() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9 _=;,:{}<>+*/\"'-]{0,60}"
}

/// A path and one full skip-marker line for its language.
fn marker() -> impl Strategy<Value = (&'static str, &'static str)> {
    prop_oneof![
        Just(("tests/a.rs", "#[ignore]")),
        Just(("tests/a.rs", "#[ ignore = \"slow\" ]")),
        Just(("a.test.ts", "it.skip('x', f);")),
        Just(("a.test.ts", "describe.only('x', f);")),
        Just(("a.test.js", "xit('x', f);")),
        Just(("test_a.py", "@pytest.mark.skip")),
        Just(("test_a.py", "@unittest.skip('r')")),
        Just(("test_a.py", "pytest.skip('r')")),
        Just(("test_a.py", "self.skipTest('r')")),
        Just(("a_test.go", "t.Skip(\"r\")")),
        Just(("a_test.go", "b.SkipNow()")),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn each_inserted_marker_line_is_counted_exactly_once(
        base in proptest::collection::vec(plain_line(), 0..40),
        (path, line) in marker(),
        positions in proptest::collection::vec(any::<prop::sample::Index>(), 1..6),
    ) {
        let mut lines = base;
        prop_assert_eq!(count_markers(path, &lines.join("\n")), 0);
        for position in &positions {
            let at = position.index(lines.len() + 1);
            lines.insert(at, line.to_string());
        }
        prop_assert_eq!(count_markers(path, &lines.join("\n")), positions.len());
    }

    #[test]
    fn files_without_a_marker_table_never_count(text in ".{0,400}", name in "[a-z]{1,10}\\.(md|txt|toml|json|yml|c|java)") {
        prop_assert_eq!(count_markers(&name, &text), 0);
    }

    #[test]
    fn test_file_evidence_follows_its_definition(
        red in "[0-9a-f]{4}",
        red_bytes in proptest::option::of(0u64..10_000),
        current in proptest::option::of(("[0-9a-f]{4}", 0u64..10_000)),
    ) {
        let evidence = TestFileEvidence::compare(
            "tests/a.rs",
            &red,
            red_bytes,
            current.as_ref().map(|(digest, bytes)| (digest.as_str(), *bytes)),
        );
        prop_assert_eq!(evidence.exists, current.is_some());
        prop_assert_eq!(evidence.current_bytes, current.as_ref().map(|(_, bytes)| *bytes));
        prop_assert_eq!(evidence.red_bytes, red_bytes);
        match &current {
            None => prop_assert!(evidence.changed && evidence.shrank),
            Some((digest, bytes)) => {
                prop_assert_eq!(evidence.changed, digest != &red);
                prop_assert_eq!(evidence.shrank, red_bytes.is_some_and(|red| *bytes < red));
            }
        }
    }
}
