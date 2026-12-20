//! A ring cut down because a drain was at work at the birth of its thread, the rings of ended
//! threads not given back yet, is made whole by the next drain: it is not cut down for life.
//!
//! One test in its own process: it sets the sizes of the rings before any ring exists, and
//! holds the one observer of the process.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, mpsc};

use t3dd_base::HostProfile;
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_journal::{
    JournalEntry, JournalGap, JournalSettingsValues, RECORD_BYTES, RecordObserver,
    apply_journal_settings, drain, journal, register_current_thread, set_record_observer,
    set_record_subscribers,
};

/// Fixed (test): the records of a whole ring.
const WANTED: u32 = 64;
/// Fixed (test): the records of a ring cut down to the least.
const LEAST: u32 = 16;

/// Holds the drain that shows it its first record until it is let go.
struct HeldDrain {
    met: AtomicBool,
    both: Arc<Barrier>,
}

impl RecordObserver for HeldDrain {
    fn record(&self, _entry: &JournalEntry<'_>) {
        if !self.met.swap(true, Ordering::Relaxed) {
            // At work, then let go.
            self.both.wait();
            self.both.wait();
        }
    }

    fn gap(&self, _gap: &JournalGap) {}
}

#[test]
fn a_ring_cut_down_while_a_drain_works_is_made_whole_by_the_next() {
    // Room for two whole rings, exactly.
    let mut values = JournalSettingsValues::with_rules(1 << 30, HostProfile::Development);
    values.thread_ring_records = WANTED;
    values.min_ring_records = LEAST;
    values.rings_max_bytes = 2 * u64::from(WANTED) * RECORD_BYTES as u64;
    apply_journal_settings(&values);
    let both = Arc::new(Barrier::new(2));
    let observer = HeldDrain {
        met: AtomicBool::new(false),
        both: Arc::clone(&both),
    };
    assert!(set_record_observer(Box::new(observer)).is_ok());
    set_record_subscribers(1);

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
        let Ok(held) = drained.join() else {
            panic!("the drain held fails");
        };
        assert_eq!((held.records, held.rings_released), (1, 1));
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
