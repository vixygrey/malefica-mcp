//! Tests for the pull request check, with real git, records, and slices.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::Value;

use super::*;
use crate::record_entry::{Body, Context, GateExpectation, GateReceipt, GateStatus, TestedFile};
use crate::rules_config::Evidence as EvidenceSettings;
use crate::settings_signature::tests::{commit as signed_commit, ssh_key};
use crate::slice::{Cut, cut, history_heads, next_from, published_paths};
use crate::test_git::{git, git_output, hermetic_git, write};
use crate::test_project::Project;

pub(crate) const GATES: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"true\"\n[test]\ntemplate = \"true {name}\"\n";

pub(crate) struct Pr {
    pub(crate) project: Project,
    pub(crate) base: String,
}

impl Pr {
    /// A clone whose `main` holds the settings and `src/lib.rs`, with the branch
    /// `work` checked out from it.
    pub(crate) fn new() -> Self {
        Self::with(&[(".malefica/config/gates.toml", GATES)])
    }

    pub(crate) fn with(files: &[(&str, &str)]) -> Self {
        let mut all = files.to_vec();
        all.push(("src/lib.rs", "fn a() {}\n"));
        all.push(("README.md", "readme\n"));
        all.push((".gitignore", ".malefica/runtime/\nscratch/\n"));
        let project = Project::new(&all);
        git(project.root(), &["switch", "-q", "-c", "work"]);
        let base = self_head(project.root());
        Self { project, base }
    }

    pub(crate) fn root(&self) -> &Path {
        self.project.root()
    }

    pub(crate) fn commands(&self) -> Sha256Digest {
        let commit = &self.base;
        let config = read_at(self.root(), commit, hermetic_git).unwrap().unwrap();
        let (gates, _) = config.settings().unwrap();
        CommandSet::of(&gates).digest().unwrap()
    }

    pub(crate) fn blob(&self, path: &str) -> Option<ObjectId> {
        if !self.root().join(path).exists() {
            return None;
        }
        Some(ObjectId::parse(&git_output(self.root(), &["hash-object", path])).unwrap())
    }

    /// Records a passing verify run that saw `paths` as they are now, under `commands`,
    /// with `changed` paths changing during the run.
    pub(crate) fn observe_with(&self, paths: &[&str], commands: &Sha256Digest, changed: &[&str]) {
        let tested: Vec<TestedFile> = paths
            .iter()
            .map(|path| TestedFile {
                path: (*path).to_string(),
                blob: self.blob(path),
            })
            .collect();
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
            head: Some(ObjectId::parse(&self_head(self.root())).unwrap()),
            tested_start: tested.clone(),
            tested_end: tested,
            changed: changed.iter().map(|path| (*path).to_string()).collect(),
        };
        self.project.record().append(&context, &body).unwrap();
    }

    pub(crate) fn observe(&self, paths: &[&str]) {
        self.observe_with(paths, &self.commands(), &[]);
    }

    /// Commits everything, with a slice of every new record entry, as the hook will.
    pub(crate) fn commit(&self, message: &str) -> String {
        git(self.root(), &["add", "-A"]);
        let entries = self.project.record().read_entries().unwrap();
        if let Some((_, first)) = entries.first()
            && let Body::Opened { chain, .. } = &first.body
        {
            let names = git_output(self.root(), &["ls-files", EVIDENCE_DIR]);
            let names: Vec<&str> = names
                .lines()
                .filter_map(|line| line.strip_prefix(&format!("{EVIDENCE_DIR}/")))
                .collect();
            let from = next_from(chain, names.iter().copied());
            let tree = git_output(self.root(), &["write-tree"]);
            let published =
                published_paths(self.root(), &[&tree, &self.base], hermetic_git).unwrap();
            let tip = ObjectId::parse(&self_head(self.root())).unwrap();
            let history = history_heads(self.root(), Some(&tip), &entries, hermetic_git).unwrap();
            let evidence = EvidenceSettings::default();
            let slices = cut(
                &entries,
                &Cut {
                    from,
                    config: None,
                    published: &published,
                    history: &history,
                    evidence: &evidence,
                },
            )
            .unwrap();
            for slice in slices {
                let path = format!("{EVIDENCE_DIR}/{}", slice.file_name());
                std::fs::create_dir_all(self.root().join(EVIDENCE_DIR)).unwrap();
                std::fs::write(self.root().join(&path), slice.to_bytes().unwrap()).unwrap();
            }
            git(self.root(), &["add", "-A"]);
        }
        git(
            self.root(),
            &["commit", "-q", "--allow-empty", "-m", message],
        );
        self_head(self.root())
    }

    /// Commits without writing a slice, as `--no-verify` would.
    pub(crate) fn commit_bare(&self, message: &str) -> String {
        git(self.root(), &["add", "-A"]);
        git(
            self.root(),
            &["commit", "-q", "--allow-empty", "-m", message],
        );
        self_head(self.root())
    }

    pub(crate) fn judge(&self) -> Judgement {
        match check(self.root(), &self.base, "HEAD", hermetic_git).unwrap() {
            Verdict::Judged(judgement) => *judgement,
            other => panic!("{other:?}"),
        }
    }
}

