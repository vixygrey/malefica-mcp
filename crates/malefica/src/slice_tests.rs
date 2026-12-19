//! Tests for writing, reading, and merging slices, with a real record.

use super::*;
use crate::record_entry::{Context, GateExpectation, GateStatus};
use crate::record_hash::Salt;
use crate::test_git::{committed_repo, git, git_output, write};
use crate::test_project::{Project, gates};

pub(super) fn context() -> Context {
    Context {
        config: Some(Sha256Digest::parse(&"c".repeat(64)).unwrap()),
        commands: Some(Sha256Digest::parse(&"d".repeat(64)).unwrap()),
        base: Some(ObjectId::parse(&"b".repeat(40)).unwrap()),
        session: Some("5".repeat(32)),
        client: Some("test-host".to_string()),
    }
}

fn id(letter: char) -> ObjectId {
    ObjectId::parse(&letter.to_string().repeat(40)).unwrap()
}

fn receipt(expectation: GateExpectation) -> GateReceipt {
    GateReceipt {
        name: "test".to_string(),
        status: GateStatus::Pass,
        expectation,
        exit_code: Some(1),
        duration_ms: 12,
        waited_ms: 0,
        command: Sha256Digest::parse(&"e".repeat(64)).unwrap(),
    }
}

fn tested(paths: &[&str]) -> Vec<TestedFile> {
    paths
        .iter()
        .map(|path| TestedFile {
            path: (*path).to_string(),
            blob: Some(id('a')),
        })
        .collect()
}

/// A red step that saw `paths`, with every path-holding field naming the first.
pub(super) fn red(key: &str, paths: &[&str]) -> Body {
    let first = paths.first().copied().unwrap_or("src/a.rs");
    Body::TddStep {
        step: TddStep::Red,
        key: key.to_string(),
        files: vec![first.to_string(), "src/**".to_string()],
        receipt: receipt(GateExpectation::Nonzero),
        test_file: None,
        selector: Some(Box::new(RedSelector::of(
            first,
            Some("totals"),
            id('a'),
            10,
        ))),
        markers: vec![MarkerCount {
            path: first.to_string(),
            count: 0,
        }],
        head: Some(id('f')),
        tested_start: tested(paths),
        tested_end: tested(paths),
        changed: paths.iter().map(|path| (*path).to_string()).collect(),
    }
}

fn verify(paths: &[&str]) -> Body {
    Body::VerifyGate {
        receipts: vec![receipt(GateExpectation::Zero)],
        head: Some(id('f')),
        tested_start: tested(paths),
        tested_end: tested(paths),
        changed: Vec::new(),
    }
}

fn refused(paths: &[&str]) -> Body {
    Body::Refused {
        check: Check::Edit,
        paths: paths.iter().map(|path| (*path).to_string()).collect(),
        reason: "outside_cycle".to_string(),
    }
}

fn task(key: &str) -> Body {
    Body::Task {
        name: format!("task {key}"),
        key: key.to_string(),
        tracker: None,
        requirements: vec!["REQ-1".to_string()],
    }
}

/// A record holding `bodies` after its `opened` entry, read back in stored form.
pub(super) fn record_of(bodies: &[Body]) -> (Project, Vec<(Entry, RecordEntry)>) {
    let project = Project::with_gates(&gates(&[], "true"));
    let record = project.record();
    for body in bodies {
        record.append(&context(), body).unwrap();
    }
    let entries = record.read_entries().unwrap();
    (project, entries)
}

pub(super) fn published(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|path| (*path).to_string()).collect()
}

pub(super) fn slices_of(
    entries: &[(Entry, RecordEntry)],
    from: u64,
    published: &BTreeSet<String>,
    evidence: &Evidence,
) -> Vec<Slice> {
    let config = Sha256Digest::parse(&"c".repeat(64)).unwrap();
    cut(
        entries,
        &Cut {
            from,
            config: Some(&config),
            published,
            history: &BTreeSet::new(),
            evidence,
        },
    )
    .unwrap()
}

fn only(slices: Vec<Slice>) -> Slice {
    assert_eq!(slices.len(), 1, "{slices:?}");
    slices.into_iter().next().unwrap()
}

fn hidden(entry: &Entry, name: &str) -> bool {
    matches!(entry.fields().get(name), Some(Field::Hidden { .. }))
}

fn is_stub(entry: &Entry) -> bool {
    entry
        .fields()
        .values()
        .all(|field| matches!(field, Field::Hidden { .. }))
}

