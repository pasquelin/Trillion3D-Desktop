//! The budget of the rings under the model checker (`loom`): the reservation the engine runs,
//! called on the checker's atomics, every interleaving explored.
//!
//! The budget holds two whole rings, and the empty rings of two ended threads fill it. Two threads
//! are registered together: there is room for both, so neither is cut down, whatever the
//! interleaving, though one alone may give the ended rings back and the other never waits for it.
//! The twin is the old shape, where the bytes of an ended ring came back only as it was given back:
//! the thread that finds the other at work on them is cut down. It is expected to fail.

use loom::sync::atomic::{AtomicU64, Ordering};
use loom::sync::{Arc, Mutex};

use super::{RingsBytes, reserve_new_ring, reserve_ring, reserve_whole, ring_bytes};

/// Fixed (test): the records of a whole ring.
const WANTED: u32 = 64;
/// Fixed (test): the records of a ring cut down to the least.
const LEAST: u32 = 16;

impl RingsBytes for AtomicU64 {
    fn now(&self) -> u64 {
        self.load(Ordering::Relaxed)
    }

    fn add(&self, bytes: u64) {
        self.fetch_add(bytes, Ordering::Relaxed);
    }

    fn take_out(&self, bytes: u64) {
        self.fetch_sub(bytes, Ordering::Release);
    }

    fn update(&self, next: impl FnMut(u64) -> Option<u64>) -> Result<u64, u64> {
        self.try_update(Ordering::Relaxed, Ordering::Acquire, next)
    }
}

/// The rings as the model keeps them.
struct Rings {
    /// The bytes against the budget.
    bytes: AtomicU64,
    /// The bytes of the empty rings of ended threads that left the budget.
    ended: AtomicU64,
    /// The empty rings of ended threads, until they are given back.
    to_give_back: Mutex<u32>,
}

impl Rings {
    /// Gives the ended rings back, out of the count that holds them, as the service does: one by
    /// one, without waiting for who does it already.
    fn give_back(&self, held_in: &AtomicU64) {
        if let Ok(mut rings) = self.to_give_back.try_lock() {
            while *rings > 0 {
                *rings -= 1;
                held_in.take_out(ring_bytes(WANTED));
            }
        }
    }
}

/// How a thread reserves its ring, within a budget: the records it had.
type Reserve = fn(&Rings, u64) -> u32;

/// The engine's reservation.
fn reserve(rings: &Rings, budget: u64) -> u32 {
    let counts = (&rings.bytes, &rings.ended);
    reserve_new_ring(counts, WANTED, LEAST, budget, || {
        rings.give_back(&rings.ended);
    })
    .0
}

/// The old shape: a reservation of a whole ring, then the ended rings given back, then what
/// remains.
fn give_back_then_reserve(rings: &Rings, budget: u64) -> u32 {
    let counts = (&rings.bytes, &rings.ended);
    if reserve_whole(counts, WANTED, budget) {
        return WANTED;
    }
    rings.give_back(&rings.bytes);
    reserve_ring(counts, WANTED, LEAST, budget).0
}

/// Two threads registered together beside two ended rings, whose bytes left the budget already
/// or not (`room_left`).
fn two_births_beside_two_ended_rings(reserve: Reserve, room_left: bool) {
    loom::model(move || {
        let budget = 2 * ring_bytes(WANTED);
        let (used, left) = if room_left { (0, budget) } else { (budget, 0) };
        let rings = Arc::new(Rings {
            bytes: AtomicU64::new(used),
            ended: AtomicU64::new(left),
            to_give_back: Mutex::new(2),
        });
        let other = {
            let rings = Arc::clone(&rings);
            loom::thread::spawn(move || reserve(&rings, budget))
        };
        let one = reserve(&rings, budget);
        let Ok(other) = other.join() else {
            panic!("the other thread failed");
        };
        assert_eq!((one, other), (WANTED, WANTED), "a ring cut down with room");
        assert_eq!(rings.bytes.load(Ordering::Relaxed), budget);
        // One of the two gave every ended ring back.
        assert_eq!(rings.ended.load(Ordering::Relaxed), 0);
    });
}

#[test]
fn two_threads_born_together_beside_two_ended_rings_are_whole() {
    two_births_beside_two_ended_rings(reserve, true);
}

#[test]
#[should_panic(expected = "a ring cut down with room")]
fn the_old_shape_cuts_a_ring_down_with_room() {
    two_births_beside_two_ended_rings(give_back_then_reserve, false);
}
