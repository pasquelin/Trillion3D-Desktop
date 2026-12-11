//! The model of the queue of the switches, explored by the model checker (`loom`): it calls
//! the engine's own code (`switch_queue`), over the checker's atomics; the two queues of ranks
//! are a lock of the checker, which gives one total order to their pushes and pops. What a fault
//! does instead is a reconstruction, written here and named so, kept to show the checker finds
//! it.
//!
//! The host of the model takes every request of its pass, then answers them, the answer apart
//! from the take, as the lists of the host are; it reads the invocation it answers in the place.
//! Each command's wait ends and raises « reader gone »: without it no place comes back. An
//! outcome is a function of its invocation, so that a reader who gets another's is seen.
//!
//! The checks: at each answer, I1 (`a request is never answered twice`); at each outcome read —
//! by a wait (Q-6), at a deadline (Q-7), by a late reader (Q-7, Q-8) —, I7 (`each wait gives the
//! outcome of its request`: its own, or « not found » for a late reader, never another's), and
//! in Q-6, once the game ends, that the wait got one; at each giving back, I8 (`each place comes
//! back once`: a rank never enters a list twice); in Q-8, as the late reader ends, I10 (`a live
//! request is never said not found`); at rest, I3 (`every request has its answer`, the host
//! running or stopped: the queue keeps only places refused by their command), then I8 again,
//! counted on the list of the free places and the places held; at each take by a command and
//! at rest, that the place is one of the commands, never one kept apart (Q-9). Q-8 runs at
//! three switches of the checker, the others at two.
//!
//! An exchange of the command that would compare the state alone, without the use count, has
//! no interleaving here that shows it: a place comes back only once the wait of its command
//! ended, after the command's own exchange, so the place cannot be taken again under it. The
//! count stays: it names the use whose answer and whose « reader gone » decide who gives the
//! place back. Game Q-5 keeps the stop of the host under two commands and one place.

use std::collections::VecDeque;
use std::num::NonZeroUsize;

use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::sync::{Arc, Mutex};
use loom::thread;

use super::{
    Deposit, Flag, HELD_OUTCOME_WORDS, PlaceRead, PlaceState, PlaceUse, PlaceWord, QueueAtomics,
    Ranks, SwitchQueue, Word,
};

/// The atomics of the model checker, and its lock for the queues of ranks.
struct Explored;

impl Word for AtomicU64 {
    fn new(value: u64) -> Self {
        Self::new(value)
    }

    fn load(&self, order: Ordering) -> u64 {
        Self::load(self, order)
    }

    fn store(&self, value: u64, order: Ordering) {
        Self::store(self, value, order);
    }

    fn compare_exchange(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64> {
        Self::compare_exchange(self, current, new, success, failure)
    }
}

impl Flag for AtomicBool {
    fn new(value: bool) -> Self {
        Self::new(value)
    }

    fn load(&self, order: Ordering) -> bool {
        Self::load(self, order)
    }

    fn store(&self, value: bool, order: Ordering) {
        Self::store(self, value, order);
    }
}

/// A queue of ranks under a lock of the checker.
struct LockedRanks(Mutex<VecDeque<u32>>);

impl Ranks for LockedRanks {
    fn with_capacity(capacity: NonZeroUsize) -> Self {
        Self(Mutex::new(VecDeque::with_capacity(capacity.get())))
    }

    fn push(&self, rank: u32) -> Result<(), u32> {
        match self.0.lock() {
            Ok(mut ranks) => {
                // I8 at each giving back: a rank is never in a list twice.
                assert!(
                    !ranks.contains(&rank),
                    "each place comes back once: {rank} is given back twice"
                );
                ranks.push_back(rank);
                Ok(())
            }
            Err(_) => Err(rank),
        }
    }

    fn pop(&self) -> Option<u32> {
        self.0.lock().ok()?.pop_front()
    }
}

impl QueueAtomics for Explored {
    type Word = AtomicU64;
    type Flag = AtomicBool;
    type Ranks = LockedRanks;

