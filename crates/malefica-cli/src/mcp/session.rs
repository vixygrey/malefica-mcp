//! Who writes: the server's session ID and the client name the host reports
//! (the many-agents decision, decided on #13).

use malefica::record_hash::{RandomError, fill_random};

/// The longest client name recorded, in characters.
pub const MAX_CLIENT_CHARS: usize = 100;

/// A new random 128-bit session ID, as 32 lowercase hexadecimal characters.
///
/// # Errors
///
/// Returns [`RandomError`] when the operating system's random source fails.
pub fn new_session_id() -> Result<String, RandomError> {
    let mut bytes = [0_u8; 16];
    fill_random(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The client name to record: the name as the host reports it, or `None` when it is
/// missing, empty, longer than [`MAX_CLIENT_CHARS`], or holds a control character.
pub fn client_name(reported: Option<&str>) -> Option<String> {
    let name = reported?;
    let length = name.chars().count();
    if length == 0 || length > MAX_CLIENT_CHARS || name.chars().any(char::is_control) {
        return None;
    }
    Some(name.to_string())
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
