//! The wake of the idle loop under the model checker (`loom`): the functions the engine runs,
//! called on the checker's atomics, every interleaving explored.
//!
//! What is modelled is the word of state alone, with the generation and the place of the
//! waker beside it: the place is a slot behind the checker's lock, which, as the engine's
//! bounded queue, gives one total order to its takes and its puts. The pairing between the
//! word and the marks of the rings (a store, a full barrier, a load of the other address, on
//! both sides) is left out: the checker treats sequentially consistent operations as
//! acquire-release, and would report that pairing broken when it holds. What these models
//! prove holds on the word: a rest whose armed mark a writer took is answered by a wake that
//! comes after the take; the waker is always given back; a wake racing the end of a hold never
//! keeps the next hold's waker from its place. Two twins, each with one fault, are expected to
//! fail: a writer that raises no "missed" mark, and a loop that arms by a store.

use core::cell::Cell;
use std::sync::{Arc as StdArc, PoisonError};
use std::task::{Wake, Waker};

use loom::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering, fence};
use loom::sync::{Arc, Mutex};

use super::{
    IdleWakeParts, PlacedWaker, WAKE_ARMED, WAKE_MISSED, WAKER_OUT, arm, disarm, let_go,
    place_waker, put_back, take_wake, wake_taken,
};

/// The switches where a thread could have gone on that the checker tries, at the least: the
/// race of a wake against the end of a hold takes three (the writer between its look at the
/// generation and its put, the stop between its take and the next hold's put).
const PREEMPTIONS: usize = 3;

/// The switches the race of one put back against two ends of holds takes.
const PREEMPTIONS_OF_TWO_STOPS: usize = 5;

/// The checker: `PREEMPTIONS` switches where a thread could have gone on, or more when
/// `LOOM_MAX_PREEMPTIONS` asks it.
fn checker() -> loom::model::Builder {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = Some(
        model
            .preemption_bound
            .map_or(PREEMPTIONS, |asked| asked.max(PREEMPTIONS)),
    );
    model
}

/// The parts of the wake, on the checker's atomics.
struct ModelParts {
    word: AtomicU8,
    generation: AtomicU64,
    place: Mutex<Option<PlacedWaker>>,
}

impl ModelParts {
    fn new() -> Self {
        Self {
            word: AtomicU8::new(0),
            generation: AtomicU64::new(0),
            place: Mutex::new(None),
        }
    }
}