    fn fence(order: Ordering) {
        loom::sync::atomic::fence(order);
    }
}

/// What a fault of the model does instead of the engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    /// None: the engine's code.
    None,
    /// QF1: the command does not read `closed` again after its deposit.
    CloseNotRead,
    /// QF2: the host takes a request without its exchange.
    TakenWithoutExchange,
    /// QF3: the host gives a place back at its take.
    GivenBackAtTake,
    /// QF4: the host lowers its flag of work after its last take.
    FlagLoweredLate,
    /// QF6: the host emits before it marks the place answered.
    EmittedBeforeAnswer,
    /// QF7: the rank goes back in the list of the free places before the word is written.
    RankFreedFirst,
    /// QF8: the host gives a place back at its answer, without a look at « reader gone ».
    FreedBeforeReader,
    /// QF9: the wait, at its end, reads the word again rather than judge on its exchange.
    FreedOnPlainRead,
    /// QF10: the late reader keeps the outcome without reading the word again.
    LateReadWithoutSecondWord,
    /// QF11: the late reader goes to the ring on a state changed at the same count.
    LateReadToRingOnNewState,
    /// QF12: a place kept apart, given back, enters the list of the free places.
    KeptPlaceFreed,
}

/// Fixed (model): the outcome of `invocation`, a function of it.
fn outcome_of(invocation: u64) -> [u64; HELD_OUTCOME_WORDS] {
    [invocation * 2 + 1, invocation, 0, 0]
}

/// What a late reader found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LateRead {
    /// The request was not answered yet: deposited or taken.
    Pending,
    /// The outcome.
    Outcome([u64; HELD_OUTCOME_WORDS]),
    /// Neither the places nor the ring of the outcomes hold it.
    NotFound,
}

/// The world of a game.
struct Model {
    queue: SwitchQueue<Explored>,
    fault: Fault,
    /// The flag of work of the host.
    work: AtomicBool,
    /// The answers of each invocation, by its number (the games ask at most `INVOCATIONS`).
    answers: [AtomicU32; INVOCATIONS],
    /// The ring of the outcomes, which keeps the newest alone: its invocation, 0 for none; the
    /// outcome is a function of it.
    ring: AtomicU64,
    /// The waits counted among the readers of the events, and the events emitted.
    readers: AtomicU32,
    events: AtomicU32,
    /// Whether the host of a game whose host runs one pass is done.
    host_done: AtomicBool,
    /// Whether the host's answer gives the checker a switch between marking the place answered
    /// and giving it back: for the games whose host runs on a thread of its own.
    split_answer: bool,
}

/// Fixed (model): the invocations of a game, numbered from 1, and one more for the number 0.
const INVOCATIONS: usize = 4;

impl Model {
    /// A world of `places` places, with `fault`.
    fn new(places: usize, fault: Fault) -> Self {
        Self::kept_apart(places, 0, fault)
    }

