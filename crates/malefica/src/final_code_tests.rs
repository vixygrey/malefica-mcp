//! Tests for which files the pull request check judges and which runs observed them,
//! with real git, records, and slices. The pull request fixture is the check's.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;
use crate::pr_check::tests::{GATES, Pr, outcome, report, self_head};
use crate::pr_check::{Property, TreeEntry, Verdict, check};
use crate::record_entry::{Body, Context, GateExpectation};
use crate::test_git::{git, hermetic_git, write};

#[test]
fn content_edited_after_the_run_is_not_observed() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 3; }\n");
    pr.observe(&["src/lib.rs"]);
    write(pr.root(), "src/lib.rs", "fn a() { 4; }\n");
    pr.commit("feat: change a after the run");
    assert!(!pr.judge().passed());
}

#[test]
fn a_run_under_other_commands_or_that_saw_a_change_does_not_count() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 5; }\n");
    pr.observe_with(
        &["src/lib.rs"],
        &Sha256Digest::parse(&"9".repeat(64)).unwrap(),
        &[],
    );
    pr.observe_with(&["src/lib.rs"], &pr.commands(), &["src/lib.rs"]);
    pr.commit("feat: change a");
    assert!(!pr.judge().passed());
}

#[test]
fn a_file_outside_the_runs_tested_content_is_judged_by_the_runs_head() {
    let pr = Pr::new();
    write(pr.root(), "src/new.rs", "fn n() {}\n");
    pr.commit_bare("feat: add a file");
    // A run that saw nothing changed against HEAD still observes HEAD's content.
    pr.observe(&[]);
    pr.commit("chore: evidence");
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
}

#[test]
fn a_deletion_is_judged_and_can_be_observed() {
    let pr = Pr::new();
    std::fs::remove_file(pr.root().join("src/lib.rs")).unwrap();
    pr.commit_bare("feat: remove a");
    assert!(!pr.judge().passed());
    pr.observe(&[]);
    pr.commit("chore: evidence");
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    assert_eq!(judgement.files[0].blob, None);
}

#[test]
fn files_the_base_changed_after_the_branch_started_are_not_judged() {
    let pr = Pr::new();
    git(pr.root(), &["switch", "-q", "main"]);
    write(pr.root(), "src/other.rs", "fn o() {}\n");
    write(pr.root(), "src/lib.rs", "fn a() { base; }\n");
    git(pr.root(), &["add", "-A"]);
    git(pr.root(), &["commit", "-q", "-m", "feat: base moves"]);
    let moved = self_head(pr.root());
    git(pr.root(), &["switch", "-q", "work"]);
    write(pr.root(), "src/mine.rs", "fn m() {}\n");
    pr.observe(&["src/mine.rs"]);
    pr.commit("feat: mine");
    let judgement = match check(pr.root(), &moved, "HEAD", hermetic_git).unwrap() {
        Verdict::Judged(judgement) => *judgement,
        other => panic!("{other:?}"),
    };
    let judged: Vec<&str> = judgement
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(judged, ["src/mine.rs"]);
    assert!(judgement.passed(), "{}", report(&judgement));
}

#[test]
fn a_conflict_resolution_in_a_merge_of_the_base_is_judged() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { mine; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: mine");
    git(pr.root(), &["switch", "-q", "main"]);
    write(pr.root(), "src/lib.rs", "fn a() { theirs; }\n");
    git(pr.root(), &["commit", "-q", "-am", "feat: theirs"]);
    let moved = self_head(pr.root());
    git(pr.root(), &["switch", "-q", "work"]);
    let merge = hermetic_git()
        .args([
            "-c",
            "user.email=t@e.st",
            "-c",
            "user.name=T",
            "merge",
            "-q",
            "main",
        ])
        .current_dir(pr.root())
        .output()
        .unwrap();
    assert!(!merge.status.success());
    write(pr.root(), "src/lib.rs", "fn a() { both; }\n");
    pr.commit_bare("merge: main");
    let judge = || match check(pr.root(), &moved, "HEAD", hermetic_git).unwrap() {
        Verdict::Judged(judgement) => *judgement,
        other => panic!("{other:?}"),
    };
    let unresolved = judge();
    assert!(!unresolved.passed());
    let merge_report = unresolved.commits.last().unwrap();
    assert_eq!(merge_report.unobserved, ["src/lib.rs"]);
    pr.observe(&[]);
    pr.commit("chore: evidence");
    assert!(judge().passed(), "{}", report(&judge()));
}