pub(crate) fn self_head(root: &Path) -> String {
    git_output(root, &["rev-parse", "HEAD"])
}

pub(crate) fn outcome(judgement: &Judgement, property: Property) -> &Outcome {
    judgement
        .outcomes
        .iter()
        .find(|outcome| outcome.property == property)
        .unwrap()
}

pub(crate) fn report(judgement: &Judgement) -> String {
    judgement.report().unwrap()
}

#[test]
fn an_observed_change_passes_with_every_property_and_a_statement() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 1; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: change a");
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    assert_eq!(
        judgement.properties(),
        [
            "MALEFICA_SETTINGS_ISOLATED",
            "MALEFICA_SLICES_CONSISTENT",
            "MALEFICA_TRAILERS_ANCHORED",
            "MALEFICA_FINAL_CODE_SELF_REPORTED",
        ]
    );
    assert_eq!(judgement.files.len(), 1);
    assert!(judgement.files[0].observed_by.is_some());
    let time = jiff::Timestamp::from_second(1_800_000_000).unwrap();
    let statement = judgement.statement(time).unwrap();
    assert_eq!(
        statement["subject"][0]["digest"]["gitCommit"],
        judgement.head.as_str()
    );
    assert_eq!(statement["predicate"]["verifier"]["id"], VERIFIER_ID);
    assert_eq!(
        statement["predicate"]["verifier"]["policies"][0]["digest"]["gitCommit"],
        pr.base.as_str()
    );
    assert_eq!(
        statement["predicate"]["verifier"]["policies"][2]["digest"]["sha256"],
        pr.commands().as_str()
    );
    assert_eq!(
        statement["predicate"]["timeCreated"],
        "2027-01-15T08:00:00Z"
    );
    let text = report(&judgement);
    assert!(
        text.starts_with("# Malefica pull request check passed"),
        "{text}"
    );
    assert!(text.contains("self-reported"), "{text}");
}

#[test]
fn the_verdict_depends_only_on_its_inputs() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 1; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: change a");
    let first = pr.judge();
    let second = pr.judge();
    assert_eq!(first, second);
    let early = jiff::Timestamp::from_second(1).unwrap();
    let late = jiff::Timestamp::from_second(2_000_000_000).unwrap();
    let mut a = first.statement(early).unwrap();
    let mut b = second.statement(late).unwrap();
    a["predicate"]["timeCreated"] = Value::Null;
    b["predicate"]["timeCreated"] = Value::Null;
    assert_eq!(a, b);
}

#[test]
fn an_unobserved_change_fails_and_says_what_to_do() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 2; }\n");
    pr.commit_bare("feat: change a without a run");
    let judgement = pr.judge();
    assert!(!judgement.passed());
    assert!(judgement.statement(jiff::Timestamp::now()).is_none());
    let problems = &outcome(&judgement, Property::FinalCodeSelfReported).problems;
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].starts_with("`src/lib.rs` at the head was not observed"),
        "{problems:?}"
    );
    assert!(
        problems[0].contains("rerun the verify gate"),
        "{problems:?}"
    );
    assert!(
        !judgement
            .properties()
            .contains(&"MALEFICA_FINAL_CODE_SELF_REPORTED")
    );
    assert!(report(&judgement).contains("`src/lib.rs`: not observed"));
}

