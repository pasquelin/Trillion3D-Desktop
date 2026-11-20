//! The mark of a ring with records, under the model checker: the shape of the exchange
//! between a writer and the service, every interleaving explored.
//!
//! The writer publishes a record (the tail of its ring, released), then exchanges the mark to
//! true; the service exchanges the mark to false (acquire), then looks at the tail. Whatever
//! the interleaving, the record is either seen by that drain or left marked for the next one:
//! never in the ring with the mark down. The same shape with a plain load of the mark before
//! the store, which the writer once did, lets the model find the record left unmarked.
//!
//! What the model leaves out: the full barriers between the mark and "wake armed", on both
//! sides of the idle wake. The checker treats sequentially consistent operations as
//! acquire-release, so it would report that pairing as broken when it holds; the barriers
//! are left to the review and to the ordering of the hardware.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The record already in the ring when the test starts, marked; and the one the writer adds.
const RECORD_BEFORE: u64 = 1;
const RECORD_ADDED: u64 = 2;

#[test]
fn a_record_is_seen_by_the_drain_or_left_marked() {
    loom::model(|| {
        let tail = Arc::new(AtomicU64::new(RECORD_BEFORE));
        let pending = Arc::new(AtomicBool::new(true));
        let writer = {
            let (tail, pending) = (Arc::clone(&tail), Arc::clone(&pending));
            loom::thread::spawn(move || {
                tail.store(RECORD_ADDED, Ordering::Release);
                // Marked already or not, the exchange leaves the mark up after the record.
                pending.swap(true, Ordering::Release);
            })
        };
        // The service: the mark down, then what the ring holds.
        pending.swap(false, Ordering::Acquire);
        let seen = tail.load(Ordering::Acquire);
        assert!(writer.join().is_ok());
        assert!(
            seen == RECORD_ADDED || pending.load(Ordering::Relaxed),
            "a record left in the ring with the mark down"
        );
    });
}