/// The slice's bytes read back.
fn reread(slice: &Slice) -> Slice {
    parse(&slice.file_name(), &slice.to_bytes().unwrap()).unwrap()
}

#[test]
fn a_slice_writes_and_reads_back_exactly() {
    let (_project, entries) = record_of(&[red("invoice", &["src/a.rs"]), verify(&["src/a.rs"])]);
    let slice = only(slices_of(
        &entries,
        0,
        &published(&["src/a.rs"]),
        &Evidence::default(),
    ));
    let header = slice.header();
    assert_eq!((header.from, header.to, header.v), (0, 2, 1));
    let Body::Opened { chain, root, .. } = &entries[0].1.body else {
        panic!()
    };
    assert_eq!(&header.chain, chain);
    assert_eq!(&header.root, root);
    assert_eq!(slice.file_name(), format!("{chain}-0-2.jsonl"));
    assert_eq!(reread(&slice), slice);
    let bytes = slice.to_bytes().unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.ends_with('\n'));
    assert_eq!(text.lines().count(), 4);
    assert!(text.starts_with("{\"chain\":"), "{text}");
}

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
fn a_detected_entry_must_hold_digests_in_their_shape() {
    let slice = sample();
    let detected = serde_json::json!({
        "v": 1, "kind": "detected", "date": "2026-12-18", "time": "10:00:00Z",
        "config": null, "commands": null, "base": null, "session": null, "client": null,
        "test": null,
    });
    let refuse =
        |fields: Value| refusal(&slice, &with_line(&slice, 1, &entry_line(0, None, fields)));
    let mut text = detected.clone();
    text["verify.0"] = serde_json::json!({"name": "rust-test", "command": "cargo test"});
    assert!(refuse(text).contains("`verify.0` is not in its shape"));
    let mut template = detected.clone();
    template["test"] = Value::from("cargo test {name}");
    assert!(refuse(template).contains("`test` is not in its shape"));
    let mut missing = detected;
    missing.as_object_mut().unwrap().remove("test");
    assert!(refuse(missing).contains("lacks the field `test`"));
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
fn sharing_nothing_or_nothing_new_writes_no_slice() {
    let (_project, entries) = record_of(&[verify(&["src/a.rs"])]);
    let paths = published(&["src/a.rs"]);
    let none = Evidence {
        share: Share::None,
        ..Evidence::default()
    };
    assert!(slices_of(&entries, 0, &paths, &none).is_empty());
    assert!(slices_of(&entries, 2, &paths, &Evidence::default()).is_empty());
    assert!(slices_of(&[], 0, &paths, &Evidence::default()).is_empty());
    let config = Sha256Digest::parse(&"c".repeat(64)).unwrap();
    let error = cut(
        &entries,
        &Cut {
            from: 9,
            config: Some(&config),
            published: &paths,
            history: &BTreeSet::new(),
            evidence: &Evidence::default(),
        },
    )
    .unwrap_err();
    assert!(
        matches!(error, SliceError::RecordBehind { to: 8, last: 1, .. }),
        "{error:?}"
    );
}

#[test]
fn the_next_slice_starts_after_the_chains_last_committed_one() {
    let chain = ChainId::parse(&"1".repeat(32)).unwrap();
    let other = ChainId::parse(&"2".repeat(32)).unwrap();
    let names = [
        file_name(&chain, 0, 4),
        file_name(&chain, 5, 9),
        file_name(&other, 0, 40),
        "notes.txt".to_string(),
    ];
    assert_eq!(next_from(&chain, names.iter().map(String::as_str)), 10);
    assert_eq!(next_from(&chain, ["notes.txt"]), 0);
    let fresh = ChainId::parse(&"3".repeat(32)).unwrap();
    assert_eq!(next_from(&fresh, names.iter().map(String::as_str)), 0);
}

#[test]
fn file_names_are_strict() {
    let chain = "1".repeat(32);
    assert!(parse_file_name(&format!("{chain}-0-0.jsonl")).is_some());
    assert!(parse_file_name(&format!("{chain}-10-200.jsonl")).is_some());
    for name in [
        format!("{chain}-01-2.jsonl"),
        format!("{chain}-3-2.jsonl"),
        format!("{chain}-0-2.json"),
        format!("{chain}-0-2-3.jsonl"),
        format!("{chain}--2.jsonl"),
        format!("{}-0-2.jsonl", "A".repeat(32)),
        "x-0-2.jsonl".to_string(),
    ] {
        assert!(parse_file_name(&name).is_none(), "{name}");
    }
}

#[test]
fn a_long_range_is_split_within_the_limits_and_an_oversized_entry_is_refused() {
    let bodies: Vec<Body> = (0..7).map(|_| verify(&["src/a.rs"])).collect();
    let (_project, entries) = record_of(&bodies);
    let paths = published(&["src/a.rs"]);
    let config = Sha256Digest::parse(&"c".repeat(64)).unwrap();
    let evidence = Evidence::default();
    let request = Cut {
        from: 0,
        config: Some(&config),
        published: &paths,
        history: &BTreeSet::new(),
        evidence: &evidence,
    };
    let few = Limits {
        entries: 3,
        ..LIMITS
    };
    let slices = cut_within(&entries, &request, &few).unwrap();
    let ranges: Vec<(u64, u64)> = slices
        .iter()
        .map(|slice| (slice.header().from, slice.header().to))
        .collect();
    assert_eq!(ranges, [(0, 2), (3, 5), (6, 7)]);
    for slice in &slices {
        assert_eq!(&reread(slice), slice);
    }
    let line = entries[1].0.to_line().unwrap().len() + 1;
    let small = Limits {
        file_bytes: 600 + 2 * line,
        ..LIMITS
    };
    let slices = cut_within(&entries, &request, &small).unwrap();
    assert!(slices.len() > 1);
    assert!(
        slices
            .iter()
            .all(|slice| slice.to_bytes().unwrap().len() <= 600 + 2 * line)
    );
    let narrow = Limits {
        line_bytes: 100,
        ..LIMITS
    };
    let error = cut_within(&entries, &request, &narrow).unwrap_err();
    assert!(
        matches!(error, SliceError::EntryTooLarge { seq: 0, .. }),
        "{error:?}"
    );
}

// ---------------------------------------------------------------------------
// Strict reading
// ---------------------------------------------------------------------------

fn sample() -> Slice {
    let (_project, entries) = record_of(&[red("invoice", &["src/a.rs"]), verify(&["src/a.rs"])]);
    only(slices_of(
        &entries,
        0,
        &published(&["src/a.rs"]),
        &Evidence::default(),
    ))
}

fn text_of(slice: &Slice) -> String {
    String::from_utf8(slice.to_bytes().unwrap()).unwrap()
}

/// The reason `bytes`, named as `slice`, is refused, or a panic when it is read.
fn refusal(slice: &Slice, bytes: &[u8]) -> String {
    match parse(&slice.file_name(), bytes) {
        Ok(read) => panic!("expected a refusal, read {read:?}"),
        Err(error) => error.to_string(),
    }
}

/// `slice` with entry line `index` (1 for the first entry) replaced by `line`.
fn with_line(slice: &Slice, index: usize, line: &str) -> Vec<u8> {
    let text = text_of(slice);
    let mut lines: Vec<&str> = text.lines().collect();
    lines[index] = line;
    (lines.join("\n") + "\n").into_bytes()
}

/// An entry line for entry `seq` with `fields`, hashed correctly after `prev`.
fn entry_line(seq: u64, prev: Option<&Sha256Digest>, fields: Value) -> String {
    let Value::Object(fields) = fields else {
        panic!()
    };
    let entry = Entry::seal(seq, prev.cloned(), fields.into_iter().collect(), || {
        Ok::<_, std::convert::Infallible>(Salt::random().unwrap())
    })
    .unwrap();
    entry.to_line().unwrap()
}

#[test]
fn a_name_header_or_count_that_disagrees_is_refused() {
    let slice = sample();
    let bytes = slice.to_bytes().unwrap();
    assert!(matches!(
        parse("evidence.jsonl", &bytes),
        Err(SliceError::Name { .. })
    ));
    let other = ChainId::parse(&"9".repeat(32)).unwrap();
    let wrong = parse(&file_name(&other, 0, 2), &bytes)
        .unwrap_err()
        .to_string();
    assert!(
        wrong.contains("the header names another chain or range"),
        "{wrong}"
    );
    let shorter = parse(&file_name(&slice.header().chain, 0, 1), &bytes)
        .unwrap_err()
        .to_string();
    assert!(shorter.contains("another chain or range"), "{shorter}");
    let text = text_of(&slice);
    let cut_short: String = text
        .lines()
        .take(3)
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(
        refusal(&slice, cut_short.as_bytes())
            .contains("holds 2 entries, but its range 0 to 2 has 3")
    );
    let unterminated = text.trim_end_matches('\n');
    assert!(refusal(&slice, unterminated.as_bytes()).contains("does not end with a newline"));
}

#[test]
fn a_header_must_be_canonical_and_version_1() {
    let slice = sample();
    let text = text_of(&slice);
    let spaced = text.replacen("{\"chain\":", "{ \"chain\":", 1);
    assert!(refusal(&slice, spaced.as_bytes()).contains("not in canonical form"));
    let later = text.replacen(",\"v\":1}", ",\"v\":2}", 1);
    assert!(refusal(&slice, later.as_bytes()).contains("version 2"));
    let extra = text.replacen(",\"v\":1}", ",\"v\":1,\"x\":1}", 1);
    assert!(refusal(&slice, extra.as_bytes()).contains("not a slice header"));
}

#[test]
fn an_edited_or_reordered_entry_fails_the_chain() {
    let slice = sample();
    let text = text_of(&slice);
    let edited = text.replacen("\"duration_ms\":12", "\"duration_ms\":13", 1);
    assert_ne!(edited, text);
    assert!(refusal(&slice, edited.as_bytes()).contains("does not verify"));
    let lines: Vec<&str> = text.lines().collect();
    let swapped = format!("{}\n{}\n{}\n{}\n", lines[0], lines[2], lines[1], lines[3]);
    assert!(refusal(&slice, swapped.as_bytes()).contains("but entry 0 comes next"));
}

#[test]
fn unknown_kinds_and_fields_and_half_hidden_entries_are_refused() {
    let slice = sample();
    let shared = |kind: &str| {
        serde_json::json!({
            "v": 1, "kind": kind, "date": "2026-12-16", "time": "10:00:00Z",
            "config": null, "commands": null, "base": null, "session": null, "client": null,
        })
    };
    let mut unknown_kind = shared("verdict");
    unknown_kind["x"] = Value::from(1);
    let line = entry_line(0, None, unknown_kind);
    assert!(
        refusal(&slice, &with_line(&slice, 1, &line))
            .contains("kind `verdict` is not one this Malefica knows")
    );
    let mut unknown_field = shared("trusted");
    unknown_field["granted"] = Value::from("9".repeat(64));
    unknown_field["source"] = Value::from("trust");
    unknown_field["colour"] = Value::from("red");
    let line = entry_line(0, None, unknown_field.clone());
    assert!(refusal(&slice, &with_line(&slice, 1, &line)).contains("has the field `colour`"));
    let mut missing = unknown_field.clone();
    missing.as_object_mut().unwrap().remove("colour");
    missing.as_object_mut().unwrap().remove("source");
    let line = entry_line(0, None, missing);
    assert!(refusal(&slice, &with_line(&slice, 1, &line)).contains("lacks the field `source`"));
    let mut wrong = unknown_field.clone();
    wrong.as_object_mut().unwrap().remove("colour");
    wrong["source"] = Value::from("magic");
    let line = entry_line(0, None, wrong.clone());
    assert!(refusal(&slice, &with_line(&slice, 1, &line)).contains("`source` is not in its shape"));
    wrong["source"] = Value::from("trust");
    let mut entry = Entry::from_line(&entry_line(0, None, wrong)).unwrap();
    entry.hide("kind").unwrap();
    let line = entry.to_line().unwrap();
    assert!(refusal(&slice, &with_line(&slice, 1, &line)).contains("hides its `kind`"));
}

#[test]
fn paths_outside_the_repository_or_under_version_control_state_are_refused() {
    let slice = sample();
    for path in [
        "/etc/passwd",
        "../x",
        "src/../x",
        "src//a.rs",
        ".git/config",
        "a/.JJ/x",
        "src/\u{7}",
    ] {
        let mut fields = serde_json::json!({
            "v": 1, "kind": "refused", "date": "2026-12-16", "time": "10:00:00Z",
            "config": null, "commands": null, "base": null, "session": null, "client": null,
            "check": "edit", "reason": "outside_cycle",
        });
        fields["paths.0"] = Value::from(path);
        let line = entry_line(0, None, fields);
        let reason = refusal(&slice, &with_line(&slice, 1, &line));
        assert!(reason.contains("`paths.0` names"), "{path}: {reason}");
    }
}

#[test]
fn a_slice_over_the_size_limit_is_refused_before_reading() {
    let slice = sample();
    let mut bytes = slice.to_bytes().unwrap();
    bytes.resize(MAX_FILE_BYTES + 1, b' ');
    assert!(matches!(
        parse(&slice.file_name(), &bytes),
        Err(SliceError::TooLarge { .. })
    ));
    let chain = &slice.header().chain;
    let huge = file_name(chain, 0, MAX_ENTRIES as u64);
    let error = parse(&huge, b"{}\n").unwrap_err().to_string();
    assert!(
        error.contains("more than the 10000 a slice may hold"),
        "{error}"
    );
}

#[test]
fn a_line_over_the_limit_is_refused() {
    let slice = sample();
    let long = "x".repeat(MAX_LINE_BYTES);
    let error = refusal(&slice, &with_line(&slice, 1, &long));
    assert!(error.contains("line 2"), "{error}");
    assert!(error.contains("bytes a line may hold"), "{error}");
}

// ---------------------------------------------------------------------------
// Merging
// ---------------------------------------------------------------------------

#[test]
fn overlapping_slices_merge_with_the_disclosed_copy_winning() {
    let (_project, entries) =
        record_of(&[red("invoice", &["src/a.rs"]), red("report", &["src/b.rs"])]);
    let evidence = Evidence::default();
    let a = only(slices_of(&entries, 0, &published(&["src/a.rs"]), &evidence));
    let b = only(slices_of(&entries, 1, &published(&["src/b.rs"]), &evidence));
    let merged = merge([&a, &b]).unwrap();
    let chain = &merged[&a.header().chain];
    assert_eq!(chain.entries.len(), 3);
    assert!(chain.entries.values().all(|entry| !is_stub(entry)));
    for (seq, entry) in &chain.entries {
        let (stored, _) = &entries[usize::try_from(*seq).unwrap()];
        assert_eq!(entry.hash(), stored.hash());
    }
    assert_eq!(merge([&b, &a]).unwrap(), merged);
}

#[test]
fn slices_with_gaps_merge_and_disagreeing_copies_do_not() {
    let (_project, entries) = record_of(&[
        verify(&["src/a.rs"]),
        verify(&["src/a.rs"]),
        verify(&["src/a.rs"]),
    ]);
    let evidence = Evidence::default();
    let paths = published(&["src/a.rs"]);
    let all = only(slices_of(&entries, 0, &paths, &evidence));
    let early = Slice {
        header: Header {
            to: 1,
            ..all.header().clone()
        },
        entries: all.entries()[..2].to_vec(),
    };
    let late = Slice {
        header: Header {
            from: 3,
            ..all.header().clone()
        },
        entries: all.entries()[3..].to_vec(),
    };
    let merged = merge([&early, &late]).unwrap();
    let keys: Vec<u64> = merged[&all.header().chain]
        .entries
        .keys()
        .copied()
        .collect();
    assert_eq!(keys, [0, 1, 3]);

    let (_other, rewritten) = record_of(&[verify(&["src/a.rs"])]);
    let mut forged = only(slices_of(&rewritten, 0, &paths, &evidence));
    forged.header.chain = all.header().chain.clone();
    forged.header.root = all.header().root.clone();
    let error = merge([&all, &forged]).unwrap_err().to_string();
    assert!(error.contains("disagree"), "{error}");

    let mut elsewhere = early.clone();
    elsewhere.header.root = Some(id('7'));
    assert!(matches!(
        merge([&early, &elsewhere]),
        Err(SliceError::Root { .. })
    ));
}

#[test]
fn neighbouring_entries_from_different_slices_must_chain() {
    let (_project, entries) = record_of(&[verify(&["src/a.rs"]), verify(&["src/a.rs"])]);
    let paths = published(&["src/a.rs"]);
    let all = only(slices_of(&entries, 0, &paths, &Evidence::default()));
    let (_other, other_entries) = record_of(&[verify(&["src/a.rs"]), verify(&["src/a.rs"])]);
    let other = only(slices_of(&other_entries, 0, &paths, &Evidence::default()));
    let first = Slice {
        header: Header {
            to: 1,
            ..all.header().clone()
        },
        entries: all.entries()[..2].to_vec(),
    };
    let second = Slice {
        header: Header {
            from: 2,
            ..all.header().clone()
        },
        entries: other.entries()[2..].to_vec(),
    };
    let error = merge([&first, &second]).unwrap_err().to_string();
    assert!(
        error.contains("does not point to the entry before it"),
        "{error}"
    );
}

// ---------------------------------------------------------------------------
// Published paths
// ---------------------------------------------------------------------------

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
fn the_documented_example_reads_and_discloses_what_the_page_says() {
    let document = include_str!("../../../docs/formats/slice.md");
    let example = document.find("## Example").unwrap();
    let named = &document[example..];
    let name_start = named.find("named `").unwrap() + "named `".len();
    let name = &named[name_start..name_start + named[name_start..].find('`').unwrap()];
    let fence = "```text\n";
    let start = named.find(fence).unwrap() + fence.len();
    let end = start + named[start..].find("```").unwrap();
    let slice = parse(name, &named.as_bytes()[start..end]).unwrap();
    let entries = slice.entries();
    assert_eq!(entries.len(), 3);
    assert!(!is_stub(&entries[0]));
    assert!(is_stub(&entries[1]));
    assert!(hidden(&entries[2], "tested_start.0"));
    assert_eq!(
        entries[2]
            .value("tested_start.1")
            .and_then(|item| item.get("path")),
        Some(&Value::from("src/lib.rs"))
    );
    for entry in [&entries[0], &entries[2]] {
        assert!(hidden(entry, "time") && !hidden(entry, "date"));
    }
    let merged = merge([&slice]).unwrap();
    assert_eq!(merged.len(), 1);
}

#[test]
fn every_rule_for_a_disclosed_entry_is_enforced() {
    let slice = sample();
    let trusted = || {
        serde_json::json!({
            "v": 1, "kind": "trusted", "date": "2026-12-16", "time": "10:00:00Z",
            "config": null, "commands": null, "base": null, "session": null, "client": null,
            "granted": "9".repeat(64), "source": "trust",
        })
    };
    let refuse =
        |fields: Value| refusal(&slice, &with_line(&slice, 1, &entry_line(0, None, fields)));
    let mut kind = trusted();
    kind["kind"] = Value::from(3);
    assert!(refuse(kind).contains("`kind` is not a string"));
    let mut version = trusted();
    version["v"] = Value::from(2);
    assert!(refuse(version).contains("`v` is not entry schema version 1"));
    let mut scalar_as_list = trusted();
    scalar_as_list.as_object_mut().unwrap().remove("source");
    scalar_as_list["source.0"] = Value::from("trust");
    assert!(
        refuse(scalar_as_list)
            .contains("the field `source.0` is not written as a `trusted` entry writes it")
    );
    let mut refused = trusted();
    let fields = refused.as_object_mut().unwrap();
    fields.remove("granted");
    fields.remove("source");
    fields.insert("kind".to_string(), Value::from("refused"));
    fields.insert("check".to_string(), Value::from("edit"));
    fields.insert("reason".to_string(), Value::from("outside_cycle"));
    let mut gaps = refused.clone();
    gaps["paths.1"] = Value::from("src/a.rs");
    assert!(refuse(gaps).contains("the list `paths` has gaps"));
    let mut list_as_scalar = refused.clone();
    list_as_scalar["paths"] = Value::from("src/a.rs");
    assert!(
        refuse(list_as_scalar)
            .contains("the field `paths` is not written as a `refused` entry writes it")
    );
    let mut entry = Entry::from_line(&entry_line(0, None, trusted())).unwrap();
    entry.hide("v").unwrap();
    let line = entry.to_line().unwrap();
    assert!(refusal(&slice, &with_line(&slice, 1, &line)).contains("hides its `v`"));
}

#[test]
fn a_slice_with_more_lines_than_its_range_is_refused() {
    let slice = sample();
    let text = text_of(&slice);
    let last = text.lines().last().unwrap().to_string();
    let longer = format!("{text}{last}\n");
    assert!(refusal(&slice, longer.as_bytes()).contains("holds more lines than its range 0 to 2"));
}

#[test]
fn a_record_that_does_not_open_with_an_opened_entry_is_not_sliced() {
    let (_project, mut entries) = record_of(&[verify(&["src/a.rs"])]);
    entries.remove(0);
    let config = Sha256Digest::parse(&"c".repeat(64)).unwrap();
    let paths = published(&["src/a.rs"]);
    let evidence = Evidence::default();
    let error = cut(
        &entries,
        &Cut {
            from: 0,
            config: Some(&config),
            published: &paths,
            history: &BTreeSet::new(),
            evidence: &evidence,
        },
    )
    .unwrap_err();
    assert!(matches!(error, SliceError::NotOpened), "{error:?}");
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