    /// A world of `places` places, the last `kept` of them kept apart for the reopening, with
    /// `fault`.
    fn kept_apart(places: usize, kept: usize, fault: Fault) -> Self {
        Self {
            queue: SwitchQueue::new(
                NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN),
                kept,
                1,
            ),
            fault,
            work: AtomicBool::new(false),
            answers: core::array::from_fn(|_| AtomicU32::new(0)),
            ring: AtomicU64::new(0),
            readers: AtomicU32::new(0),
            events: AtomicU32::new(0),
            host_done: AtomicBool::new(false),
            split_answer: false,
        }
    }

    /// The same world, its host's answer split for the checker.
    fn split(mut self) -> Self {
        self.split_answer = true;
        self
    }

    /// The request of `invocation` has its answer: I1, at each answer.
    fn answered(&self, invocation: u64) {
        let before = self
            .answer_count(invocation)
            .map_or(0, |count| count.fetch_add(1, Ordering::Relaxed));
        assert!(
            before == 0,
            "a request is never answered twice: {invocation}"
        );
    }

    /// The count of the answers of `invocation`.
    fn answer_count(&self, invocation: u64) -> Option<&AtomicU32> {
        self.answers.get(usize::try_from(invocation).ok()?)
    }

    /// A command asks: the immediate refusals (closed, no place) are answers; a deposit refused
    /// by its own exchange is one; otherwise the host is woken. The place taken, if queued.
    fn command(&self, invocation: u64) -> Option<PlaceUse> {
        if self.queue.is_closed() {
            self.answered(invocation);
            return None;
        }
        let Some(taken) = self.queue.take_place() else {
            self.answered(invocation);
            return None;
        };
        self.taken_for_a_command(taken);
        let refused = if self.fault == Fault::CloseNotRead {
            // Reconstruction (QF1): written and queued, the close never read again.
            self.queue.write_request(taken, (invocation, 0), 0);
            self.queue.enqueue(taken.rank);
            false
        } else {
            self.queue.deposit(taken, (invocation, 0), 0) == Deposit::RefusedClosed
        };
        if refused {
            self.answered(invocation);
            return None;
        }
        self.work.swap(true, Ordering::AcqRel);
        Some(taken)
    }

    /// A place taken for a command: never one kept apart for the reopening.
    fn taken_for_a_command(&self, taken: PlaceUse) {
        assert!(
            usize::try_from(taken.rank).is_ok_and(|rank| rank < self.queue.for_commands()),
            "a command never takes a kept place: {}",
            taken.rank
        );
    }

    /// The host poses the request of `invocation` in the first place kept apart, as the
    /// reopening of its module will: deposited, « reader gone » raised at once — nobody waits
    /// on it —, and the host woken.
    fn pose_kept(&self, invocation: u64) {
        let kept = PlaceUse {
            rank: t3dd_base::noise::saturated_u32(self.queue.for_commands()),
            count: 0,
        };
        self.queue.write_request(kept, (invocation, 0), 0);
        self.queue.enqueue(kept.rank);
        let _ = self.queue.raise_reader_gone(kept);
        self.work.swap(true, Ordering::AcqRel);
    }

    /// The end of the wait of the place `used`: « reader gone », and the place given back when
    /// the host answered it.
    fn wait_ends(&self, used: PlaceUse) {
        if self.fault != Fault::FreedOnPlainRead {
            self.queue.reader_gone(used);
            return;
        }
        // Reconstruction (QF9): the bit raised, then the word read again.
        let raised = self.queue.raise_reader_gone(used).is_some();
        thread::yield_now();
        if raised
            && self
                .queue
                .word_of(used)
                .is_some_and(|word| word.is(used.count, PlaceState::Answered))
        {
            self.queue.give_back(used);
        }
    }

    /// One pass of the host, after its flag is taken: every request taken, then answered.
    fn pass(&self) {
        let mut taken = Vec::new();
        loop {
            let next = if self.fault == Fault::TakenWithoutExchange {
                self.take_without_exchange()
            } else {
                self.queue.take_request().map(|request| request.place)
            };
            let Some(used) = next else {
                break;
            };
            if self.fault == Fault::GivenBackAtTake {
                // Reconstruction (QF3): the place given back as it is taken.
                self.queue.give_back(used);
            }
            taken.push(used);
        }
        if self.fault == Fault::FlagLoweredLate {
            // Reconstruction (QF4): the flag lowered after the last take.
            self.work.store(false, Ordering::Release);
        }
        for used in taken {
            self.answer(used);
        }
    }

    /// Reconstruction (QF2): the host takes the next request without its exchange.
    fn take_without_exchange(&self) -> Option<PlaceUse> {
        let rank = self.queue.pop_deposited()?;
        let word = self.queue.peek_word(rank)?;
        Some(PlaceUse {
            rank,
            count: word.count(),
        })
    }

    /// The host answers the place `used`: the outcome in the place, its copy in the ring, the
    /// place answered, then the event, after a fence, when a wait is counted.
    fn answer(&self, used: PlaceUse) {
        let invocation = self.queue.invocation_of(used);
        self.answered(invocation);
        self.queue.write_outcome(used, outcome_of(invocation), &[]);
        self.ring.store(invocation, Ordering::Release);
        if self.fault == Fault::EmittedBeforeAnswer {
            // Reconstruction (QF6): the event before the place says answered.
            self.emit();
            self.queue.answer(used);
            return;
        }
        match self.fault {
            Fault::TakenWithoutExchange => {
                // Reconstruction (QF2): no exchange at the take, a plain answer.
                let Some(word) = self.queue.peek_word(used.rank) else {
                    return;
                };
                self.queue
                    .exchange_word(used.rank, word, word.with_state(PlaceState::Answered));
            }
            Fault::FreedBeforeReader => {
                // Reconstruction (QF8): given back at the answer, whatever the reader.
                self.queue.mark_answered(used);
                if self.split_answer {
                    thread::yield_now();
                }
                self.queue.give_back(used);
            }
            Fault::KeptPlaceFreed => {
                if self
                    .queue
                    .mark_answered(used)
                    .is_some_and(PlaceWord::reader_gone)
                {
                    self.queue.give_back_whatever_the_rank(used);
                }
            }
            Fault::RankFreedFirst => {
                if self
                    .queue
                    .mark_answered(used)
                    .is_some_and(PlaceWord::reader_gone)
                {
                    self.queue.give_back_rank_first(used);
                }
            }
            _ if self.split_answer => {
                // The engine's answer (`SwitchQueue::answer`) in its two parts, the checker
                // free to switch between them.
                let marked = self.queue.mark_answered(used);
                thread::yield_now();
                if marked.is_some_and(PlaceWord::reader_gone) {
                    self.queue.give_back(used);
                }
            }
            _ => self.queue.answer(used),
        }
        self.emit();
    }

    /// The event of an answer: a fence, then the count of the waits read.
    fn emit(&self) {
        loom::sync::atomic::fence(Ordering::SeqCst);
        if self.readers.load(Ordering::Relaxed) > 0 {
            self.events.fetch_add(1, Ordering::Release);
        }
    }

    /// The passes of the host while its flag of work is up.
    fn serve(&self) {
        loop {
            let up = if self.fault == Fault::FlagLoweredLate {
                self.work.load(Ordering::Acquire)
            } else {
                self.work.swap(false, Ordering::AcqRel)
            };
            if !up {
                return;
            }
            self.pass();
        }
    }

    /// The host closes, answers what was deposited, then takes the queue again.
    fn stop(&self) {
        self.queue.close();
        self.pass();
        self.pass();
    }

    /// The wait of `invocation` reads the place `used` one last time, at its deadline: the
    /// outcome when the place says answered. I7: it is the outcome of `invocation`.
    fn deadline_read(&self, used: PlaceUse, invocation: u64) {
        let Some(word) = self.queue.word_of(used) else {
            return;
        };
        if word.is(used.count, PlaceState::Answered) {
            self.judged(invocation, self.queue.outcome_of(used, &mut []));
        }
    }

    /// The wait of `invocation`, counted among the readers: its fence, a read of the place,
    /// then a read at each event until the host of a one-pass game is done. Whether it got its
    /// outcome; I7 when it got one.
    fn wait_for_event(&self, used: PlaceUse, invocation: u64) -> bool {
        self.readers.fetch_add(1, Ordering::SeqCst);
        loom::sync::atomic::fence(Ordering::SeqCst);
        let mut seen = 0;
        loop {
            if let Some(word) = self.queue.word_of(used)
                && word.is(used.count, PlaceState::Answered)
            {
                self.judged(invocation, self.queue.outcome_of(used, &mut []));
                return true;
            }
            loop {
                let events = self.events.load(Ordering::Acquire);
                if events > seen {
                    seen = events;
                    break;
                }
                if self.host_done.load(Ordering::Acquire)
                    && self.events.load(Ordering::Acquire) == seen
                {
                    return false;
                }
                thread::yield_now();
            }
        }
    }

    /// The late reader of `invocation`: the places first, each read twice around its fields,
    /// then the ring. I7: its own outcome, pending, or not found — never another's.
    fn late_read(&self, invocation: u64) -> LateRead {
        for rank in 0..t3dd_base::noise::saturated_u32(self.queue.len()) {
            let read = match self.fault {
                Fault::LateReadWithoutSecondWord => {
                    self.queue.read_without_second_word(rank, invocation)
                }
                Fault::LateReadToRingOnNewState => {
                    self.queue.read_once_moving_on_state(rank, invocation)
                }
                _ => self.queue.read_by_invocation(rank, invocation, &mut []),
            };
            match read {
                PlaceRead::Elsewhere => {}
                PlaceRead::Moved => break,
                PlaceRead::Deposited { .. } | PlaceRead::Taken { .. } => return LateRead::Pending,
                PlaceRead::Answered { outcome, .. } => return self.judged(invocation, outcome),
            }
        }
        if self.ring.load(Ordering::Acquire) == invocation {
            return self.judged(invocation, outcome_of(invocation));
        }
        LateRead::NotFound
    }

    /// I7, for a wait or a late reader: the outcome read is that of `invocation`.
    fn judged(&self, invocation: u64, outcome: [u64; HELD_OUTCOME_WORDS]) -> LateRead {
        assert_eq!(
            outcome,
            outcome_of(invocation),
            "each wait gives the outcome of its request: {invocation} read another's"
        );
        LateRead::Outcome(outcome)
    }

    /// At rest: I3, then I8.
    fn at_rest(&self, asked: &[u64]) {
        for &invocation in asked {
            assert!(
                self.answer_count(invocation)
                    .is_some_and(|count| count.load(Ordering::Relaxed) == 1),
                "every request has its answer: {invocation} has none"
            );
        }
        let mut held = Vec::new();
        while let Some(rank) = self.queue.pop_deposited() {
            let refused = self
                .queue
                .peek_word(rank)
                .is_some_and(|word| word.state() == PlaceState::Refused);
            assert!(
                refused,
                "every request has its answer: the queue keeps a request at rest"
            );
            held.push(rank);
        }
        let mut free = Vec::new();
        while let Some(used) = self.queue.take_place() {
            self.taken_for_a_command(used);
            assert!(
                !free.contains(&used.rank) && !held.contains(&used.rank),
                "each place comes back once: {} is free twice",
                used.rank
            );
            free.push(used.rank);
        }
        // The places kept apart for the reopening are never taken here: each counted as free
        // once its word says it free.
        let kept_apart = self.queue.len() - self.queue.for_commands();
        for rank in self.queue.for_commands()..self.queue.len() {
            let free_word = u32::try_from(rank)
                .ok()
                .and_then(|rank| self.queue.peek_word(rank))
                .is_some_and(|word| word.state() == PlaceState::Free);
            assert!(
                free_word,
                "a place kept apart is free at rest: {rank} is not"
            );
        }
        assert_eq!(
            free.len() + held.len() + kept_apart,
            self.queue.len(),
            "each place comes back once: a place never came back"
        );
    }
}