#[test]
fn a_settings_change_must_stand_alone_and_names_paths_it_moves_out() {
    let pr = Pr::new();
    write(
        pr.root(),
        ".malefica/config/gates.toml",
        &format!("{GATES}[files]\nother = [\"src/**\"]\n"),
    );
    write(pr.root(), "src/lib.rs", "fn a() { 6; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("chore: loosen");
    let judgement = pr.judge();
    let problems = &outcome(&judgement, Property::SettingsIsolated).problems;
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("also `src/lib.rs`"), "{problems:?}");
    assert!(problems[0].ends_with("split it so the settings change is a commit of its own"));
    assert_eq!(judgement.moved_out, Ok(vec!["src/lib.rs".to_string()]));
    assert!(report(&judgement).contains("move out of implementation"));
    assert!(!judgement.passed());
}

#[test]
fn a_settings_commit_on_its_own_passes() {
    let pr = Pr::new();
    write(
        pr.root(),
        ".malefica/config/gates.toml",
        &format!("{GATES}[files]\nother = [\"docs/**\"]\n"),
    );
    pr.commit("chore: classes");
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    assert_eq!(judgement.moved_out, Ok(Vec::new()));
    // It judges no file, so the final-code claim has nothing to cover and holds.
    assert!(judgement.files.is_empty());
    assert!(
        judgement
            .properties()
            .contains(&"MALEFICA_FINAL_CODE_SELF_REPORTED")
    );
}

#[test]
fn pull_request_settings_that_cannot_be_read_are_reported() {
    let pr = Pr::new();
    write(pr.root(), ".malefica/config/gates.toml", "version = 2\n");
    pr.commit("chore: break settings");
    let judgement = pr.judge();
    assert!(judgement.moved_out.is_err());
    assert!(report(&judgement).contains("cannot be read"));
}

#[test]
fn slices_that_were_changed_removed_or_are_not_slices_fail() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 7; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: a");
    git(pr.root(), &["switch", "-q", "main"]);
    git(pr.root(), &["merge", "-q", "--ff-only", "work"]);
    let merged_base = self_head(pr.root());
    git(pr.root(), &["switch", "-q", "work"]);
    let evidence = pr.root().join(EVIDENCE_DIR);
    let slice: PathBuf = std::fs::read_dir(&evidence)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut bytes = std::fs::read(&slice).unwrap();
    bytes.insert(0, b' ');
    std::fs::write(&slice, &bytes).unwrap();
    write(pr.root(), &format!("{EVIDENCE_DIR}/notes.txt"), "x\n");
    pr.commit_bare("chore: tamper");
    let judgement = match check(pr.root(), &merged_base, "HEAD", hermetic_git).unwrap() {
        Verdict::Judged(judgement) => *judgement,
        other => panic!("{other:?}"),
    };
    let problems = &outcome(&judgement, Property::SlicesConsistent).problems;
    assert!(
        problems
            .iter()
            .any(|p| p.contains("differs from the base's copy")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("notes.txt` is not an evidence slice")),
        "{problems:?}"
    );
    assert!(!judgement.passed());

    std::fs::remove_file(&slice).unwrap();
    std::fs::remove_file(evidence.join("notes.txt")).unwrap();
    pr.commit_bare("chore: remove");
    let judgement = match check(pr.root(), &merged_base, "HEAD", hermetic_git).unwrap() {
        Verdict::Judged(judgement) => *judgement,
        other => panic!("{other:?}"),
    };
    let problems = &outcome(&judgement, Property::SlicesConsistent).problems;
    assert!(
        problems
            .iter()
            .any(|p| p.contains("the pull request removes")),
        "{problems:?}"
    );
}

#[test]
fn a_slice_that_does_not_parse_fails_and_gives_no_evidence() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 8; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: a");
    let evidence = pr.root().join(EVIDENCE_DIR);
    let slice: PathBuf = std::fs::read_dir(&evidence)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(&slice).unwrap().replacen(
        "\"duration_ms\":1",
        "\"duration_ms\":2",
        1,
    );
    std::fs::write(&slice, text).unwrap();
    git(pr.root(), &["commit", "-q", "--amend", "-a", "--no-edit"]);
    let judgement = pr.judge();
    assert!(!outcome(&judgement, Property::SlicesConsistent).holds());
    assert!(!judgement.passed());
}

