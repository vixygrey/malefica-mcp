//! Property tests for the stored record: any edit, removal, or truncation is caught
//! against the stored head, and crashes that leave partial lines lose no entry.
use std::fs;
use std::process::Command;

use proptest::prelude::*;
use tempfile::TempDir;

use super::*;
use crate::record_entry::Check;
use crate::test_tamper::{apply, tamper};

/// A `git` that reports a repository with no commits, so each case skips `git init`.
fn no_commits() -> Command {
    Command::new("false")
}

fn refused(index: usize) -> Body {
    Body::Refused {
        check: Check::Commit,
        paths: vec![format!("src/file_{index}.rs")],
        reason: format!("reason_{index}"),
    }
}

fn context() -> Context {
    Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn any_edit_removal_or_truncation_is_caught(
        appends in 1_usize..5,
        tamper in tamper(),
    ) {
        let repo = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let fs = RepositoryFs::open(repo.path()).unwrap();
        let state = StateDir::at(home.path().join("malefica"));
        let record = Record::new(repo.path(), &fs, &state, no_commits);
        for index in 0..appends {
            record.append(&context(), &refused(index)).unwrap();
        }
        let path = repo.path().join(RECORD_PATH);
        let bytes = fs::read(&path).unwrap();
        let Some(tampered) = apply(&bytes, &tamper) else {
            return Ok(());
        };
        fs::write(&path, &tampered).unwrap();
        prop_assert!(record.read().is_err(), "{:?} was not caught", tamper);
    }

    #[test]
    fn crashes_mid_line_lose_no_complete_entry(
        partials in prop::collection::vec("[ -~]{1,40}", 1..4),
    ) {
        let repo = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let fs = RepositoryFs::open(repo.path()).unwrap();
        let state = StateDir::at(home.path().join("malefica"));
        let record = Record::new(repo.path(), &fs, &state, no_commits);
        let path = repo.path().join(RECORD_PATH);
        record.append(&context(), &refused(0)).unwrap();
        let mut expected_partial = String::new();
        for (index, partial) in partials.iter().enumerate() {
            // A crash leaves part of a line after the last complete one.
            let mut bytes = fs::read(&path).unwrap();
            bytes.extend_from_slice(partial.as_bytes());
            fs::write(&path, &bytes).unwrap();
            expected_partial.push_str(partial);
            expected_partial.push('\n');
            prop_assert_eq!(record.read().unwrap().len(), index + 2);
            record.append(&context(), &refused(index + 1)).unwrap();
        }
        let entries = record.read().unwrap();
        prop_assert_eq!(entries.len(), partials.len() + 2);
        for (index, entry) in entries.iter().skip(1).enumerate() {
            prop_assert_eq!(&entry.body, &refused(index));
        }
        prop_assert_eq!(
            fs::read_to_string(repo.path().join(PARTIAL_PATH)).unwrap(),
            expected_partial
        );
    }
}
