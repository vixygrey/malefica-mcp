//! Which environment variables a gate command inherits (the gates-configuration
//! decision).
//!
//! A gate starts with an empty environment and inherits only a small default set of
//! names, plus the names `gates.toml` lists in `environment.allow`. The list comes only
//! from the committed settings, never from Malefica's own environment, because anything
//! that sets that environment, such as an agent-edited `.mcp.json`, could otherwise
//! widen what a gate inherits (the evidence-slices decision, the settings-from-the-base
//! decision). Trust covers the list (the project-trust decision).
//!
//! Credential-like names and Malefica's reserved `MALEFICA_` prefix are rejected, so a
//! gate cannot be handed a secret through its environment. Only names are checked;
//! values are never read until a gate runs, and never written anywhere but the gate's
//! own environment.

use std::ffi::OsString;

use thiserror::Error;

/// The names every gate inherits when they are set.
pub const DEFAULT_NAMES: [&str; 5] = ["PATH", "HOME", "TMPDIR", "TMP", "TEMP"];

/// The most names `environment.allow` may list.
pub const MAX_NAMES: usize = 100;

/// The longest name, in bytes.
pub const MAX_NAME_BYTES: usize = 128;

/// The prefix Malefica reserves for its own variables.
const RESERVED_PREFIX: &str = "MALEFICA_";

/// The names a gate inherits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateEnvironment {
    /// The defaults, then the configured names that are not defaults, sorted.
    names: Vec<String>,
}

/// An `environment.allow` list Malefica will not use.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EnvironmentError {
    #[error(
        "`environment.allow` lists {count} names, more than {MAX_NAMES}; list only the variables the gate commands need"
    )]
    TooMany { count: usize },
    #[error(
        "`environment.allow` {}; list only portable names (ASCII letters, digits, and `_`, not starting with a digit, at most {MAX_NAME_BYTES} bytes) that hold no credential",
        describe(invalid, refused)
    )]
    Names {
        /// Names that are not portable environment variable names, sorted.
        invalid: Vec<String>,
        /// Credential-like names and names with the reserved prefix, sorted.
        refused: Vec<String>,
    },
}

fn describe(invalid: &[String], refused: &[String]) -> String {
    let mut problems = Vec::new();
    if !invalid.is_empty() {
        problems.push(format!("has invalid names: {}", quoted(invalid)));
    }
    if !refused.is_empty() {
        problems.push(format!(
            "has credential-like or reserved names: {}",
            quoted(refused)
        ));
    }
    problems.join(", and ")
}

fn quoted(names: &[String]) -> String {
    names
        .iter()
        .map(|name| format!("`{}`", name.escape_debug()))
        .collect::<Vec<_>>()
        .join(", ")
}

impl GateEnvironment {
    /// The defaults alone, for a `gates.toml` with no `environment.allow`.
    pub fn defaults() -> Self {
        Self {
            names: DEFAULT_NAMES.iter().map(ToString::to_string).collect(),
        }
    }

    /// The defaults plus `allow`, the `environment.allow` list.
    ///
    /// # Errors
    ///
    /// Returns [`EnvironmentError`] when the list is too long, or names any variable
    /// that is not portable, is credential-like, or has the reserved prefix. Every bad
    /// name is reported at once.
    pub fn new(allow: &[String]) -> Result<Self, EnvironmentError> {
        if allow.len() > MAX_NAMES {
            return Err(EnvironmentError::TooMany { count: allow.len() });
        }
        let mut invalid: Vec<String> = allow
            .iter()
            .filter(|name| !is_portable(name))
            .cloned()
            .collect();
        let mut refused: Vec<String> = allow
            .iter()
            .filter(|name| is_portable(name) && is_refused(name))
            .cloned()
            .collect();
        if !invalid.is_empty() || !refused.is_empty() {
            invalid.sort();
            invalid.dedup();
            refused.sort();
            refused.dedup();
            return Err(EnvironmentError::Names { invalid, refused });
        }
        let mut configured: Vec<&String> = allow
            .iter()
            .filter(|name| !DEFAULT_NAMES.contains(&name.as_str()))
            .collect();
        configured.sort();
        configured.dedup();
        let mut environment = Self::defaults();
        environment.names.extend(configured.into_iter().cloned());
        Ok(environment)
    }

    /// Every name a gate inherits, defaults first.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The variables a gate inherits, with values from `lookup`, which is
    /// [`std::env::var_os`] outside tests. Names `lookup` has no value for are left out.
    pub fn select(&self, lookup: impl Fn(&str) -> Option<OsString>) -> Vec<(String, OsString)> {
        self.names
            .iter()
            .filter_map(|name| lookup(name).map(|value| (name.clone(), value)))
            .collect()
    }
}

/// Whether `name` is a portable environment variable name.
fn is_portable(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    name.len() <= MAX_NAME_BYTES
        && (first == b'_' || first.is_ascii_alphabetic())
        && bytes.all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
}

/// Whether `name` looks like it holds a credential, or is reserved for Malefica.
fn is_refused(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if upper.starts_with(RESERVED_PREFIX) {
        return true;
    }
    if matches!(
        upper.as_str(),
        "AWS_ACCESS_KEY_ID"
            | "GOOGLE_APPLICATION_CREDENTIALS"
            | "DOCKER_AUTH_CONFIG"
            | "SSH_AUTH_SOCK"
            | "SSH_AGENT_PID"
            | "DATABASE_URL"
    ) {
        return true;
    }
    upper.split('_').any(|segment| {
        matches!(
            segment,
            "TOKEN" | "SECRET" | "PASSWORD" | "CREDENTIAL" | "CREDENTIALS" | "JWT" | "AUTH"
        )
    }) || upper.contains("API_KEY")
        || upper.contains("ACCESS_KEY")
        || upper.contains("PRIVATE_KEY")
}

#[cfg(test)]
#[path = "gate_environment_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "gate_environment_prop_tests.rs"]
mod prop_tests;
