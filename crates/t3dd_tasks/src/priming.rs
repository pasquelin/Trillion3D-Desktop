//! The priming tasks (§3.11): a task of preparation a module enlists once, played once and only
//! once on each thread that runs tasks, never inside the run of an image — what a thread must
//! have done once before it enters its steady state, and that would allocate in an image
//! otherwise.
//!
//! The table is a fixed row of cases, made at start (`task.priming.max_entries`). The word of a
//! case holds the number of its enlistment and its phase, each change of phase a
//! compare-and-swap on the whole word; nothing writes the content of a case while it is live.
//! The enlisters follow each other under a lock of their own, held for a few writes, so that
//! the numbers are published in order; no worker ever takes it.
//!
//! A request travels in the word of the departure of each place, which the loop of a worker
//! reads once per turn already: a task pays nothing for it. A worker plays at its birth, after
//! a task that was not of an image, or at its rest; an attached thread at its attach and at
//! the entry of its waits and pumps. A thread plays the cases in the order of their numbers,
//! and stops at the first live case it cannot read: it asks itself again and keeps the number
//! before it, so that no case is skipped in silence nor played twice.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use atomic_refcell::AtomicRefCell;
use t3dd_base::{ErrorCode, ModuleName, NanoDuration};

use crate::atomics::{
    AtomicWord, Atomics, Backoff, CountingWord, Hardware, generation_of, phase_of, word,
};
use crate::commands::MOST_PARTICIPANT_PLACES;
use crate::diagnostics::wide;
use crate::fixed::TaskPayload;
use crate::participant::{
    LEAVING, Occupant, ParticipantIndex, ParticipantSlot, Scheduler, Shared, TaskError,
    ask_priming_in, codes, copy_cell, departure_of, lock, priming_asked, put_cell, read_cell,
    take_priming_request_in, unpark_participant,
};

/// What a priming task runs: a name, for the diagnostics, and a compiled function, given the
/// payload enlisted. It never waits and never blocks: it runs once on each thread that runs
/// tasks, off the image, and what it makes on that thread belongs to the module that enlists
/// it. A fault it gives, or a panic, is told and withdraws the enlistment; the thread goes on.
pub struct PrimingKind {
    /// The name of the task.
    pub name: &'static str,
    /// The function run, with the payload enlisted.
    pub run: fn(TaskPayload) -> Result<(), ErrorCode>,
}

/// A priming task to enlist.
#[derive(Clone, Copy)]
pub struct PrimingSpec {
    /// What runs.
    pub kind: &'static PrimingKind,
    /// With what.
    pub payload: TaskPayload,
    /// The module it belongs to.
    pub module: ModuleName,
}

/// Where an enlistment is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PrimingState {
    /// Some thread that is counted has not played it yet: `played` of the `awaited` have. The
    /// workers are counted, those that decided to leave left out; with no worker, the attached
    /// threads that run tasks. No longer in the table (the scheduler stopped): nobody is
    /// awaited, and it is played nowhere any more.
    Pending {
        /// The threads counted that played it.
        played: u32,
        /// The threads counted.
        awaited: u32,
    },
    /// Every thread counted played it: any work posted after this reading is taken by a
    /// thread that played it, the threads born later playing it before their first task.
    Played,
    /// It gave a fault, or panicked, and was withdrawn at once: no thread plays it any more.
    /// The first fault is kept.
    Failed {
        /// The code it gave; `task.priming_panicked` for a panic.
        code: ErrorCode,
        /// The participant it failed on.
        participant: ParticipantIndex,
        /// Whether it panicked.
        panicked: bool,
    },
}

/// An enlistment: neither `Clone` nor `Copy`. Dropped, it is withdrawn: no thread plays it from
/// then on, not even one born after; a thread that plays it at that moment ends it. A module
/// keeps it in its state of run, so that it goes with the module. It holds the scheduler
/// weakly: dropped after the scheduler, it does nothing.
pub struct Priming {
    shared: Weak<Shared>,
    case: usize,
    number: u64,
}

impl Priming {
    /// Where it is (`PrimingState`), read off the image: three atomic reads per place of
    /// worker. It never waits for a thread to play it.
    pub fn state(&self) -> PrimingState {
        match self.shared.upgrade() {
            Some(shared) => state_of(&shared, self.case, self.number),
            None => NOT_IN_TABLE,
        }
    }

    /// Withdraws it, as dropping it does.
    pub fn withdraw(self) {
        drop(self);
    }

    /// Tests only: where it is in the table of `shared`, read whether or not the scheduler
    /// still holds that state.
    #[cfg(test)]
    pub(crate) fn state_in(&self, shared: &Shared) -> PrimingState {
        state_of(shared, self.case, self.number)
    }
}

