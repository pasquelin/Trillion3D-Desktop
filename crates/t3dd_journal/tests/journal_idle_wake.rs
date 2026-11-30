//! The wake of the idle loop: armed, the record that fills an empty ring wakes the loop, once;
//! disarmed, or when the ring held records already, nothing wakes it.
//!
//! One test in its own process: the hold of the waker of the journal is the process's.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::task::{Wake, Waker};
use std::time::{Duration, Instant};

use t3dd_journal::{
    JournalError, any_ring_pending, arm_idle_wake, disarm_idle_wake, drain, hold_idle_waker,
    journal,
};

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

/// Drains every ring until none holds a record.
fn drain_everything() {
    for _ in 0..2 {
        while drain().busy {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!any_ring_pending());
}

#[test]
fn the_idle_loop_is_woken_once_by_a_record() {
    let wakes = Arc::new(CountedWakes(AtomicU32::new(0)));
    let hold = match hold_idle_waker(HOLDER) {
        Ok(hold) => hold,
        Err(refused) => panic!("the first hold is taken: {refused}"),
    };
    hold.set_waker(Waker::from(Arc::clone(&wakes)));
    // One hold at a time: a second is refused, its refusal naming the first.
    assert_eq!(
        hold_idle_waker("a second host").map(|second| second.holder()),
        Err(JournalError::IdleWakerAlreadySet { holder: HOLDER })
    );
    let woken = || wakes.0.load(Ordering::Relaxed);
    // The ring of this thread exists, and is empty.
    journal!(info, "test.idle", "ring made");
    assert!(any_ring_pending());
    drain_everything();

    // Armed: the first record into the empty ring wakes the loop, the next does not.
    arm_idle_wake();
    journal!(info, "test.idle", "wakes");
    assert_eq!(woken(), 1);
    journal!(info, "test.idle", "does not wake again");
    assert_eq!(woken(), 1);

    // Armed again while the ring holds records: no wake, the loop drains them anyway.
    arm_idle_wake();
    journal!(info, "test.idle", "into a ring with records");
    assert_eq!(woken(), 1);

    // Drained, then armed: a wake again.
    disarm_idle_wake();
    drain_everything();
    arm_idle_wake();
    journal!(info, "test.idle", "wakes again");
    assert_eq!(woken(), 2);

    // Disarmed: the loop is running, nothing wakes it.
    disarm_idle_wake();
    drain_everything();
    journal!(info, "test.idle", "while running");
    assert_eq!(woken(), 2);

    // Another thread, its first record: a ring of its own, empty before; one wake.
    drain_everything();
    arm_idle_wake();
    std::thread::scope(|scope| {
        scope.spawn(|| journal!(info, "test.idle", "from another thread"));
    });
    assert_eq!(woken(), 3);
    disarm_idle_wake();
    // The ring of the ended thread is given back by a drain, and only it.
    let started = Instant::now();
    let mut released = 0;
    while released == 0 {
        assert!(
            started.elapsed() < DEADLINE,
            "the ended thread's ring was never given back"
        );
        released += drain().rings_released;
        std::thread::yield_now();
    }
    drain_everything();
    released += drain().rings_released;
    assert_eq!(released, 1);

    // The hold let go, its waker leaves with it: a record wakes the waker of the next hold,
    // never the one let go.
    drop(hold);
    let next = Arc::new(CountedWakes(AtomicU32::new(0)));
    let next_hold = match hold_idle_waker(HOLDER) {
        Ok(hold) => hold,
        Err(refused) => panic!("a hold let go frees its place: {refused}"),
    };
    next_hold.set_waker(Waker::from(Arc::clone(&next)));
    arm_idle_wake();
    journal!(info, "test.idle", "wakes the next hold's loop");
    assert_eq!(next.0.load(Ordering::Relaxed), 1);
    assert_eq!(woken(), 3);
    disarm_idle_wake();
}

/// The holder of the waker in this test.
const HOLDER: &str = "the test of the idle wake";

/// The longest the test waits for a ring to be given back.
const DEADLINE: Duration = Duration::from_secs(60);
