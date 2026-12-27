//! Tests for `malefica init`, with real git, a scripted terminal, and the pull request
//! check reading what it wrote.

use std::fs;

use super::*;
use crate::command_set::CommandSet;
use crate::edit_payload::Host;
use crate::pr_check::{Verdict, check};
use crate::record_entry::RecordEntry;
use crate::test_git::{git, git_output, hermetic_git, write};
use crate::test_project::{MAIN, Project, gates};
use crate::test_terminal::Script;

const CARGO: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\n";

fn now() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_800_000_000).unwrap()
}

fn init(project: &Project, script: &mut Script) -> Result<bool, String> {
    let store = project.store();
    let record = project.record();
    run(
        &Setup {
            root: project.root(),
            fs: &project.fs,
            store: Some(&store),
            record: &record,
            git: hermetic_git,
            hosts: &[],
        },
        script,
        now(),
    )
}

fn bodies(project: &Project) -> Vec<Body> {
    project
        .record()
        .read_entries()
        .unwrap()
        .into_iter()
        .map(|(_, entry): (_, RecordEntry)| entry.body)
        .collect()
}

fn read(project: &Project, path: &str) -> String {
    fs::read_to_string(project.root().join(path)).unwrap()
}

fn evidence_files(project: &Project) -> Vec<String> {
    match fs::read_dir(project.root().join(EVIDENCE_DIR)) {
        Ok(entries) => entries
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[test]
fn an_adoption_detects_writes_trusts_and_carries_the_detected_entry_to_the_pull_request() {
    let project = Project::new(&[
        ("Cargo.toml", CARGO),
        ("src/lib.rs", "fn a() {}\n"),
        (".gitignore", "target/"),
    ]);
    let mut script = Script::new(&[Some(""), Some("y")]);
    assert_eq!(init(&project, &mut script), Ok(true), "{}", script.shown);
    let shown = &script.shown;
    for line in [
        "Ignore rule: added `.malefica/runtime/` to `.gitignore`",
        "Detected Rust (`Cargo.toml`). Malefica runs these commands only after a person trusts them:",
        "  verify rust-test: cargo test --locked",
        "  verify rust-lint: cargo clippy --locked -- -D warnings",
        "  test template: cargo test --locked {name}",
        "Settings: wrote `.malefica/config/gates.toml` and `.malefica/config/rules.toml`",
        "Hooks: installed the pre-commit, commit-msg, post-commit, and pre-push hooks in ",
        "Using origin/main at ",
        "The base has no settings yet.",
        "Trusted. A `trusted` entry for ",
        "Evidence: wrote `.malefica/evidence/",
        "Next: commit any change to `.gitignore` on its own",
        "its gates run once that commit is merged there and fetched",
    ] {
        assert!(shown.contains(line), "{line}: {shown}");
    }
    assert_eq!(
        read(&project, ".gitignore"),
        "target/\n.malefica/runtime/\n"
    );
    let written = read(&project, ".malefica/config/gates.toml");
    let gates = crate::gates_config::parse(written.as_bytes()).unwrap();
    assert_eq!(gates.files(), &crate::file_class::FileClasses::defaults());
    assert_eq!(
        read(&project, ".malefica/config/rules.toml"),
        RULES_TEMPLATE
    );
    let digest = CommandSet::of(&gates).digest().unwrap();
    assert!(project.store().read().unwrap().trust_for(&digest).is_some());
    let kinds: Vec<&str> = bodies(&project).iter().map(Body::kind).collect();
    assert_eq!(kinds, ["opened", "detected", "trusted"]);
    let Body::Detected { verify, test } = &bodies(&project)[1] else {
        panic!()
    };
    assert_eq!(verify[0].name, "rust-test");
    assert_eq!(verify[0].command, Sha256Digest::of(b"cargo test --locked"));
    assert_eq!(*test, Some(Sha256Digest::of(b"cargo test --locked {name}")));
    assert_eq!(evidence_files(&project).len(), 1);

    // The person commits as told, and the pull request check reads the comparison.
    // The hooks init installed call a `malefica` the tests do not install, so these
    // commits run none.
    let root = project.root();
    let commit = |message: &str| {
        git(
            root,
            &[
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-q",
                "-m",
                message,
            ],
        );
    };
    git(root, &["add", ".gitignore"]);
    commit("chore: ignore the record");
    git(root, &["add", ".malefica"]);
    commit("chore: adopt Malefica");
    let base = git_output(root, &["rev-parse", MAIN]);
    let Verdict::Adoption(adoption) = check(root, &base, "HEAD", hermetic_git).unwrap() else {
        panic!()
    };
    assert!(adoption.passed());
    assert!(
        adoption.slices.problems.is_empty(),
        "{:?}",
        adoption.slices.problems
    );
    let report = adoption.report().unwrap();
    assert!(
        report.contains("Every command matches what `malefica init` detected"),
        "{report}"
    );
}

#[test]
fn detecting_runs_nothing_and_changes_no_project_file_even_once_trusted() {
    const MARKER: &str = "ran-by-npm-test";
    let package = format!(
        "{{\"name\": \"a\", \"private\": true, \"scripts\": {{\"test\": \"touch {MARKER}\"}}}}\n"
    );
    let project = Project::new(&[
        ("package.json", &package),
        ("go.mod", "module example.com/a\n"),
        ("pytest.ini", "[pytest]\n"),
        ("src/lib.rs", "fn a() {}\n"),
    ]);
    let mut script = Script::new(&[Some(""), Some("y")]);
    assert_eq!(init(&project, &mut script), Ok(true), "{}", script.shown);
    for command in [
        "  verify go-test: go test ./...",
        "  verify python-test: python3 -m pytest",
        "  verify javascript-test: npm test",
    ] {
        assert!(
            script.shown.contains(command),
            "{command}: {}",
            script.shown
        );
    }
    assert!(bodies(&project).iter().any(|body| body.kind() == "trusted"));
    // init wrote only its own files: the ignore rule and `.malefica/`.
    let status = git_output(
        project.root(),
        &["status", "--porcelain", "--untracked-files=all"],
    );
    let changed: Vec<&str> = status
        .lines()
        .map(|line| &line[3..])
        .filter(|path| !path.starts_with(".malefica/"))
        .collect();
    assert_eq!(changed, [".gitignore"], "{status}");
    assert!(!project.root().join(MARKER).exists());

    // The marker does appear when the detected `npm test` runs, so its absence above
    // shows init ran none of the commands it trusted. A verify gate runs every
    // command even after one fails, so running them would have reached this one.
    let ran = std::process::Command::new("npm")
        .args(["test", "--silent"])
        .current_dir(project.root())
        .status()
        .unwrap();
    assert!(ran.success());
    assert!(project.root().join(MARKER).exists());
}

fn init_with_hosts(project: &Project, hosts: &[Host]) -> (Result<bool, String>, String) {
    let store = project.store();
    let record = project.record();
    let mut script = Script::not_interactive();
    let result = run(
        &Setup {
            root: project.root(),
            fs: &project.fs,
            store: Some(&store),
            record: &record,
            git: hermetic_git,
            hosts,
        },
        &mut script,
        now(),
    );
    (result, script.shown)
}

#[test]
fn hosts_named_with_host_get_their_adapters() {
    let project = Project::new(&[("go.mod", "module example.com/a\n")]);
    let (result, shown) = init_with_hosts(&project, &[Host::ClaudeCode, Host::Codex]);
    // Without a terminal, nothing is trusted, so init is not complete either way.
    assert_eq!(result, Ok(false), "{shown}");
    assert!(
        shown.contains("Adapter for claude-code: wrote .claude/settings.json."),
        "{shown}"
    );
    assert!(
        shown.contains("Adapter for codex: wrote .codex/hooks.json."),
        "{shown}"
    );
    assert!(shown.contains("open /hooks in Codex"), "{shown}");
    assert_eq!(
        read(&project, ".claude/settings.json"),
        crate::adapters::adapter(Host::ClaudeCode).contents
    );
}

#[test]
fn an_adapter_that_cannot_be_installed_leaves_init_incomplete_and_writes_none() {
    let project = Project::new(&[("go.mod", "module example.com/a\n")]);
    write(
        project.root(),
        ".opencode/plugins/malefica-check-edit.ts",
        "// mine\n",
    );
    let (result, shown) = init_with_hosts(&project, &[Host::Pi, Host::OpenCode]);
    assert_eq!(result, Ok(false));
    assert!(
        shown.contains("Adapter for opencode: not installed, because .opencode/plugins/malefica-check-edit.ts: it exists with other content"),
        "{shown}"
    );
    assert!(!project.root().join(".pi").exists());
    // The rest of the setup still happened.
    assert!(read(&project, ".malefica/config/gates.toml").contains("go-test"));
}

#[test]
fn without_a_terminal_it_writes_the_files_but_chooses_and_trusts_nothing() {
    let project = Project::new(&[("go.mod", "module example.com/a\n")]);
    let mut script = Script::not_interactive();
    assert_eq!(init(&project, &mut script), Ok(false));
    assert!(
        script
            .shown
            .contains("only a person at an interactive terminal may choose the base and trust the commands, so nothing was chosen or trusted; run `malefica trust` in a terminal"),
        "{}",
        script.shown
    );
    let state = project.store().read().unwrap();
    assert!(state.base.is_none() && state.trusted.is_empty());
    let kinds: Vec<&str> = bodies(&project).iter().map(Body::kind).collect();
    assert_eq!(kinds, ["opened", "detected"]);
    assert!(read(&project, ".malefica/config/gates.toml").contains("name = \"go-test\""));
    assert_eq!(read(&project, ".gitignore"), ".malefica/runtime/\n");
    assert!(script.shown.contains("Ignore rule: created `.gitignore`"));
    assert!(
        script
            .shown
            .contains("Before you commit, run `malefica trust` in a terminal to choose the base")
    );
    assert_eq!(evidence_files(&project).len(), 1);
}

#[test]
fn a_configured_repository_keeps_its_settings_and_trusts_the_bases_commands() {
    let project = Project::with_gates(&gates(&[("test", "cargo test")], "cargo test {name}"));
    write(project.root(), ".gitignore", ".malefica/runtime/\n");
    let mut script = Script::new(&[Some(""), Some("y")]);
    assert_eq!(init(&project, &mut script), Ok(true), "{}", script.shown);
    assert!(script.shown.contains("Ignore rule: git already ignores"));
    assert!(
        script
            .shown
            .contains("`.malefica/config/` already exists, so `malefica init` leaves it as it is")
    );
    assert!(!script.shown.contains("Next:"));
    let state = project.store().read().unwrap();
    assert_eq!(state.trusted.len(), 1);
    assert_eq!(state.trusted[0].source, TrustSource::Init);
    let kinds: Vec<&str> = bodies(&project).iter().map(Body::kind).collect();
    assert_eq!(kinds, ["opened", "trusted"]);
    assert!(evidence_files(&project).is_empty());
}

#[test]
fn nothing_detected_writes_no_settings_but_records_that_nothing_was_found() {
    let project = Project::new(&[("README.md", "hello\n")]);
    let mut script = Script::new(&[Some("")]);
    assert_eq!(init(&project, &mut script), Ok(false));
    assert!(
        script.shown.contains("no `Cargo.toml`, `go.mod`, pytest configuration, or `package.json` test script was found, so no settings were written"),
        "{}",
        script.shown
    );
    assert!(
        script
            .shown
            .contains("the base has no settings yet, so there is nothing to trust")
    );
    assert!(!project.root().join(CONFIG_DIR).exists());
    let detected = bodies(&project);
    assert_eq!(
        detected[1],
        Body::Detected {
            verify: Vec::new(),
            test: None
        }
    );
    assert!(evidence_files(&project).is_empty());
}

#[test]
fn a_hook_manager_is_left_alone_and_told_what_to_add() {
    let project = Project::new(&[
        ("pytest.ini", "[pytest]\n"),
        (".pre-commit-config.yaml", "repos: []\n"),
    ]);
    let mut script = Script::not_interactive();
    assert_eq!(init(&project, &mut script), Ok(false));
    let shown = &script.shown;
    assert!(
        shown.contains("Hooks: this repository runs its hooks through the pre-commit framework (`.pre-commit-config.yaml`), so `malefica init` changes nothing there. Add these lines so Malefica's pre-commit, commit-msg, post-commit, pre-push hooks run.\nIn `.pre-commit-config.yaml`, add under `repos:`:\n      - repo: local\n"),
        "{shown}"
    );
    assert!(
        shown.contains("\nThen run `pre-commit install --hook-type pre-commit"),
        "{shown}"
    );
    let hooks_path = hermetic_git()
        .args(["config", "--get", "core.hooksPath"])
        .current_dir(project.root())
        .output()
        .unwrap();
    assert_eq!(hooks_path.status.code(), Some(1));
}

#[test]
fn declining_trust_trusts_nothing_and_a_second_run_changes_nothing() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    let mut script = Script::new(&[Some(""), Some("n")]);
    assert_eq!(init(&project, &mut script), Ok(true));
    assert!(script.shown.contains("Not trusted, so nothing changed."));
    assert!(project.store().read().unwrap().trusted.is_empty());
    let entries = bodies(&project).len();
    let mut again = Script::new(&[Some("n")]);
    assert_eq!(init(&project, &mut again), Ok(true), "{}", again.shown);
    assert!(again.shown.contains("Ignore rule: git already ignores"));
    assert!(
        again
            .shown
            .contains("already exists, so `malefica init` leaves it as it is")
    );
    assert!(again.shown.contains("Hooks: the pre-commit, commit-msg, post-commit, and pre-push hooks are already installed in "));
    assert!(
        again
            .shown
            .contains("the base has no settings yet, so there is nothing to trust")
    );
    assert_eq!(bodies(&project).len(), entries);
}

#[test]
fn an_ignore_rule_another_rule_undoes_is_reported() {
    let project = Project::new(&[
        ("Cargo.toml", CARGO),
        (".malefica/.gitignore", "!runtime/\n"),
    ]);
    let mut script = Script::not_interactive();
    assert_eq!(init(&project, &mut script), Ok(false));
    assert!(
        script.shown.contains("git still does not ignore it, because a later rule un-ignores it; find that rule with `git check-ignore -v --no-index .malefica/runtime/evidence.jsonl`"),
        "{}",
        script.shown
    );
}

#[test]
fn a_repository_with_no_commits_is_set_up_without_a_base_or_trust() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    write(root, "Cargo.toml", CARGO);
    let fs = RepositoryFs::open(root).unwrap();
    let state_dir = tempfile::tempdir().unwrap();
    let state = crate::state_dir::StateDir::at(state_dir.path().join("malefica"));
    let record = Record::new(root, &fs, &state, hermetic_git);
    let mut script = Script::new(&[]);
    let setup = Setup {
        root,
        fs: &fs,
        store: None,
        record: &record,
        git: hermetic_git,
        hosts: &[],
    };
    assert_eq!(run(&setup, &mut script, now()), Ok(false));
    assert!(
        script.shown.contains("the repository has no commits yet, and Malefica keeps the base and trust by its first commit"),
        "{}",
        script.shown
    );
    assert!(root.join(".malefica/config/gates.toml").exists());
    let kinds: Vec<&str> = record
        .read_entries()
        .unwrap()
        .iter()
        .map(|(_, entry)| entry.body.kind())
        .collect();
    assert_eq!(kinds, ["opened", "detected"]);
    assert_eq!(fs::read_dir(root.join(EVIDENCE_DIR)).unwrap().count(), 1);
}

