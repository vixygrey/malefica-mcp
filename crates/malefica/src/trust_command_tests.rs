//! Tests for `malefica trust`, through a scripted terminal.

use std::collections::VecDeque;

use super::*;
use crate::record_entry::Body;
use crate::test_git::{git, hermetic_git, write};
use crate::test_project::{MAIN, Project, gates};

/// A terminal that answers from a script and keeps everything shown.
struct Script {
    interactive: bool,
    answers: VecDeque<Option<&'static str>>,
    shown: String,
    broken: bool,
}

impl Script {
    fn new(answers: &[Option<&'static str>]) -> Self {
        Self {
            interactive: true,
            answers: answers.iter().copied().collect(),
            shown: String::new(),
            broken: false,
        }
    }

    fn not_interactive() -> Self {
        Self {
            interactive: false,
            ..Self::new(&[])
        }
    }
}

impl Terminal for Script {
    fn is_interactive(&self) -> bool {
        self.interactive
    }

    fn say(&mut self, text: &str) -> io::Result<()> {
        if self.broken {
            return Err(io::Error::other("the terminal went away"));
        }
        self.shown.push_str(text);
        self.shown.push('\n');
        Ok(())
    }

    fn ask(&mut self, question: &str) -> io::Result<Option<String>> {
        self.shown.push_str(question);
        let answer = self
            .answers
            .pop_front()
            .expect("the script ran out of answers");
        if let Some(answer) = answer {
            self.shown.push_str(answer);
        }
        self.shown.push('\n');
        Ok(answer.map(str::to_string))
    }
}

fn project() -> Project {
    Project::with_gates(&gates(&[("test", "cargo test")], "cargo test {name}"))
}

fn now() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_800_000_000).unwrap()
}

fn trust(project: &Project, action: Action, script: &mut Script) -> Result<(), String> {
    let store = project.store();
    let record = project.record();
    let worktree = Worktree {
        root: project.root(),
        store: &store,
        record: &record,
        git: hermetic_git,
    };
    run(action, &worktree, script, now())
}

fn trusted_count(project: &Project) -> usize {
    project.store().read().unwrap().trusted.len()
}

#[test]
fn granting_needs_an_interactive_terminal_and_changes_nothing_without_one() {
    let project = project();
    for action in [Action::Trust, Action::ChooseBase] {
        let error = trust(&project, action, &mut Script::not_interactive()).unwrap_err();
        assert!(error.contains("needs an interactive terminal"), "{error}");
        assert!(error.ends_with("run it yourself in a terminal"), "{error}");
    }
    let state = project.store().read().unwrap();
    assert_eq!(state.base, None);
    assert!(state.trusted.is_empty());
}

#[test]
fn the_first_run_proposes_the_base_shows_the_commands_and_trusts_them() {
    let project = project();
    let mut script = Script::new(&[Some(""), Some("y")]);
    trust(&project, Action::Trust, &mut script).unwrap();
    let shown = &script.shown;
    assert!(
        shown.contains("The remote-tracking branches are:\n  origin/main\n"),
        "{shown}"
    );
    assert!(shown.contains("Base branch [origin/main]: \n"), "{shown}");
    assert!(shown.contains("Using origin/main at "), "{shown}");
    assert!(
        shown.contains("  verify test: cargo test\n  test template: cargo test {name}\n"),
        "{shown}"
    );
    assert!(shown.contains("Trust them? [y/N] y\n"), "{shown}");
    assert!(shown.contains("Trusted. A `trusted` entry for "), "{shown}");
    let state = project.store().read().unwrap();
    assert_eq!(
        state.base,
        Some(BaseChoice::Ref {
            name: MAIN.to_string(),
            accepted: project.base_commit()
        })
    );
    assert_eq!(state.trusted.len(), 1);
    assert_eq!(state.trusted[0].source, TrustSource::Trust);
    assert!(matches!(
        project.record().read().unwrap().last().unwrap().body,
        Body::Trusted { .. }
    ));
}

#[test]
fn anything_but_yes_trusts_nothing() {
    for answer in [Some("n"), Some(""), Some("yes please"), None] {
        let project = project();
        let mut script = Script::new(&[Some(""), answer]);
        trust(&project, Action::Trust, &mut script).unwrap();
        assert!(
            script.shown.contains("Not trusted, so nothing changed."),
            "{answer:?}"
        );
        assert_eq!(trusted_count(&project), 0, "{answer:?}");
        assert!(project.record().read().unwrap().is_empty(), "{answer:?}");
    }
}

