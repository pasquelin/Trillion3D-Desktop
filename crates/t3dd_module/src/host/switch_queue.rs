//! The queue of the switches asked of the host: a command deposits a whole request in a place
//! of a reserve made when the host is born, without a lock, and wakes the host; the host alone
//! takes the requests, in the order of the queue, decides them, and answers each in its place.
//!
//! **A place** holds the request (the invocation, then the module, the kind and the bit
//! « `admin` granted »), the outcome the host answers, and **its word**: the state in the low
//! byte (free, deposited, taken by the host, answered, refused by its command), the bit « reader
//! gone » (the wait of the command ended), and above them **the use count of the place**, moved
//! on when the place is given back and never back to a value it had. Every exchange of the
//! command starts from the exact word it wrote; every exchange of the host compares the state
//! and the count and keeps the bit « reader gone » as it reads it.
//!
//! **A place is given back** once the host answered it and the wait of its command ended: the
//! second of the two gives it back, once, both bits being set by exchanges on the same word. A
//! place refused by its command is given back by the host when it takes it. Giving back is
//! always, in this order: the word (count + 1, free), then the rank back in the list of the free
//! places — in the other order, a command that takes the rank would read the old count and
//! deposit, and the word written after would erase its request.
//!
//! **The close**: the host raises `closed`, then passes a sequentially consistent fence, then
//! takes the queue; a command deposits, passes the same fence, then reads `closed`. Either the
//! host sees the request, or the command sees the close and refuses its own request by an
//! exchange from the exact word it wrote; the exchange decides between the two.
//!
//! The protocol is written over an interface of atomics: those of the hardware in the engine,
//! those of the model checker (`loom`) in its model, which calls this code rather than copying
//! it.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::num::NonZeroUsize;

use t3dd_collections::BoundedQueue;

/// An atomic word of 64 bits.
pub(crate) trait Word: Send + Sync {
    /// A word holding `value`.
    fn new(value: u64) -> Self;
    /// Loads it.
    fn load(&self, order: Ordering) -> u64;
    /// Stores it.
    fn store(&self, value: u64, order: Ordering);
    /// Compares and exchanges it.
    fn compare_exchange(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64>;
}

/// An atomic flag.
pub(crate) trait Flag: Send + Sync {
    /// A flag holding `value`.
    fn new(value: bool) -> Self;
    /// Loads it.
    fn load(&self, order: Ordering) -> bool;
    /// Stores it.
    fn store(&self, value: bool, order: Ordering);
}

/// A bounded queue of ranks of places, without a lock in the engine.
pub(crate) trait Ranks: Send + Sync {
    /// A queue of `capacity` ranks.
    fn with_capacity(capacity: NonZeroUsize) -> Self;
    /// Pushes `rank`; gives it back when the queue is full.
    fn push(&self, rank: u32) -> Result<(), u32>;
    /// The oldest rank.
    fn pop(&self) -> Option<u32>;
}

/// The atomics the queue is built on.
pub(crate) trait QueueAtomics: Send + Sync + 'static {
    /// A word.
    type Word: Word;
    /// A flag.
    type Flag: Flag;
    /// A queue of ranks.
    type Ranks: Ranks;
    /// A fence.
    fn fence(order: Ordering);
}

impl Word for AtomicU64 {
    #[inline]
    fn new(value: u64) -> Self {
        Self::new(value)
    }

    #[inline]
    fn load(&self, order: Ordering) -> u64 {
        Self::load(self, order)
    }

    #[inline]
    fn store(&self, value: u64, order: Ordering) {
        Self::store(self, value, order);
    }

    #[inline]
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
    #[inline]
    fn new(value: bool) -> Self {
        Self::new(value)
    }

    #[inline]
    fn load(&self, order: Ordering) -> bool {
        Self::load(self, order)
    }

    #[inline]
    fn store(&self, value: bool, order: Ordering) {
        Self::store(self, value, order);
    }
}

impl Ranks for BoundedQueue<u32> {
    fn with_capacity(capacity: NonZeroUsize) -> Self {
        Self::new(capacity)
    }

    #[inline]
    fn push(&self, rank: u32) -> Result<(), u32> {
        Self::push(self, rank)
    }

    #[inline]
    fn pop(&self) -> Option<u32> {
        Self::pop(self)
    }
}

/// The atomics of the hardware, and the lock-free queues of the collections of the engine.
pub(crate) struct Hardware;

