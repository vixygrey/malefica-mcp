//! Tests for what a slice discloses, with a real record. The record and slice
//! helpers are the slice tests'.

use super::*;
use crate::record_entry::{DetectedCommand, TrustSource};
use crate::record_hash::Sha256Digest;
use crate::rules_config::Evidence;
use crate::slice::tests::{
    hidden, id, is_stub, only, published, record_of, red, refused, reread, slices_of, task, verify,
};
use crate::slice::{cut, parse};
use crate::test_git::{committed_repo, git, git_output, write};

#[test]
fn entries_that_bear_on_published_paths_are_disclosed_and_others_are_stubs() {
    let (_project, entries) = record_of(&[
        red("invoice", &["src/a.rs"]),
        red("draft", &["scratch/b.rs"]),
        verify(&["src/a.rs"]),
        refused(&["src/a.rs"]),
        refused(&["scratch/b.rs"]),
    ]);
    let slice = only(slices_of(
        &entries,
        0,
        &published(&["src/a.rs"]),
        &Evidence::default(),
    ));
    let stubs: Vec<bool> = slice.entries().iter().map(is_stub).collect();
    // opened, red on a.rs, red on b.rs, verify on a.rs, refusal on a.rs, refusal on b.rs
    assert_eq!(stubs, [false, false, true, false, false, true]);
    for (entry, (stored, _)) in slice.entries().iter().zip(&entries) {
        assert_eq!(entry.hash(), stored.hash());
    }
}

#[test]
fn a_trust_grant_is_always_disclosed() {
    let (_project, entries) = record_of(&[Body::Trusted {
        granted: Sha256Digest::parse(&"9".repeat(64)).unwrap(),
        source: TrustSource::Trust,
    }]);
    let slice = only(slices_of(
        &entries,
        0,
        &published(&[]),
        &Evidence::default(),
    ));
    assert!(slice.entries().iter().all(|entry| !is_stub(entry)));
}

#[test]
fn a_detected_entry_is_always_disclosed_and_reads_back() {
    let (_project, entries) = record_of(&[Body::Detected {
        verify: vec![DetectedCommand {
            name: "rust-test".to_string(),
            command: Sha256Digest::parse(&"8".repeat(64)).unwrap(),
        }],
        test: Some(Sha256Digest::parse(&"7".repeat(64)).unwrap()),
    }]);
    let slice = only(slices_of(
        &entries,
        0,
        &published(&[]),
        &Evidence::default(),
    ));
    assert!(slice.entries().iter().all(|entry| !is_stub(entry)));
    let read = parse(&slice.file_name(), &slice.to_bytes().unwrap()).unwrap();
    assert_eq!(
        read.entries()[1].value("verify.0"),
        entries[1].0.value("verify.0")
    );
}

#[test]
fn within_a_disclosed_entry_every_unpublished_path_is_hidden() {
    let (_project, entries) = record_of(&[red("invoice", &["scratch/b.rs", "src/a.rs"])]);
    let slice = only(slices_of(
        &entries,
        1,
        &published(&["src/a.rs"]),
        &Evidence::default(),
    ));
    let entry = &slice.entries()[0];
    // Items are in path order: 0 is scratch/b.rs, 1 is src/a.rs.
    for name in ["tested_start.0", "tested_end.0", "changed.0"] {
        assert!(hidden(entry, name), "{name}");
    }
    for name in [
        "tested_start.1",
        "tested_end.1",
        "changed.1",
        "head",
        "receipt",
        "key",
        "step",
        "kind",
        "v",
    ] {
        assert!(!hidden(entry, name), "{name}");
    }
    // The red step names scratch/b.rs as its test, in `files`, and in `markers`.
    for name in ["selector", "markers.0", "files.0"] {
        assert!(hidden(entry, name), "{name}");
    }
    // A pattern is never a published path.
    assert!(hidden(entry, "files.1"));
    assert!(!entry.to_line().unwrap().contains("scratch"));
    assert_eq!(reread(&slice), slice);
}

#[test]
fn a_published_test_file_and_declared_file_stay_disclosed() {
    let (_project, entries) = record_of(&[red("invoice", &["src/a.rs"])]);
    let slice = only(slices_of(
        &entries,
        1,
        &published(&["src/a.rs"]),
        &Evidence::default(),
    ));
    let entry = &slice.entries()[0];
    for name in ["selector", "markers.0", "files.0"] {
        assert!(!hidden(entry, name), "{name}");
    }
}

#[test]
fn a_task_is_disclosed_with_its_cycle_and_a_bug_with_its_red_step() {
    let (_project, entries) = record_of(&[
        task("invoice"),
        task("draft"),
        red("invoice", &["src/a.rs"]),
        Body::Bug {
            bug: "#7".to_string(),
            link: None,
            red: 3,
        },
        Body::Bug {
            bug: "#8".to_string(),
            link: None,
            red: 1,
        },
    ]);
    let slice = only(slices_of(
        &entries,
        1,
        &published(&["src/a.rs"]),
        &Evidence::default(),
    ));
    let stubs: Vec<bool> = slice.entries().iter().map(is_stub).collect();
    assert_eq!(stubs, [false, true, false, false, true]);
}

