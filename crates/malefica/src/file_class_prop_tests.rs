//! Property tests for file classes: the precedence holds for any lists, and nothing a
//! project writes can move `.malefica/` out of the other class.

use proptest::prelude::*;

use super::*;

fn pattern() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            1 => Just("**".to_string()),
            6 => "[ab.*?]{1,3}".prop_filter("valid segment", |s| {
                s != "." && s != ".." && !s.contains("**")
            }),
        ],
        1..3,
    )
    .prop_map(|segments| segments.join("/"))
}

fn list() -> impl Strategy<Value = Option<Vec<String>>> {
    proptest::option::of(proptest::collection::vec(pattern(), 0..4))
}

fn path() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        "[ab.]{1,3}".prop_filter("normalized segment", |s| s != "." && s != ".."),
        1..4,
    )
    .prop_map(|segments| segments.join("/"))
}

fn any_match(patterns: &[FilePattern], path: &str) -> bool {
    patterns.iter().any(|p| p.matches(path).unwrap())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_path_takes_the_first_class_that_matches(
        test in list(),
        build in list(),
        other in list(),
        path in path(),
    ) {
        let classes = FileClasses::new(test.as_deref(), build.as_deref(), other.as_deref()).unwrap();
        let expected = if path.starts_with(".malefica/") {
            FileClass::Other
        } else if any_match(classes.patterns(ClassKey::Test), &path) {
            FileClass::Test
        } else if any_match(classes.patterns(ClassKey::Build), &path) {
            FileClass::Build
        } else if any_match(classes.patterns(ClassKey::Other), &path) {
            FileClass::Other
        } else {
            FileClass::Implementation
        };
        prop_assert_eq!(classes.classify(&path).unwrap(), expected);
    }

    #[test]
    fn nothing_moves_the_malefica_directory_out_of_other(
        test in list(),
        build in list(),
        other in list(),
        rest in path(),
    ) {
        let classes = FileClasses::new(test.as_deref(), build.as_deref(), other.as_deref()).unwrap();
        let path = format!(".malefica/{rest}");
        prop_assert_eq!(classes.classify(&path).unwrap(), FileClass::Other);
    }

    #[test]
    fn one_rejected_pattern_rejects_the_whole_settings(
        good in proptest::collection::vec(pattern(), 0..3),
        position in 0usize..4,
        which in 0usize..3,
    ) {
        let mut list = good;
        let index = position.min(list.len());
        list.insert(index, "src/**/".to_string());
        let mut lists: [Option<&[String]>; 3] = [None, None, None];
        lists[which] = Some(list.as_slice());
        let error = FileClasses::new(lists[0], lists[1], lists[2]).unwrap_err();
        let is_pattern_error = matches!(
            error,
            ClassesError::Pattern { index: i, reason: PatternError::TrailingSlash, .. } if i == index
        );
        prop_assert!(is_pattern_error, "{:?}", error);
    }
}