#[test]
fn a_terminal_that_fails_stops_init_with_the_way_out() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    let mut script = Script::new(&[]);
    script.broken = true;
    let error = init(&project, &mut script).unwrap_err();
    assert!(
        error.starts_with("cannot write to the terminal: the terminal went away"),
        "{error}"
    );
}

#[test]
fn the_files_init_writes_are_read_back_as_written() {
    let detected = crate::detect::Detected {
        found: vec![
            crate::detect::Found {
                language: crate::detect::Language::Python,
                file: "pytest.ini",
            },
            crate::detect::Found {
                language: crate::detect::Language::JavaScript,
                file: "package.json",
            },
        ],
        notes: Vec::new(),
    };
    let gates = crate::gates_config::parse(gates_text(&detected).as_bytes()).unwrap();
    let names: Vec<&str> = gates
        .verify()
        .iter()
        .map(|command| command.name())
        .collect();
    assert_eq!(names, ["python-test", "javascript-test"]);
    assert_eq!(gates.test().template(), "python3 -m pytest {file}::{name}");
    assert_eq!(gates.files(), &crate::file_class::FileClasses::defaults());
    let rules = crate::rules_config::parse(RULES_TEMPLATE.as_bytes(), |_| false).unwrap();
    assert_eq!(rules, RulesConfig::default());
}