impl QueueAtomics for Hardware {
    type Word = AtomicU64;
    type Flag = AtomicBool;
    type Ranks = BoundedQueue<u32>;

    #[inline]
    fn fence(order: Ordering) {
        core::sync::atomic::fence(order);
    }
}

/// Fixed (format): the bits of the state of a place, the low byte of its word.
const STATE_MASK: u64 = 0xFF;
/// Fixed (format): the bit « reader gone » of the word of a place, above its state.
const READER_GONE: u64 = 1 << 8;
/// Fixed (format): where the use count of a place starts in its word.
const COUNT_SHIFT: u32 = 16;
/// Fixed (format): the bits of the use count of a place: it never comes back to a value it had
/// in the life of a host (2⁴⁸ uses of one place).
const COUNT_BITS: u32 = 48;
/// The mask of a use count.
const COUNT_MASK: u64 = (1 << COUNT_BITS) - 1;
/// Fixed (format): the bits of the rank of a place in a receipt, below its count: a reserve
/// holds at most 2¹⁶ places — the host is not born with a larger one
/// (`module.reserve_too_large`), and `SwitchQueue::new` makes no more.
pub(crate) const RANK_BITS: u32 = 16;
/// The mask of a rank in a receipt.
const RANK_MASK: u64 = (1 << RANK_BITS) - 1;
/// The most places a reserve holds.
pub(crate) const MOST_PLACES: usize = 1 << RANK_BITS;

/// Fixed (format): the state of a place, in the low byte of its word, by its rank (`rank`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PlaceState {
    /// In the list of the free places, or taken by a command that writes its request.
    Free,
    /// Its request is deposited, in the queue.
    Deposited,
    /// The host took its request.
    Taken,
    /// The host answered it: its outcome is in the place.
    Answered,
    /// Its command refused it, the host being closed.
    Refused,
}

t3dd_base::define_choice_table!(pub(crate) PlaceState {
    Free,
    Deposited,
    Taken,
    Answered,
    Refused
} read);

impl PlaceState {
    /// The state of `byte`, the low byte of a word (`STATE_MASK`), which a rank holds whole; a
    /// byte no state writes reads free.
    const fn of(byte: u64) -> Self {
        match Self::from_rank(byte as usize) {
            Some(state) => state,
            None => Self::Free,
        }
    }
}

/// The word of a place: its state, the bit « reader gone » and its use count.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlaceWord(u64);

impl PlaceWord {
    /// The word of use `count` in `state`, the reader not gone.
    pub(crate) const fn new(count: u64, state: PlaceState) -> Self {
        Self(((count & COUNT_MASK) << COUNT_SHIFT) | state.rank() as u64)
    }

    /// The use count.
    pub(crate) const fn count(self) -> u64 {
        self.0 >> COUNT_SHIFT
    }

    /// The state.
    pub(crate) const fn state(self) -> PlaceState {
        PlaceState::of(self.0 & STATE_MASK)
    }

    /// Whether the wait of its command ended.
    pub(crate) const fn reader_gone(self) -> bool {
        self.0 & READER_GONE != 0
    }

    /// The same word in `state`, the bit « reader gone » kept.
    #[must_use]
    pub(crate) const fn with_state(self, state: PlaceState) -> Self {
        Self((self.0 & !STATE_MASK) | state.rank() as u64)
    }

    /// The same word with the bit « reader gone » set.
    #[must_use]
    pub(crate) const fn gone(self) -> Self {
        Self(self.0 | READER_GONE)
    }

    /// Whether it is the word of use `count` in `state`, whatever the bit « reader gone ».
    pub(crate) fn is(self, count: u64, state: PlaceState) -> bool {
        self.count() == count & COUNT_MASK && self.state() == state
    }
}

/// A use of a place: its rank and its count, in one word (the rank on 16 bits, the count on
/// 48), as a receipt carries it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlaceUse {
    /// The rank of the place in the reserve.
    pub(crate) rank: u32,
    /// Its use count when it was taken.
    pub(crate) count: u64,
}

impl PlaceUse {
    /// As one word.
    pub(crate) const fn word(self) -> u64 {
        ((self.count & COUNT_MASK) << RANK_BITS) | (self.rank as u64 & RANK_MASK)
    }

    /// From one word.
    pub(crate) const fn of_word(word: u64) -> Self {
        Self {
            // The mask keeps 16 bits: the cast is exact.
            rank: (word & RANK_MASK) as u32,
            count: (word >> RANK_BITS) & COUNT_MASK,
        }
    }
}

