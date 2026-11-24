//! Models of the close of a run (amendment 16 point 1), explored by the model checker (`loom`),
//! as the end of a node is in `model`. They keep the orders of the engine.
//!
//! The count of closed runs: the worker that ends run `g` moves the generation, frees the slot,
//! then moves the count of closed runs to `g + 1`. Freed, the slot may take run `g + 1` at once,
//! which another worker may end before the first one moved the count: moved by `fetch_max`,
//! the count never goes back, and the wait of `g + 1` always ends; stored, it can go back to
//! `g + 1` after `g + 2`, and the wait of `g + 1` never ends — the test that stores shows the
//! checker finds it.
//!
//! The outcome kept: two places, by the parity of the generation, each under a flag of borrow
//! as the engine's cell. The worker that ends a run tries its place once and never waits: a
//! reader still copying from it — of the run before the one before — keeps it, and this
//! outcome is not kept (its wait reads `Done`). A writer that waited for the reader would turn
//! as long as the reader is held off the core — the test that waits shows the checker finds
//! the turns.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::thread;

/// The state of a run of a slot, as the close reads and writes it.
struct Slot {
    generation: AtomicU64,
    busy: AtomicBool,
    closed: AtomicU64,
    /// Whether the count of closed runs moves by `fetch_max`.
    by_max: bool,
}

impl Slot {
    /// Ends the run in flight: the generation moved, the slot freed, then the count moved.
    fn end(&self) {
        let closing = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.busy.store(false, Ordering::Release);
        if self.by_max {
            self.closed.fetch_max(closing, Ordering::SeqCst);
        } else {
            self.closed.store(closing, Ordering::SeqCst);
        }
    }
}

/// Run 0 ends on one worker; the host starts run 1 as soon as the slot is free, and another
/// worker ends it.
fn two_closes(by_max: bool) {
    let slot = Arc::new(Slot {
        generation: AtomicU64::new(0),
        busy: AtomicBool::new(true),
        closed: AtomicU64::new(0),
        by_max,
    });
    let first = {
        let slot = Arc::clone(&slot);
        thread::spawn(move || slot.end())
    };
    // The host: the slot free, run 1 taken, then ended.
    while slot
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        thread::yield_now();
    }
    let ticket = slot.generation.load(Ordering::Acquire);
    slot.end();
    assert!(first.join().is_ok());
    assert!(
        slot.closed.load(Ordering::SeqCst) > ticket,
        "the wait of run {ticket} never ends: the count of closed runs went back"
    );
}

/// The count of closed runs never goes back: the wait of the next run always ends.
#[test]
fn graph_close_count_moves_by_max() {
    super::model::checker().check(|| two_closes(true));
}

/// Stored rather than moved by its maximum, the count can go back, and the checker finds it.
#[test]
#[should_panic]
fn graph_close_count_stored_is_found() {
    super::model::checker().check(|| two_closes(false));
}

/// A flag of borrow, as the engine's cell: 0 free, `WRITING` written, else the readers.
const WRITING: u32 = u32::MAX;

/// A place of outcome: its flag, the generation and the outcome it keeps.
struct Place {
    flag: AtomicU32,
    generation: AtomicU64,
    outcome: AtomicU64,
}

impl Place {
    fn new() -> Self {
        Self {
            flag: AtomicU32::new(0),
            generation: AtomicU64::new(u64::MAX),
            outcome: AtomicU64::new(0),
        }
    }
}

/// The places of a slot, and the turns its writers made waiting for a reader.
struct Kept {
    places: [Place; 2],
    turns: AtomicU32,
    /// Whether the writer waits for the reader (the cell the engine had before).
    waits: bool,
}

impl Kept {
    /// The worker that ends run `generation` keeps `outcome`: once, never a wait — or, for
    /// the model of the old cell, until the reader let go.
    fn keep(&self, generation: u64, outcome: u64) {
        let place = &self.places[usize::from(generation & 1 == 1)];
        loop {
            if place
                .flag
                .compare_exchange(0, WRITING, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                place.generation.store(generation, Ordering::Relaxed);
                place.outcome.store(outcome, Ordering::Relaxed);
                place.flag.store(0, Ordering::Release);
                return;
            }
            if !self.waits {
                return;
            }
            self.turns.fetch_add(1, Ordering::Relaxed);
            thread::yield_now();
        }
    }

    /// The host reads the outcome of run `generation`: what it kept, or `None` (`Done`) when
    /// a later run took its place.
    fn read(&self, generation: u64) -> Option<u64> {
        let place = &self.places[usize::from(generation & 1 == 1)];
        loop {
            let readers = place.flag.load(Ordering::Relaxed);
            if readers != WRITING
                && place
                    .flag
                    .compare_exchange(readers, readers + 1, Ordering::Acquire, Ordering::Relaxed)
                    .is_ok()
            {
                let kept = (place.generation.load(Ordering::Relaxed) == generation)
                    .then(|| place.outcome.load(Ordering::Relaxed));
                place.flag.fetch_sub(1, Ordering::Release);
                return kept;
            }
            thread::yield_now();
        }
    }
}

/// Run 0 ended with outcome 10; the host reads it while the workers end runs 1 and 2 (outcomes
/// 11 and 12), run 2 in the place of run 0.
fn reader_held(waits: bool) {
    let kept = Arc::new(Kept {
        places: [Place::new(), Place::new()],
        turns: AtomicU32::new(0),
        waits,
    });
    kept.keep(0, 10);
    let writer = {
        let kept = Arc::clone(&kept);
        thread::spawn(move || {
            kept.keep(1, 11);
            kept.keep(2, 12);
        })
    };
    let read = kept.read(0);
    assert!(writer.join().is_ok());
    // The reader sees its own outcome, or `Done`: never the outcome of another run.
    assert!(matches!(read, Some(10) | None), "{read:?}");
    assert_eq!(kept.read(1), Some(11));
    assert_eq!(
        kept.turns.load(Ordering::Relaxed),
        0,
        "the worker that ends a run turned, waiting for a reader"
    );
}

/// The worker that keeps an outcome never waits for a reader held off its core.
#[test]
fn graph_outcome_kept_without_waiting() {
    super::model::checker().check(|| reader_held(false));
}

/// The old cell: the writer waits for the reader, and the checker finds it turning.
#[test]
#[should_panic]
fn graph_outcome_writer_that_waits_is_found() {
    super::model::checker().check(|| reader_held(true));
}