#[test]
fn a_plain_merge_of_the_base_changes_nothing() {
    let pr = Pr::new();
    git(pr.root(), &["switch", "-q", "main"]);
    write(
        pr.root(),
        ".malefica/config/gates.toml",
        &GATES.replace("run = \"true\"", "run = \"true \""),
    );
    git(pr.root(), &["commit", "-q", "-am", "chore: settings"]);
    write(pr.root(), "src/base.rs", "fn b() {}\n");
    git(pr.root(), &["add", "-A"]);
    git(pr.root(), &["commit", "-q", "-m", "feat: base"]);
    let moved = self_head(pr.root());
    git(pr.root(), &["switch", "-q", "work"]);
    git(pr.root(), &["merge", "-q", "--no-edit", "main"]);
    let judgement = match check(pr.root(), &moved, "HEAD", hermetic_git).unwrap() {
        Verdict::Judged(judgement) => *judgement,
        other => panic!("{other:?}"),
    };
    assert!(
        outcome(&judgement, Property::SettingsIsolated).holds(),
        "{}",
        report(&judgement)
    );
    assert!(judgement.files.is_empty());
    assert!(judgement.passed(), "{}", report(&judgement));
}

fn entry(id: char) -> TreeEntry {
    TreeEntry {
        kind: "blob".to_string(),
        id: ObjectId::parse(&id.to_string().repeat(40)).unwrap(),
        size: Some(1),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The pull-request-check decision: a file is judged exactly when the head's
    /// content differs from both the base tip's and the merge base's, among judged
    /// classes.
    #[test]
    fn a_file_is_judged_exactly_when_the_pull_request_changed_it(
        states in proptest::collection::vec((0..3u8, 0..3u8, 0..3u8, any::<bool>()), 1..12),
        has_merge in any::<bool>(),
    ) {
        let letters = ['a', 'b', 'c'];
        let mut base = Tree::new();
        let mut head = Tree::new();
        let mut merge = Tree::new();
        let mut expected = BTreeSet::new();
        for (index, (b, h, m, other)) in states.iter().enumerate() {
            let path = if *other { format!("docs/{index}.md") } else { format!("src/{index}.rs") };
            // 2 means absent.
            let put = |tree: &mut Tree, state: u8| {
                if state < 2 {
                    tree.insert(path.clone(), entry(letters[usize::from(state)]));
                }
            };
            put(&mut base, *b);
            put(&mut head, *h);
            put(&mut merge, *m);
            let judged = h != b && (!has_merge || h != m) && !(*b == 2 && *h == 2);
            if judged && !*other {
                expected.insert(path.clone());
            }
        }
        let classes = FileClasses::new(None, None, Some(&["docs/**".to_string()])).unwrap();
        let found: BTreeSet<String> = judged_paths(&base, &head, has_merge.then_some(&merge), &classes)
            .into_keys()
            .collect();
        prop_assert_eq!(found, expected);
    }
}

#[test]
fn a_head_with_no_common_history_judges_every_differing_file() {
    let pr = Pr::new();
    git(pr.root(), &["switch", "-q", "--orphan", "lonely"]);
    write(pr.root(), "src/lib.rs", "fn lonely() {}\n");
    pr.commit_bare("feat: unrelated root");
    pr.observe(&[]);
    pr.commit("chore: evidence");
    let judgement = pr.judge();
    let judged: Vec<&str> = judgement
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(judged, ["src/lib.rs"]);
    assert_eq!(judgement.commits.len(), 2);
    assert!(judgement.passed(), "{}", report(&judgement));
}

#[test]
fn a_passing_green_step_observes_content() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 13; }\n");
    let context = Context {
        config: None,
        commands: Some(pr.commands()),
        base: None,
        session: None,
        client: None,
    };
    let tested = vec![TestedFile {
        path: "src/lib.rs".to_string(),
        blob: pr.blob("src/lib.rs"),
    }];
    let step = |step: crate::tdd::TddStep| Body::TddStep {
        step,
        key: "a".to_string(),
        files: vec!["src/lib.rs".to_string()],
        receipt: GateReceipt {
            name: "test".to_string(),
            status: GateStatus::Pass,
            expectation: GateExpectation::Zero,
            exit_code: Some(0),
            duration_ms: 1,
            waited_ms: 0,
            command: Sha256Digest::parse(&"e".repeat(64)).unwrap(),
        },
        test_file: None,
        selector: None,
        markers: Vec::new(),
        head: None,
        tested_start: tested.clone(),
        tested_end: tested.clone(),
        changed: Vec::new(),
    };
    // A red step's pass is a failing test, so it observes nothing; green does.
    pr.project
        .record()
        .append(&context, &step(crate::tdd::TddStep::Red))
        .unwrap();
    pr.commit("feat: a at red");
    assert!(!pr.judge().passed());
    pr.project
        .record()
        .append(&context, &step(crate::tdd::TddStep::Green))
        .unwrap();
    pr.commit("feat: a at green");
    assert!(pr.judge().passed(), "{}", report(&pr.judge()));
}

