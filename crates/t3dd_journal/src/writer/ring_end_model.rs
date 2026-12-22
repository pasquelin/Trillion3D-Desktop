//! The bytes of the ring of a thread that ends beside a drain, under the model checker (`loom`):
//! the functions the engine runs, called on the checker's atomics, every interleaving explored.
//!
//! The thread writes a record, or loses one, then ends, while a drain takes what the ring holds.
//! Whatever the order, a ring left empty with its losses said is out of the budget once both are
//! done, given back by that drain or its room left by the end; and its bytes leave the counts
//! once, never twice nor zero times. The ring is a pair of counts, published as those of the
//! engine's are; the steps of the drain are written here in the order of `ServiceState::drain`.
//! The twin looks for the end without the lock, and is expected to fail.

use std::sync::PoisonError;

use loom::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use loom::sync::{Arc, Mutex};

use super::{
    ENDED, EndOfRing, PENDING, RingsBytes, ended_as_it_was_drained, ring_ends, ring_given_back,
};

/// Fixed (test): the bytes of the ring.
const BYTES: u64 = 64;

/// The ring and the counts, on the checker's atomics.
struct Ring {
    marks: AtomicU8,
    /// The records written, and those taken.
    written: AtomicU64,
    taken: AtomicU64,
    lost: AtomicU64,
    ending: Mutex<()>,
    /// The lock is taken: the engine's shape.
    locks: bool,
    used: AtomicU64,
    ended: AtomicU64,
}

impl EndOfRing for Ring {
    fn alone<R>(&self, look: impl FnOnce() -> R) -> R {
        let _ending = self
            .locks
            .then(|| self.ending.lock().unwrap_or_else(PoisonError::into_inner));
        look()
    }

    fn losses_said(&self) -> bool {
        self.lost.load(Ordering::Relaxed) == 0
    }

    fn marks_now(&self) -> u8 {
        self.marks.load(Ordering::Acquire)
    }

    fn raise(&self, marks: u8) {
        self.marks.fetch_or(marks, Ordering::Release);
    }

    fn clear(&self) -> u8 {
        self.marks.swap(0, Ordering::Relaxed)
    }
}

impl Ring {
    fn is_empty(&self) -> bool {
        self.taken.load(Ordering::Acquire) == self.written.load(Ordering::Acquire)
    }

    /// The thread: a record, or a loss, then its end.
    fn writes_then_ends(&self, loses: bool) {
        if loses {
            self.lost.fetch_add(1, Ordering::Relaxed);
        } else {
            self.written.store(1, Ordering::Release);
            self.raise(PENDING);
        }
        ring_ends(self, (&self.used, &self.ended), BYTES, || self.is_empty());
    }

    /// A drain. Says whether it gave the ring back.
    fn drain(&self) -> bool {
        let mut ended = self.marks.fetch_and(!PENDING, Ordering::Acquire) & ENDED != 0;
        let took = !self.is_empty();
        if took {
            self.taken.store(1, Ordering::Release);
        }
        let lost = self.lost.swap(0, Ordering::Relaxed) != 0;
        if !ended && (took || lost) {
            ended = ended_as_it_was_drained(self);
        }
        let given_back = ended && self.is_empty();
        if given_back {
            ring_given_back(self, (&self.used, &self.ended), BYTES);
        }
        given_back
    }
}

/// A thread that ends beside a drain, then the drain after, if the first left the ring.
fn an_end_beside_a_drain(locks: bool, loses: bool) {
    loom::model(move || {
        let ring = Arc::new(Ring {
            marks: AtomicU8::new(0),
            written: AtomicU64::new(0),
            taken: AtomicU64::new(0),
            lost: AtomicU64::new(0),
            ending: Mutex::new(()),
            locks,
            used: AtomicU64::new(BYTES),
            ended: AtomicU64::new(0),
        });
        let thread = {
            let ring = Arc::clone(&ring);
            loom::thread::spawn(move || ring.writes_then_ends(loses))
        };
        let given_back = ring.drain();
        assert!(thread.join().is_ok());
        if ring.is_empty() && ring.losses_said() {
            assert_eq!(ring.used.now(), 0, "an empty ring still in the budget");
        }
        if !given_back {
            assert!(ring.drain(), "the drain after gives the ring back");
        }
        assert_eq!((ring.used.now(), ring.ended.now()), (0, 0));
    });
}

#[test]
fn the_bytes_of_a_ring_that_ends_beside_a_drain_leave_the_budget_once() {
    an_end_beside_a_drain(true, false);
    an_end_beside_a_drain(true, true);
}

#[test]
#[should_panic(expected = "an empty ring still in the budget")]
fn an_end_looked_for_without_the_lock_leaves_an_empty_ring_in_the_budget() {
    an_end_beside_a_drain(false, false);
}
