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

mod common;
use common::fix_the_budget;
use t3dd_base::test_support::{Lift, TEST_RUN_LIMIT, until_within};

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

/// Waits until the service delivered `count` records of `writer`; fails past the deadline.
fn wait_delivered(writer: usize, count: u64) {
    assert!(
        until_within(TEST_RUN_LIMIT, core::time::Duration::ZERO, &mut || {
            DELIVERED.per_writer[writer].load(Ordering::Relaxed) >= count
        }),
        "writer {writer} waits for record {count}"
    );
}

/// The one site of the test: the warm-up and the counted writes go through it, so that the
/// counted part meets no site for the first time.
fn write(writer: u64, record: u64) {
    journal!(info, "test.no_allocation", "{} {}", writer, record);
}

#[test]
fn journal_writes_and_drains_allocate_nothing() {
    fix_the_budget();
    assert!(set_record_observer(Box::new(Counter)).is_ok());
    set_record_subscribers(1);
    let writers = std::thread::available_parallelism()
        .map_or(1, |units| units.get())
        .min(MOST_WRITERS);
    let per_writer = RECORDS / writers as u64;
    // A burst fills half a ring, then waits for the service: nothing is lost.
    let burst = u64::from(DEFAULT_THREAD_RING_RECORDS / 2);
    let warmed = Barrier::new(writers + 1);
    let draining = AtomicBool::new(false);
    std::thread::scope(|scope| {
        // Lowered as it falls, a failure included: the threads that loop on it end before the
        // scope waits for them.
        let draining_on = Lift::holding(&draining);
        let drainer = scope.spawn(|| {
            // Warming up: the history, the site's rank, every ring adopted.
            warmed.wait();
            // A drain between two looks, kept in the fact waited for.
            let warmed_up = until_within(TEST_RUN_LIMIT, core::time::Duration::ZERO, &mut || {
                let delivered = (0..writers)
                    .all(|writer| DELIVERED.per_writer[writer].load(Ordering::Relaxed) > 0);
                if !delivered {
                    drain();
                }
                delivered
            });
            if !warmed_up {
                return u64::MAX;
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
                write(writer as u64, 0);
                warmed.wait();
                wait_delivered(writer, 1);
                let counted = allocation_counter::measure(|| {
                    let mut sent = 0;
                    while sent < per_writer {
                        let end = (sent + burst).min(per_writer);
                        for record in sent..end {
                            write(writer as u64, record);
                        }
                        sent = end;
                        wait_delivered(writer, 1 + sent);
                    }
                });
                counted.count_total
            }));
        }
        // Every writer is joined and the drain stopped before any check: a failed writer
        // fails the test, never hangs it.
        let allocations: Vec<u64> = written
            .into_iter()
            .map(|handle| handle.join().unwrap_or(u64::MAX))
            .collect();
        drop(draining_on);
        let drained = drainer.join().unwrap_or(u64::MAX);
        for (writer, allocations) in allocations.into_iter().enumerate() {
            assert_eq!(allocations, 0, "writer {writer} allocated");
        }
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
