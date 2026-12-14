//! Property tests for `record verify`: an untouched record always verifies against its
//! heads, and any edit, removal, or truncation is always reported as tampered.
use std::fs;

use proptest::prelude::*;
use tempfile::TempDir;

use super::*;
use crate::record_entry::{Check, Context};
use crate::test_tamper::{Tamper, apply, tamper};

/// A `git` that reports a repository with no commits, so each case skips `git init`.
fn no_commits() -> Command {
    Command::new("false")
}

fn append(record: &Record<'_, fn() -> Command>, index: usize) {
    record
        .append(
            &Context {
                config: None,
                commands: None,
                base: None,
                session: None,
                client: None,
            },
            &Body::Refused {
                check: Check::Tamper,
                paths: vec![format!("tests/{index}.rs")],
                reason: format!("reason_{index}"),
            },
        )
        .unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn verify_reports_tampering_exactly_when_the_record_was_changed(
        appends in 1_usize..5,
        anchored in any::<prop::sample::Index>(),
        change in proptest::option::of(tamper()),
    ) {
        let repo = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let filesystem = RepositoryFs::open(repo.path()).unwrap();
        let state = StateDir::at(home.path().join("malefica"));
        let record: Record<'_, fn() -> Command> =
            Record::new(repo.path(), &filesystem, &state, no_commits);
        // A head kept by hand partway through, as `record anchor` would print it.
        let anchor_after = anchored.index(appends);
        let mut kept = None;
        for index in 0..appends {
            append(&record, index);
            if index == anchor_after {
                kept = anchor(&record).unwrap();
            }
        }
        let kept: Vec<Head> = kept.into_iter().collect();
        let path = repo.path().join(RECORD_PATH);
        let changed = change.as_ref().and_then(|change: &Tamper| {
            apply(&fs::read(&path).unwrap(), change)
        });
        if let Some(bytes) = &changed {
            fs::write(&path, bytes).unwrap();
        }
        let report = verify(repo.path(), &filesystem, &state, &kept, no_commits).unwrap();
        prop_assert_eq!(report.tampered(), changed.is_some(), "{}", report.render());
    }
}