impl Drop for Priming {
    fn drop(&mut self) {
        if let Some(shared) = self.shared.upgrade() {
            retire(&shared.priming, self.case, self.number);
        }
    }
}

/// The state of an enlistment no longer in the table.
pub(crate) const NOT_IN_TABLE: PrimingState = PrimingState::Pending {
    played: 0,
    awaited: 0,
};

impl Scheduler {
    /// Enlists a priming task (§3.11): off the image — a preparation, a thread of the module,
    /// the facade — never from a step. It waits for no thread to play it: only for another
    /// enlistment under way, a few writes. Every worker is woken once, and plays it at its rest.
    ///
    /// # Errors
    ///
    /// `task.priming_table_full` when every case of `task.priming.max_entries` is taken, or
    /// that setting is 0; `task.stopping`.
    pub fn enlist_priming(&self, spec: PrimingSpec) -> Result<Priming, TaskError> {
        enlist(&self.shared, spec)
    }
}

// ----- the word of a case ---------------------------------------------------------------

/// Fixed (structure): a case free.
const FREE: u64 = 0;
/// Fixed (structure): a case taken by an enlister, its content being written.
const WRITING: u64 = 1;
/// Fixed (structure): an enlistment published: played by the threads.
const LIVE: u64 = 2;
/// Fixed (structure): an enlistment whose task failed, its fault being written.
const FAILING: u64 = 3;
/// Fixed (structure): an enlistment whose task failed: played by nobody, freed when withdrawn.
pub(crate) const FAILED: u64 = 4;

/// Fixed (format): the low bits of the longest play of a case that hold its participant; above
/// them, the mark of a play longer than the budget written to the journal; above it, the
/// duration, in nanoseconds. The participants stay far below (`task.max_participants` and
/// `task.attached_participants_max` at their highest).
const LONGEST_PLACE_BITS: u32 = 16;
/// The mask of the participant in the longest play of a case.
const LONGEST_PLACE_MASK: u64 = (1 << LONGEST_PLACE_BITS) - 1;

// Every place of participant the settings admit holds in the bits of the participant of the
// longest play.
const _: () = assert!(MOST_PARTICIPANT_PLACES <= LONGEST_PLACE_MASK + 1);
/// The mark, in the longest play of a case, of a play longer than the budget written to the
/// journal: once per enlistment, and once more by each such play that ends after its
/// enlistment left the case.
const OVERLONG_SAID: u64 = 1 << LONGEST_PLACE_BITS;
/// Where the duration starts in the longest play of a case.
const LONGEST_NANOS_SHIFT: u32 = LONGEST_PLACE_BITS + 1;

/// Fixed (format): the low bits of the word of the ends told of a case that hold how far they
/// are told; the number of the enlistment is above. Each mark of a number is above every mark
/// of the numbers before it.
const TOLD_BITS: u32 = 2;
/// Fixed (structure): « played everywhere » told.
const TOLD_PLAYED: u64 = 1;
/// Fixed (structure): « played everywhere » told, then a fault kept: its end is to tell.
const TOLD_REOPENED: u64 = 2;
/// Fixed (structure): the last end told — a fault, or a withdrawal.
const TOLD_LAST: u64 = 3;

/// The mark of the ends of the enlistment `number` told as far as `stage`.
const fn told_mark(number: u64, stage: u64) -> u64 {
    (number << TOLD_BITS) | stage
}

/// The words of a case the protocol moves, over the atomics `A`: the hardware's in the engine,
/// the model checker's in its models.
pub(crate) struct CaseWords<A: Atomics = Hardware> {
    /// The number of its enlistment, and its phase.
    word: A::U64,
    /// The longest play of its enlistment, in nanoseconds above, its participant below, and
    /// between them the mark of a play over the budget told: the larger kept, by
    /// compare-and-swap, never for another enlistment.
    longest: A::U64,
    /// How far the ends of its enlistment are told (`told_mark`): played everywhere, then a
    /// fault, or a withdrawal; the larger kept.
    told: A::U64,
}

/// What a reader found in a case.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Look<T> {
    /// Its enlistment is gone, or is no longer live: not to play.
    Gone,
    /// Live, but its content could not be read now: to play at a later look.
    Unreadable,
    /// Live, and read.
    Live(T),
}

impl<A: Atomics> CaseWords<A> {
    pub(crate) fn new() -> Self {
        Self {
            word: A::U64::new(word(0, FREE)),
            longest: A::U64::new(0),
            told: A::U64::new(0),
        }
    }

    /// The word, read.
    #[inline]
    pub(crate) fn seen(&self) -> u64 {
        self.word.load(Ordering::Acquire)
    }

