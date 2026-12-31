//! A ring cut down because a drain was at work at the birth of its thread, the rings of ended
//! threads not given back yet, is made whole by the next drain: it is not cut down for life. The
//! empty rings of ended threads cut none down, whoever is at work on them.
//!
//! One test in its own process: it sets the sizes of the rings before any ring exists, and
//! holds the one observer of the process.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, mpsc};

use t3dd_base::HostProfile;
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_journal::{
    JournalEntry, JournalGap, JournalSettingsValues, RECORD_BYTES, RecordObserver,
    apply_journal_settings, drain, drain_at_work, journal, register_current_thread,
    set_record_observer, set_record_subscribers,
};

/// Fixed (test): the records of a whole ring.
const WANTED: u32 = 64;
/// Fixed (test): the records of a ring cut down to the least.
const LEAST: u32 = 16;

/// Holds the drain that shows it a record, once each time it is armed, until it is let go.
struct HeldDrain {
    armed: Arc<AtomicBool>,
    both: Arc<Barrier>,
}

impl RecordObserver for HeldDrain {
    fn record(&self, _entry: &JournalEntry<'_>) {
        if self.armed.swap(false, Ordering::Relaxed) {
            // At work, then let go.
            self.both.wait();
            self.both.wait();
        }
    }

    fn gap(&self, _gap: &JournalGap) {}
}

/// Gives the rings a budget of `rings` whole ones, exactly.
fn room_for(rings: u64) {
    let mut values = JournalSettingsValues::with_rules(1 << 30, HostProfile::Development);
    values.thread_ring_records = WANTED;
    values.min_ring_records = LEAST;
    values.rings_max_bytes = rings * u64::from(WANTED) * RECORD_BYTES as u64;
    apply_journal_settings(&values);
}

#[test]
fn rings_born_and_ended_beside_a_drain_at_work() {
    room_for(2);
    let armed = Arc::new(AtomicBool::new(true));
    let both = Arc::new(Barrier::new(2));
    let observer = HeldDrain {
        armed: Arc::clone(&armed),
        both: Arc::clone(&both),
    };
    assert!(set_record_observer(Box::new(observer)).is_ok());
    set_record_subscribers(1);
    a_ring_cut_down_while_a_drain_works_is_made_whole_by_the_next(&both);
    armed.store(true, Ordering::Relaxed);
    the_empty_rings_of_ended_threads_are_room_while_a_drain_works(&both);
    armed.store(true, Ordering::Relaxed);
    a_ring_whose_thread_ends_as_a_drain_empties_it_is_given_back_by_that_drain(&both);
}

/// The one ring with records is that of an ended thread: its bytes come back with the drain that
/// empties it, so a ring born meanwhile is cut down, then made whole by the next drain.
fn a_ring_cut_down_while_a_drain_works_is_made_whole_by_the_next(both: &Barrier) {
    // This thread holds one ring and lives; another writes a record in the other, and ends.
    assert!(register_current_thread().is_ok());
    let ended = std::thread::spawn(|| {
        assert!(register_current_thread().is_ok());
        journal!(info, "test.whole", "held");
    });
    assert!(ended.join().is_ok());

    std::thread::scope(|scope| {
        // A drain at work on that record.
        let drained = scope.spawn(drain);
        both.wait();
        let at_work = drain_at_work();
        // Born meanwhile, a thread does not wait for the drain, and its ring is cut down.
        let (born, is_born) = mpsc::channel();
        let (go, may_write) = mpsc::channel::<()>();
        let (wrote, has_written) = mpsc::channel();
        let writer = scope.spawn(move || {
            let registered = register_current_thread().is_ok();
            let _ = born.send(registered);
            // Each order: a whole ring of records, with no drain while they are written.
            while may_write.recv().is_ok() {
                for record in 0..WANTED {
                    journal!(info, "test.whole", "record {}", record);
                }
                let _ = wrote.send(());
            }
        });
        let registered = is_born.recv_timeout(TEST_WAIT_LIMIT);
        both.wait();
        assert_eq!(registered, Ok(true), "its birth waited for the drain");
        assert!(at_work, "a drain at work is not said");
        let Ok(held) = drained.join() else {
            panic!("the drain held fails");
        };
        assert_eq!((held.records, held.rings_released), (1, 1));
        assert!(!drain_at_work(), "a drain that ended is said at work");
        // The note that says the ring cut down, and its rest made.
        let said = drain();
        assert_eq!((said.records, said.gaps), (1, 0));

        // A whole ring of records is kept, twice: the ring stays whole.
        for _ in 0..2 {
            assert!(go.send(()).is_ok());
            assert!(has_written.recv_timeout(TEST_WAIT_LIMIT).is_ok());
            let kept = drain();
            assert_eq!((kept.records, kept.gaps), (u64::from(WANTED), 0));
        }
        // Its thread ended, the ring and its rest both come back.
        drop(go);
        assert!(writer.join().is_ok());
        assert_eq!(drain().rings_released, 2);
    });
}