#[test]
fn a_refused_slice_lends_its_runs_to_no_file() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 11; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: a");
    let first: BTreeSet<String> = evidence_names(&pr);
    write(pr.root(), "src/b.rs", "fn b() {}\n");
    pr.observe(&["src/b.rs"]);
    pr.commit("feat: b");
    let second = evidence_names(&pr)
        .difference(&first)
        .next()
        .cloned()
        .unwrap();
    // Break the second slice, the only one that observed `src/b.rs`.
    let path = pr.root().join(EVIDENCE_DIR).join(&second);
    let text = std::fs::read_to_string(&path).unwrap().replacen(
        "\"duration_ms\":1",
        "\"duration_ms\":2",
        1,
    );
    std::fs::write(&path, text).unwrap();
    git(pr.root(), &["commit", "-q", "--amend", "-a", "--no-edit"]);
    let judgement = pr.judge();
    assert!(!outcome(&judgement, Property::SlicesConsistent).holds());
    let observed = |path: &str| {
        judgement
            .files
            .iter()
            .find(|file| file.path == path)
            .unwrap()
            .observed_by
            .is_some()
    };
    assert!(observed("src/lib.rs"), "the unbroken slice still counts");
    assert!(
        !observed("src/b.rs"),
        "nothing from the refused slice counts"
    );
}

#[test]
fn nothing_a_slice_holds_is_run() {
    let pr = Pr::new();
    let name = "src/$(touch ran-a)`touch ran-b`;touch ran-c.rs";
    write(pr.root(), name, "fn c() {}\n");
    pr.observe(&[name]);
    pr.commit("feat: c");
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    for marker in ["ran-a", "ran-b", "ran-c.rs"] {
        assert!(!pr.root().join(marker).exists(), "{marker}");
        assert!(!pr.root().join("src").join(marker).exists(), "{marker}");
        assert!(
            !std::env::current_dir().unwrap().join(marker).exists(),
            "{marker}"
        );
    }
}

/// The slice files committed at `HEAD`.
fn evidence_names(pr: &Pr) -> BTreeSet<String> {
    git_output(
        pr.root(),
        &[
            "ls-tree",
            "--name-only",
            "HEAD",
            &format!("{EVIDENCE_DIR}/"),
        ],
    )
    .lines()
    .map(|line| {
        line.trim_start_matches(&format!("{EVIDENCE_DIR}/"))
            .to_string()
    })
    .collect()
}

#[test]
fn trailers_must_name_a_head_a_slice_reaches() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 9; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: a");
    let entries = pr.project.record().read_entries().unwrap();
    let (last, _) = entries.last().unwrap();
    let Body::Opened { chain, .. } = &entries[0].1.body else {
        panic!()
    };
    let good = format!("Malefica-Record: {chain} {} {}", last.seq(), last.hash());
    git(
        pr.root(),
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            &format!("chore: anchored\n\n{good}"),
        ],
    );
    assert!(pr.judge().passed(), "{}", report(&pr.judge()));
    let bad = format!(
        "Malefica-Record: {chain} {} {}",
        last.seq() + 5,
        last.hash()
    );
    git(
        pr.root(),
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            &format!("chore: unanchored\n\n{bad}"),
        ],
    );
    git(
        pr.root(),
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "chore: junk\n\nMalefica-Record: nonsense",
        ],
    );
    let judgement = pr.judge();
    let problems = &outcome(&judgement, Property::TrailersAnchored).problems;
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems
            .iter()
            .any(|p| p.contains("which no slice in the pull request holds"))
    );
    assert!(problems.iter().any(|p| p.contains("that is not a head")));
    assert!(!judgement.passed());
}

#[test]
fn a_base_that_asks_for_no_trailer_has_no_trailer_judged() {
    let pr = Pr::with(&[
        (".malefica/config/gates.toml", GATES),
        (
            ".malefica/config/rules.toml",
            "version = 1\n[evidence]\ncommit_trailer = false\n",
        ),
    ]);
    write(pr.root(), "src/lib.rs", "fn a() { 12; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: a");
    // This trailer is not a head, which fails a base that asks for trailers, as
    // `trailers_must_name_a_head_a_slice_reaches` shows.
    git(
        pr.root(),
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "chore: junk\n\nMalefica-Record: nonsense",
        ],
    );
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    assert!(
        outcome(&judgement, Property::TrailersAnchored)
            .problems
            .is_empty()
    );
    assert_eq!(
        judgement.properties(),
        [
            "MALEFICA_SETTINGS_ISOLATED",
            "MALEFICA_SLICES_CONSISTENT",
            "MALEFICA_FINAL_CODE_SELF_REPORTED",
        ]
    );
}