    /// Takes the case for the enlistment `number` when free: whether it did.
    pub(crate) fn claim(&self, number: u64) -> bool {
        let now = self.seen();
        phase_of(now) == FREE
            && self
                .word
                .compare_exchange(
                    now,
                    word(number, WRITING),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
    }

    /// Publishes the case taken, its content written: no longest play yet. A play of the
    /// enlistment the case held before is never noted over this zero: it notes under a read
    /// borrow of the content, which the writing of the content waited out, or it borrows after
    /// that writing and sees the case taken again (`note_under_borrow`). A reading of the list
    /// reads the longest play under the same borrow, the word read again (`each_reading`). The
    /// borrow orders both, so the longest play itself needs no order.
    pub(crate) fn publish(&self, number: u64) {
        self.longest.store(0, Ordering::Relaxed);
        self.word.store(word(number, LIVE), Ordering::Release);
    }

    /// Reads the live enlistment `number`: `copy` gives its content, or nothing when it cannot
    /// be read without waiting; the word is read again after, and the content counts only when
    /// nothing moved.
    pub(crate) fn look<T>(&self, number: u64, copy: impl FnOnce() -> Option<T>) -> Look<T> {
        let seen = self.seen();
        if seen != word(number, LIVE) {
            return Look::Gone;
        }
        let copied = copy();
        if self.seen() != seen {
            return Look::Gone;
        }
        copied.map_or(Look::Unreadable, Look::Live)
    }

    /// The task of the live enlistment `number` failed: its fault written by `write`, while no
    /// reader may take the case for live. Whether this fault is the one kept: never for
    /// another enlistment, never a second fault.
    pub(crate) fn fail(&self, number: u64, write: impl FnOnce()) -> bool {
        if self
            .word
            .compare_exchange(
                word(number, LIVE),
                word(number, FAILING),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            return false;
        }
        write();
        self.word.store(word(number, FAILED), Ordering::Release);
        true
    }

    /// Marks the end « played everywhere » of the enlistment `number` told: whether it was not
    /// yet — the first to mark it gives its count of untold ends back. A fault kept since is
    /// seen by `reopen_if_failed`, or by its failer (`reopen_while_failing`).
    pub(crate) fn tell_played(&self, number: u64) -> bool {
        self.told
            .fetch_max(told_mark(number, TOLD_PLAYED), Ordering::AcqRel)
            < told_mark(number, TOLD_PLAYED)
    }

    /// Marks the last end of the enlistment `number` told — its fault, or its withdrawal:
    /// `None` when it was told already; otherwise whether a count of untold ends is given back,
    /// which is not the case when only « played » was told and no fault reopened it.
    pub(crate) fn tell_last(&self, number: u64) -> Option<bool> {
        let held = self
            .told
            .fetch_max(told_mark(number, TOLD_LAST), Ordering::AcqRel);
        (held < told_mark(number, TOLD_LAST)).then_some(held != told_mark(number, TOLD_PLAYED))
    }

    /// After `tell_played`, a barrier, then the word read: a fault kept since the case was read
    /// live reopens its end, counted in `untold`, so that the fault is told too. Facing
    /// `reopen_while_failing`, one of the two sees the other.
    pub(crate) fn reopen_if_failed(&self, number: u64, untold: &A::U32) {
        A::fence(Ordering::SeqCst);
        if self.seen() != word(number, LIVE) {
            self.reopen(number, untold);
        }
    }

    /// While its fault is written, before the case is seen failed, a barrier: an enlistment told
    /// played already is reopened, counted in `untold`, so that its fault is told too. Who sees
    /// the case failed sees the fault counted.
    pub(crate) fn reopen_while_failing(&self, number: u64, untold: &A::U32) {
        A::fence(Ordering::SeqCst);
        self.reopen(number, untold);
    }

    /// Reopens the end of the enlistment `number` told played only, counted in `untold` before
    /// it can be told: the count given back when another changed the mark meanwhile. The mark
    /// is read first, after the caller's barrier, so that a fault before « played » (the common
    /// case) counts nothing: a read after the barrier pairs with the other side as an exchange
    /// would — whoever does not see the other's write is seen by it, and that other reopens.
    fn reopen(&self, number: u64, untold: &A::U32) {
        if self.told.load(Ordering::Acquire) != told_mark(number, TOLD_PLAYED) {
            return;
        }
        untold.fetch_add(1, Ordering::AcqRel);
        if self
            .told
            .compare_exchange(
                told_mark(number, TOLD_PLAYED),
                told_mark(number, TOLD_REOPENED),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            untold.fetch_sub(1, Ordering::AcqRel);
        }
    }

    /// Whether every end of the enlistment `number` in phase `phase` is told already: its last
    /// one, or « played » while it is still live.
    pub(crate) fn is_told(&self, number: u64, phase: u64) -> bool {
        let told = self.told.load(Ordering::Acquire);
        told >= told_mark(number, TOLD_LAST)
            || (phase == LIVE && told == told_mark(number, TOLD_PLAYED))
    }

    /// Frees the case of the enlistment `number`, live or failed; a fault being written is
    /// waited out (a few writes). Its last end is marked told first. Whether a count of untold
    /// ends is given back.
    pub(crate) fn retire(&self, number: u64) -> bool {
        let untold = self.tell_last(number) == Some(true);
        let mut wait = Backoff::default();
        let mut now = self.seen();
        loop {
            if generation_of(now) != number {
                return untold;
            }
            match phase_of(now) {
                LIVE | FAILED => {
                    match self.word.compare_exchange(
                        now,
                        word(number, FREE),
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    ) {
                        Ok(_) => return untold,
                        Err(seen) => now = seen,
                    }
                }
                FAILING => {
                    A::relax(&mut wait);
                    now = self.seen();
                }
                _ => return untold,
            }
        }
    }

    /// Keeps the play of `nanos` on participant `place` of the enlistment `number` when it is
    /// the longest, and marks a play over the budget (`over`) told: whether this play is to
    /// write to the journal — the first over it, or one over it that ended after its enlistment
    /// left the case, said without a mark. Nothing is kept once the case holds another
    /// enlistment: its word is read between the read of the longest play and its exchange, its
    /// caller holding the content borrowed so that the case is not taken again meanwhile
    /// (`note_under_borrow`).
    pub(crate) fn note_play(&self, number: u64, nanos: u64, place: usize, over: bool) -> bool {
        let this = (nanos.min(u64::MAX >> LONGEST_NANOS_SHIFT) << LONGEST_NANOS_SHIFT)
            | (wide(place) & LONGEST_PLACE_MASK);
        let mut held = self.longest.load(Ordering::Relaxed);
        loop {
            let now = self.seen();
            if generation_of(now) != number || !matches!(phase_of(now), LIVE | FAILING | FAILED) {
                return over;
            }
            let first_over = over && held & OVERLONG_SAID == 0;
            let said = (held & OVERLONG_SAID) | if first_over { OVERLONG_SAID } else { 0 };
            let kept = (held & !OVERLONG_SAID).max(this) | said;
            if kept == held {
                return false;
            }
            match self.longest.compare_exchange_weak(
                held,
                kept,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return first_over,
                Err(seen) => held = seen,
            }
        }
    }

    /// The longest play and its participant, when one ended.
    pub(crate) fn longest(&self) -> Option<(NanoDuration, usize)> {
        let longest = self.longest.load(Ordering::Relaxed) & !OVERLONG_SAID;
        (longest != 0).then(|| {
            (
                NanoDuration(longest >> LONGEST_NANOS_SHIFT),
                usize::try_from(longest & LONGEST_PLACE_MASK).unwrap_or(0),
            )
        })
    }
}

/// The participant of `place` takes its place, on the thread that makes it (a worker's birth,
/// an attach): its number played set back to zero, then `occupy` writes the occupant, a
/// barrier, then the number published read. Facing an enlister — its case published, a
/// barrier, the occupants read — one of the two sees the other: the participant plays the
/// enlistment before its first task, or the enlister asks it to.
pub(crate) fn take_place<A: Atomics>(
    played: &A::U64,
    occupy: impl FnOnce(),
    published: &A::U64,
) -> u64 {
    played.store(0, Ordering::Relaxed);
    occupy();
    placed::<A>(published)
}

/// A participant has taken its place, its number played at zero: a barrier, then the number
/// published read (`take_place`; an attach, whose place is taken by a compare-and-swap).
pub(crate) fn placed<A: Atomics>(published: &A::U64) -> u64 {
    A::fence(Ordering::SeqCst);
    published.load(Ordering::Acquire)
}

/// An enlister asks each participant of `words` to play: a barrier after its number
/// published, then the request posed in the word of each occupant `words` reads — lazily,
/// after the barrier.
pub(crate) fn announce<'a, A: Atomics>(words: impl Iterator<Item = &'a A::U32>) {
    A::fence(Ordering::SeqCst);
    for word in words {
        ask_priming_in::<A>(word);
    }
}