impl SwitchQueue<Explored> {
    /// The word of the place of `rank`, acquire.
    fn peek_word(&self, rank: u32) -> Option<PlaceWord> {
        Some(self.place(rank)?.word(Ordering::Acquire))
    }

    /// Reconstruction: a plain exchange of the word of `rank` from `from` to `to`.
    fn exchange_word(&self, rank: u32, from: PlaceWord, to: PlaceWord) -> bool {
        self.place(rank).is_some_and(|place| {
            place
                .word
                .compare_exchange(from.0, to.0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        })
    }

    /// Reconstruction (QF12): the place given back, its rank back in the list whatever it is.
    fn give_back_whatever_the_rank(&self, used: PlaceUse) {
        if let Some(place) = self.place(used.rank) {
            place.word.store(
                PlaceWord::new(used.count.wrapping_add(1), PlaceState::Free).0,
                Ordering::Release,
            );
        }
        let _ = self.free.push(used.rank);
    }

    /// Reconstruction (QF7): the rank back in the list first, the word written after.
    fn give_back_rank_first(&self, used: PlaceUse) {
        let _ = self.free.push(used.rank);
        if let Some(place) = self.place(used.rank) {
            place.word.store(
                PlaceWord::new(used.count.wrapping_add(1), PlaceState::Free).0,
                Ordering::Release,
            );
        }
    }

    /// Reconstruction (QF10): the late read without the second read of the word.
    fn read_without_second_word(&self, rank: u32, invocation: u64) -> PlaceRead {
        let Some(place) = self.place(rank) else {
            return PlaceRead::Elsewhere;
        };
        let first = place.word(Ordering::Acquire);
        if place.invocation.load(Ordering::Acquire) != invocation {
            return PlaceRead::Elsewhere;
        }
        let request = place.request.load(Ordering::Acquire);
        match first.state() {
            PlaceState::Deposited => PlaceRead::Deposited { request },
            PlaceState::Taken => PlaceRead::Taken { request },
            PlaceState::Answered => PlaceRead::Answered {
                request,
                outcome: self.outcome_of(
                    PlaceUse {
                        rank,
                        count: first.count(),
                    },
                    &mut [],
                ),
            },
            PlaceState::Free | PlaceState::Refused => PlaceRead::Elsewhere,
        }
    }

    /// Reconstruction (QF11): the late read done once, thrown away on any change of the word,
    /// of the count or of the state alone.
    fn read_once_moving_on_state(&self, rank: u32, invocation: u64) -> PlaceRead {
        let Some(place) = self.place(rank) else {
            return PlaceRead::Elsewhere;
        };
        let first = place.word(Ordering::Acquire);
        if matches!(first.state(), PlaceState::Free | PlaceState::Refused) {
            return PlaceRead::Elsewhere;
        }
        let read = place.invocation.load(Ordering::Acquire);
        let request = place.request.load(Ordering::Acquire);
        let second = place.word(Ordering::Acquire);
        if read != invocation {
            return PlaceRead::Elsewhere;
        }
        if second.count() != first.count() || second.state() != first.state() {
            return PlaceRead::Moved;
        }
        match first.state() {
            PlaceState::Deposited => PlaceRead::Deposited { request },
            PlaceState::Taken => PlaceRead::Taken { request },
            PlaceState::Answered => PlaceRead::Answered {
                request,
                outcome: self.outcome_of(
                    PlaceUse {
                        rank,
                        count: first.count(),
                    },
                    &mut [],
                ),
            },
            PlaceState::Free | PlaceState::Refused => PlaceRead::Elsewhere,
        }
    }
}

/// Fixed (model): the switches where a thread could have gone on, as the models of the engine
/// use, unless `LOOM_MAX_PREEMPTIONS` asks another bound, taken as it is.
const PREEMPTIONS: usize = 2;

/// Fixed (model): the switches the late read racing the take needs: from the reader to the
/// host after its first read of the word, from the host back to the reader right after the
/// take, from the reader to the host before its third read — the path of its two reads again.
const LATE_READ_PREEMPTIONS: usize = 3;

/// The checker, at `PREEMPTIONS`, or at the bound asked by `LOOM_MAX_PREEMPTIONS`.
fn checker() -> loom::model::Builder {
    checker_at(PREEMPTIONS)
}

/// The checker at `bound` switches, or at the bound asked by `LOOM_MAX_PREEMPTIONS`.
fn checker_at(bound: usize) -> loom::model::Builder {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = Some(model.preemption_bound.unwrap_or(bound));
    model
}

/// Fixed (model): the times the host of a game on a thread of its own looks at its flag of work.
const HOST_LOOKS: usize = 2;

/// The host of a game on a thread of its own: `HOST_LOOKS` times, its passes while its flag is
/// up, the checker free to switch between two looks; the game serves what is left at rest.
fn host_thread(model: &Arc<Model>) -> thread::JoinHandle<()> {
    let model = Arc::clone(model);
    thread::spawn(move || {
        for _ in 0..HOST_LOOKS {
            model.serve();
            thread::yield_now();
        }
    })
}

/// Q-1: two commands deposit while the host takes the queue, one place.
fn two_commands_one_place(fault: Fault) {
    checker().check(move || {
        let model = Arc::new(Model::new(1, fault));
        let second = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                if let Some(used) = model.command(2) {
                    model.wait_ends(used);
                }
            })
        };
        if let Some(used) = model.command(1) {
            model.wait_ends(used);
        }
        model.serve();
        assert!(second.join().is_ok());
        model.serve();
        model.at_rest(&[1, 2]);
    });
}

