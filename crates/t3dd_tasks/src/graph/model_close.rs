//! Models of the close of a run (amendment 16 point 1), explored by the model checker (`loom`),
//! as the end of a node is in `model`. They run the engine's own code, over the checker's
//! atomics (`crate::atomics`): the close of a run (`close_run`), the outcome kept
//! (`KeptOutcome`, its three words) and the order in which a worker reads a measure before it
//! closes it (`epoch_to_close`). What each protocol did before is a reconstruction, written
//! here and named so, kept to show the checker finds its fault.
//!
//! The count of closed runs: the worker that ends run `g` moves the generation, takes the run
//! armed after it, frees the slot, then moves the count of closed runs to `g + 1`. Freed, the
//! slot may take run `g + 1` at once, which another worker may end before the first one moved
//! the count: moved by `fetch_max`, the count never goes back, and the wait of `g + 1` always
//! ends; stored (before), it can go back to `g + 1` after `g + 2`, and the wait of `g + 1`
//! never ends.
//!
//! The outcome kept (amendment 18 point 3): atomic words under a count of sequence — odd while
//! written, read again when a write passed. The worker that ends a run never waits, and an
//! outcome is never lost to a reader held off its core. The protocol before — two places by
//! parity, a writer that gives up when a reader of the run before the one before holds its
//! place — loses it.
//!
//! The start reads the measure it launches (review 3 of L3, point 7): it says so, then
//! publishes the measure; a worker reads the measure, then whether the start reads it, and
//! never closes it then. Read in the other order (before), a worker may close it under the
//! start.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::thread;

use super::run::{RunWords, close_run, fail_refused};
use super::table::{KeptOutcome, OutcomeWords};
use crate::atomics::Explored;
use crate::participant::{NO_MEASURE, epoch_to_close};

/// The mark of the run armed after run 0.
const ARMED_AFTER: u64 = 5;

/// The state of a run of a slot, as the close reads and writes it.
struct Slot {
    generation: AtomicU64,
    after: AtomicU64,
    busy: AtomicBool,
    closed: AtomicU64,
    failure: AtomicU64,
    /// Whether the run closes as the engine does; else as before.
    engine: bool,
}

impl Slot {
    /// Ends the run in flight: the run armed after it, by its mark.
    fn end(&self) -> u64 {
        if self.engine {
            return close_run(&RunWords::<Explored> {
                generation: &self.generation,
                after: &self.after,
                busy: &self.busy,
                closed: &self.closed,
                failure: &self.failure,
            });
        }
        // Reconstruction of before: the count of closed runs stored.
        let closing = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let after = self.after.swap(0, Ordering::SeqCst);
        self.busy.store(false, Ordering::Release);
        self.closed.store(closing, Ordering::SeqCst);
        after
    }
}

