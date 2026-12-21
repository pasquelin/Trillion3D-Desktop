//! The budget of the rings under the model checker (`loom`): the reservation the engine runs,
//! called on the checker's atomic, every interleaving explored.
//!
//! The budget holds two whole rings; the empty ring of an ended thread takes the place of one.
//! Two threads are registered together: there is room for both once the ended ring is given back,
//! so neither is cut down, whatever the interleaving. The twin is the old shape, which looked at
//! the bytes used, then reserved: both threads see the room of one ring, none gives the ended
//! ring back, and the second is cut down. It is expected to fail.

use loom::sync::atomic::{AtomicU64, Ordering};
use loom::sync::{Arc, Mutex};

use super::{RingsBytes, reserve_new_ring, reserve_ring, ring_bytes};

/// Fixed (test): the records of a whole ring.
const WANTED: u32 = 64;
/// Fixed (test): the records of a ring cut down to the least.
const LEAST: u32 = 16;

impl RingsBytes for AtomicU64 {
    fn update(&self, next: impl FnMut(u64) -> Option<u64>) -> Result<u64, u64> {
        self.try_update(Ordering::Relaxed, Ordering::Relaxed, next)
    }
}

/// The rings as the model keeps them.
struct Rings {
    bytes: AtomicU64,
    /// The records of the empty ring of an ended thread, until it is given back.
    ended: Mutex<Option<u32>>,
}

impl Rings {
    /// Gives the ended ring back, as the service does: without waiting for who does it already.
    fn give_back(&self) {
        if let Ok(mut ended) = self.ended.try_lock()
            && let Some(records) = ended.take()
        {
            self.bytes.fetch_sub(ring_bytes(records), Ordering::Relaxed);
        }
    }
}

/// How a thread reserves its ring, within a budget: the records it had.
type Reserve = fn(&Rings, u64) -> u32;

/// The engine's reservation.
fn reserve(rings: &Rings, budget: u64) -> u32 {
    reserve_new_ring(&rings.bytes, WANTED, LEAST, budget, || rings.give_back()).0
}

/// The old shape: a look at the bytes used, then the reservation.
fn look_then_reserve(rings: &Rings, budget: u64) -> u32 {
    if rings.bytes.load(Ordering::Relaxed) + ring_bytes(WANTED) > budget {
        rings.give_back();
    }
    reserve_ring(&rings.bytes, WANTED, LEAST, budget).0
}

/// Two threads registered together beside an ended ring.
fn two_births_beside_an_ended_ring(reserve: Reserve) {
    loom::model(move || {
        let budget = 2 * ring_bytes(WANTED);
        let rings = Arc::new(Rings {
            bytes: AtomicU64::new(ring_bytes(WANTED)),
            ended: Mutex::new(Some(WANTED)),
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
    });
}

#[test]
fn two_threads_born_together_beside_an_ended_ring_are_whole() {
    two_births_beside_an_ended_ring(reserve);
}

#[test]
#[should_panic(expected = "a ring cut down with room")]
fn the_old_shape_cuts_a_ring_down_with_room() {
    two_births_beside_an_ended_ring(look_then_reserve);
}
