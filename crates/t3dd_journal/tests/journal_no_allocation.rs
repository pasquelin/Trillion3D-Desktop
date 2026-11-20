//! A journal without allocation: a million records written by as many threads as the
//! machine has processing units, counted per thread, while the service drains; no record
//! lost under the capacity of the rings, and no allocation in a write or in a drain once the
//! rings, the history and the site exist.
//!
//! One test in its own process: it sets the observer of the records.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Barrier;

use t3dd_base::ArgValue;
use t3dd_journal::{
    JournalEntry, JournalGap, RecordObserver, drain, journal, register_current_thread,
    set_record_observer, set_record_subscribers, settings::DEFAULT_THREAD_RING_RECORDS,
};

/// The records written by every thread together.
const RECORDS: u64 = 1_000_000;

/// The most writers counted apart; a machine with more processing units uses this many.
const MOST_WRITERS: usize = 256;

/// What the service delivered, per writer, and the gaps it found.
struct Delivered {
    per_writer: [AtomicU64; MOST_WRITERS],
    gaps: AtomicU64,
}

static DELIVERED: Delivered = Delivered {
    per_writer: [const { AtomicU64::new(0) }; MOST_WRITERS],
    gaps: AtomicU64::new(0),
};

/// Counts each record by the writer its first value names.
struct Counter;

impl RecordObserver for Counter {
    fn record(&self, entry: &JournalEntry<'_>) {
        if entry.channel() != Some("test.no_allocation") {
            return;
        }
        if let Some(ArgValue::Unsigned(writer)) = entry.message_args().view().value(0)
            && let Some(count) = usize::try_from(writer)
                .ok()
                .and_then(|writer| DELIVERED.per_writer.get(writer))
        {
            count.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn gap(&self, _gap: &JournalGap) {
        DELIVERED.gaps.fetch_add(1, Ordering::Relaxed);
    }
}

/// Waits until the service delivered `count` records of `writer`.
fn wait_delivered(writer: usize, count: u64) {
    while DELIVERED.per_writer[writer].load(Ordering::Relaxed) < count {
        std::thread::yield_now();
    }
}

#[test]
fn journal_writes_and_drains_allocate_nothing() {
    assert!(set_record_observer(Box::new(Counter)).is_ok());
    set_record_subscribers(1);
    let writers = std::thread::available_parallelism()
        .map_or(1, |units| units.get())
        .min(MOST_WRITERS);
    let per_writer = RECORDS / writers as u64;
    // A burst fills half a ring, then waits for the service: nothing is lost.
    let burst = u64::from(DEFAULT_THREAD_RING_RECORDS / 2);
    let warmed = Barrier::new(writers + 1);
    let draining = AtomicBool::new(true);
    std::thread::scope(|scope| {
        let drainer = scope.spawn(|| {
            // Warming up: the history, the site's rank, every ring adopted.
            warmed.wait();
            while (0..writers)
                .any(|writer| DELIVERED.per_writer[writer].load(Ordering::Relaxed) == 0)
            {
                drain();
            }
            let counted = allocation_counter::measure(|| {
                while draining.load(Ordering::Acquire) {
                    drain();
                }
            });
            counted.count_total
        });
        let mut written = Vec::new();
        for writer in 0..writers {
            let warmed = &warmed;
            written.push(scope.spawn(move || {
                assert!(register_current_thread().is_ok());
                journal!(info, "test.no_allocation", "{} {}", writer as u64, 0_u64);
                warmed.wait();
                wait_delivered(writer, 1);
                let counted = allocation_counter::measure(|| {
                    let mut sent = 0;
                    while sent < per_writer {
                        let end = (sent + burst).min(per_writer);
                        for record in sent..end {
                            journal!(info, "test.no_allocation", "{} {}", writer as u64, record);
                        }
                        sent = end;
                        wait_delivered(writer, 1 + sent);
                    }
                });
                counted.count_total
            }));
        }
        for (writer, handle) in written.into_iter().enumerate() {
            let allocations = handle.join().unwrap_or(u64::MAX);
            assert_eq!(allocations, 0, "writer {writer} allocated");
        }
        draining.store(false, Ordering::Release);
        let drained = drainer.join().unwrap_or(u64::MAX);
        assert_eq!(drained, 0, "the drain allocated");
    });
    for delivered in DELIVERED.per_writer.iter().take(writers) {
        assert_eq!(delivered.load(Ordering::Relaxed), 1 + per_writer);
    }
    assert_eq!(
        DELIVERED.gaps.load(Ordering::Relaxed),
        0,
        "records were lost"
    );
}