#[test]
fn without_sharing_neither_final_code_nor_trailers_are_required() {
    let pr = Pr::with(&[
        (".malefica/config/gates.toml", GATES),
        (
            ".malefica/config/rules.toml",
            "version = 1\n[evidence]\nshare = \"none\"\n",
        ),
    ]);
    write(pr.root(), "src/lib.rs", "fn a() { 10; }\n");
    git(pr.root(), &["add", "-A"]);
    git(
        pr.root(),
        &["commit", "-q", "-m", "feat: a\n\nMalefica-Record: nonsense"],
    );
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    assert_eq!(
        judgement.properties(),
        ["MALEFICA_SETTINGS_ISOLATED", "MALEFICA_SLICES_CONSISTENT"]
    );
    assert!(report(&judgement).contains("not required by the base's rules"));
}

#[test]
fn settings_commits_must_be_signed_by_a_listed_key_when_the_base_asks() {
    let keys = tempfile::TempDir::new().unwrap();
    let (maintainer, line) = ssh_key(keys.path(), "maintainer");
    let (agent, _) = ssh_key(keys.path(), "agent");
    let rules = "version = 1\n[settings]\nsigned_by = \".malefica/config/keys/allowed_signers\"\n";
    let pr = Pr::with(&[
        (".malefica/config/gates.toml", GATES),
        (".malefica/config/rules.toml", rules),
        (
            ".malefica/config/keys/allowed_signers",
            &format!("{line}\n"),
        ),
    ]);
    let change = |n: u32| {
        write(
            pr.root(),
            ".malefica/config/gates.toml",
            &format!("{GATES}# {n}\n"),
        );
    };
    change(1);
    signed_commit(pr.root(), "chore: by the agent", Some(&agent));
    let judgement = pr.judge();
    let problems = &outcome(&judgement, Property::SettingsSigned).problems;
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("git did not verify"), "{problems:?}");
    git(pr.root(), &["reset", "-q", "--hard", &pr.base]);
    change(2);
    signed_commit(pr.root(), "chore: unsigned", None);
    let problems = outcome(&pr.judge(), Property::SettingsSigned)
        .problems
        .clone();
    assert!(problems[0].contains("is not signed"), "{problems:?}");
    git(pr.root(), &["reset", "-q", "--hard", &pr.base]);
    change(3);
    signed_commit(pr.root(), "chore: by the maintainer", Some(&maintainer));
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    assert!(judgement.properties().contains(&"MALEFICA_SETTINGS_SIGNED"));
}

#[test]
fn a_base_without_settings_is_an_adoption() {
    let pr = Pr::with(&[]);
    write(pr.root(), ".malefica/config/gates.toml", GATES);
    pr.commit_bare("chore: adopt");
    let verdict = check(pr.root(), &pr.base, "HEAD", hermetic_git).unwrap();
    let Verdict::Adoption(adoption) = &verdict else {
        panic!("{verdict:?}")
    };
    assert!(adoption.passed());
    assert!(
        adoption
            .report()
            .unwrap()
            .contains("nothing is judged and no result is produced")
    );
}

/// Appends a `detected` entry for `verify` and `template`, as `init` would.
fn record_detected(pr: &Pr, verify: &[(&str, &str)], template: Option<&str>) {
    let context = Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: None,
    };
    let body = Body::Detected {
        verify: verify
            .iter()
            .map(|(name, run)| crate::record_entry::DetectedCommand {
                name: (*name).to_string(),
                command: Sha256Digest::of(run.as_bytes()),
            })
            .collect(),
        test: template.map(|template| Sha256Digest::of(template.as_bytes())),
    };
    pr.project.record().append(&context, &body).unwrap();
}

fn adoption(pr: &Pr) -> Adoption {
    match check(pr.root(), &pr.base, "HEAD", hermetic_git).unwrap() {
        Verdict::Adoption(adoption) => *adoption,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_adoption_compares_its_commands_with_the_newest_detected_entry() {
    let pr = Pr::with(&[]);
    record_detected(&pr, &[("test", "make test")], Some("make {name}"));
    record_detected(&pr, &[("test", "true")], Some("true {name}"));
    write(pr.root(), ".malefica/config/gates.toml", GATES);
    pr.commit("chore: adopt");
    let adoption = adoption(&pr);
    assert!(
        adoption.slices.problems.is_empty(),
        "{:?}",
        adoption.slices.problems
    );
    let detected = adoption.slices.detected.as_ref().unwrap();
    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].seq, 2);
    assert_eq!(detected[0].verify[0].name, "test");
    let report = adoption.report().unwrap();
    assert!(
        report.contains("Every command matches what `malefica init` detected (record "),
        "{report}"
    );
    assert!(!report.contains("Evidence slice problems"), "{report}");
}