#[test]
fn with_no_remote_the_person_may_read_settings_from_head() {
    let repo = crate::test_git::committed_repo(&[("Cargo.toml", CARGO)]);
    let root = repo.path();
    let fs = RepositoryFs::open(root).unwrap();
    let state_dir = tempfile::tempdir().unwrap();
    let state = crate::state_dir::StateDir::at(state_dir.path().join("malefica"));
    let store = RepositoryStore::open(root, &state, hermetic_git).unwrap();
    let record = Record::new(root, &fs, &state, hermetic_git);
    let mut script = Script::new(&[Some("y"), Some("y")]);
    let setup = Setup {
        root,
        fs: &fs,
        store: Some(&store),
        record: &record,
        git: hermetic_git,
        hosts: &[],
    };
    assert_eq!(
        run(&setup, &mut script, now()),
        Ok(true),
        "{}",
        script.shown
    );
    assert!(
        script
            .shown
            .contains("Read the settings from HEAD instead?")
    );
    assert!(
        script
            .shown
            .contains("With no base branch, Malefica reads its settings from HEAD, so its gates run as soon as that commit is made."),
        "{}",
        script.shown
    );
    let state = store.read().unwrap();
    assert_eq!(state.base, Some(BaseChoice::NoBase));
    assert_eq!(state.trusted.len(), 1);
}