/// Q-2: a command crosses the stop of the host.
fn a_command_crosses_the_stop(fault: Fault) {
    checker().check(move || {
        let model = Arc::new(Model::new(1, fault));
        let command = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                if let Some(used) = model.command(1) {
                    model.wait_ends(used);
                }
            })
        };
        model.stop();
        assert!(command.join().is_ok());
        model.at_rest(&[1]);
    });
}

/// Q-3: the reserve is empty for the second command.
fn the_reserve_empty(fault: Fault) {
    checker().check(move || {
        let model = Arc::new(Model::new(1, fault));
        let second = {
            let model = Arc::clone(&model);
            thread::spawn(move || model.command(2))
        };
        let first = model.command(1);
        let Ok(second) = second.join() else {
            panic!("the second command failed");
        };
        model.serve();
        for used in [first, second].into_iter().flatten() {
            model.wait_ends(used);
        }
        model.at_rest(&[1, 2]);
    });
}

/// Q-4: a deposit after the last take of a pass: the first deposit starts a pass of the host,
/// on a thread of its own, and the second may come after its last take.
fn a_deposit_after_the_last_take(fault: Fault) {
    checker().check(move || {
        let model = Arc::new(Model::new(2, fault));
        let host = host_thread(&model);
        for invocation in [1, 2] {
            if let Some(used) = model.command(invocation) {
                model.wait_ends(used);
            }
        }
        assert!(host.join().is_ok());
        model.serve();
        model.at_rest(&[1, 2]);
    });
}

