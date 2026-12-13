//! Property tests for the file boundary's path rules and write scope.
use std::fs;

use proptest::prelude::*;
use tempfile::tempdir;

use super::*;

/// A plain path segment that is never a secret name.
fn segment() -> impl Strategy<Value = String> {
    "[a-z0-9_-]{1,12}".prop_filter("not a secret name", |name| !is_secret_path(Path::new(name)))
}

/// `word` with each ASCII letter's case flipped where `flips` says so.
fn recase(word: &str, flips: &[bool]) -> String {
    word.chars()
        .zip(flips.iter().chain(std::iter::repeat(&false)))
        .map(|(letter, flip)| {
            if *flip {
                letter.to_ascii_uppercase()
            } else {
                letter
            }
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn traversal_never_changes_an_outside_file(
        name in segment(),
        bytes in prop::collection::vec(any::<u8>(), 0..128),
    ) {
        let outside = tempdir().unwrap();
        let root = outside.path().join("repo");
        fs::create_dir(&root).unwrap();
        fs::write(outside.path().join(&name), b"canary").unwrap();
        let filesystem = RepositoryFs::open(&root).unwrap();
        for path in [format!("../{name}"), format!(".malefica/../../{name}")] {
            let path = Path::new(&path);
            prop_assert!(filesystem.read(path).is_err());
            prop_assert!(filesystem.write_atomic(path, &bytes).is_err());
            prop_assert!(filesystem.write_new(path, &bytes).is_err());
            prop_assert!(filesystem.remove_file(path).is_err());
            prop_assert!(filesystem.lock(path, Duration::ZERO).is_err());
        }
        prop_assert_eq!(fs::read(outside.path().join(&name)).unwrap(), b"canary");
    }

    #[test]
    fn a_dot_or_empty_segment_is_always_refused(
        segments in prop::collection::vec(segment(), 0..4),
        bad in prop_oneof![Just(""), Just("."), Just("..")],
        at in any::<prop::sample::Index>(),
    ) {
        let mut parts = segments;
        let index = at.index(parts.len() + 1);
        parts.insert(index, bad.to_string());
        let joined = parts.join("/");
        let refused = matches!(
            RepositoryFs::validate_path(Path::new(&joined)),
            Err(FsError::InvalidPath { .. })
        );
        prop_assert!(refused, "{}", joined);
    }

    #[test]
    fn writes_outside_the_workspace_create_nothing(
        segments in prop::collection::vec(segment(), 1..4),
        bytes in prop::collection::vec(any::<u8>(), 0..64),
    ) {
        let root = tempdir().unwrap();
        let filesystem = RepositoryFs::open(root.path()).unwrap();
        let path = PathBuf::from(segments.join("/"));
        let outside = matches!(
            filesystem.write_atomic(&path, &bytes),
            Err(FsError::OutsideWorkspace { .. })
        );
        prop_assert!(outside);
        prop_assert!(filesystem.create_dir_all(&path).is_err());
        prop_assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn every_ascii_case_of_the_settings_directory_is_refused(
        workspace_flips in prop::collection::vec(any::<bool>(), 9),
        settings_flips in prop::collection::vec(any::<bool>(), 6),
        rest in prop::collection::vec(segment(), 0..3),
    ) {
        let mut parts = vec![
            recase(WORKSPACE_DIR, &workspace_flips),
            recase(SETTINGS_NAME, &settings_flips),
        ];
        parts.extend(rest);
        let joined = parts.join("/");
        let refused = matches!(
            RepositoryFs::validate_path(Path::new(&joined)),
            Err(FsError::Settings { .. })
        );
        prop_assert!(refused, "{}", joined);
    }

    #[test]
    fn written_bytes_read_back_exactly_and_leave_no_temporary(
        name in segment(),
        first in prop::collection::vec(any::<u8>(), 0..256),
        second in prop::collection::vec(any::<u8>(), 0..256),
    ) {
        let root = tempdir().unwrap();
        let filesystem = RepositoryFs::open(root.path()).unwrap();
        filesystem.create_dir_all(Path::new(".malefica/runtime")).unwrap();
        let path = PathBuf::from(format!(".malefica/runtime/{name}"));
        filesystem.write_new(&path, &first).unwrap();
        prop_assert_eq!(filesystem.read(&path).unwrap(), first);
        filesystem.write_atomic(&path, &second).unwrap();
        prop_assert_eq!(filesystem.read(&path).unwrap(), second);
        prop_assert_eq!(
            filesystem.read_dir_names(Path::new(".malefica/runtime")).unwrap(),
            vec![OsString::from(&name)]
        );
    }
}