#[test]
fn a_base_that_cannot_be_used_stops_init_before_it_writes_anything() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    project.choose_main();
    git(project.root(), &["update-ref", "-d", MAIN]);
    let error = init(&project, &mut Script::new(&[])).unwrap_err();
    assert!(error.contains("origin/main"), "{error}");
    assert!(!project.root().join(".malefica").exists());
    assert!(!project.root().join(".gitignore").exists());
}

#[test]
fn a_base_branch_typed_wrong_or_with_broken_settings_leaves_trust_undone() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    let mut script = Script::new(&[Some("upstream/nope")]);
    assert_eq!(init(&project, &mut script), Ok(false));
    assert!(
        script
            .shown
            .contains("`upstream/nope` is not one of the remote-tracking branches listed"),
        "{}",
        script.shown
    );
    assert!(project.store().read().unwrap().base.is_none());

    let broken = Project::with_gates("version = 2\n");
    let mut script = Script::new(&[Some("")]);
    assert_eq!(init(&broken, &mut script), Ok(false));
    assert!(
        script.shown.contains("It was read from `origin/main`"),
        "{}",
        script.shown
    );
    assert!(broken.store().read().unwrap().trusted.is_empty());
}

#[test]
fn commands_already_trusted_are_not_asked_about_again() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    let detected = crate::detect::detect(&project.fs);
    let gates = crate::gates_config::parse(gates_text(&detected).as_bytes()).unwrap();
    project
        .store()
        .update(|state| state.grant(CommandSet::of(&gates), TrustSource::Trust, now()))
        .unwrap()
        .unwrap();
    let mut script = Script::new(&[Some("")]);
    assert_eq!(init(&project, &mut script), Ok(true), "{}", script.shown);
    assert!(
        script
            .shown
            .contains("Trust: these commands are already trusted.")
    );
    assert!(!script.shown.contains("Trust them?"));
}

