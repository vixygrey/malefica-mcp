//! Tests for the adoption report: the rules on their own, and the report built from
//! real git through `check`.

use std::path::Path;

use proptest::prelude::*;

use super::*;
use crate::pr_check::{Verdict, check};
use crate::test_git::{committed_repo, git, git_output, hermetic_git, write};

const GATES: &str = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"cargo test --locked\"\n[test]\ntemplate = \"cargo test {name}\"\n";

#[test]
fn commands_that_cannot_fail_are_flagged() {
    for command in [
        "true",
        ":",
        "exit 0",
        "exit",
        "  true  ",
        "echo",
        "echo tests passed",
        "printf 'ok\\n'",
        "cargo test || true",
        "cargo test ||  :",
        "cargo test || exit 0",
        "make check; true",
        "make check ; :",
        "make check; exit 0",
    ] {
        assert!(cannot_fail(command), "{command}");
    }
}

#[test]
fn ordinary_commands_are_not_flagged() {
    for command in [
        "cargo test --locked",
        "echo start && cargo test",
        "echo x | grep x",
        "true && cargo test",
        "exit 1",
        "trueish",
        "echoes",
        "cargo test || false",
        "pytest -q",
    ] {
        assert!(!cannot_fail(command), "{command}");
    }
}

#[test]
fn durations_are_written_in_their_largest_whole_unit() {
    assert_eq!(duration(Duration::from_secs(90)), "90s");
    assert_eq!(duration(Duration::from_secs(600)), "10m");
    assert_eq!(duration(Duration::from_secs(7200)), "2h");
}

#[test]
fn only_new_rule_lines_of_codeowners_are_added() {
    let base = "# owners\n* @team\n";
    let head = "# owners\n* @team\n\n/.malefica/config/ @maintainer\n  /.github/workflows/ @maintainer  \n# a note\n";
    assert_eq!(
        added_rules(head, Some(base)),
        [
            "/.malefica/config/ @maintainer",
            "/.github/workflows/ @maintainer"
        ]
    );
    assert_eq!(added_rules("* @team\n", None), ["* @team"]);
    assert!(added_rules("# nothing\n\n", None).is_empty());
}

/// A repository whose base commit has `files`, and whose head adds `changes`.
fn adoption_of(files: &[(&str, &str)], changes: &[(&str, &str)]) -> Adoption {
    let repo = committed_repo(files);
    let root = repo.path();
    let base = git_output(root, &["rev-parse", "HEAD"]);
    for (path, body) in changes {
        write(root, path, body);
    }
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "chore: adopt"]);
    match check(root, &base, "HEAD", hermetic_git).unwrap() {
        Verdict::Adoption(adoption) => *adoption,
        other => panic!("{other:?}"),
    }
}

fn decisions_of(adoption: &Adoption) -> &Decisions {
    adoption.decisions.as_ref().unwrap()
}

#[test]
fn an_adoption_with_the_defaults_lists_its_commands_and_nothing_else() {
    let adoption = adoption_of(
        &[("src/lib.rs", "fn a() {}\n")],
        &[(".malefica/config/gates.toml", GATES)],
    );
    assert!(adoption.passed());
    let decisions = decisions_of(&adoption);
    assert_eq!(decisions.verify.len(), 1);
    assert_eq!(decisions.verify[0].run, "cargo test --locked");
    assert_eq!(decisions.template, "cargo test {name}");
    assert!(decisions.cannot_fail.is_empty());
    assert!(decisions.differing.is_empty(), "{:?}", decisions.differing);
    assert!(decisions.moved.is_empty());
    let report = adoption.report().unwrap();
    assert!(
        report.starts_with("# Malefica pull request check: adoption"),
        "{report}"
    );
    assert!(
        report.contains("- verify `test`, timeout 10m: `cargo test --locked`"),
        "{report}"
    );
    assert!(
        report.contains("- test template, timeout 5m: `cargo test {name}`"),
        "{report}"
    );
    assert!(
        report.contains("No evidence slice in this pull request discloses a `detected` entry"),
        "{report}"
    );
    for heading in [
        "cannot fail",
        "differ from their defaults",
        "moved out",
        "CODEOWNERS",
    ] {
        assert!(!report.contains(heading), "{heading}: {report}");
    }
}