/// Run 0, with a run armed after it, ends on one worker; the host starts run 1 as soon as the
/// slot is free, and another worker ends it.
fn two_closes(engine: bool) {
    let slot = Arc::new(Slot {
        generation: AtomicU64::new(0),
        after: AtomicU64::new(ARMED_AFTER),
        busy: AtomicBool::new(true),
        closed: AtomicU64::new(0),
        failure: AtomicU64::new(0),
        engine,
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
    let second = slot.end();
    let Ok(first) = first.join() else {
        panic!("the first close failed");
    };
    assert_eq!(
        (first, second),
        (ARMED_AFTER, 0),
        "the run armed after run 0 was not started once"
    );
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
#[should_panic(expected = "the count of closed runs went back")]
fn graph_close_count_stored_is_found() {
    super::model::checker().check(|| two_closes(false));
}

/// The words of the outcomes of runs 0, 1 and 2: each of the three words differs from run to
/// run.
const WORDS: [OutcomeWords; 3] = [
    OutcomeWords::ended(10, 1),
    OutcomeWords::failed(11, 21),
    OutcomeWords::ended(12, 3),
];

/// The words of run `generation`.
fn words_of(generation: u64) -> OutcomeWords {
    WORDS
        .get(usize::try_from(generation).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or(OutcomeWords::DONE)
}

/// How the outcome of a slot is kept and read: as the engine does, or in the two places of
/// before.
trait KeepsOutcome: Send + Sync + 'static {
    /// The worker that ends run `generation` keeps its words.
    fn keep(&self, generation: u64);
    /// The host reads the words of run `generation`, or `None` (`Done`) when a later run's
    /// are kept.
    fn read(&self, generation: u64) -> Option<OutcomeWords>;
}

impl KeepsOutcome for KeptOutcome<Explored> {
    fn keep(&self, generation: u64) {
        self.write(generation, words_of(generation));
    }

    fn read(&self, generation: u64) -> Option<OutcomeWords> {
        let (kept, words) = KeptOutcome::read(self);
        (kept == generation).then_some(words)
    }
}

/// Run 0 ended; a host still reads it while the worker ends runs 1 and 2: it reads the words of
/// run 0 whole, or `Done`, never another run's nor a mix; and the words of run 2 are kept.
fn old_reader(kept: impl KeepsOutcome) {
    let kept = Arc::new(kept);
    kept.keep(0);
    let writer = {
        let kept = Arc::clone(&kept);
        thread::spawn(move || {
            kept.keep(1);
            kept.keep(2);
        })
    };
    let read = kept.read(0);
    assert!(writer.join().is_ok());
    assert!(
        read.is_none_or(|words| words == words_of(0)),
        "the host read words that are not run 0's: {read:?}"
    );
    assert_eq!(
        kept.read(2),
        Some(words_of(2)),
        "the outcome of run 2 was lost"
    );
}

/// The outcome under a count of sequence: never lost, read whole, the writer never waits.
#[test]
fn graph_outcome_sequenced_never_lost() {
    super::model::checker().check(|| old_reader(KeptOutcome::<Explored>::new()));
}

/// The two places of before: an old reader makes the writer give the outcome up, and the
/// checker finds it.
#[test]
#[should_panic(expected = "the outcome of run 2 was lost")]
fn graph_outcome_two_places_lose_it_is_found() {
    super::model::checker().check(|| {
        old_reader(Kept {
            places: [Place::new(), Place::new()],
        });
    });
}

/// What the start and a worker share about the measure at start.
struct Measure {
    start_reads: AtomicBool,
    epoch: AtomicU64,
    closed_by_worker: AtomicBool,
}

/// The start says it reads the measure, then publishes it; a worker late on the window tries
/// to close it — by the engine's order, or by the order of before.
fn worker_late(engine: bool) {
    let measure = Arc::new(Measure {
        start_reads: AtomicBool::new(false),
        epoch: AtomicU64::new(NO_MEASURE),
        closed_by_worker: AtomicBool::new(false),
    });
    let worker = {
        let measure = Arc::clone(&measure);
        thread::spawn(move || {
            let closes = if engine {
                epoch_to_close::<Explored>(&measure.epoch, &measure.start_reads).is_some()
            } else {
                // Reconstruction of before: the flag read first, then the epoch.
                let reads = measure.start_reads.load(Ordering::Acquire);
                measure.epoch.load(Ordering::Acquire) != NO_MEASURE && !reads
            };
            if closes {
                measure.closed_by_worker.store(true, Ordering::Release);
            }
        })
    };
    // The start, as the scheduler does it: it says it reads, then launches the measure.
    measure.start_reads.store(true, Ordering::Release);
    measure.epoch.store(NO_MEASURE + 1, Ordering::Release);
    assert!(worker.join().is_ok());
    assert!(
        !measure.closed_by_worker.load(Ordering::Acquire),
        "a worker closed the measure the start reads"
    );
}

/// The engine's order: a worker that sees the measure sees that the start reads it.
#[test]
fn graph_measure_read_by_the_start_is_left_alone() {
    super::model::checker().check(|| worker_late(true));
}

/// The flag first: a worker may read it before the start sets it, then see the measure; the
/// checker finds it.
#[test]
#[should_panic(expected = "a worker closed the measure the start reads")]
fn graph_measure_flag_read_first_is_found() {
    super::model::checker().check(|| worker_late(false));
}

/// No node named.
const NO_NODE: u32 = u32::MAX;

/// The words of the run of a slot, for a run armed and refused at its start.
struct Refused {
    generation: AtomicU64,
    after: AtomicU64,
    busy: AtomicBool,
    closed: AtomicU64,
    failure: AtomicU64,
    outcome: KeptOutcome<Explored>,
    /// Whether the refusal is written as the engine does; else as before.
    engine: bool,
}

impl Refused {
    fn words(&self) -> RunWords<'_, Explored> {
        RunWords {
            generation: &self.generation,
            after: &self.after,
            busy: &self.busy,
            closed: &self.closed,
            failure: &self.failure,
        }
    }

    /// The run armed, refused at its start: failed at once, then closed.
    fn fail(&self) {
        let words = OutcomeWords::failed(NO_NODE, 21);
        if self.engine {
            let _ = fail_refused(&self.words(), &self.outcome, words);
            return;
        }
        // Reconstruction of before: the slot closed, then the fault written.
        let generation = self.generation.load(Ordering::Acquire);
        let _ = close_run(&self.words());
        self.failure.store(1 << 32, Ordering::Release);
        self.outcome.write(generation, words);
    }
}

/// A run armed after another is refused at its start, which kept its slot; the host launches a
/// run on the same slot meanwhile: refused while the slot is kept, and once it starts, its run
/// never finds the fault of the run refused, nor is it seen ended (amendment 18 point 4).
fn launch_during_refusal(engine: bool) {
    let slot = Arc::new(Refused {
        generation: AtomicU64::new(0),
        after: AtomicU64::new(0),
        busy: AtomicBool::new(true),
        closed: AtomicU64::new(0),
        failure: AtomicU64::new(0),
        outcome: KeptOutcome::new(),
        engine,
    });
    let refusal = {
        let slot = Arc::clone(&slot);
        thread::spawn(move || slot.fail())
    };
    // The host launches, as `start` does: the slot taken, the fault of the run cleared, its
    // ticket read.
    let launched = slot
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    let ticket = launched.then(|| {
        slot.failure.store(0, Ordering::Relaxed);
        slot.generation.load(Ordering::Acquire)
    });
    assert!(refusal.join().is_ok());
    if let Some(ticket) = ticket {
        assert_eq!(
            slot.failure.load(Ordering::Acquire),
            0,
            "the run launched found the fault of the run refused"
        );
        assert!(
            slot.closed.load(Ordering::SeqCst) <= ticket,
            "the run launched is seen ended"
        );
    }
}

/// The fault, the outcome and the close written before the slot is free: a launch meanwhile
/// waits or starts clean.
#[test]
fn graph_armed_refusal_frees_its_slot_last() {
    super::model::checker().check(|| launch_during_refusal(true));
}

/// Freed first, the slot takes a launch whose run then finds the fault of the run refused; the
/// checker finds it.
#[test]
#[should_panic(expected = "the run launched found the fault of the run refused")]
fn graph_armed_refusal_freed_first_is_found() {
    super::model::checker().check(|| launch_during_refusal(false));
}

/// Reconstruction of before: a flag of borrow, as the cell of before: 0 free, `WRITING`
/// written, else the readers.
const WRITING: u32 = u32::MAX;

/// Reconstruction of before: a place of outcome, its flag, the generation it keeps and the
/// words, by the run they are of.
struct Place {
    flag: AtomicU32,
    generation: AtomicU64,
    words_of: AtomicU64,
}

impl Place {
    fn new() -> Self {
        Self {
            flag: AtomicU32::new(0),
            generation: AtomicU64::new(u64::MAX),
            words_of: AtomicU64::new(u64::MAX),
        }
    }
}

/// Reconstruction of before: the two places of a slot.
struct Kept {
    places: [Place; 2],
}

impl KeepsOutcome for Kept {
    /// The worker that ends run `generation` keeps its words once, and gives them up when a
    /// reader holds the place.
    fn keep(&self, generation: u64) {
        let place = &self.places[usize::from(generation & 1 == 1)];
        if place
            .flag
            .compare_exchange(0, WRITING, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            place.generation.store(generation, Ordering::Relaxed);
            place.words_of.store(generation, Ordering::Relaxed);
            place.flag.store(0, Ordering::Release);
        }
    }

    fn read(&self, generation: u64) -> Option<OutcomeWords> {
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
                    .then(|| words_of(place.words_of.load(Ordering::Relaxed)));
                place.flag.fetch_sub(1, Ordering::Release);
                return kept;
            }
            thread::yield_now();
        }
    }
}