#[test]
fn hooks_that_already_run_through_a_manager_need_nothing_and_several_managers_each_get_lines() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    let root = project.root();
    for (name, call) in [
        ("pre-commit", "malefica hook pre-commit"),
        ("commit-msg", "malefica hook commit-msg \"$1\""),
        ("post-commit", "malefica hook post-commit"),
        ("pre-push", "malefica hook pre-push \"$@\""),
    ] {
        let path = root.join(".husky").join(name);
        write(root, &format!(".husky/{name}"), &format!("{call}\n"));
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    git(root, &["config", "core.hooksPath", ".husky"]);
    let mut script = Script::not_interactive();
    init(&project, &mut script).unwrap();
    assert!(
        script
            .shown
            .contains("Hooks: all four of Malefica's hooks run through husky (`.husky/`)."),
        "{}",
        script.shown
    );

    let both = Project::new(&[
        ("Cargo.toml", CARGO),
        (".pre-commit-config.yaml", "repos: []\n"),
    ]);
    write(both.root(), ".husky/pre-commit", "npm test\n");
    let mut script = Script::not_interactive();
    init(&both, &mut script).unwrap();
    for line in [
        "For husky (`.husky/`), in each file under `.husky/`, add its line:",
        "For the pre-commit framework (`.pre-commit-config.yaml`), in `.pre-commit-config.yaml`, add under `repos:`:",
    ] {
        assert!(script.shown.contains(line), "{line}: {}", script.shown);
    }
}