#[test]
fn an_adoption_warns_about_commands_that_differ_from_what_init_detected() {
    let pr = Pr::with(&[]);
    record_detected(
        &pr,
        &[("test", "cargo test --locked"), ("lint", "cargo clippy")],
        Some("cargo test {name}"),
    );
    write(pr.root(), ".malefica/config/gates.toml", GATES);
    pr.commit("chore: adopt");
    let report = adoption(&pr).report().unwrap();
    for line in [
        "Warning: these differ from what `malefica init` detected (record ",
        "- verify `test` changed after `malefica init` detected it",
        "- verify `lint`, which `malefica init` detected, was dropped",
        "- the test template changed after `malefica init` detected it",
    ] {
        assert!(report.contains(line), "{line}: {report}");
    }
}

#[test]
fn an_adoption_without_a_detected_entry_or_with_bad_slices_says_so() {
    let pr = Pr::with(&[]);
    write(pr.root(), ".malefica/config/gates.toml", GATES);
    write(pr.root(), &format!("{EVIDENCE_DIR}/notes.txt"), "hello\n");
    pr.commit_bare("chore: adopt");
    let adoption = adoption(&pr);
    assert_eq!(adoption.slices.detected.as_deref(), Some(&[][..]));
    let report = adoption.report().unwrap();
    assert!(
        report.contains("No evidence slice in this pull request discloses a `detected` entry"),
        "{report}"
    );
    assert!(report.contains("## Evidence slice problems"), "{report}");
    assert!(
        report.contains("`.malefica/evidence/notes.txt` is not an evidence slice"),
        "{report}"
    );
}

#[test]
fn unknown_commits_and_option_like_names_are_refused() {
    let pr = Pr::new();
    for spec in ["no-such-branch", "--output=x", ""] {
        let error = check(pr.root(), spec, "HEAD", hermetic_git).unwrap_err();
        assert!(
            matches!(error, CheckError::UnknownCommit { .. }),
            "{spec}: {error:?}"
        );
    }
}

#[test]
fn invalid_base_settings_cannot_be_judged() {
    let pr = Pr::with(&[(".malefica/config/gates.toml", "version = 2\n")]);
    let error = check(pr.root(), &pr.base, "HEAD", hermetic_git).unwrap_err();
    assert!(
        matches!(error, CheckError::BaseSettings { .. }),
        "{error:?}"
    );
    assert!(error.to_string().ends_with("fix them there"));
}

#[test]
fn the_per_commit_report_marks_each_commit() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 11; }\n");
    pr.commit_bare("feat: unobserved step");
    write(pr.root(), "src/lib.rs", "fn a() { 12; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: observed step");
    write(pr.root(), "README.md", "docs\n");
    pr.commit_bare("docs: readme");
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    let marks: Vec<(usize, usize)> = judgement
        .commits
        .iter()
        .map(|commit| (commit.judged, commit.unobserved.len()))
        .collect();
    assert_eq!(marks, [(1, 1), (1, 0), (0, 0)]);
    let text = report(&judgement);
    assert!(text.contains("for information only"), "{text}");
    assert!(text.contains("changes no judged file"), "{text}");
}

/// The git-only decision: a pull request whose code is in one
/// commit made without a slice, and whose slice is in an evidence commit at its
/// tip that holds only `.malefica/evidence/`, passes once its final code was
/// observed. Writing that commit is what `malefica evidence commit` does (#12).
#[test]
fn a_pull_request_with_one_evidence_commit_at_its_tip_passes() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 1; }\n");
    pr.observe(&["src/lib.rs"]);
    let code = pr.commit_bare("feat: change a");
    pr.commit("chore: evidence");
    let evidence_only = git_output(pr.root(), &["diff", "--name-only", &code, "HEAD"]);
    assert!(
        !evidence_only.is_empty()
            && evidence_only
                .lines()
                .all(|path| path.starts_with(&format!("{EVIDENCE_DIR}/"))),
        "{evidence_only}"
    );
    let judgement = pr.judge();
    assert!(judgement.passed(), "{}", report(&judgement));
    assert_eq!(judgement.files.len(), 1);
    assert_eq!(judgement.commits.len(), 2);
    // The code commit carries no slice, which the per-commit report shows is
    // fine: its content was observed by the run the tip's slice holds.
    assert!(judgement.commits[0].unobserved.is_empty());
}