// ----- the table ------------------------------------------------------------------------

/// The fault of a task that failed.
#[derive(Clone, Copy)]
struct Fault {
    code: ErrorCode,
    participant: usize,
    panicked: bool,
}

/// What an enlistment holds.
#[derive(Clone, Copy)]
struct Content {
    kind: &'static PrimingKind,
    payload: TaskPayload,
    module: ModuleName,
    fault: Option<Fault>,
}

/// One case of the table.
struct PrimingCase {
    words: CaseWords,
    /// Written while the case is being written or its fault is, never while it is live.
    content: AtomicRefCell<Option<Content>>,
}

/// The table of the priming tasks.
pub(crate) struct PrimingTable {
    cases: Box<[PrimingCase]>,
    /// The lock of the enlisters, and the last number given: taken by the thread that enlists
    /// only, for a few writes, never by a worker.
    enlisting: Mutex<u64>,
    /// The highest number published: every enlistment up to it is past its writing.
    published: AtomicU64,
    /// The ends of the enlistments the pump of the topics has not told — played everywhere, a
    /// fault, a fault after played — read alone when none. Each end is counted up before it can
    /// be told, a fault after played included, so that a count is never given back before it
    /// was counted; a reopening that finds nothing to reopen gives its own count back, which
    /// leaves it one too high for a moment: one walk of the table, never an end untold.
    untold: AtomicU32,
    /// Tests only: the reads made for priming beyond the word of a departure and the number a
    /// birth or an attach reads.
    #[cfg(test)]
    pub(crate) looks: AtomicU64,
    /// Tests only: the calls out of line the look of a worker made, after a task, with a request
    /// of priming in its word (a look with no task in hand decides only a departure).
    #[cfg(test)]
    pub(crate) asked_calls: AtomicU64,
}