#[test]
fn every_decision_that_loosens_or_changes_the_defaults_is_listed() {
    let gates = "version = 1\n[[verify.command]]\nname = \"test\"\nrun = \"cargo test || true\"\ntimeout = \"20m\"\n[[verify.command]]\nname = \"lint\"\nrun = \"echo linted\"\n[test]\ntemplate = \"true {name}\"\ntimeout = \"90s\"\n[files]\nother = [\"src/legacy/**\"]\n[environment]\nallow = [\"DATABASE_HOST\"]\n[queue]\nmax_wait = \"1h\"\n";
    let rules = "version = 1\n[evidence]\nshare = \"none\"\ntime = \"full\"\nrefusals = \"check-only\"\ncommit_trailer = false\n[commits]\nrequire_reference = true\nreference_pattern = \"JIRA-[0-9]+\"\n";
    let adoption = adoption_of(
        &[
            ("src/lib.rs", "fn a() {}\n"),
            ("src/legacy/old.rs", "fn o() {}\n"),
            ("CODEOWNERS", "* @team\n"),
        ],
        &[
            (".malefica/config/gates.toml", gates),
            (".malefica/config/rules.toml", rules),
            ("CODEOWNERS", "* @team\n/.malefica/config/ @maintainer\n"),
        ],
    );
    let decisions = decisions_of(&adoption);
    assert_eq!(
        decisions.cannot_fail,
        ["cargo test || true", "echo linted", "true {name}"]
    );
    let differing = decisions.differing.join("\n");
    for expected in [
        "the timeout of verify command `test`: \"20m\" (default \"10m\")",
        "`test.timeout`: \"90s\" (default \"5m\")",
        "`queue.max_wait`: \"1h\" (default \"15m\")",
        "`environment.allow`: [\"DATABASE_HOST\"]",
        "`files.other`: [",
        "`evidence.share`: \"none\" (default \"commit\")",
        "`evidence.time`: \"full\" (default \"date\")",
        "`evidence.refusals`: \"check-only\" (default \"reasons\")",
        "`evidence.commit_trailer`: false (default true)",
        "`commits.require_reference`: true (default false)",
        "`commits.reference_pattern`: \"JIRA-[0-9]+\"",
    ] {
        assert!(differing.contains(expected), "{expected}\n{differing}");
    }
    assert!(!differing.contains("`lint`"), "{differing}");
    assert_eq!(
        decisions.moved,
        [("src/legacy/old.rs".to_string(), FileClass::Other)]
    );
    assert_eq!(
        adoption.codeowners,
        Some((
            "CODEOWNERS".to_string(),
            vec!["/.malefica/config/ @maintainer".to_string()]
        ))
    );
    let report = adoption.report().unwrap();
    assert!(
        report.contains("`echo linted` exits 0 whatever the code does"),
        "{report}"
    );
    assert!(report.contains("simple pattern check"), "{report}");
    assert!(report.contains("`src/legacy/old.rs`: other"), "{report}");
    assert!(report.contains("they do not guard it"), "{report}");
}

#[test]
fn a_signers_setting_and_the_codeowners_file_github_reads_first_are_reported() {
    let rules = "version = 1\n[settings]\nsigned_by = \".malefica/config/keys/allowed_signers\"\n";
    let adoption = adoption_of(
        &[("src/lib.rs", "fn a() {}\n"), ("CODEOWNERS", "* @root\n")],
        &[
            (".malefica/config/gates.toml", GATES),
            (".malefica/config/rules.toml", rules),
            (
                ".malefica/config/keys/allowed_signers",
                "t@e.st ssh-ed25519 AAAA\n",
            ),
            (".github/CODEOWNERS", "* @team\n"),
        ],
    );
    let differing = decisions_of(&adoption).differing.join("\n");
    assert!(
        differing.contains(
            "`settings.signed_by`: \".malefica/config/keys/allowed_signers\" (default none)"
        ),
        "{differing}"
    );
    assert_eq!(
        adoption.codeowners,
        Some((
            ".github/CODEOWNERS".to_string(),
            vec!["* @team".to_string()]
        ))
    );
}