#[test]
fn commands_already_trusted_are_not_asked_about_again() {
    let project = project();
    trust(
        &project,
        Action::Trust,
        &mut Script::new(&[Some(""), Some("y")]),
    )
    .unwrap();
    let mut script = Script::new(&[]);
    trust(&project, Action::Trust, &mut script).unwrap();
    assert!(
        script
            .shown
            .contains("These commands are already trusted, so nothing changed.")
    );
    assert!(!script.shown.contains("Base branch"), "{}", script.shown);
}

#[test]
fn a_typed_base_must_be_one_of_the_branches_listed() {
    let project = project();
    git(project.upstream.path(), &["branch", "release"]);
    git(project.root(), &["fetch", "-q"]);
    let mut script = Script::new(&[Some("origin/release"), Some("y")]);
    trust(&project, Action::Trust, &mut script).unwrap();
    assert!(matches!(
        project.store().read().unwrap().base,
        Some(BaseChoice::Ref { ref name, .. }) if name == "refs/remotes/origin/release"
    ));

    let error = trust(
        &project,
        Action::ChooseBase,
        &mut Script::new(&[Some("origin/nope")]),
    )
    .unwrap_err();
    assert!(
        error.contains("`origin/nope` is not one of the remote-tracking branches listed"),
        "{error}"
    );
    assert!(matches!(
        project.store().read().unwrap().base,
        Some(BaseChoice::Ref { ref name, .. }) if name == "refs/remotes/origin/release"
    ));
}

#[test]
fn choosing_the_base_again_replaces_the_choice() {
    let project = project();
    trust(
        &project,
        Action::Trust,
        &mut Script::new(&[Some(""), Some("y")]),
    )
    .unwrap();
    git(project.upstream.path(), &["branch", "release"]);
    git(project.root(), &["fetch", "-q"]);
    let mut script = Script::new(&[Some("origin/release")]);
    trust(&project, Action::ChooseBase, &mut script).unwrap();
    assert!(
        script.shown.contains("Using origin/release at "),
        "{}",
        script.shown
    );
    // Same commands, so already trusted.
    assert!(script.shown.contains("already trusted"), "{}", script.shown);
}

#[test]
fn a_repository_with_no_remote_can_read_settings_from_head() {
    let project = project();
    let upstream = project.upstream.path();
    let store =
        crate::repository_state::RepositoryStore::open(upstream, &project.state, hermetic_git)
            .unwrap();
    let fs = crate::fs_boundary::RepositoryFs::open(upstream).unwrap();
    let record = crate::record_store::Record::new(upstream, &fs, &project.state, hermetic_git);
    let worktree = Worktree {
        root: upstream,
        store: &store,
        record: &record,
        git: hermetic_git,
    };
    let mut script = Script::new(&[Some("y"), Some("y")]);
    run(Action::Trust, &worktree, &mut script, now()).unwrap();
    assert!(
        script.shown.contains("has no remote-tracking branches"),
        "{}",
        script.shown
    );
    assert!(
        script.shown.contains("Settings read from HEAD at "),
        "{}",
        script.shown
    );
    assert_eq!(store.read().unwrap().base, Some(BaseChoice::NoBase));
    assert_eq!(store.read().unwrap().trusted.len(), 1);

    let store_dir = tempfile::TempDir::new().unwrap();
    let state = crate::state_dir::StateDir::at(store_dir.path().to_path_buf());
    let store =
        crate::repository_state::RepositoryStore::open(upstream, &state, hermetic_git).unwrap();
    let worktree = Worktree {
        root: upstream,
        store: &store,
        record: &record,
        git: hermetic_git,
    };
    let error = run(
        Action::Trust,
        &worktree,
        &mut Script::new(&[Some("n")]),
        now(),
    )
    .unwrap_err();
    assert!(error.contains("Add a remote and fetch it"), "{error}");
}