/// Fixed (format): the words of an outcome a place holds besides the bits of the modules it
/// names: its head, the head of its code, the head of the capability of a block, the rank of
/// the reason of a block.
pub(crate) const HELD_OUTCOME_WORDS: usize = 4;

/// Fixed (structure): the reads again of a late reader at one count: a request deposited has
/// two steps at most before it at one count, taken then answered.
const LATE_REREADS: usize = 2;

/// One place of the reserve.
pub(crate) struct SwitchPlace<A: QueueAtomics> {
    /// Its state, the bit « reader gone » and its use count.
    word: A::Word,
    /// The invocation that asked, written by the command.
    invocation: A::Word,
    /// The source of that invocation, as one word (`SourceId::to_word`), its turn of replay
    /// included: what the event of its answer carries, so that its wait ends on it.
    source: A::Word,
    /// The module, the kind and the bit « `admin` granted », written by the command.
    request: A::Word,
    /// The outcome, written by the host alone at the answer.
    outcome: [A::Word; HELD_OUTCOME_WORDS],
    /// The modules the outcome names, one bit per module present.
    named: Box<[A::Word]>,
}

impl<A: QueueAtomics> SwitchPlace<A> {
    /// A free place, of use 0, with `named_words` words of bits.
    fn new(named_words: usize) -> Self {
        Self {
            word: A::Word::new(PlaceWord::new(0, PlaceState::Free).0),
            invocation: A::Word::new(0),
            source: A::Word::new(0),
            request: A::Word::new(0),
            outcome: core::array::from_fn(|_| A::Word::new(0)),
            named: (0..named_words).map(|_| A::Word::new(0)).collect(),
        }
    }

    /// Its word.
    fn word(&self, order: Ordering) -> PlaceWord {
        PlaceWord(self.word.load(order))
    }
}

/// What a command's deposit came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Deposit {
    /// The request is in the queue: the host answers it.
    Queued,
    /// The host closed: the command refused its own request; the place stays in the queue,
    /// marked refused, for the host to give back if it takes it.
    RefusedClosed,
}

/// A request the host took.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Taken {
    /// The place and its use.
    pub(crate) place: PlaceUse,
    /// The invocation that asked.
    pub(crate) invocation: u64,
    /// The word of its source.
    pub(crate) source: u64,
    /// The word of the request.
    pub(crate) request: u64,
}

/// What a read of a place, by its invocation, found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PlaceRead {
    /// The place holds no request of this invocation.
    Elsewhere,
    /// The count of the place changed while it was read — the request answered and its place
    /// given back —: what was read is thrown away, the outcome is in the ring.
    Moved,
    /// The request is deposited, not yet taken.
    Deposited { request: u64 },
    /// The host took the request and did not answer yet.
    Taken { request: u64 },
    /// The host answered: the outcome, its bits written into the buffer given.
    Answered {
        request: u64,
        outcome: [u64; HELD_OUTCOME_WORDS],
    },
}

/// The reserve of the places, the list of the free places, the queue of the requests deposited
/// and the flag of the close.
pub(crate) struct SwitchQueue<A: QueueAtomics> {
    places: Box<[SwitchPlace<A>]>,
    free: A::Ranks,
    deposited: A::Ranks,
    closed: A::Flag,
    /// The places the commands may take, the first of the reserve; the others are kept apart.
    for_commands: usize,
}