impl PrimingTable {
    /// The table of `max_entries` cases, at start; none at 0.
    pub(crate) fn new(max_entries: u32) -> Self {
        let enlisting = Mutex::new(0);
        // The lock of some systems is made at its first take: taken once here, at start, so
        // that no enlistment allocates.
        drop(lock(&enlisting));
        Self {
            cases: (0..max_entries)
                .map(|_| PrimingCase {
                    words: CaseWords::new(),
                    content: AtomicRefCell::new(None),
                })
                .collect(),
            enlisting,
            published: AtomicU64::new(0),
            untold: AtomicU32::new(0),
            #[cfg(test)]
            looks: AtomicU64::new(0),
            #[cfg(test)]
            asked_calls: AtomicU64::new(0),
        }
    }

    /// The number published.
    #[inline]
    pub(crate) fn published(&self) -> &AtomicU64 {
        &self.published
    }

    /// Tests only: a read made for priming.
    #[inline]
    fn looked(&self) {
        #[cfg(test)]
        self.looks.fetch_add(1, Ordering::Relaxed);
    }
}

/// Whether `occupant` runs tasks: the workers, and the attached threads but the conductor.
#[inline]
fn runs_tasks(occupant: Occupant) -> bool {
    occupant != Occupant::Free
}

/// Enlists `spec` (`Scheduler::enlist_priming`; the opener of a module calls it too).
pub(crate) fn enlist(shared: &Arc<Shared>, spec: PrimingSpec) -> Result<Priming, TaskError> {
    let table = &shared.priming;
    if shared.stopping.load(Ordering::Acquire) {
        return Err(TaskError::Stopping);
    }
    let content = Content {
        kind: spec.kind,
        payload: spec.payload,
        module: spec.module,
        fault: None,
    };
    let (case, number) = {
        let mut last = lock(&table.enlisting);
        if shared.stopping.load(Ordering::Acquire) {
            return Err(TaskError::Stopping);
        }
        let number = *last + 1;
        let case = table
            .cases
            .iter()
            .position(|case| case.words.claim(number))
            .ok_or(TaskError::PrimingTableFull)?;
        let held = &table.cases[case];
        // A reader that copied the case of an enlistment gone may hold it a moment: waited out.
        put_cell(&held.content, Some(content));
        table.untold.fetch_add(1, Ordering::AcqRel);
        held.words.publish(number);
        table.published.store(number, Ordering::Release);
        *last = number;
        (case, number)
    };
    announce::<Hardware>(
        shared
            .slots
            .iter()
            .filter(|slot| runs_tasks(slot.occupant()))
            .map(|slot| &slot.state.departure),
    );
    // Facing the stop — its word written, a barrier, the cases cleared — the barrier above
    // makes one see the other: the stop cleared this case, or the stop is seen here.
    if shared.stopping.load(Ordering::Relaxed) {
        retire(table, case, number);
        return Err(TaskError::Stopping);
    }
    // Each worker and each helper of preparation woken without condition: one asleep plays at its
    // rest and sleeps again; one
    // awake keeps a token, and its next park returns at once.
    for place in 0..shared.worker_places {
        let occupant = shared.slots[place].occupant();
        if occupant.family().is_some() || occupant == Occupant::PreparationHelper {
            unpark_participant(shared, place);
        }
    }
    Ok(Priming {
        shared: Arc::downgrade(shared),
        case,
        number,
    })
}

/// Withdraws the enlistment `number` of `case`.
fn retire(table: &PrimingTable, case: usize, number: u64) {
    if let Some(held) = table.cases.get(case)
        && held.words.retire(number)
    {
        table.untold.fetch_sub(1, Ordering::AcqRel);
    }
}