#[test]
fn a_run_that_saw_an_unpublished_file_vouches_only_for_what_it_lists() {
    let pr = Pr::new();
    write(pr.root(), "src/x.rs", "fn x() {}\n");
    pr.commit_bare("feat: x");
    write(pr.root(), "src/lib.rs", "fn a() { 14; }\n");
    write(pr.root(), "scratch/notes.rs", "draft\n");
    pr.observe(&["src/lib.rs", "scratch/notes.rs"]);
    pr.commit("feat: a");
    let judgement = pr.judge();
    let observed: Vec<(&str, bool)> = judgement
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.observed_by.is_some()))
        .collect();
    assert_eq!(observed, [("src/lib.rs", true), ("src/x.rs", false)]);
}

#[test]
fn a_run_before_the_first_commit_has_no_head_to_fall_back_on() {
    let commands = Sha256Digest::parse(&"c".repeat(64)).unwrap();
    let context = Context {
        config: None,
        commands: Some(commands.clone()),
        base: None,
        session: None,
        client: None,
    };
    let body = Body::VerifyGate {
        receipts: vec![GateReceipt {
            name: "test".to_string(),
            status: GateStatus::Pass,
            expectation: GateExpectation::Zero,
            exit_code: Some(0),
            duration_ms: 1,
            waited_ms: 0,
            command: Sha256Digest::parse(&"e".repeat(64)).unwrap(),
        }],
        head: None,
        tested_start: Vec::new(),
        tested_end: Vec::new(),
        changed: Vec::new(),
    };
    let stamp = crate::record_entry::Stamp::now();
    let fields = crate::record_entry::to_fields(&stamp, &context, &body).unwrap();
    let entry = Entry::seal(0, None, fields, || {
        Ok::<_, std::convert::Infallible>(crate::record_hash::Salt::random().unwrap())
    })
    .unwrap();
    let chain = ChainId::parse(&"1".repeat(32)).unwrap();
    let seen = observation(&chain, &entry, &commands).unwrap();
    assert!(seen.complete && seen.head.is_none());
    let mut hidden = entry.clone();
    hidden.hide("head").unwrap();
    assert!(!observation(&chain, &hidden, &commands).unwrap().complete);
}
