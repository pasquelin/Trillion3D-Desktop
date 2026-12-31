//! The gate of loading of a device (§3.8): the creations asked `ForLoad` that have not ended, and
//! those that failed. The façade reads it before it says the loading ended; the module writes it
//! at its point of service, as the ends of the creations arrive. Two atomic counts: `Send + Sync`,
//! read without a lock.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// The counts of a gate.
#[derive(Debug, Default)]
struct GateCounts {
    pending: AtomicU32,
    failed: AtomicU32,
    /// The closings of the gate: each entry into an open gate.
    closings: AtomicU32,
    /// The creations that entered the gate since its making: its progress with `ended`.
    entered: AtomicU32,
    /// The creations of the gate that ended since its making.
    ended: AtomicU32,
}

/// What a reader of the gate holds.
#[derive(Clone, Debug, Default)]
pub struct LoadGate {
    counts: Arc<GateCounts>,
}

impl LoadGate {
    /// A gate with nothing in it.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The creations that entered the gate and have not ended.
    pub fn pending(&self) -> u32 {
        self.counts.pending.load(Ordering::Acquire)
    }

    /// The creations of the gate that failed.
    pub fn failed(&self) -> u32 {
        self.counts.failed.load(Ordering::Acquire)
    }

    /// The closings of the gate so far: a reader that compares two readings knows the gate opened
    /// and closed again between them.
    pub(crate) fn closings(&self) -> u32 {
        self.counts.closings.load(Ordering::Acquire)
    }

    /// The creations that entered the gate since its making, and those that ended: the progress
    /// of the preparation (`shader.prepare.progress`).
    pub(crate) fn progress(&self) -> (u32, u32) {
        (
            self.counts.entered.load(Ordering::Acquire),
            self.counts.ended.load(Ordering::Acquire),
        )
    }

    /// Whether the gate is passed: no creation pending.
    pub(crate) fn is_open(&self) -> bool {
        self.pending() == 0
    }

    /// One creation enters the gate: written by the module as it hands a creation `ForLoad` to the
    /// layer.
    pub(crate) fn enter(&self) {
        // Counted before the gate closes: a reader that sees it closed sees this closing.
        if self.counts.pending.load(Ordering::Acquire) == 0 {
            self.counts.closings.fetch_add(1, Ordering::AcqRel);
        }
        self.counts.entered.fetch_add(1, Ordering::AcqRel);
        self.counts.pending.fetch_add(1, Ordering::AcqRel);
    }

    /// One creation of the gate ended, ready or failed: written by the module at its point of
    /// service, as the ends of the creations arrive.
    pub(crate) fn leave(&self, failed: bool) {
        // The failure counted before the count is lowered: a reader that sees the gate open sees
        // its failures. The count lowered checked: an end without its entry is a fault of the
        // module, not a wrap below zero, and its failure is taken back.
        if failed {
            self.counts.failed.fetch_add(1, Ordering::AcqRel);
        }
        let left = self
            .counts
            .pending
            .try_update(Ordering::AcqRel, Ordering::Acquire, |pending| {
                pending.checked_sub(1)
            })
            .is_ok();
        if left {
            self.counts.ended.fetch_add(1, Ordering::AcqRel);
        } else if failed {
            self.counts.failed.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_opens_when_every_creation_ended() {
        let gate = LoadGate::new();
        let reader = gate.clone();
        assert!(reader.is_open());
        gate.enter();
        gate.enter();
        assert_eq!(reader.pending(), 2);
        gate.leave(false);
        assert!(!reader.is_open());
        gate.leave(true);
        assert!(reader.is_open());
        assert_eq!(reader.failed(), 1);
        gate.leave(false);
        assert_eq!(reader.pending(), 0);
        // A failure without its entry counts nothing. Fault seen failing: a failure counted by an
        // end that matched no entry.
        gate.leave(true);
        assert_eq!(reader.failed(), 1);
        // Each entry into an open gate is a closing. Fault seen failing: no count of the closings,
        // a gate closed twice between two readings seen as one closing.
        assert_eq!(reader.closings(), 1);
        gate.enter();
        gate.enter();
        assert_eq!(reader.closings(), 2);
    }
}