#[test]
fn too_much_evidence_is_refused_before_it_is_read() {
    let tree = |count: usize, size: u64| -> Tree {
        (0..count)
            .map(|n| {
                (
                    format!("{EVIDENCE_DIR}/{}-{n}-{n}.jsonl", "1".repeat(32)),
                    TreeEntry {
                        kind: "blob".to_string(),
                        id: ObjectId::parse(&"2".repeat(40)).unwrap(),
                        size: Some(size),
                    },
                )
            })
            .collect()
    };
    let pr = Pr::new();
    let reader = Git {
        root: pr.root(),
        git: &hermetic_git,
    };
    let (problems, merged) =
        read_slices(&reader, &Tree::new(), &tree(MAX_SLICES + 1, 10), None).unwrap();
    assert!(merged.is_none());
    assert!(
        problems[0].ends_with("split the pull request"),
        "{problems:?}"
    );
    let (problems, _) =
        read_slices(&reader, &Tree::new(), &tree(2, MAX_SLICE_BYTES), None).unwrap();
    assert!(problems[0].contains("bytes of evidence"), "{problems:?}");
}

pub(crate) fn judge_between(pr: &Pr, base: &str) -> Judgement {
    match check(pr.root(), base, "HEAD", hermetic_git).unwrap() {
        Verdict::Judged(judgement) => *judgement,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_git_that_cannot_run_is_an_error() {
    let pr = Pr::new();
    let missing = || Command::new("/nonexistent/git");
    let error = check(pr.root(), &pr.base, "HEAD", missing).unwrap_err();
    assert!(matches!(error, CheckError::Git { .. }), "{error:?}");
}

#[test]
fn a_long_list_is_cut_short_in_the_report() {
    let pr = Pr::new();
    for n in 0..(MAX_LISTED + 3) {
        write(pr.root(), &format!("src/f{n}.rs"), "fn f() {}\n");
    }
    pr.commit_bare("feat: many files");
    let text = report(&pr.judge());
    assert!(text.contains("- and 3 more"), "{text}");
}

#[test]
fn a_slice_that_overlaps_the_bases_is_read_with_it() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 15; }\n");
    pr.observe(&["src/lib.rs"]);
    // The same record, sliced onto the base from another branch first.
    git(pr.root(), &["stash", "-q", "-u"]);
    git(pr.root(), &["switch", "-q", "main"]);
    git(pr.root(), &["stash", "pop", "-q"]);
    let main_pr = Pr {
        project: pr.project,
        base: pr.base.clone(),
    };
    main_pr.commit("feat: a on main");
    let base = self_head(main_pr.root());
    git(main_pr.root(), &["switch", "-q", "work"]);
    write(main_pr.root(), "src/lib.rs", "fn a() { 15; }\n");
    main_pr.observe(&["src/lib.rs"]);
    main_pr.commit("feat: a on work");
    let judgement = judge_between(&main_pr, &base);
    assert!(
        outcome(&judgement, Property::SlicesConsistent).holds(),
        "{}",
        report(&judgement)
    );
}

#[test]
fn slices_of_one_chain_that_disagree_fail_and_give_no_evidence() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 16; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: a");
    let evidence = pr.root().join(EVIDENCE_DIR);
    let slice: PathBuf = std::fs::read_dir(&evidence)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(&slice).unwrap();
    let (header, body) = text.split_once('\n').unwrap();
    let mut header: Value = serde_json::from_str(header).unwrap();
    let to = header["to"].as_u64().unwrap();
    // A second slice of the same entries, claiming another repository's root.
    header["root"] = Value::from("7".repeat(40));
    let lines: Vec<&str> = body.lines().collect();
    header["from"] = Value::from(to);
    let copy = format!(
        "{}\n{}\n",
        serde_json_canonicalizer::to_string(&header).unwrap(),
        lines.last().unwrap()
    );
    let chain = header["chain"].as_str().unwrap();
    std::fs::write(evidence.join(format!("{chain}-{to}-{to}.jsonl")), copy).unwrap();
    pr.commit_bare("chore: forged");
    let judgement = pr.judge();
    let slices = &outcome(&judgement, Property::SlicesConsistent).problems;
    assert!(
        slices.iter().any(|p| p.contains("different root commits")),
        "{slices:?}"
    );
    let final_code = &outcome(&judgement, Property::FinalCodeSelfReported).problems;
    assert!(
        final_code[0].starts_with("the slices could not be merged"),
        "{final_code:?}"
    );
}