#[test]
fn settings_that_cannot_be_used_fail_the_adoption_with_the_reason() {
    for (path, body) in [
        (".malefica/config/gates.toml", "version = 2\n"),
        (".malefica/config/rules.toml", "colour = 1\n"),
    ] {
        let mut changes = vec![(".malefica/config/gates.toml", GATES)];
        changes.retain(|(p, _)| *p != path);
        changes.push((path, body));
        let adoption = adoption_of(&[("src/lib.rs", "fn a() {}\n")], &changes);
        assert!(!adoption.passed());
        let report = adoption.report().unwrap();
        assert!(
            report.contains("## The settings cannot be used"),
            "{report}"
        );
        assert!(report.contains("fix them in this pull request"), "{report}");
    }
    let adoption = adoption_of(
        &[("src/lib.rs", "fn a() {}\n")],
        &[(".malefica/config/rules.toml", "version = 1\n")],
    );
    assert!(
        adoption
            .decisions
            .unwrap_err()
            .contains("has no gates.toml")
    );
}

#[test]
fn a_settings_directory_that_cannot_be_read_fails_the_adoption() {
    let repo = committed_repo(&[("src/lib.rs", "fn a() {}\n")]);
    let root = repo.path();
    let base = git_output(root, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(root.join(".malefica/config")).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", root.join(".malefica/config/gates.toml")).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "chore: adopt with a link"]);
    let Verdict::Adoption(adoption) = check(root, &base, "HEAD", hermetic_git).unwrap() else {
        panic!()
    };
    assert!(!adoption.passed());
}

#[test]
fn without_settings_on_either_side_malefica_is_not_in_use() {
    let repo = committed_repo(&[("src/lib.rs", "fn a() {}\n")]);
    let root: &Path = repo.path();
    let base = git_output(root, &["rev-parse", "HEAD"]);
    write(root, "README.md", "docs\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "docs: readme"]);
    let verdict = check(root, &base, "HEAD", hermetic_git).unwrap();
    let Verdict::NotInUse { base, head } = &verdict else {
        panic!("{verdict:?}")
    };
    assert!(Verdict::not_in_use_report(base, head).contains("Malefica is not in use here"));
}

#[test]
fn a_long_list_is_cut_short() {
    let lines: Vec<String> = (0..60).map(|n| n.to_string()).collect();
    let mut out = String::new();
    list(&mut out, &lines).unwrap();
    assert!(out.ends_with("- and 10 more\n"), "{out}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Forcing success on any command is always flagged, whatever came before.
    #[test]
    fn a_forced_success_ending_is_always_flagged(
        command in "[a-z][a-z -]{0,20}",
        ending in proptest::sample::select(&FORCED_SUCCESS[..]),
    ) {
        let forced = format!("{command} {ending}");
        prop_assert!(cannot_fail(&forced), "{}", forced);
    }

    /// A command made of plain words that does not start with `echo`, `printf`,
    /// `true`, `:`, or `exit` is never flagged.
    #[test]
    fn plain_commands_are_never_flagged(command in "[a-df-su-z][a-z -]{0,20}") {
        prop_assume!(!command.starts_with("printf") && !command.starts_with(':'));
        prop_assert!(!cannot_fail(&command), "{}", command);
    }
}

#[test]
fn every_class_and_setting_value_has_its_written_name() {
    assert_eq!(
        [
            class_name(FileClass::Implementation),
            class_name(FileClass::Test),
            class_name(FileClass::Build),
            class_name(FileClass::Other),
        ],
        ["implementation", "test", "build", "other"]
    );
    assert_eq!(
        [share(Share::Commit), share(Share::None)],
        ["commit", "none"]
    );
    assert_eq!(
        [time(Time::Date), time(Time::Full), time(Time::None)],
        ["date", "full", "none"]
    );
    assert_eq!(
        [refusals(Refusals::Reasons), refusals(Refusals::CheckOnly)],
        ["reasons", "check-only"]
    );
}

/// The decisions of verify commands named and run as `verify`, with `template`.
fn commands(verify: &[(&str, &str)], template: &str) -> Decisions {
    Decisions {
        verify: verify
            .iter()
            .map(|(name, run)| CommandLine {
                name: (*name).to_string(),
                run: (*run).to_string(),
                timeout: DEFAULT_VERIFY_TIMEOUT,
            })
            .collect(),
        template: template.to_string(),
        test_timeout: DEFAULT_TEST_TIMEOUT,
        cannot_fail: Vec::new(),
        differing: Vec::new(),
        moved: Vec::new(),
    }
}

/// What `init` would record for `verify` and `template`.
fn detected(verify: &[(&str, &str)], template: Option<&str>) -> Detection {
    Detection {
        chain: ChainId::parse(&"a".repeat(32)).unwrap(),
        seq: 1,
        verify: verify
            .iter()
            .map(|(name, run)| DetectedCommand {
                name: (*name).to_string(),
                command: Sha256Digest::of(run.as_bytes()),
            })
            .collect(),
        test: template.map(|template| Sha256Digest::of(template.as_bytes())),
    }
}

const RUST: [(&str, &str); 2] = [
    ("rust-test", "cargo test --locked"),
    ("rust-lint", "cargo clippy --locked -- -D warnings"),
];
const TEMPLATE: &str = "cargo test --locked {name}";

#[test]
fn commands_init_detected_unchanged_have_no_differences() {
    assert!(compare(&commands(&RUST, TEMPLATE), &detected(&RUST, Some(TEMPLATE))).is_empty());
}

#[test]
fn each_changed_added_or_dropped_command_is_named() {
    let decisions = commands(
        &[
            ("rust-test", "cargo test --locked || true"),
            ("docs", "cargo doc --locked"),
        ],
        "cargo test {name}",
    );
    assert_eq!(
        compare(&decisions, &detected(&RUST, Some(TEMPLATE))),
        [
            "verify `rust-test` changed after `malefica init` detected it",
            "verify `docs` was added by hand; `malefica init` did not detect it",
            "verify `rust-lint`, which `malefica init` detected, was dropped",
            "the test template changed after `malefica init` detected it",
        ]
    );
}

#[test]
fn when_init_detected_nothing_every_command_was_written_by_hand() {
    assert_eq!(
        compare(&commands(&RUST[..1], TEMPLATE), &detected(&[], None)),
        [
            "verify `rust-test` was added by hand; `malefica init` did not detect it",
            "the test template was written by hand; `malefica init` detected none",
        ]
    );
}

#[test]
fn a_renamed_command_is_one_added_and_one_dropped() {
    let decisions = commands(&[("test", RUST[0].1)], TEMPLATE);
    assert_eq!(
        compare(&decisions, &detected(&RUST[..1], Some(TEMPLATE))),
        [
            "verify `test` was added by hand; `malefica init` did not detect it",
            "verify `rust-test`, which `malefica init` detected, was dropped",
        ]
    );
}

#[test]
fn slices_that_cannot_be_read_are_reported_even_when_the_settings_cannot_be_used() {
    let id = ObjectId::parse(&"b".repeat(40)).unwrap();
    let slices = AdoptionSlices {
        problems: vec!["the slices disagree".to_string()],
        detected: None,
    };
    let usable = Adoption {
        base: id.clone(),
        head: id.clone(),
        decisions: Ok(commands(&RUST, TEMPLATE)),
        codeowners: None,
        slices: slices.clone(),
    };
    let report = usable.report().unwrap();
    assert!(
        report.contains(
            "The evidence slices could not be read, so these commands could not be compared"
        ),
        "{report}"
    );
    assert!(report.contains("## Evidence slice problems"), "{report}");
    assert!(report.contains("- the slices disagree"), "{report}");
    let unusable = Adoption {
        decisions: Err("gates.toml is broken".to_string()),
        ..usable
    };
    let report = unusable.report().unwrap();
    assert!(
        report.contains("## The settings cannot be used"),
        "{report}"
    );
    assert!(report.contains("- the slices disagree"), "{report}");
}