#[test]
fn files_detection_could_not_read_are_shown_as_notes() {
    let project = Project::new(&[("go.mod", "module example.com/a\n")]);
    std::os::unix::fs::symlink("/etc/hosts", project.root().join("Cargo.toml")).unwrap();
    let mut script = Script::not_interactive();
    init(&project, &mut script).unwrap();
    assert!(
        script.shown.contains("Note: `Cargo.toml` was not read: "),
        "{}",
        script.shown
    );
    assert!(script.shown.contains("Detected Go (`go.mod`)."));
}

#[test]
fn settings_are_never_written_through_a_link() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), project.root().join(".malefica")).unwrap();
    // git refuses to look beyond the link, so init stops before it writes anything.
    let error = init(&project, &mut Script::not_interactive()).unwrap_err();
    assert!(error.contains("beyond a symbolic link"), "{error}");
    assert!(fs::read_dir(elsewhere.path()).unwrap().next().is_none());
}

#[test]
fn a_settings_file_that_cannot_be_written_says_what_to_do() {
    use std::os::unix::fs::PermissionsExt;
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    let workspace = project.root().join(".malefica");
    fs::create_dir(&workspace).unwrap();
    write(project.root(), ".gitignore", ".malefica/runtime/\n");
    fs::set_permissions(&workspace, fs::Permissions::from_mode(0o500)).unwrap();
    let result = init(&project, &mut Script::not_interactive());
    fs::set_permissions(&workspace, fs::Permissions::from_mode(0o755)).unwrap();
    let error = result.unwrap_err();
    assert!(
        error.ends_with("Malefica never replaces a settings file, so remove `.malefica/config/` if you want it written again, then run `malefica init` again"),
        "{error}"
    );
}

#[test]
fn an_ignore_file_that_cannot_be_appended_to_says_what_to_do() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    fs::create_dir(project.root().join(".gitignore")).unwrap();
    let error = init(&project, &mut Script::not_interactive()).unwrap_err();
    assert!(
        error.ends_with(
            "add `.malefica/runtime/` to `.gitignore` yourself, then run `malefica init` again"
        ),
        "{error}"
    );
    assert!(!project.root().join(".malefica/config").exists());
}