/// Q-5: two commands, one place, the stop of the host.
fn two_commands_and_the_stop(fault: Fault) {
    checker().check(move || {
        let model = Arc::new(Model::new(1, fault));
        let first = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                if let Some(used) = model.command(1) {
                    model.wait_ends(used);
                }
            })
        };
        let second = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                if let Some(used) = model.command(2) {
                    model.wait_ends(used);
                }
            })
        };
        model.serve();
        model.stop();
        assert!(first.join().is_ok() && second.join().is_ok());
        model.at_rest(&[1, 2]);
    });
}

/// Q-6: the host answers while the wait counts itself.
fn the_answer_crosses_the_wait(fault: Fault) {
    checker().check(move || {
        let model = Arc::new(Model::new(1, fault));
        let host = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                while !model.work.load(Ordering::Acquire) {
                    thread::yield_now();
                }
                model.serve();
                model.host_done.store(true, Ordering::Release);
            })
        };
        let Some(used) = model.command(1) else {
            panic!("the place is free");
        };
        let got = model.wait_for_event(used, 1);
        model.wait_ends(used);
        assert!(host.join().is_ok());
        assert!(
            got,
            "each wait gives the outcome of its request: it got none"
        );
        model.at_rest(&[1]);
    });
}

/// Q-7: one place; the wait of the first command ends at its deadline while the host answers
/// it, the second command takes the place, and a late reader of the first reads meanwhile.
/// The host runs on a thread of its own.
fn a_place_taken_again_under_a_late_reader(fault: Fault) {
    checker().check(move || {
        let model = Arc::new(Model::new(1, fault).split());
        let first = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                if let Some(used) = model.command(1) {
                    model.deadline_read(used, 1);
                    model.wait_ends(used);
                    // Later, after `pending`: the checker free to switch before the read.
                    thread::yield_now();
                    let _ = model.late_read(1);
                }
            })
        };
        let second = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                if let Some(used) = model.command(2) {
                    model.wait_ends(used);
                }
            })
        };
        let host = host_thread(&model);
        assert!(first.join().is_ok() && second.join().is_ok() && host.join().is_ok());
        model.serve();
        model.at_rest(&[1, 2]);
    });
}

