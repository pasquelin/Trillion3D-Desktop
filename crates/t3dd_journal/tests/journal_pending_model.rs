//! The marks of a ring, under the model checker: the shape of what a writer, the end of its
//! thread and the service exchange on one word, every interleaving explored.
//!
//! The writer publishes a record (the tail of its ring, released), then raises the mark by a
//! read-modify-write; the service lowers it by a read-modify-write in Acquire, then looks at
//! the tail. Whatever the interleaving, and whatever the mark was before, the record is
//! either seen by that drain or left marked for the next one: never in the ring with the mark
//! down. The old shape, a plain load of the mark before a store, lets the model find the
//! record left unmarked: its twin is expected to fail.
//!
//! The end of a thread raises both marks in one write; a drain that lowers the mark either
//! reads the end, and with it the last record, or leaves the mark up for the next drain.
//!
//! What the model leaves out: the full barriers between a mark and "wake armed", on both
//! sides of the idle wake. The checker treats sequentially consistent operations as
//! acquire-release, so it would report that pairing as broken when it holds; the barriers
//! are left to the review and to the ordering of the hardware.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicU8, AtomicU64, Ordering};

/// The marks of a ring, as the journal keeps them.
const PENDING: u8 = 1;
const ENDED: u8 = 1 << 1;

/// The record already in the ring when the test starts; and the one the writer adds.
const RECORD_BEFORE: u64 = 1;
const RECORD_ADDED: u64 = 2;

/// How the writer raises the mark after its record.
#[derive(Clone, Copy)]
enum Raise {
    /// A read-modify-write: the journal's.
    Exchange,
    /// A plain load, then a store when the mark looked down: the old shape.
    LoadThenStore,
}

/// One writer and one drain on a ring whose mark starts at `marks`.
fn writer_against_drain(marks: u8, raise: Raise) {
    loom::model(move || {
        let tail = Arc::new(AtomicU64::new(RECORD_BEFORE));
        let mark = Arc::new(AtomicU8::new(marks));
        let writer = {
            let (tail, mark) = (Arc::clone(&tail), Arc::clone(&mark));
            loom::thread::spawn(move || {
                tail.store(RECORD_ADDED, Ordering::Release);
                match raise {
                    Raise::Exchange => {
                        mark.fetch_or(PENDING, Ordering::Release);
                    }
                    Raise::LoadThenStore => {
                        if mark.load(Ordering::Relaxed) & PENDING == 0 {
                            mark.store(PENDING, Ordering::Release);
                        }
                    }
                }
            })
        };
        // The service: the mark down, then what the ring holds.
        mark.fetch_and(!PENDING, Ordering::Acquire);
        let seen = tail.load(Ordering::Acquire);
        assert!(writer.join().is_ok());
        assert!(
            seen == RECORD_ADDED || mark.load(Ordering::Relaxed) & PENDING != 0,
            "a record left in the ring with the mark down"
        );
    });
}

#[test]
fn a_record_is_seen_by_the_drain_or_left_marked() {
    writer_against_drain(PENDING, Raise::Exchange);
    writer_against_drain(0, Raise::Exchange);
}

#[test]
#[should_panic(expected = "a record left in the ring with the mark down")]
fn the_old_shape_leaves_a_record_unmarked() {
    writer_against_drain(PENDING, Raise::LoadThenStore);
}

#[test]
fn an_end_is_read_with_the_last_record_or_left_marked() {
    loom::model(|| {
        let tail = Arc::new(AtomicU64::new(RECORD_BEFORE));
        let mark = Arc::new(AtomicU8::new(PENDING));
        let ending = {
            let (tail, mark) = (Arc::clone(&tail), Arc::clone(&mark));
            loom::thread::spawn(move || {
                // A last record, then the ring let go and both marks raised in one write.
                tail.store(RECORD_ADDED, Ordering::Release);
                mark.fetch_or(PENDING | ENDED, Ordering::Release);
            })
        };
        // The service: the mark down, the end read on the value it gives back.
        let before = mark.fetch_and(!PENDING, Ordering::Acquire);
        let ended = before & ENDED != 0;
        let seen = tail.load(Ordering::Acquire);
        assert!(ending.join().is_ok());
        let after = mark.load(Ordering::Relaxed);
        if ended {
            // An end read comes with the last record: the ring may be given back.
            assert_eq!(seen, RECORD_ADDED, "an end read without the last record");
        } else {
            // An end not read yet is left marked, with both marks, for the next drain.
            assert_eq!(after, PENDING | ENDED, "an end left without its marks");
        }
    });
}