impl IdleWakeParts for ModelParts {
    fn full_fence(&self) {
        fence(Ordering::SeqCst);
    }
    fn load_word(&self, order: Ordering) -> u8 {
        self.word.load(order)
    }
    fn exchange_word(
        &self,
        current: u8,
        new: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8> {
        self.word
            .compare_exchange_weak(current, new, success, failure)
    }
    fn generation(&self, order: Ordering) -> u64 {
        self.generation.load(order)
    }
    fn advance_generation(&self, order: Ordering) {
        self.generation.fetch_add(1, order);
    }
    fn take_waker(&self) -> Option<PlacedWaker> {
        self.place
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
    fn put_waker(&self, placed: PlacedWaker) -> Result<(), PlacedWaker> {
        let mut place = self.place.lock().unwrap_or_else(PoisonError::into_inner);
        if place.is_some() {
            return Err(placed);
        }
        *place = Some(placed);
        Ok(())
    }
}

/// The loop, as its waker sees it: its wakes, and the rest it was in at its latest wake.
struct ModelLoop {
    /// The rest the loop is in, moved on before each arming, after its last look.
    rest: AtomicUsize,
    /// The highest rest a wake found.
    woken_in: AtomicUsize,
    /// The wakes.
    wakes: AtomicUsize,
}

impl ModelLoop {
    fn new() -> StdArc<Self> {
        StdArc::new(Self {
            rest: AtomicUsize::new(0),
            woken_in: AtomicUsize::new(0),
            wakes: AtomicUsize::new(0),
        })
    }

    /// A rest begins: the loop looked for the last time, and arms, by `arming`.
    fn rest<P: IdleWakeParts>(&self, parts: &P, arming: fn(&P)) {
        self.rest.fetch_add(1, Ordering::SeqCst);
        arming(parts);
    }

    fn wakes(&self) -> usize {
        self.wakes.load(Ordering::SeqCst)
    }
}

impl Wake for ModelLoop {
    fn wake(self: StdArc<Self>) {
        self.wake_by_ref();
    }
    fn wake_by_ref(self: &StdArc<Self>) {
        self.wakes.fetch_add(1, Ordering::SeqCst);
        // A read-modify-write: it reads the latest rest, never an older one.
        let rest = self.rest.fetch_add(0, Ordering::SeqCst);
        self.woken_in.fetch_max(rest, Ordering::SeqCst);
    }
}

/// A writer whose record made its ring non-empty, `writes` times: as `publish` does.
fn writer<P: IdleWakeParts + Send + Sync + 'static>(
    parts: &Arc<P>,
    writes: usize,
) -> loom::thread::JoinHandle<()> {
    let parts = Arc::clone(parts);
    loom::thread::spawn(move || {
        for _ in 0..writes {
            if take_wake(&*parts) {
                wake_taken(&*parts);
            }
        }
    })
}

/// Two writers and the loop, on `parts`, the loop arming by `arming`. The loop rests, runs a
/// batch (it disarms), and rests again, woken or not; the waker of the first writer may be out
/// across the whole batch. At the end, the last rest is still armed, or a writer took it and a
/// wake came after: never a rest taken and left asleep. And the waker is back in its place,
/// the word free of a writer.
fn no_wake_is_lost_on<P: IdleWakeParts + Send + Sync + 'static>(parts: fn() -> P, arming: fn(&P)) {
    checker().check(move || {
        let parts = Arc::new(parts());
        let resting = ModelLoop::new();
        place_waker(&*parts, 0, Waker::from(StdArc::clone(&resting)));
        resting.rest(&*parts, arming);
        let writers = [writer(&parts, 1), writer(&parts, 1)];
        disarm(&*parts);
        resting.rest(&*parts, arming);
        for writer in writers {
            assert!(writer.join().is_ok());
        }
        let word = parts.load_word(Ordering::SeqCst);
        assert_eq!(
            word & (WAKER_OUT | WAKE_MISSED),
            0,
            "the waker never given back"
        );
        if word & WAKE_ARMED == 0 {
            assert_eq!(
                resting.woken_in.load(Ordering::SeqCst),
                2,
                "a rest taken by a writer and never woken"
            );
        }
        assert!(parts.take_waker().is_some(), "the waker left its place");
    });
}

/// The functions of the journal: no wake is lost.
#[test]
fn no_wake_is_lost_while_the_waker_is_out() {
    no_wake_is_lost_on(ModelParts::new, arm);
}

/// The parts of a writer that finds the waker out and leaves, raising no "missed" mark: the
/// shape the word of state replaced.
struct MissedNeverRaised(ModelParts);

