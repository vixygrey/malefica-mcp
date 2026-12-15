//! Tests for the session ID and the client name.

use super::*;

#[test]
fn a_session_id_is_32_lowercase_hex_characters_and_new_each_time() {
    let first = new_session_id().unwrap();
    assert_eq!(first.len(), 32);
    assert!(
        first
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "{first}"
    );
    assert_ne!(first, new_session_id().unwrap());
}

#[test]
fn a_client_name_is_kept_only_when_it_is_short_plain_text() {
    assert_eq!(
        client_name(Some("claude-code")).as_deref(),
        Some("claude-code")
    );
    let longest = "c".repeat(MAX_CLIENT_CHARS);
    assert_eq!(client_name(Some(&longest)), Some(longest.clone()));
    let long = "c".repeat(MAX_CLIENT_CHARS + 1);
    for name in [
        None,
        Some(""),
        Some("two\nlines"),
        Some("\u{1b}[31m"),
        Some(long.as_str()),
    ] {
        assert_eq!(client_name(name), None, "{name:?}");
    }
}
