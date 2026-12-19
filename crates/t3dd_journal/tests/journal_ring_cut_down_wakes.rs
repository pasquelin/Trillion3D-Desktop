//! The empty rings of threads ended at rest cut no new ring down: their bytes come back at its
//! birth. A ring cut down by threads that live wakes the idle loop, even when the level of its
//! note is turned off.
//!
//! One test in its own process: it sets the sizes of the rings before any ring exists, and
//! holds the waker of the journal, the process's.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Barrier};
use std::task::{Wake, Waker};

use t3dd_base::HostProfile;
use t3dd_journal::{
    JournalLevel, JournalSettingsValues, RECORD_BYTES, apply_journal_settings, arm_idle_wake,
    disarm_idle_wake, hold_idle_waker, register_current_thread,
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

/// Registers a thread with the journal, and ends it.
fn a_thread_registered_then_ended() {
    let ended = std::thread::spawn(|| assert!(register_current_thread().is_ok())).join();
    assert!(ended.is_ok());
}

#[test]
fn ended_rings_cut_no_ring_down_and_a_ring_cut_down_wakes_the_loop() {
    // Room for two whole rings; the notes of the journal, warnings, turned off.
    let wanted = 64_u32;
    let least = 16_u32;
    let mut values = JournalSettingsValues::with_rules(1 << 30, HostProfile::Development);
    values.thread_ring_records = wanted;
    values.min_ring_records = least;
    values.rings_max_bytes = 2 * u64::from(wanted) * RECORD_BYTES as u64;
    values.unlisted_level = JournalLevel::Error;
    apply_journal_settings(&values);
    let wakes = Arc::new(CountedWakes(AtomicU32::new(0)));
    let hold = match hold_idle_waker("the test of a ring cut down") {
        Ok(hold) => hold,
        Err(refused) => panic!("the first hold is taken: {refused}"),
    };
    hold.set_waker(Waker::from(Arc::clone(&wakes)));
    let woken = || wakes.0.load(Ordering::Relaxed);

    // The loop rests. Two threads take the whole budget and end: their end wakes nothing.
    arm_idle_wake();
    a_thread_registered_then_ended();
    a_thread_registered_then_ended();
    assert_eq!(woken(), 0);

    // The third ring is whole: cut down, it would wake the loop.
    a_thread_registered_then_ended();
    assert_eq!(woken(), 0);

    // Two threads that live hold the whole budget. The next ring is cut down; its note is not
    // written, and it wakes the loop all the same.
    let both_registered = Barrier::new(3);
    let let_end = Barrier::new(3);
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                let registered = register_current_thread();
                both_registered.wait();
                let_end.wait();
                assert!(registered.is_ok());
            });
        }
        both_registered.wait();
        let before = woken();
        let ended = std::thread::spawn(register_current_thread).join();
        let after = woken();
        let_end.wait();
        assert_eq!(before, 0);
        assert!(matches!(ended, Ok(Ok(()))));
        assert_eq!(after, 1);
    });
    disarm_idle_wake();
}
