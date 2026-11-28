//! The wake of the log armed at rest (`docs/design/frame.md` §3.10, amendments 1 and 3): a
//! record written while the loop arms is either seen by the arming or wakes the loop, and
//! arming allocates nothing. One program of its own, and one test: the waker of the log, and
//! its mark "wake armed", are the process's.

mod l5_common;

use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use t3dd_frame::idle::{RestArming, arm_at_rest};
use t3dd_journal::{disarm_idle_wake, journal};

use l5_common::{CountedWakes, drain_everything, give_waker};

/// The rounds of the race between a record and the arming: enough for the record to land
/// before, during and after the arming, on any machine.
const ROUNDS: u32 = 4_000;

/// The longest the test waits for the rings to be drained.
const DEADLINE: Duration = Duration::from_secs(60);

#[test]
fn idle_wake_sees_write_during_arming() {
    let wakes = CountedWakes::new(None);
    give_waker(&wakes);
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
        drain_everything(started, DEADLINE);
        let before = wakes.count();
        ready.wait();
        let armed = arm_at_rest();
        done.wait();
        // The record is in its ring now: found by the arming, or it woke the loop.
        let woken = wakes.count() > before;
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
    drain_everything(started, DEADLINE);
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
