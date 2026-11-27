//! The wake of the log armed at rest (`docs/design/frame.md` §3.10, amendments 1 and 3): a
//! record written while the loop arms is either seen by the arming or wakes the loop, and
//! arming allocates nothing. One program of its own, and one test: the waker of the log, and
//! its mark "wake armed", are the process's.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Barrier};
use std::task::{Wake, Waker};
use std::time::{Duration, Instant};

use t3dd_frame::idle::{RestArming, arm_at_rest};
use t3dd_journal::{any_ring_pending, disarm_idle_wake, drain, journal, set_idle_waker};

/// The rounds of the race between a record and the arming: enough for the record to land
/// before, during and after the arming, on any machine.
const ROUNDS: u32 = 4_000;

/// The longest the test waits for the rings to be drained.
const DEADLINE: Duration = Duration::from_secs(60);

/// Counts the wakes of the loop.
struct CountedWakes(AtomicU32);

impl Wake for CountedWakes {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

/// Drains the rings until none holds a record: no record is written meanwhile.
fn drain_everything(started: Instant) {
    while any_ring_pending() {
        assert!(started.elapsed() < DEADLINE, "the rings were never drained");
        drain();
    }
}

#[test]
fn idle_wake_sees_write_during_arming() {
    let wakes = Arc::new(CountedWakes(AtomicU32::new(0)));
    assert_eq!(set_idle_waker(Waker::from(Arc::clone(&wakes))), Ok(()));
    let started = Instant::now();
    // One writer, alive through every round, so that no ring is made nor ended in a round:
    // only its record races the arming.
    let ready = Arc::new(Barrier::new(2));
    let done = Arc::new(Barrier::new(2));
    let writer = {
        let (ready, done) = (Arc::clone(&ready), Arc::clone(&done));
        std::thread::spawn(move || {
            journal!(info, "test.rest", "the ring of the writer");
            for round in 0..ROUNDS {
                ready.wait();
                journal!(info, "test.rest", "round {}", round);
                done.wait();
            }
        })
    };
    let (mut seen, mut woke) = (0_u32, 0_u32);
    for _ in 0..ROUNDS {
        drain_everything(started);
        let before = wakes.0.load(Ordering::Relaxed);
        ready.wait();
        let armed = arm_at_rest();
        done.wait();
        // The record is in its ring now: found by the arming, or it woke the loop.
        let woken = wakes.0.load(Ordering::Relaxed) > before;
        match armed {
            RestArming::Pending => seen += 1,
            RestArming::Armed => {
                assert!(
                    woken,
                    "a record written while the loop armed neither was seen nor woke it"
                );
                woke += 1;
            }
        }
        disarm_idle_wake();
    }
    let joined = writer.join();
    assert!(joined.is_ok(), "the writer ended");
    assert_eq!(seen + woke, ROUNDS);
    arming_allocates_nothing(started);
}

/// Arming at rest allocates nothing: in the same test, since a second test would arm and
/// disarm the one wake of the process while the race above runs.
fn arming_allocates_nothing(started: Instant) {
    journal!(info, "test.rest", "the ring of this thread");
    drain_everything(started);
    let mut armed = 0_u32;
    let alloc = allocation_counter::measure(|| {
        for _ in 0..ROUNDS {
            if arm_at_rest() == RestArming::Armed {
                armed += 1;
            }
            disarm_idle_wake();
        }
    });
    assert_eq!(alloc.count_total, 0, "{alloc:?}");
    assert!(armed > 0);
}