impl<A: QueueAtomics> core::fmt::Debug for SwitchQueue<A> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SwitchQueue")
            .field("places", &self.places.len())
            .field("closed", &self.closed.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl<A: QueueAtomics> SwitchQueue<A> {
    /// A reserve of `places` places (at least one, at most `MOST_PLACES`), each holding
    /// `named_words` words of bits, every place free; the last `kept_apart` of them are kept
    /// out of the list of the free places, which the commands take from: the place the host
    /// poses a reopening of the module of place i in is the rank `for_commands() + i`. The
    /// queue of the requests deposited has the capacity of the whole reserve, so that it is
    /// never full: a place is in it once at most.
    pub(crate) fn new(places: NonZeroUsize, kept_apart: usize, named_words: usize) -> Self {
        let count = places.get().min(MOST_PLACES);
        let capacity = NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN);
        let free = A::Ranks::with_capacity(capacity);
        let for_commands = count.saturating_sub(kept_apart);
        for rank in 0..for_commands {
            // Every rank fits: the reserve holds at most `MOST_PLACES` places, and the list of
            // the free places has room for each.
            if let Ok(rank) = u32::try_from(rank) {
                let _ = free.push(rank);
            }
        }
        Self {
            places: (0..count).map(|_| SwitchPlace::new(named_words)).collect(),
            free,
            deposited: A::Ranks::with_capacity(capacity),
            closed: A::Flag::new(false),
            for_commands,
        }
    }

    /// The places of the reserve.
    pub(crate) fn len(&self) -> usize {
        self.places.len()
    }

    /// The places the commands may take: the reserve but those kept apart.
    pub(crate) fn for_commands(&self) -> usize {
        self.for_commands
    }

    /// The place of `rank`.
    fn place(&self, rank: u32) -> Option<&SwitchPlace<A>> {
        self.places.get(usize::try_from(rank).ok()?)
    }

    // --- The command's side.

    /// Whether the host closed: one load, acquire.
    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Takes a free place: its rank and its use count, read on its word; `None` when every
    /// place is held.
    pub(crate) fn take_place(&self) -> Option<PlaceUse> {
        let rank = self.free.pop()?;
        let count = self.place(rank)?.word(Ordering::Acquire).count();
        Some(PlaceUse { rank, count })
    }

    /// Writes the request in the place taken (`taken`): the invocation and the word of its
    /// source, the word of the request, then the word (count, deposited), released. The fields
    /// are released as well: a reader that sees one of them sees the place taken, and reads its
    /// word again.
    pub(crate) fn write_request(
        &self,
        taken: PlaceUse,
        (invocation, source): (u64, u64),
        request: u64,
    ) {
        let Some(place) = self.place(taken.rank) else {
            return;
        };
        place.invocation.store(invocation, Ordering::Release);
        place.source.store(source, Ordering::Release);
        place.request.store(request, Ordering::Release);
        place.word.store(
            PlaceWord::new(taken.count, PlaceState::Deposited).0,
            Ordering::Release,
        );
    }

    /// Puts the rank of the place in the queue of the requests deposited. The queue is never
    /// full: it has the capacity of the reserve, and a place is in it once at most.
    pub(crate) fn enqueue(&self, rank: u32) {
        let _ = self.deposited.push(rank);
    }

    /// After a deposit: a sequentially consistent fence, then the flag of the close, read
    /// relaxed (the fence orders it).
    pub(crate) fn closed_after_deposit(&self) -> bool {
        A::fence(Ordering::SeqCst);
        self.closed.load(Ordering::Relaxed)
    }

    /// The command refuses its own request, the host being closed: an exchange from the exact
    /// word it wrote, (count, deposited), to (count, refused). Whether it won: lost, the host
    /// took the request and answers it.
    pub(crate) fn refuse_own(&self, taken: PlaceUse) -> bool {
        self.place(taken.rank).is_some_and(|place| {
            place
                .word
                .compare_exchange(
                    PlaceWord::new(taken.count, PlaceState::Deposited).0,
                    PlaceWord::new(taken.count, PlaceState::Refused).0,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
        })
    }

    /// Deposits the request of `invocation` in the place taken: written, queued, then the close
    /// read after the fence; a close seen refuses the request by its command's exchange.
    pub(crate) fn deposit(&self, taken: PlaceUse, invocation: (u64, u64), request: u64) -> Deposit {
        self.write_request(taken, invocation, request);
        self.enqueue(taken.rank);
        if self.closed_after_deposit() && self.refuse_own(taken) {
            Deposit::RefusedClosed
        } else {
            Deposit::Queued
        }
    }

    /// The wait of the command of the place of `used` ended: the bit « reader gone » raised by
    /// an exchange from a word of that use; finding the place answered, it gives it back. Once
    /// per use: a second call, or a call for a use that ended, changes nothing.
    pub(crate) fn reader_gone(&self, used: PlaceUse) {
        if let Some(found) = self.raise_reader_gone(used)
            && found.state() == PlaceState::Answered
        {
            self.give_back(used);
        }
    }

    /// Raises the bit « reader gone » of the place of `used`: the word the exchange replaced,
    /// `None` when the place holds another use, or the bit was set already.
    pub(crate) fn raise_reader_gone(&self, used: PlaceUse) -> Option<PlaceWord> {
        let place = self.place(used.rank)?;
        let mut word = place.word(Ordering::Acquire);
        loop {
            if word.count() != used.count & COUNT_MASK || word.reader_gone() {
                return None;
            }
            match place.word.compare_exchange(
                word.0,
                word.gone().0,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(word),
                Err(now) => word = PlaceWord(now),
            }
        }
    }

    // --- The host's side.

    /// The host closes: the flag raised, released, then a sequentially consistent fence; the
    /// host takes the queue after.
    pub(crate) fn close(&self) {
        self.closed.store(true, Ordering::Release);
        A::fence(Ordering::SeqCst);
    }

    /// The oldest rank deposited, popped from the queue.
    pub(crate) fn pop_deposited(&self) -> Option<u32> {
        self.deposited.pop()
    }

    /// Takes the request of the place of `rank`, popped from the queue: the exchange of
    /// (count, deposited) to (count, taken), the bit « reader gone » kept as read; a place
    /// found refused by its command is given back, and `None` said. The exchange acquires the
    /// fields of the request.
    pub(crate) fn take_place_request(&self, rank: u32) -> Option<Taken> {
        let place = self.place(rank)?;
        let mut word = place.word(Ordering::Acquire);
        loop {
            match word.state() {
                PlaceState::Deposited => {
                    match place.word.compare_exchange(
                        word.0,
                        word.with_state(PlaceState::Taken).0,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    ) {
                        Ok(_) => {
                            return Some(Taken {
                                place: PlaceUse {
                                    rank,
                                    count: word.count(),
                                },
                                invocation: place.invocation.load(Ordering::Relaxed),
                                source: place.source.load(Ordering::Relaxed),
                                request: place.request.load(Ordering::Relaxed),
                            });
                        }
                        Err(now) => word = PlaceWord(now),
                    }
                }
                PlaceState::Refused => {
                    self.give_back(PlaceUse {
                        rank,
                        count: word.count(),
                    });
                    return None;
                }
                // A rank is queued only once deposited: no other state is found here.
                PlaceState::Free | PlaceState::Taken | PlaceState::Answered => return None,
            }
        }
    }

    /// The host takes the next request of the queue, skipping (and giving back) the places
    /// refused by their command; `None` once the queue is empty.
    pub(crate) fn take_request(&self) -> Option<Taken> {
        while let Some(rank) = self.pop_deposited() {
            if let Some(taken) = self.take_place_request(rank) {
                return Some(taken);
            }
        }
        None
    }

    /// The invocation the place of `used` holds.
    #[cfg(test)]
    pub(crate) fn invocation_of(&self, used: PlaceUse) -> u64 {
        self.place(used.rank)
            .map_or(0, |place| place.invocation.load(Ordering::Acquire))
    }

    /// Writes the outcome of the place of `used`: its four words and its bits (missing words
    /// read zero), each released, before the place is answered.
    pub(crate) fn write_outcome(
        &self,
        used: PlaceUse,
        outcome: [u64; HELD_OUTCOME_WORDS],
        named: &[u64],
    ) {
        let Some(place) = self.place(used.rank) else {
            return;
        };
        for (slot, word) in place.outcome.iter().zip(outcome) {
            slot.store(word, Ordering::Release);
        }
        for (at, slot) in place.named.iter().enumerate() {
            slot.store(named.get(at).copied().unwrap_or(0), Ordering::Release);
        }
    }

    /// The host answered the place of `used`, its outcome written: the exchange of (count,
    /// taken) to (count, answered), sequentially consistent, the bit « reader gone » kept.
    /// The word the exchange replaced: the host gives the place back when it says the reader
    /// gone. `None` when the place does not hold this use taken.
    pub(crate) fn mark_answered(&self, used: PlaceUse) -> Option<PlaceWord> {
        let place = self.place(used.rank)?;
        let mut word = place.word(Ordering::Acquire);
        loop {
            if !word.is(used.count, PlaceState::Taken) {
                return None;
            }
            match place.word.compare_exchange(
                word.0,
                word.with_state(PlaceState::Answered).0,
                Ordering::SeqCst,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(word),
                Err(now) => word = PlaceWord(now),
            }
        }
    }

    /// The host answered the place of `used`: marked answered, and given back when the wait
    /// of its command already ended.
    pub(crate) fn answer(&self, used: PlaceUse) {
        if self.mark_answered(used).is_some_and(PlaceWord::reader_gone) {
            self.give_back(used);
        }
    }

    /// Gives back the place of `used`: the word (count + 1, free), released, then — for a place
    /// the commands take — the rank back in the list of the free places, never in the other
    /// order. A place kept apart for the reopening stays with its module: it never enters the
    /// list the commands take from.
    pub(crate) fn give_back(&self, used: PlaceUse) {
        let Some(place) = self.place(used.rank) else {
            return;
        };
        place.word.store(
            PlaceWord::new(used.count.wrapping_add(1), PlaceState::Free).0,
            Ordering::Release,
        );
        if usize::try_from(used.rank).is_ok_and(|rank| rank < self.for_commands) {
            let _ = self.free.push(used.rank);
        }
    }

    // --- The readers' side.

    /// The word of the place of `used`, read sequentially consistent: what the final answer
    /// reads after its own fence.
    pub(crate) fn word_of(&self, used: PlaceUse) -> Option<PlaceWord> {
        Some(self.place(used.rank)?.word(Ordering::SeqCst))
    }

    /// The outcome the place of `used` holds, its bits written into `named` (as many words as
    /// both hold). Read once the word says the place answered.
    pub(crate) fn outcome_of(
        &self,
        used: PlaceUse,
        named: &mut [u64],
    ) -> [u64; HELD_OUTCOME_WORDS] {
        let Some(place) = self.place(used.rank) else {
            return [0; HELD_OUTCOME_WORDS];
        };
        for (slot, word) in named.iter_mut().zip(place.named.iter()) {
            *slot = word.load(Ordering::Acquire);
        }
        core::array::from_fn(|at| {
            place
                .outcome
                .get(at)
                .map_or(0, |word| word.load(Ordering::Acquire))
        })
    }

    /// Reads the place of `rank` for the request of `invocation`: the word (acquire), the
    /// invocation and the request, the outcome when the word says answered (its bits into
    /// `named`), then the word again. Every field is read acquire: a field a later use wrote
    /// makes the second read of the word see that use. Kept when the second read finds the same
    /// count and the same state. At the same count with another state — the host took or
    /// answered the request between the two reads —, the place is read again, at most
    /// `LATE_REREADS` times: a request has no more steps than that at one count. A changed
    /// count, the place given back, is `Moved`: its outcome is in the ring.
    pub(crate) fn read_by_invocation(
        &self,
        rank: u32,
        invocation: u64,
        named: &mut [u64],
    ) -> PlaceRead {
        let Some(place) = self.place(rank) else {
            return PlaceRead::Elsewhere;
        };
        let mut first = place.word(Ordering::Acquire);
        for _ in 0..=LATE_REREADS {
            if matches!(first.state(), PlaceState::Free | PlaceState::Refused) {
                return PlaceRead::Elsewhere;
            }
            let read = place.invocation.load(Ordering::Acquire);
            if read != invocation {
                // Another's request, at this count or a later one: whatever the word says
                // next, the place does not hold this invocation — nothing more is read.
                return PlaceRead::Elsewhere;
            }
            let request = place.request.load(Ordering::Acquire);
            let outcome = (first.state() == PlaceState::Answered).then(|| {
                self.outcome_of(
                    PlaceUse {
                        rank,
                        count: first.count(),
                    },
                    named,
                )
            });
            let second = place.word(Ordering::Acquire);
            if second.count() != first.count() {
                return PlaceRead::Moved;
            }
            if second.state() != first.state() {
                first = second;
                continue;
            }
            return match (first.state(), outcome) {
                (PlaceState::Deposited, _) => PlaceRead::Deposited { request },
                (PlaceState::Taken, _) => PlaceRead::Taken { request },
                (PlaceState::Answered, Some(outcome)) => PlaceRead::Answered { request, outcome },
                _ => PlaceRead::Elsewhere,
            };
        }
        // A third change at one count does not exist: by defence, the reader goes to the ring.
        PlaceRead::Moved
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use super::{Deposit, Hardware, PlaceRead, PlaceState, PlaceUse, PlaceWord, SwitchQueue};

    /// The number of each state of a place is a format, kept in the low byte of its word: it
    /// never changes.
    #[test]
    fn every_state_of_a_place_keeps_its_number() {
        assert_eq!(PlaceState::ALL.map(PlaceState::rank), [0, 1, 2, 3, 4]);
        assert_eq!(
            PlaceState::ALL,
            [
                PlaceState::Free,
                PlaceState::Deposited,
                PlaceState::Taken,
                PlaceState::Answered,
                PlaceState::Refused
            ]
        );
    }

    /// The word of a place packs its state, the bit « reader gone » and its count apart; a
    /// receipt packs the rank and the count apart.
    #[test]
    fn the_words_of_a_place_keep_their_fields_apart() {
        let word = PlaceWord::new(7, PlaceState::Taken).gone();
        assert_eq!(
            (word.count(), word.state(), word.reader_gone()),
            (7, PlaceState::Taken, true)
        );
        let answered = word.with_state(PlaceState::Answered);
        assert!(answered.reader_gone() && answered.is(7, PlaceState::Answered));
        let used = PlaceUse {
            rank: 65_535,
            count: (1 << 48) - 1,
        };
        assert_eq!(PlaceUse::of_word(used.word()), used);
    }

    /// A request goes round: deposited, taken, answered, read by its invocation, then given
    /// back by the end of its wait, its count moved on.
    #[test]
    fn a_place_comes_back_with_its_count_moved_on() {
        let queue = SwitchQueue::<Hardware>::new(NonZeroUsize::MIN, 0, 1);
        let Some(taken) = queue.take_place() else {
            panic!("the one place is free");
        };
        assert!(queue.take_place().is_none(), "the reserve holds one place");
        assert_eq!(queue.deposit(taken, (41, 0), 9), Deposit::Queued);
        let mut named = [0];
        assert_eq!(
            queue.read_by_invocation(taken.rank, 41, &mut named),
            PlaceRead::Deposited { request: 9 }
        );
        let Some(request) = queue.take_request() else {
            panic!("the request is queued");
        };
        assert_eq!((request.invocation, request.request), (41, 9));
        queue.write_outcome(request.place, [1, 2, 3, 4], &[5]);
        queue.answer(request.place);
        assert_eq!(
            queue.read_by_invocation(taken.rank, 41, &mut named),
            PlaceRead::Answered {
                request: 9,
                outcome: [1, 2, 3, 4]
            }
        );
        assert_eq!(named, [5]);
        assert!(queue.take_place().is_none(), "its reader is still there");
        queue.reader_gone(taken);
        let Some(again) = queue.take_place() else {
            panic!("the place came back");
        };
        assert_eq!((again.rank, again.count), (taken.rank, taken.count + 1));
    }

    /// Closed, the host leaves a request deposited after its last take to its command, which
    /// refuses it; the host gives the place back when it takes it.
    #[test]
    fn a_request_deposited_after_the_close_is_refused_by_its_command() {
        let queue = SwitchQueue::<Hardware>::new(NonZeroUsize::MIN, 0, 1);
        queue.close();
        let Some(taken) = queue.take_place() else {
            panic!("the one place is free");
        };
        assert_eq!(queue.deposit(taken, (3, 0), 0), Deposit::RefusedClosed);
        assert!(
            queue.take_request().is_none(),
            "a refused place is not taken"
        );
        assert!(queue.take_place().is_some(), "the host gave the place back");
    }

    /// A place kept apart for the reopening, given back, stays out of the list the commands
    /// take from: two places, one kept apart; once the commands hold theirs, giving back the
    /// one kept apart frees nothing for them, its word written free all the same.
    #[test]
    fn a_reopening_place_given_back_never_enters_the_free_list() {
        let Some(two) = NonZeroUsize::new(2) else {
            panic!("two is not zero");
        };
        let queue = SwitchQueue::<Hardware>::new(two, 1, 1);
        assert_eq!(queue.for_commands(), 1);
        let Some(held) = queue.take_place() else {
            panic!("the place of the commands is free");
        };
        assert_eq!(held.rank, 0);
        let kept_apart = PlaceUse { rank: 1, count: 0 };
        queue.give_back(kept_apart);
        assert!(
            queue.take_place().is_none(),
            "a place kept apart entered the list of the free places"
        );
        assert_eq!(
            queue.word_of(kept_apart),
            Some(PlaceWord::new(1, PlaceState::Free)),
            "its word is written free, at the next count"
        );
        assert_eq!(
            queue.read_by_invocation(kept_apart.rank, 0, &mut [0]),
            PlaceRead::Elsewhere,
            "its word is free"
        );
    }
}

#[cfg(test)]
#[path = "switch_queue_model.rs"]
mod model;