/// At the stop, after its word and its barrier: every enlistment leaves the table.
pub(crate) fn clear(shared: &Shared) {
    let table = &shared.priming;
    for (at, case) in table.cases.iter().enumerate() {
        let now = case.words.seen();
        if matches!(phase_of(now), LIVE | FAILING | FAILED) {
            retire(table, at, generation_of(now));
        }
    }
}

// ----- the plays ------------------------------------------------------------------------

/// A worker born with `published` read at its birth plays every enlistment up to it, before its
/// first task; an attached thread at its attach.
pub(crate) fn play_born(shared: &Shared, place: usize, published: u64) {
    if published > 0 {
        play_up_to(shared, place, published);
    }
}

/// The participant of `place` plays what it was asked to: its request taken off, the number
/// published read, every live enlistment past the one it played last, in order.
pub(crate) fn play_asked(shared: &Shared, place: usize) {
    let Some(slot) = shared.slots.get(place) else {
        return;
    };
    let _asked = take_priming_request_in::<Hardware>(&slot.state.departure);
    shared.priming.looked();
    let published = shared.priming.published.load(Ordering::Acquire);
    play_up_to(shared, place, published);
}

/// Plays, on participant `place`, the live enlistments numbered past the one it played last and
/// up to `published`, in the order of their numbers, then keeps how far it went. It stops at the
/// first live case it cannot read: it asks itself again, and keeps the number before it.
fn play_up_to(shared: &Shared, place: usize, published: u64) {
    let Some(slot) = shared.slots.get(place) else {
        return;
    };
    let table = &shared.priming;
    let mut done = slot.state.played.load(Ordering::Relaxed);
    while done < published {
        // The case of the smallest number past `done`: at most `task.priming.max_entries`
        // reads, without allocation, on a cold path.
        let mut next: Option<(usize, u64)> = None;
        for (at, case) in table.cases.iter().enumerate() {
            table.looked();
            let now = case.words.seen();
            let number = generation_of(now);
            if phase_of(now) != FREE
                && number > done
                && number <= published
                && next.is_none_or(|(_, least)| number < least)
            {
                next = Some((at, number));
            }
        }
        let Some((at, number)) = next else {
            done = published;
            break;
        };
        let case = &table.cases[at];
        match case.words.look(number, || {
            case.content.try_borrow().ok().and_then(|content| *content)
        }) {
            Look::Gone => done = number,
            Look::Live(content) => {
                play_case(shared, place, at, number, content);
                done = number;
            }
            Look::Unreadable => {
                done = number - 1;
                ask_priming_in::<Hardware>(&slot.state.departure);
                break;
            }
        }
    }
    slot.state.played.store(done, Ordering::Release);
}

/// Notes a play of the enlistment `number` in `case` (`CaseWords::note_play`) under a read
/// borrow of its content, a writer waited out (a few writes): a case taken again writes its
/// content — which waits this borrow out — before it publishes its new enlistment, and a borrow
/// after that write sees the case taken again. So a play is never noted for another enlistment.
fn note_under_borrow(
    case: &PrimingCase,
    number: u64,
    nanos: u64,
    place: usize,
    over: bool,
) -> bool {
    read_cell(&case.content, |_| {
        case.words.note_play(number, nanos, place, over)
    })
}

/// Plays the enlistment `number` of case `at` on participant `place`: its panic caught, its
/// fault kept and told, its duration kept, a play longer than the budget of a batch written to
/// the journal once.
fn play_case(shared: &Shared, place: usize, at: usize, number: u64, content: Content) {
    let case = &shared.priming.cases[at];
    let started = shared.clock.now();
    let (kind, payload) = (content.kind, content.payload);
    let ran = std::panic::catch_unwind(move || (kind.run)(payload));
    let spent = shared.clock.now().saturating_since(started);
    let budget = shared.tunables.batch_budget_ns.load(Ordering::Relaxed);
    if note_under_borrow(case, number, spent.0, place, budget > 0 && spent.0 > budget) {
        t3dd_journal::journal!(
            warn,
            "task",
            "the priming task {} of the module {} took {} on participant {}, longer than the budget of a batch",
            kind.name,
            content.module.0,
            spent,
            place
        );
    }
    let (code, panicked, message) = match &ran {
        Ok(Ok(())) => return,
        Ok(Err(code)) => (*code, false, ""),
        Err(payload) => {
            // The stack the hook kept for the panic is not a node's: let go.
            drop(crate::diagnostics::take_panic_stack());
            (
                codes::PRIMING_PANICKED,
                true,
                t3dd_base::panic_text(payload.as_ref()),
            )
        }
    };
    let fault = Fault {
        code,
        participant: place,
        panicked,
    };
    // The case still holds the content played: nothing writes it while it is live. The readers
    // hold it for one copy, waited out. Told played already, its fault is one end more to tell,
    // counted before the case is seen failed.
    if case.words.fail(number, || {
        put_cell(
            &case.content,
            Some(Content {
                fault: Some(fault),
                ..content
            }),
        );
        case.words
            .reopen_while_failing(number, &shared.priming.untold);
    }) {
        let fault = if panicked {
            TaskError::PrimingPanicked
        } else {
            TaskError::PrimingFailed { code }
        };
        t3dd_journal::journal!(
            error,
            "task",
            "the priming task {} of the module {} failed on participant {} and is withdrawn: {}{}{}",
            kind.name,
            content.module.0,
            place,
            fault.to_string(),
            if panicked { ": " } else { "" },
            message
        );
    }
}