/// Q-8: one place, one request; the first command deposits it, then a late reader of it reads
/// while the host takes and answers it and the wait of the command ends. I10: a request
/// deposited, live, is never said « not found ». At three switches, the reader that sees two
/// changes at one count — deposited, taken, answered — is explored.
fn a_late_read_racing_the_take(fault: Fault) {
    checker_at(LATE_READ_PREEMPTIONS).check(move || {
        let model = Arc::new(Model::new(1, fault).split());
        let Some(used) = model.command(1) else {
            panic!("the place is free");
        };
        let reader = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                let read = model.late_read(1);
                assert!(
                    read != LateRead::NotFound,
                    "a live request is never said not found"
                );
            })
        };
        let host = host_thread(&model);
        model.wait_ends(used);
        assert!(reader.join().is_ok() && host.join().is_ok());
        model.serve();
        model.at_rest(&[1]);
    });
}

#[test]
fn q1_two_commands_one_place() {
    two_commands_one_place(Fault::None);
}

#[test]
fn q2_a_command_crosses_the_stop() {
    a_command_crosses_the_stop(Fault::None);
}

#[test]
fn q3_the_reserve_empty() {
    the_reserve_empty(Fault::None);
}

#[test]
fn q4_a_deposit_after_the_last_take() {
    a_deposit_after_the_last_take(Fault::None);
}

