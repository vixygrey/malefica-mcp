//! Tests for the trust check, grants, revocation, and the entries they record.

use super::*;
use crate::record_entry::{Body, Check};
use crate::test_project::{Project, gates};

fn project() -> Project {
    let project = Project::with_gates(&gates(&[("test", "cargo test")], "cargo test {name}"));
    project.choose_main();
    project
}

fn now() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_800_000_000).unwrap()
}

#[test]
fn untrusted_commands_are_refused_with_every_command_in_full() {
    let project = project();
    let error = check(&project.store(), &project.settings()).unwrap_err();
    assert!(matches!(error, TrustError::Untrusted { .. }), "{error:?}");
    let message = error.to_string();
    assert!(message.contains("  verify test: cargo test\n"), "{message}");
    assert!(
        message.contains("  test template: cargo test {name}\n"),
        "{message}"
    );
    assert!(
        message.contains("  inherited environment: HOME, PATH, TEMP, TMP, TMPDIR\n"),
        "{message}"
    );
    assert!(
        message.ends_with("run `malefica trust` in a terminal; no tool call can trust them."),
        "{message}"
    );
}

#[test]
fn a_grant_records_a_trusted_entry_then_keeps_trust() {
    let project = project();
    let settings = project.settings();
    let record = project.record();
    let granted = grant(
        &project.store(),
        &record,
        &settings,
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    assert_eq!(granted, Granted::New { dropped: None });
    let trusted = check(&project.store(), &settings).unwrap();
    let digest = CommandSet::of(&settings.gates).digest().unwrap();
    assert_eq!(trusted.digest(), &digest);
    assert_eq!(trusted.commands(), &CommandSet::of(&settings.gates));

    let entries = record.read().unwrap();
    let last = entries.last().unwrap();
    assert_eq!(
        last.body,
        Body::Trusted {
            granted: digest.clone(),
            source: TrustSource::Trust
        }
    );
    assert_eq!(last.context.commands.as_ref(), Some(&digest));
    assert_eq!(last.context.base.as_ref(), Some(&project.base_commit()));
    assert!(last.context.config.is_some());
    assert_eq!(last.context.session, None);

    // Granting again records nothing more.
    assert_eq!(
        grant(
            &project.store(),
            &record,
            &settings,
            TrustSource::Init,
            now()
        )
        .unwrap(),
        Granted::Already
    );
    assert_eq!(record.read().unwrap().len(), entries.len());
}

#[test]
fn trust_follows_the_exact_command_set() {
    let project = project();
    let record = project.record();
    grant(
        &project.store(),
        &record,
        &project.settings(),
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    project.upstream_commit(&[(
        ".malefica/config/gates.toml",
        &gates(&[("test", "cargo test --locked")], "cargo test {name}"),
    )]);
    let error = check(&project.store(), &project.settings()).unwrap_err();
    assert!(matches!(error, TrustError::Untrusted { .. }), "{error:?}");
    // A change that runs nothing keeps trust.
    let project = self::project();
    grant(
        &project.store(),
        &project.record(),
        &project.settings(),
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    project.upstream_commit(&[(
        ".malefica/config/gates.toml",
        &(gates(&[("test", "cargo test")], "cargo test {name}") + "[queue]\nmax_wait = \"1m\"\n"),
    )]);
    check(&project.store(), &project.settings()).unwrap();
}

#[test]
fn revoking_stops_the_commands_and_says_whether_they_were_trusted() {
    let project = project();
    let settings = project.settings();
    assert!(!revoke(&project.store(), &settings).unwrap());
    grant(
        &project.store(),
        &project.record(),
        &settings,
        TrustSource::Trust,
        now(),
    )
    .unwrap();
    assert!(revoke(&project.store(), &settings).unwrap());
    assert!(check(&project.store(), &settings).is_err());
}

#[test]
fn a_refusal_is_recorded_as_a_trust_refusal() {
    let project = project();
    let settings = project.settings();
    let record = project.record();
    let context = context(
        &settings,
        None,
        Some("s".repeat(32)),
        Some("host".to_string()),
    )
    .unwrap();
    record_refusal(&record, &context).unwrap();
    let last = record.read().unwrap().pop().unwrap();
    assert_eq!(
        last.body,
        Body::Refused {
            check: Check::Trust,
            paths: Vec::new(),
            reason: UNTRUSTED_REASON.to_string()
        }
    );
    assert_eq!(last.context.commands, None);
    assert_eq!(last.context.client.as_deref(), Some("host"));
}

#[test]
fn with_no_base_the_context_has_no_base() {
    let project = Project::with_gates(&gates(&[("test", "true")], "t {name}"));
    let settings = crate::base_config::load(
        project.root(),
        crate::base_config::Base::NoBase,
        crate::test_git::hermetic_git,
    )
    .unwrap();
    let context = context(&settings, None, None, None).unwrap();
    assert_eq!(context.base, None);
    assert!(context.config.is_some());
}

#[test]
fn trust_that_cannot_be_read_is_an_error_not_a_refusal() {
    let project = project();
    let store = project.store();
    let path = project
        .state
        .path()
        .join(crate::repository_state::REPOSITORIES_DIR);
    // Break the file the store reads.
    let file = std::fs::read_dir(&path)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "json"))
        .unwrap();
    std::fs::write(file, "{").unwrap();
    let error = check(&store, &project.settings()).unwrap_err();
    assert!(matches!(error, TrustError::State(_)), "{error:?}");
}