#[test]
fn the_evidence_settings_hide_times_and_reasons() {
    let (_project, entries) = record_of(&[refused(&["src/a.rs"])]);
    let paths = published(&["src/a.rs"]);
    let cases = [
        (Time::Date, Refusals::Reasons, [false, true, false]),
        (Time::Full, Refusals::Reasons, [false, false, false]),
        (Time::None, Refusals::CheckOnly, [true, true, true]),
    ];
    for (time, refusals, expected) in cases {
        let evidence = Evidence {
            time,
            refusals,
            ..Evidence::default()
        };
        let slice = only(slices_of(&entries, 1, &paths, &evidence));
        let entry = &slice.entries()[0];
        assert_eq!(
            [
                hidden(entry, "date"),
                hidden(entry, "time"),
                hidden(entry, "reason")
            ],
            expected,
            "{time:?} {refusals:?}"
        );
        assert!(!hidden(entry, "check") && !hidden(entry, "paths.0"));
    }
}

#[test]
fn published_paths_are_every_path_in_each_tree() {
    let repo = committed_repo(&[("src/a.rs", "a\n"), ("docs/x y.md", "x\n")]);
    let root = repo.path();
    let base = git_output(root, &["rev-parse", "HEAD"]);
    git(root, &["rm", "-q", "docs/x y.md"]);
    write(root, "src/new/b.rs", "b\n");
    git(root, &["add", "-A"]);
    let tree = git_output(root, &["write-tree"]);
    let both = published_paths(root, &[&tree, &base], crate::test_git::hermetic_git).unwrap();
    assert_eq!(
        both,
        published(&["docs/x y.md", "src/a.rs", "src/new/b.rs"])
    );
    let staged = published_paths(root, &[&tree], crate::test_git::hermetic_git).unwrap();
    assert_eq!(staged, published(&["src/a.rs", "src/new/b.rs"]));
    let error = published_paths(root, &["not-a-tree"], crate::test_git::hermetic_git).unwrap_err();
    assert!(matches!(error, SliceError::Git { .. }), "{error:?}");
}

#[test]
fn a_run_on_published_history_is_disclosed_with_unpublished_paths_still_hidden() {
    // Every entry from `verify` has `head` ffff…, and sees scratch/b.rs only.
    let (_project, entries) = record_of(&[verify(&["scratch/b.rs"])]);
    let config = Sha256Digest::parse(&"c".repeat(64)).unwrap();
    let paths = published(&["src/a.rs"]);
    let evidence = Evidence::default();
    let slice_with = |history: &BTreeSet<ObjectId>| {
        only(
            cut(
                &entries,
                &Cut {
                    from: 1,
                    config: Some(&config),
                    published: &paths,
                    history,
                    evidence: &evidence,
                },
            )
            .unwrap(),
        )
    };
    assert!(is_stub(&slice_with(&BTreeSet::new()).entries()[0]));
    let history: BTreeSet<ObjectId> = [id('f')].into();
    let slice = slice_with(&history);
    let entry = &slice.entries()[0];
    assert!(!is_stub(entry));
    assert!(!hidden(entry, "head") && !hidden(entry, "receipts.0"));
    assert!(hidden(entry, "tested_start.0") && hidden(entry, "tested_end.0"));
    assert!(!entry.to_line().unwrap().contains("scratch"));
}

#[test]
fn history_heads_are_the_runs_heads_that_are_the_tip_or_its_ancestors() {
    let repo = committed_repo(&[("a.txt", "a\n")]);
    let root = repo.path();
    let first = ObjectId::parse(&git_output(root, &["rev-parse", "HEAD"])).unwrap();
    write(root, "b.txt", "b\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "second"]);
    let second = ObjectId::parse(&git_output(root, &["rev-parse", "HEAD"])).unwrap();
    git(root, &["switch", "-q", "-c", "side", first.as_str()]);
    write(root, "c.txt", "c\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "side"]);
    let side = ObjectId::parse(&git_output(root, &["rev-parse", "HEAD"])).unwrap();
    let with_head = |head: &ObjectId| {
        let mut body = verify(&["a.txt"]);
        if let Body::VerifyGate { head: h, .. } = &mut body {
            *h = Some(head.clone());
        }
        body
    };
    let (_project, entries) = record_of(&[
        with_head(&first),
        with_head(&second),
        with_head(&side),
        with_head(&id('7')),
    ]);
    let found =
        history_heads(root, Some(&second), &entries, crate::test_git::hermetic_git).unwrap();
    assert_eq!(found, [first.clone(), second.clone()].into());
    let none = history_heads(root, None, &entries, crate::test_git::hermetic_git).unwrap();
    assert!(none.is_empty());
}