// ----- the readings ---------------------------------------------------------------------

/// The threads counted for the enlistment `number` that played it, and those counted.
fn counts(shared: &Shared, number: u64) -> (u32, u32) {
    let tally = |slots: &[ParticipantSlot]| {
        slots
            .iter()
            .filter(|slot| {
                runs_tasks(slot.occupant())
                    && departure_of(slot.state.departure.load(Ordering::Acquire)) != LEAVING
            })
            .fold((0_u32, 0_u32), |(played, awaited), slot| {
                (
                    played + u32::from(slot.state.played.load(Ordering::Acquire) >= number),
                    awaited + 1,
                )
            })
    };
    let workers = tally(&shared.slots[..shared.worker_places]);
    if workers.1 > 0 {
        return workers;
    }
    tally(&shared.slots[shared.worker_places..])
}

/// The state of the enlistment `number` of case `at`.
fn state_of(shared: &Shared, at: usize, number: u64) -> PrimingState {
    state_counted(shared, at, number).0
}

/// The state of the enlistment `number` of case `at`, with the threads counted that played it
/// and those counted when it is live: one walk of the places.
fn state_counted(shared: &Shared, at: usize, number: u64) -> (PrimingState, u32, u32) {
    let Some(case) = shared.priming.cases.get(at) else {
        return (NOT_IN_TABLE, 0, 0);
    };
    let mut wait = Backoff::default();
    loop {
        let now = case.words.seen();
        if generation_of(now) != number {
            return (NOT_IN_TABLE, 0, 0);
        }
        match phase_of(now) {
            LIVE => {
                let (played, awaited) = counts(shared, number);
                let state = if played == awaited {
                    PrimingState::Played
                } else {
                    PrimingState::Pending { played, awaited }
                };
                return (state, played, awaited);
            }
            // Its fault is being written: a few writes.
            FAILING => wait.snooze(),
            FAILED => {
                let fault = copy_cell(&case.content).and_then(|content| content.fault);
                if case.words.seen() == now {
                    return (fault.map_or(NOT_IN_TABLE, failed), 0, 0);
                }
            }
            _ => return (NOT_IN_TABLE, 0, 0),
        }
    }
}

/// The state of a fault.
fn failed(fault: Fault) -> PrimingState {
    PrimingState::Failed {
        code: fault.code,
        participant: ParticipantIndex(fault.participant),
        panicked: fault.panicked,
    }
}

/// An enlistment as the readings off the image see it.
struct Reading {
    number: u64,
    content: Content,
    state: PrimingState,
    /// The threads counted that played it, and those counted, when it is live.
    played: u32,
    awaited: u32,
    longest: Option<(NanoDuration, usize)>,
}

/// Each enlistment in the table, live or failed, with its state, given to `each`; with
/// `untold_only`, those whose end is told already are passed over before any copy or count.
fn each_reading(shared: &Shared, untold_only: bool, mut each: impl FnMut(&PrimingCase, Reading)) {
    for (at, case) in shared.priming.cases.iter().enumerate() {
        let now = case.words.seen();
        if !matches!(phase_of(now), LIVE | FAILING | FAILED) {
            continue;
        }
        let number = generation_of(now);
        if untold_only && case.words.is_told(number, phase_of(now)) {
            continue;
        }
        // The content and the longest play read under one borrow: the case cannot be taken
        // again meanwhile, and the word read again says it still holds this enlistment.
        let Some((content, longest)) = read_cell(&case.content, |held| {
            let content = (*held)?;
            (generation_of(case.words.seen()) == number).then(|| (content, case.words.longest()))
        }) else {
            continue;
        };
        let (state, played, awaited) = state_counted(shared, at, number);
        if state == NOT_IN_TABLE {
            continue;
        }
        each(
            case,
            Reading {
                number,
                content,
                state,
                played,
                awaited,
                longest,
            },
        );
    }
}

