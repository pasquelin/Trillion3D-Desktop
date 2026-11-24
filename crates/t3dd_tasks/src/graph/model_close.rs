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
//! The outcome kept (amendment 18 point 3): atomic words under a count of sequence, as the
//! engine's `KeptOutcome` — odd while written, read again when a write passed. The worker that
//! ends a run never waits, and an outcome is never lost to a reader held off its core. The
//! protocol before — two places by parity, a writer that gives up when a reader of the run
//! before the one before holds its place — loses it, and the checker finds it.
//!
//! The start reads the measure it launches (review 3 of L3, point 7): it says so, then
//! publishes the measure; a worker reads the measure, then whether the start reads it, and
//! never closes it then. Read in the other order, a worker may close it under the start —
//! the checker finds that too.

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

/// The outcome of a slot as the engine keeps it: a count of sequence, the generation, the
/// outcome (one word stands for the words of the engine).
struct Sequenced {
    sequence: AtomicU64,
    generation: AtomicU64,
    outcome: AtomicU64,
}

impl Sequenced {
    fn new() -> Self {
        Self {
            sequence: AtomicU64::new(0),
            generation: AtomicU64::new(u64::MAX),
            outcome: AtomicU64::new(0),
        }
    }

    /// The writer: odd count, the words, even count — never a wait.
    fn keep(&self, generation: u64, outcome: u64) {
        let sequence = self.sequence.load(Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(1), Ordering::Relaxed);
        loom::sync::atomic::fence(Ordering::Release);
        self.generation.store(generation, Ordering::Relaxed);
        self.outcome.store(outcome, Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(2), Ordering::Release);
    }

    /// The reader: the outcome of `generation`, or `None` (`Done`) when a later run's is kept.
    fn read(&self, generation: u64) -> Option<u64> {
        loop {
            let before = self.sequence.load(Ordering::Acquire);
            if before & 1 == 1 {
                thread::yield_now();
                continue;
            }
            let kept = self.generation.load(Ordering::Relaxed);
            let outcome = self.outcome.load(Ordering::Relaxed);
            loom::sync::atomic::fence(Ordering::Acquire);
            if self.sequence.load(Ordering::Relaxed) == before {
                return (kept == generation).then_some(outcome);
            }
            thread::yield_now();
        }
    }
}

/// Run 0 ended with outcome 10; a host still reads it while the worker ends runs 1 and 2
/// (outcomes 11 and 12): it reads 10 or `Done`, never another run's; and the outcome of run 2
/// is kept.
fn old_reader(sequenced: bool) {
    if sequenced {
        let kept = Arc::new(Sequenced::new());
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
        assert!(matches!(read, Some(10) | None), "{read:?}");
        assert_eq!(kept.read(2), Some(12), "the outcome of run 2 was lost");
    } else {
        let kept = Arc::new(Kept {
            places: [Place::new(), Place::new()],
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
        assert!(matches!(read, Some(10) | None), "{read:?}");
        assert_eq!(kept.read(2), Some(12), "the outcome of run 2 was lost");
    }
}

/// The outcome under a count of sequence: never lost, read whole, the writer never waits.
#[test]
fn graph_outcome_sequenced_never_lost() {
    super::model::checker().check(|| old_reader(true));
}

/// The two places of before: an old reader makes the writer give the outcome up, and the
/// checker finds it.
#[test]
#[should_panic]
fn graph_outcome_two_places_lose_it_is_found() {
    super::model::checker().check(|| old_reader(false));
}

/// What the start and a worker share about the measure at start.
struct Measure {
    start_reads: AtomicBool,
    epoch: AtomicU64,
    closed_by_worker: AtomicBool,
}

/// The start says it reads the measure, then publishes it; a worker late on the window tries
/// to close it — the epoch first, then the flag (the engine), or the other way (before).
fn worker_late(epoch_first: bool) {
    let measure = Arc::new(Measure {
        start_reads: AtomicBool::new(false),
        epoch: AtomicU64::new(0),
        closed_by_worker: AtomicBool::new(false),
    });
    let worker = {
        let measure = Arc::clone(&measure);
        thread::spawn(move || {
            let (epoch, reads) = if epoch_first {
                let epoch = measure.epoch.load(Ordering::Acquire);
                (epoch, measure.start_reads.load(Ordering::Acquire))
            } else {
                let reads = measure.start_reads.load(Ordering::Acquire);
                (measure.epoch.load(Ordering::Acquire), reads)
            };
            if epoch != 0 && !reads {
                measure.closed_by_worker.store(true, Ordering::Release);
            }
        })
    };
    measure.start_reads.store(true, Ordering::Release);
    measure.epoch.store(1, Ordering::Release);
    assert!(worker.join().is_ok());
    assert!(
        !measure.closed_by_worker.load(Ordering::Acquire),
        "a worker closed the measure the start reads"
    );
}

/// The epoch first: a worker that sees the measure sees that the start reads it.
#[test]
fn graph_measure_read_by_the_start_is_left_alone() {
    super::model::checker().check(|| worker_late(true));
}

/// The flag first: a worker may read it before the start sets it, then see the measure; the
/// checker finds it.
#[test]
#[should_panic]
fn graph_measure_flag_read_first_is_found() {
    super::model::checker().check(|| worker_late(false));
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

/// The two places of a slot, as the engine had them before.
struct Kept {
    places: [Place; 2],
}

impl Kept {
    /// The worker that ends run `generation` keeps `outcome` once, and gives it up when a
    /// reader holds the place.
    fn keep(&self, generation: u64, outcome: u64) {
        let place = &self.places[usize::from(generation & 1 == 1)];
        if place
            .flag
            .compare_exchange(0, WRITING, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            place.generation.store(generation, Ordering::Relaxed);
            place.outcome.store(outcome, Ordering::Relaxed);
            place.flag.store(0, Ordering::Release);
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