/// Two threads ended without a record; the drain at work holds what gives their rings back. Two
/// threads born meanwhile take their bytes all the same: neither waits, neither is cut down.
/// Fault seen failing: the bytes come back with the rings only, both are cut down.
fn the_empty_rings_of_ended_threads_are_room_while_a_drain_works(both: &Barrier) {
    // The ring of this thread, which lives, and two more.
    room_for(3);
    for _ in 0..2 {
        let ended = std::thread::spawn(|| assert!(register_current_thread().is_ok()));
        assert!(ended.join().is_ok());
    }
    journal!(info, "test.whole", "held");
    std::thread::scope(|scope| {
        let drained = scope.spawn(drain);
        both.wait();
        let (born, is_born) = mpsc::channel();
        let live_on: Vec<_> = (0..2)
            .map(|_| {
                let born = born.clone();
                let (live_on, may_end) = mpsc::channel::<()>();
                let thread = scope.spawn(move || {
                    let _ = born.send(register_current_thread().is_ok());
                    let _ = may_end.recv();
                });
                (live_on, thread)
            })
            .collect();
        let registered = [(); 2].map(|()| is_born.recv_timeout(TEST_WAIT_LIMIT));
        both.wait();
        assert_eq!(registered, [Ok(true); 2], "a birth waited for the drain");
        let Ok(held) = drained.join() else {
            panic!("the drain held fails");
        };
        assert_eq!((held.records, held.rings_released), (1, 2));
        // A ring cut down would have written its note.
        assert_eq!(drain().records, 0, "a ring cut down with room");
        // Joined: the end of a scope waits for the threads, not for their rings to be let go.
        for (live_on, thread) in live_on {
            drop(live_on);
            assert!(thread.join().is_ok());
        }
    });
    assert_eq!(drain().rings_released, 2);
}

/// A thread ends while a drain takes its last records: its end finds the ring not empty yet, so
/// the drain that empties it gives it back, not the next. Fault seen failing: that drain does not
/// look at the end again, and the ring, empty, waits for another.
fn a_ring_whose_thread_ends_as_a_drain_empties_it_is_given_back_by_that_drain(both: &Barrier) {
    std::thread::scope(|scope| {
        let (wrote, has_written) = mpsc::channel();
        let (go, may_end) = mpsc::channel::<()>();
        let writer = scope.spawn(move || {
            assert!(register_current_thread().is_ok());
            journal!(info, "test.whole", "held");
            journal!(info, "test.whole", "left in the ring");
            let _ = wrote.send(());
            let _ = may_end.recv();
        });
        assert!(has_written.recv_timeout(TEST_WAIT_LIMIT).is_ok());
        let drained = scope.spawn(drain);
        both.wait();
        drop(go);
        let ended = writer.join();
        both.wait();
        assert!(ended.is_ok());
        let Ok(held) = drained.join() else {
            panic!("the drain held fails");
        };
        assert_eq!((held.records, held.rings_released), (2, 1));
    });
}