#[test]
fn an_evidence_directory_already_there_is_read_for_the_next_slice() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    fs::create_dir_all(project.root().join(EVIDENCE_DIR)).unwrap();
    fs::write(
        project.root().join(EVIDENCE_DIR).join("README.md"),
        "notes\n",
    )
    .unwrap();
    init(&project, &mut Script::not_interactive()).unwrap();
    assert_eq!(evidence_files(&project).len(), 2);
}

#[test]
fn a_git_that_fails_while_slicing_is_reported_with_what_to_do() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    let dir = tempfile::tempdir().unwrap();
    let broken =
        crate::test_git::faulty_git(dir.path(), "git", "ls-files -z", "echo gone >&2; exit 3");
    let git = crate::test_git::script_git(&broken);
    let store = project.store();
    let record = Record::new(project.root(), &project.fs, &project.state, git);
    let setup = Setup {
        root: project.root(),
        fs: &project.fs,
        store: Some(&store),
        record: &record,
        git,
        hosts: &[],
    };
    let error = run(&setup, &mut Script::not_interactive(), now()).unwrap_err();
    assert_eq!(
        error,
        "cannot write the first evidence slice: `git ls-files` failed: gone; run `malefica evidence commit` once the settings are merged"
    );
}

#[test]
fn a_terminal_that_goes_away_at_a_question_leaves_trust_undone() {
    let configured = Project::with_gates(&gates(&[("test", "cargo test")], "cargo test {name}"));
    let mut script = Script::new(&[Some("")]);
    script.ask_breaks = true;
    assert_eq!(init(&configured, &mut script), Ok(false));
    assert!(
        script.shown.contains(
            "cannot use the terminal: the terminal went away; run `malefica trust` in a terminal"
        ),
        "{}",
        script.shown
    );

    let adopting = Project::new(&[("Cargo.toml", CARGO)]);
    let mut script = Script::new(&[Some("")]);
    script.ask_breaks = true;
    assert_eq!(init(&adopting, &mut script), Ok(false));
    assert!(
        script
            .shown
            .contains("cannot use the terminal: the terminal went away")
    );
    assert!(adopting.store().read().unwrap().trusted.is_empty());
    // The rest of the setup still happens, so the adoption carries its evidence.
    assert_eq!(evidence_files(&adopting).len(), 1);
}

#[test]
fn a_settings_directory_that_cannot_be_inspected_stops_init() {
    use std::os::unix::fs::PermissionsExt;
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    write(project.root(), ".gitignore", ".malefica/runtime/\n");
    let workspace = project.root().join(".malefica");
    fs::create_dir(&workspace).unwrap();
    fs::set_permissions(&workspace, fs::Permissions::from_mode(0o000)).unwrap();
    let result = init(&project, &mut Script::not_interactive());
    fs::set_permissions(&workspace, fs::Permissions::from_mode(0o755)).unwrap();
    let error = result.unwrap_err();
    assert!(
        error.starts_with("cannot inspect `.malefica/config/`: ")
            && error.ends_with("check its permissions, then run `malefica init` again"),
        "{error}"
    );
}

#[test]
fn trusting_the_written_commands_past_the_limit_says_which_set_was_dropped() {
    let project = Project::new(&[("Cargo.toml", CARGO)]);
    project
        .store()
        .update(|state| {
            for n in 0..crate::repository_state::MAX_TRUSTED_SETS {
                state
                    .grant(
                        crate::repository_state::tests::set(n),
                        TrustSource::Trust,
                        jiff::Timestamp::UNIX_EPOCH,
                    )
                    .unwrap();
            }
        })
        .unwrap();
    let mut script = Script::new(&[Some(""), Some("y")]);
    assert_eq!(init(&project, &mut script), Ok(true), "{}", script.shown);
    assert!(
        script.shown.contains("The base has no settings yet."),
        "{}",
        script.shown
    );
    assert!(
        script
            .shown
            .contains("so it no longer trusts the oldest one, granted 1970-01-01T00:00:00Z."),
        "{}",
        script.shown
    );
}
