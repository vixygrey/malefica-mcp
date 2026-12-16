//! What a gate run is doing while it runs, for a host to show (decided on #13).
//!
//! A run reports when it waits behind other runs in the gate queue and when each
//! command starts. It reports no command output: the run's result carries what the
//! commands wrote, once they are done.

use std::fmt;
use std::sync::Arc;

/// What a gate run is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage<'a> {
    /// Waiting for `ahead` other runs in this worktree's gate queue.
    Queued { ahead: usize },
    /// Running the test command of a TDD step.
    Test,
    /// Running verify command `number` of `total`, named `name`.
    Verify {
        name: &'a str,
        number: usize,
        total: usize,
    },
}

impl fmt::Display for Stage<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Queued { ahead: 1 } => {
                write!(f, "waiting for 1 other run in this worktree to finish")
            }
            Self::Queued { ahead } => {
                write!(
                    f,
                    "waiting for {ahead} other runs in this worktree to finish"
                )
            }
            Self::Test => write!(f, "running the test command"),
            Self::Verify {
                name,
                number,
                total,
            } => {
                let left = total.saturating_sub(*number);
                write!(
                    f,
                    "running `{name}`, verify command {number} of {total}, with {left} left after it"
                )
            }
        }
    }
}

type Report = dyn Fn(&Stage<'_>) + Send + Sync;

/// Where a gate run reports its stages, or nowhere.
#[derive(Clone, Default)]
pub struct Progress(Option<Arc<Report>>);

impl Progress {
    /// Reports nowhere.
    pub fn none() -> Self {
        Self(None)
    }

    /// Reports each stage to `report`, on the thread that runs the gate.
    pub fn new(report: impl Fn(&Stage<'_>) + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(report)))
    }

    /// Reports `stage`.
    pub fn report(&self, stage: &Stage<'_>) {
        if let Some(report) = &self.0 {
            report(stage);
        }
    }
}

impl fmt::Debug for Progress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Progress")
            .field(&if self.0.is_some() {
                "reporting"
            } else {
                "none"
            })
            .finish()
    }
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
