//! The TDD cycle's steps and the order they must follow.
//!
//! [`TddStep`] is a recorded step of the cycle. [`next_step`] enforces the strict
//! order: the only step allowed after the current one is the next of red, green, and
//! refactor, and refactor returns to red for the next cycle. A step out of order is
//! rejected, so the caller leaves the recorded step unchanged.
//!
//! The logic is pure, so it is tested without touching the disk.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A step of the TDD cycle, written in lowercase in the evidence record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TddStep {
    /// Write a failing test.
    Red,
    /// Write the least code that makes it pass.
    Green,
    /// Clean up while the tests stay green.
    Refactor,
}

/// A requested step that does not follow the recorded one.
#[derive(Debug, Error, PartialEq, Eq)]
#[error(
    "invalid TDD transition: {requested} does not follow {current}. \
     The order is red, then green, then refactor, then red for the next cycle. \
     The recorded step is unchanged; request {expected} next."
)]
pub struct InvalidTransition {
    /// The recorded step, or `none` when no cycle has started.
    pub current: String,
    /// The requested step.
    pub requested: String,
    /// The only step allowed next.
    pub expected: String,
}

impl TddStep {
    /// Parses a lowercase step name.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "red" => Some(TddStep::Red),
            "green" => Some(TddStep::Green),
            "refactor" => Some(TddStep::Refactor),
            _ => None,
        }
    }

    /// The step's name in lowercase.
    pub fn as_str(self) -> &'static str {
        match self {
            TddStep::Red => "red",
            TddStep::Green => "green",
            TddStep::Refactor => "refactor",
        }
    }
}

/// The only step allowed after `current`: red when no cycle has started or after
/// refactor, green after red, and refactor after green.
pub fn allowed_after(current: Option<TddStep>) -> TddStep {
    match current {
        None | Some(TddStep::Refactor) => TddStep::Red,
        Some(TddStep::Red) => TddStep::Green,
        Some(TddStep::Green) => TddStep::Refactor,
    }
}

/// Checks a requested step against the recorded one.
///
/// # Errors
///
/// Returns [`InvalidTransition`] when `requested` is not the step allowed after
/// `current`.
pub fn next_step(
    current: Option<TddStep>,
    requested: TddStep,
) -> Result<TddStep, InvalidTransition> {
    let allowed = allowed_after(current);
    if requested == allowed {
        Ok(requested)
    } else {
        Err(InvalidTransition {
            current: current.map_or("none", TddStep::as_str).to_string(),
            requested: requested.as_str().to_string(),
            expected: allowed.as_str().to_string(),
        })
    }
}

#[cfg(test)]
#[path = "tdd_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tdd_prop_tests.rs"]
mod prop_tests;
