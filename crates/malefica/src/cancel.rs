//! A signal that asks a gate run to stop (decided on #13).
//!
//! A host can cancel a long verify gate or TDD step. The signal is checked while a run
//! waits for its turn in the gate queue and while its command runs, so a cancelled run
//! stops its command, gives up its turn, and records nothing: no exit was observed.
//!
//! Any number of clones share one signal, and cancelling is permanent.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A shared signal to stop a run.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// A signal nobody has raised yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks every run holding this signal, or a clone of it, to stop.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether the signal was raised.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_one_permanent_signal() {
        let signal = Cancel::new();
        let clone = signal.clone();
        assert!(!signal.is_cancelled());
        clone.cancel();
        assert!(signal.is_cancelled());
        signal.cancel();
        assert!(clone.is_cancelled());
    }
}