#[test]
fn a_settings_commit_signed_without_ssh_fails() {
    let rules = "version = 1\n[settings]\nsigned_by = \".malefica/config/keys/allowed_signers\"\n";
    let pr = Pr::with(&[
        (".malefica/config/gates.toml", GATES),
        (".malefica/config/rules.toml", rules),
        (
            ".malefica/config/keys/allowed_signers",
            "t@e.st ssh-ed25519 AAAA\n",
        ),
    ]);
    write(
        pr.root(),
        ".malefica/config/gates.toml",
        &format!("{GATES}# pgp\n"),
    );
    pr.commit_bare("chore: settings");
    let object = git_output(pr.root(), &["cat-file", "commit", "HEAD"]);
    let (header, message) = object.split_once("\n\n").unwrap();
    let forged = format!(
        "{header}\ngpgsig -----BEGIN PGP SIGNATURE-----\n x\n -----END PGP SIGNATURE-----\n\n{message}\n"
    );
    std::fs::write(pr.root().join("object"), forged).unwrap();
    let id = git_output(pr.root(), &["hash-object", "-t", "commit", "-w", "object"]);
    std::fs::remove_file(pr.root().join("object")).unwrap();
    git(pr.root(), &["reset", "-q", "--soft", &id]);
    let problems = outcome(&pr.judge(), Property::SettingsSigned)
        .problems
        .clone();
    assert!(problems[0].contains("not with SSH"), "{problems:?}");
}

#[test]
fn removed_settings_are_reported_as_unreadable() {
    let pr = Pr::with(&[
        (".malefica/config/gates.toml", GATES),
        (".malefica/config/rules.toml", "version = 1\n"),
    ]);
    std::fs::remove_file(pr.root().join(".malefica/config/gates.toml")).unwrap();
    pr.commit_bare("chore: drop gates");
    let judgement = pr.judge();
    assert!(
        judgement
            .moved_out
            .as_ref()
            .unwrap_err()
            .contains("has no gates.toml"),
        "{:?}",
        judgement.moved_out
    );
    std::fs::remove_dir_all(pr.root().join(".malefica/config")).unwrap();
    pr.commit_bare("chore: drop settings");
    let judgement = pr.judge();
    assert!(
        judgement
            .moved_out
            .as_ref()
            .unwrap_err()
            .contains("the head has no"),
        "{:?}",
        judgement.moved_out
    );
}

#[test]
fn each_git_answer_the_check_cannot_read_is_an_error() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 1; }\n");
    git(pr.root(), &["commit", "-q", "-am", "feat: a"]);
    let dir = tempfile::tempdir().unwrap();
    for (name, prefix, answer, expected) in [
        (
            "merge-base",
            "merge-base",
            "echo broken >&2; exit 2",
            "`git merge-base` failed: broken",
        ),
        (
            "ls-tree",
            "ls-tree -r -z -l --full-tree",
            "printf 'garbage\\0'",
            "it printed something that is not a tree entry",
        ),
        (
            "rev-list",
            "rev-list",
            "echo not-a-commit",
            "it printed something that is not a commit ID",
        ),
        (
            "diff-tree",
            "diff-tree",
            "printf 'garbage\\0'",
            "it printed something that is not a raw diff",
        ),
    ] {
        let script = crate::test_git::faulty_git(dir.path(), name, prefix, answer);
        let error = check(
            pr.root(),
            &pr.base,
            "HEAD",
            crate::test_git::script_git(&script),
        )
        .unwrap_err();
        assert!(matches!(error, CheckError::Git { .. }), "{name}: {error}");
        assert!(error.to_string().contains(expected), "{name}: {error}");
        assert!(
            error
                .to_string()
                .ends_with("check that the clone holds both commits and git works"),
            "{name}: {error}"
        );
    }
}

#[test]
fn git_that_cannot_start_is_an_error() {
    let pr = Pr::new();
    let error = check(pr.root(), &pr.base, "HEAD", || {
        std::process::Command::new("/nonexistent/git")
    })
    .unwrap_err();
    assert!(matches!(error, CheckError::Git { .. }), "{error}");
}
