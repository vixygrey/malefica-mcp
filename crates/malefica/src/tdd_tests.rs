//! Tests for the TDD step order, from TrueNorth's `tdd_tests.rs`
//! (vixygrey/truenorth-mcp at 24e28f7).

use super::*;

#[test]
fn parse_and_display_round_trip() {
    for (text, step) in [
        ("red", TddStep::Red),
        ("green", TddStep::Green),
        ("refactor", TddStep::Refactor),
    ] {
        assert_eq!(TddStep::parse(text), Some(step));
        assert_eq!(step.as_str(), text);
    }
    assert_eq!(TddStep::parse("blue"), None);
    assert_eq!(TddStep::parse("Red"), None);
}

#[test]
fn a_fresh_cycle_starts_at_red() {
    assert_eq!(next_step(None, TddStep::Red).unwrap(), TddStep::Red);
    assert!(next_step(None, TddStep::Green).is_err());
    assert!(next_step(None, TddStep::Refactor).is_err());
}

#[test]
fn red_advances_to_green_only() {
    assert_eq!(
        next_step(Some(TddStep::Red), TddStep::Green).unwrap(),
        TddStep::Green
    );
    assert!(next_step(Some(TddStep::Red), TddStep::Red).is_err());
    assert!(next_step(Some(TddStep::Red), TddStep::Refactor).is_err());
}

#[test]
fn green_advances_to_refactor_only() {
    assert_eq!(
        next_step(Some(TddStep::Green), TddStep::Refactor).unwrap(),
        TddStep::Refactor
    );
    assert!(next_step(Some(TddStep::Green), TddStep::Red).is_err());
    assert!(next_step(Some(TddStep::Green), TddStep::Green).is_err());
}

#[test]
fn refactor_returns_to_red_for_the_next_cycle() {
    assert_eq!(
        next_step(Some(TddStep::Refactor), TddStep::Red).unwrap(),
        TddStep::Red
    );
    assert!(next_step(Some(TddStep::Refactor), TddStep::Green).is_err());
    assert!(next_step(Some(TddStep::Refactor), TddStep::Refactor).is_err());
}

#[test]
fn an_invalid_transition_names_the_steps_and_what_to_do_next() {
    let error = next_step(Some(TddStep::Red), TddStep::Refactor).unwrap_err();
    assert_eq!(error.current, "red");
    assert_eq!(error.requested, "refactor");
    assert_eq!(error.expected, "green");
    let message = error.to_string();
    assert!(
        message.contains("refactor does not follow red"),
        "{message}"
    );
    assert!(message.contains("request green next"), "{message}");

    let fresh = next_step(None, TddStep::Green).unwrap_err();
    assert_eq!(fresh.current, "none");
    assert_eq!(fresh.expected, "red");
}