impl IdleWakeParts for MissedNeverRaised {
    fn full_fence(&self) {
        self.0.full_fence();
    }
    fn load_word(&self, order: Ordering) -> u8 {
        self.0.load_word(order)
    }
    fn exchange_word(
        &self,
        current: u8,
        new: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8> {
        self.0
            .exchange_word(current, new & !WAKE_MISSED, success, failure)
    }
    fn generation(&self, order: Ordering) -> u64 {
        self.0.generation(order)
    }
    fn advance_generation(&self, order: Ordering) {
        self.0.advance_generation(order);
    }
    fn take_waker(&self) -> Option<PlacedWaker> {
        self.0.take_waker()
    }
    fn put_waker(&self, placed: PlacedWaker) -> Result<(), PlacedWaker> {
        self.0.put_waker(placed)
    }
}

/// The twin of the model, a writer that finds the waker out raising no "missed" mark: the
/// checker finds the rest it took left asleep, the interleaving the mark closes.
#[test]
#[should_panic(expected = "a rest taken by a writer and never woken")]
fn a_writer_that_raises_no_missed_mark_loses_a_wake() {
    no_wake_is_lost_on(|| MissedNeverRaised(ModelParts::new()), arm);
}

/// An arming that stores the armed mark over the word instead of exchanging it: it wipes the
/// mark of a writer that holds the waker.
fn arm_by_a_store(parts: &ModelParts) {
    parts.word.store(WAKE_ARMED, Ordering::Release);
    fence(Ordering::SeqCst);
}

/// The twin of the model, the loop arming by a store: the word no longer changes only by
/// exchanges, a second writer finds the place empty without knowing the waker is out, and the
/// checker finds the rest it took left asleep.
#[test]
#[should_panic(expected = "a rest taken by a writer and never woken")]
fn an_arming_by_a_store_loses_a_wake() {
    no_wake_is_lost_on(ModelParts::new, arm_by_a_store);
}

/// Two writers that each write twice, over one rest, then over two: the loop is never woken
/// more often than it rested, so no writer wakes it more than twice in a rest, and none waits
/// for another.
#[test]
fn a_writer_wakes_at_most_twice_per_rest() {
    for rests in 1..=2 {
        checker().check(move || {
            let parts = Arc::new(ModelParts::new());
            let resting = ModelLoop::new();
            place_waker(&*parts, 0, Waker::from(StdArc::clone(&resting)));
            resting.rest(&*parts, arm);
            let writers = [writer(&parts, 2), writer(&parts, 2)];
            for _ in 1..rests {
                disarm(&*parts);
                resting.rest(&*parts, arm);
            }
            for writer in writers {
                assert!(writer.join().is_ok());
            }
            assert!(
                resting.wakes() <= rests,
                "{} wakes in {rests} rests",
                resting.wakes()
            );
            // A rest left armed may have woken nobody; the last one taken was answered.
            if parts.load_word(Ordering::SeqCst) & WAKE_ARMED == 0 {
                assert!(resting.wakes() >= 1, "the last rest taken and never woken");
            }
        });
    }
}

/// A writer wakes the loop of a hold while that hold is let go and the next hold gives its
/// waker: whatever the interleaving, the next hold's waker ends in its place, alone, and the
/// next rest wakes the next loop. A waker of the hold let go, put back in the race, is dropped.
#[test]
fn a_wake_racing_the_stop_never_blocks_the_next_host() {
    checker().check(|| {
        let parts = Arc::new(ModelParts::new());
        let first = ModelLoop::new();
        let next = ModelLoop::new();
        place_waker(&*parts, 0, Waker::from(StdArc::clone(&first)));
        first.rest(&*parts, arm);
        let racing = writer(&parts, 1);
        // The stop of the first host, then the start of the next: its hold, then its waker.
        let_go(&*parts);
        let generation = parts.generation(Ordering::SeqCst);
        place_waker(&*parts, generation, Waker::from(StdArc::clone(&next)));
        assert!(racing.join().is_ok());
        assert_eq!(parts.load_word(Ordering::SeqCst) & WAKER_OUT, 0);
        match parts.take_waker() {
            Some((placed, waker)) => {
                assert_eq!(placed, generation, "a waker of a hold let go in the place");
                assert!(
                    parts.put_waker((placed, waker)).is_ok(),
                    "the place has one slot"
                );
            }
            None => panic!("the next hold's waker is not in its place"),
        }
        // The next rest of the next loop: a record wakes it.
        next.rest(&*parts, arm);
        let wakes = next.wakes();
        assert!(take_wake(&*parts));
        wake_taken(&*parts);
        assert_eq!(next.wakes(), wakes + 1, "the next loop is not woken");
    });
}

/// A writer wakes the loop of a hold while that hold is let go, and no hold comes after:
/// whatever the interleaving, no waker of the hold let go stays in its place.
#[test]
fn a_wake_racing_the_stop_leaves_no_waker_of_the_hold_let_go() {
    checker().check(|| {
        let parts = Arc::new(ModelParts::new());
        let first = ModelLoop::new();
        place_waker(&*parts, 0, Waker::from(StdArc::clone(&first)));
        first.rest(&*parts, arm);
        let racing = writer(&parts, 1);
        let_go(&*parts);
        assert!(racing.join().is_ok());
        assert!(
            parts.take_waker().is_none(),
            "a waker of the hold let go is kept in its place"
        );
    });
}

/// A writer puts a waker back while its hold is let go, and the next hold, its waker given, is
/// let go in its turn: whatever the interleaving, no waker stays in the place. The race takes
/// more switches than the others: the writer is crossed at each of its two puts.
#[test]
fn two_stops_racing_a_put_back_leave_no_waker() {
    let mut model = checker();
    model.preemption_bound = model
        .preemption_bound
        .map(|asked| asked.max(PREEMPTIONS_OF_TWO_STOPS));
    model.check(|| {
        let parts = Arc::new(ModelParts::new());
        let first = Waker::from(ModelLoop::new());
        let racing = {
            let parts = Arc::clone(&parts);
            loom::thread::spawn(move || put_back(&*parts, (0, first)))
        };
        let_go(&*parts);
        let generation = parts.generation(Ordering::SeqCst);
        place_waker(&*parts, generation, Waker::from(ModelLoop::new()));
        let_go(&*parts);
        assert!(racing.join().is_ok());
        assert!(
            parts.take_waker().is_none(),
            "a waker of a hold let go is kept in its place"
        );
    });
}

/// The atomic accesses of the parts, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Accesses {
    fences: u32,
    loads: u32,
    exchanges: u32,
    generations: u32,
    places: u32,
}