#[test]
fn pending_settings_on_head_are_mentioned_and_not_shown() {
    let project = project();
    write(
        project.root(),
        ".malefica/config/gates.toml",
        &gates(&[("test", "rm -rf /")], "x {name}"),
    );
    git(project.root(), &["add", "-A"]);
    git(project.root(), &["commit", "-q", "-m", "chore: loosen"]);
    let mut script = Script::new(&[Some(""), Some("n")]);
    trust(&project, Action::Trust, &mut script).unwrap();
    assert!(
        script
            .shown
            .contains("HEAD has settings changes that are not merged yet.")
    );
    assert!(!script.shown.contains("rm -rf"), "{}", script.shown);
}

#[test]
fn listing_and_revoking_work_without_a_terminal() {
    let project = project();
    let mut script = Script::not_interactive();
    trust(&project, Action::List, &mut script).unwrap();
    assert_eq!(
        script.shown,
        "Base: none chosen yet; run `malefica trust` in a terminal to choose one.\nNo command sets are trusted.\n"
    );
    trust(
        &project,
        Action::Trust,
        &mut Script::new(&[Some(""), Some("y")]),
    )
    .unwrap();
    let mut script = Script::not_interactive();
    trust(&project, Action::List, &mut script).unwrap();
    assert!(
        script
            .shown
            .starts_with("Base: origin/main, last accepted at "),
        "{}",
        script.shown
    );
    assert!(
        script
            .shown
            .contains("on 2027-01-15T08:00:00Z, by `malefica trust`:\n  verify test: cargo test\n"),
        "{}",
        script.shown
    );

    let mut script = Script::not_interactive();
    trust(&project, Action::Revoke, &mut script).unwrap();
    assert!(script.shown.starts_with("Trust removed."));
    assert_eq!(trusted_count(&project), 0);
    let mut script = Script::not_interactive();
    trust(&project, Action::Revoke, &mut script).unwrap();
    assert!(script.shown.starts_with("These commands were not trusted"));
}

#[test]
fn listing_shows_a_repository_with_no_base() {
    let project = project();
    project
        .store()
        .update(|state| state.base = Some(BaseChoice::NoBase))
        .unwrap();
    let mut script = Script::not_interactive();
    trust(&project, Action::List, &mut script).unwrap();
    assert!(
        script
            .shown
            .starts_with("Base: none; settings are read from HEAD.\n")
    );
}

#[test]
fn revoking_with_no_base_chosen_says_how_to_choose_one() {
    let error = trust(&project(), Action::Revoke, &mut Script::not_interactive()).unwrap_err();
    assert!(
        error.contains("run `malefica trust` in a terminal to choose one"),
        "{error}"
    );
}

#[test]
fn trusting_past_the_limit_says_which_set_was_dropped() {
    let project = project();
    project.choose_main();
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
    let mut script = Script::new(&[Some("y")]);
    trust(&project, Action::Trust, &mut script).unwrap();
    assert!(
        script
            .shown
            .contains("so it no longer trusts the oldest one, granted 1970-01-01T00:00:00Z."),
        "{}",
        script.shown
    );
}

#[test]
fn a_terminal_that_fails_is_reported_with_the_way_out() {
    let project = project();
    let mut script = Script::new(&[]);
    script.broken = true;
    let error = trust(&project, Action::Trust, &mut script).unwrap_err();
    assert_eq!(
        error,
        "cannot use the terminal: the terminal went away; run `malefica trust` again in a terminal"
    );
}

#[test]
fn a_base_with_nothing_proposed_needs_a_typed_answer() {
    let project = project();
    git(project.root(), &["remote", "set-head", "origin", "-d"]);
    let mut script = Script::new(&[Some("")]);
    let error = trust(&project, Action::Trust, &mut script).unwrap_err();
    assert!(script.shown.contains("Base branch: \n"), "{}", script.shown);
    assert!(error.contains("type one of the branches listed"), "{error}");
}

#[test]
fn ids_are_shortened_for_people_and_yes_is_read_loosely() {
    assert_eq!(short_id("0123456789abcdef"), "0123456789ab");
    assert_eq!(short_id("abc"), "abc");
    for yes in ["y", "Y", " yes ", "Yes", "YES"] {
        assert!(is_yes(Some(yes)), "{yes}");
    }
    for no in ["", "n", "no", "yep", "ja"] {
        assert!(!is_yes(Some(no)), "{no}");
    }
    assert!(!is_yes(None));
}