/// The enlistments live, and those not played everywhere yet (`task.status`): the state of each
/// live case, its content never copied.
pub(crate) fn status(shared: &Shared) -> (u32, u32) {
    let mut live = 0;
    let mut pending = 0;
    for (at, case) in shared.priming.cases.iter().enumerate() {
        let now = case.words.seen();
        if phase_of(now) != LIVE {
            continue;
        }
        match state_of(shared, at, generation_of(now)) {
            // Withdrawn while read: neither live nor pending.
            NOT_IN_TABLE => {}
            PrimingState::Played => live += 1,
            PrimingState::Pending { .. } => {
                live += 1;
                pending += 1;
            }
            PrimingState::Failed { .. } => {}
        }
    }
    (live, pending)
}

/// An end the pump of the topics tells.
pub(crate) enum PrimingEnd {
    /// Played everywhere: by `workers` threads.
    Played {
        module: ModuleName,
        task: &'static str,
        number: u64,
        workers: u32,
    },
    /// Failed.
    Failed {
        module: ModuleName,
        task: &'static str,
        number: u64,
        code: ErrorCode,
        participant: usize,
        panicked: bool,
    },
}

/// Gives `tell` each end not told yet, once: the read of a counter when none waits; otherwise
/// a walk of the table, and of the places for each enlistment not told. Off the image.
pub(crate) fn tell_ends(shared: &Shared, mut tell: impl FnMut(PrimingEnd)) {
    let table = &shared.priming;
    if table.untold.load(Ordering::Acquire) == 0 {
        return;
    }
    each_reading(shared, true, |case, reading| {
        let (module, task, number) = (
            reading.content.module,
            reading.content.kind.name,
            reading.number,
        );
        match reading.state {
            PrimingState::Played => {
                if case.words.tell_played(number) {
                    table.untold.fetch_sub(1, Ordering::AcqRel);
                    tell(PrimingEnd::Played {
                        module,
                        task,
                        number,
                        workers: reading.played,
                    });
                    // A fault kept since the reading is told at a later call.
                    case.words.reopen_if_failed(number, &table.untold);
                }
            }
            PrimingState::Failed {
                code,
                participant,
                panicked,
            } => {
                if let Some(counted) = case.words.tell_last(number) {
                    if counted {
                        table.untold.fetch_sub(1, Ordering::AcqRel);
                    }
                    tell(PrimingEnd::Failed {
                        module,
                        task,
                        number,
                        code,
                        participant: participant.0,
                        panicked,
                    });
                }
            }
            PrimingState::Pending { .. } => {}
        }
    });
}

/// An enlistment, as `task.priming.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.priming", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrimingEntry {
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// The name of its task.
    #[reflect(trusted)]
    pub task: String,
    /// Its number, in the order of the enlistments.
    pub number: u64,
    /// `pending`, `played` or `failed`.
    #[reflect(trusted)]
    pub state: String,
    /// The threads counted that played it.
    pub played: u32,
    /// The threads counted.
    pub awaited: u32,
    /// The code of its fault; empty when none.
    #[reflect(trusted)]
    pub fault: String,
    /// The participant it failed on.
    pub fault_participant: Option<u64>,
    /// Whether its fault was a panic.
    pub panicked: bool,
    /// Its longest play, in nanoseconds.
    pub longest_ns: Option<u64>,
    /// The participant of its longest play.
    pub longest_participant: Option<u64>,
}

/// What `task.priming.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.priming_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrimingList {
    /// The enlistments, by their numbers.
    pub primings: Vec<PrimingEntry>,
}

/// `task.priming.list`, read off the image: allocates.
pub(crate) fn primings_of(scheduler: &Scheduler) -> PrimingList {
    let mut primings = Vec::new();
    each_reading(&scheduler.shared, false, |_, reading| {
        let (state, fault) = match reading.state {
            PrimingState::Pending { .. } => ("pending", None),
            PrimingState::Played => ("played", None),
            PrimingState::Failed {
                code,
                participant,
                panicked,
            } => ("failed", Some((code, participant, panicked))),
        };
        primings.push(PrimingEntry {
            module: reading.content.module.0.to_owned(),
            task: reading.content.kind.name.to_owned(),
            number: reading.number,
            state: state.to_owned(),
            played: reading.played,
            awaited: reading.awaited,
            fault: fault.map_or_else(String::new, |(code, _, _)| code.as_str().to_owned()),
            fault_participant: fault.map(|(_, participant, _)| wide(participant.0)),
            panicked: fault.is_some_and(|(_, _, panicked)| panicked),
            longest_ns: reading.longest.map(|(spent, _)| spent.0),
            longest_participant: reading.longest.map(|(_, place)| wide(place)),
        });
    });
    primings.sort_by_key(|entry| entry.number);
    PrimingList { primings }
}

/// What `task.worker.list` shows of the priming of the participant `slot`: the number it
/// played last, and whether a request waits for it.
pub(crate) fn of_participant(slot: &ParticipantSlot) -> (u64, bool) {
    (
        slot.state.played.load(Ordering::Acquire),
        priming_asked(slot.state.departure.load(Ordering::Acquire)),
    )
}