#[test]
fn q5_two_commands_and_the_stop() {
    two_commands_and_the_stop(Fault::None);
}

#[test]
fn q6_the_answer_crosses_the_wait() {
    the_answer_crosses_the_wait(Fault::None);
}

#[test]
fn q7_a_place_taken_again_under_a_late_reader() {
    a_place_taken_again_under_a_late_reader(Fault::None);
}

#[test]
fn a_late_read_racing_the_take_finds_its_request() {
    a_late_read_racing_the_take(Fault::None);
}

#[test]
#[should_panic(expected = "every request has its answer")]
fn a_close_not_read_after_the_deposit_is_found() {
    a_command_crosses_the_stop(Fault::CloseNotRead);
}

#[test]
#[should_panic(expected = "a request is never answered twice")]
fn a_request_answered_without_its_exchange_is_found() {
    a_command_crosses_the_stop(Fault::TakenWithoutExchange);
}

#[test]
#[should_panic(expected = "a request is never answered twice")]
fn a_place_given_back_before_its_answer_is_found() {
    two_commands_one_place(Fault::GivenBackAtTake);
}

#[test]
#[should_panic(expected = "every request has its answer")]
fn a_work_flag_lowered_after_the_last_take_is_found() {
    a_deposit_after_the_last_take(Fault::FlagLoweredLate);
}

#[test]
#[should_panic(expected = "each wait gives the outcome of its request: it got none")]
fn an_outcome_written_after_its_event_is_found() {
    the_answer_crosses_the_wait(Fault::EmittedBeforeAnswer);
}

#[test]
#[should_panic(expected = "every request has its answer")]
fn a_rank_freed_before_its_word_is_found() {
    two_commands_one_place(Fault::RankFreedFirst);
}

#[test]
#[should_panic(expected = "each place comes back once: 0 is given back twice")]
fn a_place_freed_before_its_reader_is_found() {
    a_place_taken_again_under_a_late_reader(Fault::FreedBeforeReader);
}

#[test]
#[should_panic(expected = "each place comes back once: 0 is given back twice")]
fn a_place_freed_on_a_plain_read_is_found() {
    a_place_taken_again_under_a_late_reader(Fault::FreedOnPlainRead);
}

#[test]
#[should_panic(expected = "read another's")]
fn a_late_read_without_its_second_word_is_found() {
    a_place_taken_again_under_a_late_reader(Fault::LateReadWithoutSecondWord);
}

#[test]
#[should_panic(expected = "a live request is never said not found")]
fn a_late_read_sent_to_the_ring_on_a_new_state_is_found() {
    a_late_read_racing_the_take(Fault::LateReadToRingOnNewState);
}

/// Q-9: one place for the commands, one kept apart for the reopening. The host poses a request
/// in the place kept apart and serves it, on a thread of its own, while a command takes the
/// free place and deposits; the host done, a second command asks while the first still holds
/// its place. At each take, and at rest: the rank taken is a place of the commands.
fn a_kept_place_beside_a_command(fault: Fault) {
    checker().check(move || {
        let model = Arc::new(Model::kept_apart(2, 1, fault));
        let host = {
            let model = Arc::clone(&model);
            thread::spawn(move || {
                model.pose_kept(2);
                model.serve();
            })
        };
        let used = model.command(1);
        assert!(host.join().is_ok());
        model.serve();
        assert!(
            model.command(3).is_none(),
            "the one place of the commands is held"
        );
        if let Some(used) = used {
            model.wait_ends(used);
        }
        model.at_rest(&[1, 2, 3]);
    });
}

#[test]
fn q9_a_kept_place_beside_a_command() {
    a_kept_place_beside_a_command(Fault::None);
}

#[test]
#[should_panic(expected = "a command never takes a kept place")]
fn a_kept_place_entering_the_free_list_is_found() {
    a_kept_place_beside_a_command(Fault::KeptPlaceFreed);
}
