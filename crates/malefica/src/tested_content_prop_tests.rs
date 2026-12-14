//! Property tests for the tested content: for any set of edits, it lists exactly the
//! paths whose content differs from `HEAD`, each with the ID git gives it, and
//! `changed_paths` finds exactly the paths whose IDs differ.
use std::collections::BTreeMap;

use proptest::prelude::*;

use super::*;
use crate::test_git::{committed_repo, git_output, hermetic_git, write};

const NAMES: [&str; 5] = ["a.rs", "b.rs", "dir/c.rs", "dir/deep/d.rs", "e.txt"];

/// The content of each name, or `None` when it does not exist.
fn tree() -> impl Strategy<Value = Vec<Option<String>>> {
    prop::collection::vec(proptest::option::of("[a-c]{0,3}"), NAMES.len())
}

fn ids() -> impl Strategy<Value = BTreeMap<String, Option<String>>> {
    prop::collection::btree_map(
        "[a-d]",
        proptest::option::of("[0-9]".prop_map(|digit| digit.repeat(40))),
        0..5,
    )
}

fn files(map: &BTreeMap<String, Option<String>>) -> Vec<TestedFile> {
    map.iter()
        .map(|(path, blob)| TestedFile {
            path: path.clone(),
            blob: blob.as_deref().and_then(ObjectId::parse),
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn exactly_the_differing_paths_are_listed_with_git_ids(
        before in tree(),
        after in tree(),
    ) {
        let committed: Vec<(&str, &str)> = NAMES
            .iter()
            .zip(&before)
            .filter_map(|(name, body)| body.as_deref().map(|body| (*name, body)))
            .chain(std::iter::once(("keep.rs", "kept")))
            .collect();
        let repo = committed_repo(&committed);
        let root = repo.path();
        for (name, body) in NAMES.iter().zip(&after) {
            match body {
                Some(body) => write(root, name, body),
                None => {
                    let full = root.join(name);
                    if full.exists() {
                        std::fs::remove_file(full).unwrap();
                    }
                }
            }
        }
        let expected: Vec<&str> = NAMES
            .iter()
            .zip(before.iter().zip(&after))
            .filter(|(_, (old, new))| old != new)
            .map(|(name, _)| *name)
            .collect();
        let found = tested_content(root, hermetic_git).unwrap();
        let listed: Vec<&str> = found.iter().map(|file| file.path.as_str()).collect();
        prop_assert_eq!(listed, expected);
        for file in &found {
            match &file.blob {
                Some(blob) => {
                    let git_id = git_output(root, &["hash-object", "--", &file.path]);
                    prop_assert_eq!(blob.as_str(), git_id);
                }
                None => prop_assert!(!root.join(&file.path).exists()),
            }
        }
    }

    #[test]
    fn changed_paths_are_exactly_the_differing_ids(start in ids(), end in ids()) {
        let changed = changed_paths(&files(&start), &files(&end));
        let mut expected: Vec<String> = start
            .keys()
            .chain(end.keys())
            .filter(|path| start.get(*path) != end.get(*path))
            .cloned()
            .collect();
        expected.sort();
        expected.dedup();
        prop_assert_eq!(changed, expected);
    }
}