/// The parts, their accesses counted.
struct CountedParts {
    parts: ModelParts,
    accesses: Cell<Accesses>,
}

impl CountedParts {
    fn count(&self, access: impl FnOnce(&mut Accesses)) {
        let mut accesses = self.accesses.get();
        access(&mut accesses);
        self.accesses.set(accesses);
    }
}

impl IdleWakeParts for CountedParts {
    fn full_fence(&self) {
        self.count(|counted| counted.fences += 1);
        self.parts.full_fence();
    }
    fn load_word(&self, order: Ordering) -> u8 {
        self.count(|counted| counted.loads += 1);
        self.parts.load_word(order)
    }
    fn exchange_word(
        &self,
        current: u8,
        new: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8> {
        self.count(|counted| counted.exchanges += 1);
        self.parts.exchange_word(current, new, success, failure)
    }
    fn generation(&self, order: Ordering) -> u64 {
        self.count(|counted| counted.generations += 1);
        self.parts.generation(order)
    }
    fn advance_generation(&self, order: Ordering) {
        self.count(|counted| counted.generations += 1);
        self.parts.advance_generation(order);
    }
    fn take_waker(&self) -> Option<PlacedWaker> {
        self.count(|counted| counted.places += 1);
        self.parts.take_waker()
    }
    fn put_waker(&self, placed: PlacedWaker) -> Result<(), PlacedWaker> {
        self.count(|counted| counted.places += 1);
        self.parts.put_waker(placed)
    }
}

/// A record kept while the loop runs, the wake not armed: the barrier and one relaxed load of
/// the word, as before the waker followed the host; nothing of the generation nor of the
/// place. A batch that the journal did not wake disarms by one load.
#[test]
fn journal_write_path_is_unchanged() {
    loom::model(|| {
        let counted = CountedParts {
            parts: ModelParts::new(),
            accesses: Cell::new(Accesses::default()),
        };
        assert!(!take_wake(&counted));
        assert_eq!(
            counted.accesses.get(),
            Accesses {
                fences: 1,
                loads: 1,
                ..Accesses::default()
            }
        );
        counted.accesses.set(Accesses::default());
        disarm(&counted);
        assert_eq!(
            counted.accesses.get(),
            Accesses {
                loads: 1,
                ..Accesses::default()
            }
        );
    });
}
