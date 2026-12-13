//! What the host decided for a switch asked: the outcome a place holds until the wait of its
//! command read it, its copy in the ring of the outcomes, read by the number of its invocation
//! by `module.get_switch_outcome`, and the table of the reasons of the blocks.
//!
//! **An outcome** is a head — the kind of the request, the decision, the end that answers it,
//! the cause, the bit « unchanged », the bit « reason not kept » —, the head of its code, the head
//! of the capability of a block, the rank of the reason of a block, and one bit per module
//! present for the modules it names (their order is the order of the sort, reversed for a
//! switch-off).
//!
//! **The ring of the outcomes** holds records of five words, one size in one ring: an outcome
//! takes a head record (the invocation, the head, the code, the capability, the reason), then
//! one record of bits per slice of 192 modules present (the invocation, a word with the mark
//! « bits » and the rank of the slice, three words of bits), in a row. The mark of a head and
//! that of a record of bits sit at the same place of the second word: a reader that falls on
//! the bits of an outcome partly overwritten never reads them as a head. The host alone writes,
//! at the answer, a whole copy; any thread reads it without a lock.
//!
//! **The table of the reasons** keeps the reason of a block whole, once per distinct reason of
//! the process, in a table that only grows (`boxcar`, no lock to read): an outcome carries its
//! rank. At most `module.blocked_reasons_kept` reasons; past it a new reason does not enter,
//! the outcome says « reason not kept », and the count of those is kept.

use core::sync::atomic::{AtomicU64, Ordering};
use std::num::NonZeroUsize;

use t3dd_base::ErrorMessage;
use t3dd_collections::{FixedRecord, RingRead, RingReader, SequencedRing};

use super::switch_queue::{HELD_OUTCOME_WORDS, RANK_BITS};

/// Fixed (format): the words of a record of the ring of the outcomes.
const RECORD_WORDS: usize = 5;
/// Fixed (format): the words of bits of a record of bits.
const BITS_WORDS: usize = 3;
/// Fixed (format): the modules a record of bits names: three words of 64 bits.
pub(crate) const MODULES_PER_BITS_RECORD: usize = BITS_WORDS * t3dd_collections::WORD_BITS;
/// Fixed (format): the mark of a head, in the low byte of the second word of a record.
const HEAD_MARK: u64 = 1;
/// Fixed (format): the mark of a record of bits, at the same place.
const BITS_MARK: u64 = 2;
/// Fixed (format): the mask of one byte: a mark, a kind, a decision or a cause.
const BYTE_MASK: u64 = 0xFF;
/// Fixed (format): where the rank of a slice sits in the second word of a record of bits.
const SLICE_SHIFT: u32 = 8;
/// Fixed (structure): the whole outcomes the ring of the outcomes holds at least, whatever its
/// setting: no combination of settings cuts one — a rule of the ring, not a format.
const WHOLE_OUTCOMES_KEPT: usize = 2;

/// Fixed (format): the kind of a request, as a place carries it, by its rank (`rank`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SwitchKind {
    /// Switch a module on, with what it requires.
    Enable,
    /// Switch a module off.
    Disable,
    /// Switch a module off, with the modules asked on that require it.
    DisableCascade,
    /// Open again a module and its dependents running.
    Reopen,
}

t3dd_base::define_choice_table!(pub(crate) SwitchKind {
    Enable,
    Disable,
    DisableCascade,
    Reopen
} read);

impl SwitchKind {
    /// The kind of `byte`, a byte of a record (`BYTE_MASK`), which a rank holds whole; a byte
    /// no kind writes reads as a switch-on.
    pub(crate) const fn of(byte: u64) -> Self {
        match Self::from_rank(byte as usize) {
            Some(kind) => kind,
            None => Self::Enable,
        }
    }

    /// The direction of the switch.
    pub(crate) const fn sense(self) -> Direction {
        match self {
            Self::Enable | Self::Reopen => Direction::On,
            Self::Disable | Self::DisableCascade => Direction::Off,
        }
    }
}

/// The direction of a switch: on or off, whatever its kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Direction {
    /// On.
    On,
    /// Off.
    Off,
}

/// Fixed (format): where the kind sits in the word of a request.
const KIND_SHIFT: u32 = 32;
/// Fixed (format): the bit « `admin` granted » of the word of a request.
const ADMIN_BIT: u64 = 1 << 40;

/// A request, as one word: the rank of the module named in the low half, the kind above, the
/// bit « `admin` granted » above it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SwitchRequest {
    /// The module named, by its place in the order of the start.
    pub(crate) module: u32,
    /// The kind.
    pub(crate) kind: SwitchKind,
    /// Whether the session of the command holds the scope `admin`.
    pub(crate) admin: bool,
}

impl SwitchRequest {
    /// As one word.
    pub(crate) const fn word(self) -> u64 {
        let admin = if self.admin { ADMIN_BIT } else { 0 };
        self.module as u64 | ((self.kind.rank() as u64) << KIND_SHIFT) | admin
    }

    /// From one word.
    pub(crate) const fn of_word(word: u64) -> Self {
        Self {
            // The low half: the cast keeps it whole.
            module: word as u32,
            kind: SwitchKind::of((word >> KIND_SHIFT) & BYTE_MASK),
            admin: word & ADMIN_BIT != 0,
        }
    }
}

/// Fixed (format): what the host decided for a request, as an outcome carries it, by its rank
/// (`rank`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SwitchDecision {
    /// Applied: the modules named are switched.
    Done,
    /// Nothing to do: the module was as asked.
    Unchanged,
    /// Refused, failed or cancelled, with its code.
    Failed,
}

t3dd_base::define_choice_table!(pub(crate) SwitchDecision {
    Done,
    Unchanged,
    Failed
} read);

impl SwitchDecision {
    /// The decision of `byte`, a byte of a record (`BYTE_MASK`), which a rank holds whole; a
    /// byte no decision writes reads failed.
    const fn of(byte: u64) -> Self {
        match Self::from_rank(byte as usize) {
            Some(decision) => decision,
            None => Self::Failed,
        }
    }
}

/// Fixed (format): where the kind sits in the head of an outcome.
const OUTCOME_KIND_SHIFT: u32 = 8;
/// Fixed (format): where the decision sits in the head of an outcome.
const DECISION_SHIFT: u32 = 16;
/// Fixed (format): where the kind of the cause sits in the head of an outcome.
const CAUSE_SHIFT: u32 = 24;
/// Fixed (format): the bit « unchanged » of the head of an outcome.
const UNCHANGED: u64 = 1 << 32;
/// Fixed (format): the bit « reason not kept » of the head of an outcome.
const REASON_NOT_KEPT: u64 = 1 << 33;
/// Fixed (format): where the rank of the module a request names sits in the head of an
/// outcome, on `RANK_BITS` bits: a rank of a module is below the number of places.
const NAMED_MODULE_SHIFT: u32 = 34;
/// Fixed (format): the bits of the rank of the module named.
const NAMED_MODULE_MASK: u64 = (1 << RANK_BITS) - 1;

/// The head of an outcome and its three words besides the bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutcomeHead {
    /// The kind of the request.
    pub kind: SwitchKind,
    /// The decision.
    pub decision: SwitchDecision,
    /// The kind of the cause of the end that answers it (`ChangeCause::kind_number`).
    pub cause: u8,
    /// Whether the state did not change.
    pub unchanged: bool,
    /// Whether the reason of a block could not be kept: it is in the journal.
    pub reason_not_kept: bool,
    /// The head of the hash of the code of a refusal or a failure, 0 for none.
    pub code: u64,
    /// The head of the hash of the capability of a block, 0 for none.
    pub capability: u64,
    /// The rank of the reason of a block in the table of the reasons, plus one; 0 for none.
    pub reason: u64,
    /// The place, in the order of the start, of the module the request names.
    pub module: u32,
}

impl OutcomeHead {
    /// The head word, with its mark.
    const fn head_word(self) -> u64 {
        HEAD_MARK
            | ((self.kind.rank() as u64) << OUTCOME_KIND_SHIFT)
            | ((self.decision.rank() as u64) << DECISION_SHIFT)
            | ((self.cause as u64) << CAUSE_SHIFT)
            | (((self.module as u64) & NAMED_MODULE_MASK) << NAMED_MODULE_SHIFT)
            | if self.unchanged { UNCHANGED } else { 0 }
            | if self.reason_not_kept {
                REASON_NOT_KEPT
            } else {
                0
            }
    }

    /// As the four words a place holds.
    pub(crate) const fn held(self) -> [u64; HELD_OUTCOME_WORDS] {
        [self.head_word(), self.code, self.capability, self.reason]
    }

    /// From the four words a place holds, or the four last words of a head record; `None`
    /// when the first is not a head.
    pub(crate) const fn of_held(words: [u64; HELD_OUTCOME_WORDS]) -> Option<Self> {
        let head = words[0];
        if head & BYTE_MASK != HEAD_MARK {
            return None;
        }
        Some(Self {
            kind: SwitchKind::of((head >> OUTCOME_KIND_SHIFT) & BYTE_MASK),
            decision: SwitchDecision::of((head >> DECISION_SHIFT) & BYTE_MASK),
            // The mask keeps one byte: the cast is exact.
            cause: ((head >> CAUSE_SHIFT) & BYTE_MASK) as u8,
            unchanged: head & UNCHANGED != 0,
            reason_not_kept: head & REASON_NOT_KEPT != 0,
            code: words[1],
            capability: words[2],
            reason: words[3],
            // The mask keeps sixteen bits: the cast is exact.
            module: ((head >> NAMED_MODULE_SHIFT) & NAMED_MODULE_MASK) as u32,
        })
    }
}

/// An outcome as a reader builds it, from the place of its request or from the ring of the
/// outcomes: what the host decided, the head of its code, of the capability and the rank of
/// the reason of a block; the bits of the modules it names stay in the buffer the reader gave.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SwitchOutcome {
    pub(crate) head: OutcomeHead,
}

impl SwitchOutcome {
    /// The view of the four words a place holds, or of the four last words of a head record;
    /// `None` when the first is not a head.
    pub(crate) const fn of_held(words: [u64; HELD_OUTCOME_WORDS]) -> Option<Self> {
        match OutcomeHead::of_held(words) {
            Some(head) => Some(Self { head }),
            None => None,
        }
    }
}

/// One record of the ring of the outcomes, five words: the head of an outcome, or a slice of
/// the bits of the modules it names. Written by the host alone, at the answer; read by
/// `module.get_switch_outcome`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutcomeRecord([u64; RECORD_WORDS]);

impl FixedRecord for OutcomeRecord {
    const WORDS: usize = RECORD_WORDS;
    type Words = [u64; RECORD_WORDS];
    const EMPTY_WORDS: Self::Words = [0; RECORD_WORDS];

    fn to_words(&self, out: &mut [u64]) {
        out.copy_from_slice(&self.0);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut record = [0; RECORD_WORDS];
        record.copy_from_slice(words);
        Self(record)
    }
}

impl OutcomeRecord {
    /// The head record of the outcome of `invocation`.
    fn head(invocation: u64, held: [u64; HELD_OUTCOME_WORDS]) -> Self {
        Self([invocation, held[0], held[1], held[2], held[3]])
    }

    /// The record of bits of the slice `slice` of the outcome of `invocation`.
    fn bits(invocation: u64, slice: u64, bits: [u64; BITS_WORDS]) -> Self {
        Self([
            invocation,
            BITS_MARK | (slice << SLICE_SHIFT),
            bits[0],
            bits[1],
            bits[2],
        ])
    }

    /// The invocation it belongs to.
    const fn invocation(self) -> u64 {
        self.0[0]
    }

    /// Its mark.
    const fn mark(self) -> u64 {
        self.0[1] & BYTE_MASK
    }
}

/// The records an outcome takes in the ring, for `modules` modules present: its head, and one
/// record of bits per slice.
pub(crate) const fn records_per_outcome(modules: usize) -> usize {
    1 + modules.div_ceil(MODULES_PER_BITS_RECORD)
}

/// The capacity of the ring of the outcomes: the larger of `kept` (`module.switch_outcomes_kept`)
/// and two whole outcomes, so that no setting cuts an outcome.
pub(crate) fn ring_capacity(kept: usize, modules: usize) -> NonZeroUsize {
    let whole = records_per_outcome(modules).saturating_mul(WHOLE_OUTCOMES_KEPT);
    NonZeroUsize::new(kept.max(whole)).unwrap_or(NonZeroUsize::MIN)
}

/// The writing end of the ring of the outcomes, held by the host.
pub(crate) struct OutcomeRing {
    ring: SequencedRing<OutcomeRecord>,
}

impl OutcomeRing {
    /// A ring of `capacity` records, every slot reserved now.
    pub(crate) fn new(capacity: NonZeroUsize) -> Self {
        Self {
            ring: SequencedRing::new(capacity),
        }
    }

    /// The reading end.
    pub(crate) fn reader(&self) -> RingReader<OutcomeRecord> {
        self.ring.reader()
    }

    /// The records the ring holds.
    pub(crate) fn capacity(&self) -> usize {
        self.ring.capacity()
    }

    /// Copies the outcome of `invocation`, its head `held` and the bits `named` of the modules
    /// it names, `modules` modules present: its head, then one record of bits per slice, in a
    /// row. Never waits, never allocates.
    pub(crate) fn copy(
        &mut self,
        invocation: u64,
        held: [u64; HELD_OUTCOME_WORDS],
        named: &[u64],
        modules: usize,
    ) {
        self.ring.push(OutcomeRecord::head(invocation, held));
        let slices = modules.div_ceil(MODULES_PER_BITS_RECORD);
        for slice in 0..slices {
            let first = slice * BITS_WORDS;
            let bits = core::array::from_fn(|at| named.get(first + at).copied().unwrap_or(0));
            self.ring.push(OutcomeRecord::bits(
                invocation,
                u64::try_from(slice).unwrap_or(u64::MAX),
                bits,
            ));
        }
    }
}

/// What a read of the ring found for an invocation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RingFound {
    /// The outcome, whole: its head; its bits written into the buffer given.
    Whole([u64; HELD_OUTCOME_WORDS]),
    /// Not in the ring, with the records it lost since the oldest it holds.
    NotFound { lost: u64 },
}

/// Finds in the ring read by `reader` the newest outcome of `invocation`, `modules` modules
/// present, its bits written into `named` (⌈N/64⌉ words): its head, then each record of bits
/// that follows it, all whole. An outcome partly overwritten is not found. A walk of the ring,
/// at a command only; nothing allocated.
pub(crate) fn find_outcome(
    reader: &RingReader<OutcomeRecord>,
    invocation: u64,
    modules: usize,
    named: &mut [u64],
) -> RingFound {
    let newest = reader.newest();
    let capacity = u64::try_from(reader.capacity()).unwrap_or(u64::MAX);
    let oldest = newest.saturating_sub(capacity).saturating_add(1).max(1);
    let slices = u64::try_from(modules.div_ceil(MODULES_PER_BITS_RECORD)).unwrap_or(u64::MAX);
    let mut sequence = newest;
    // `oldest` is one at least: the walk never goes below the first record.
    while sequence >= oldest {
        if let RingRead::Record(record) = reader.get(sequence)
            && record.invocation() == invocation
            && record.mark() == HEAD_MARK
        {
            let held = [record.0[1], record.0[2], record.0[3], record.0[4]];
            if read_bits(reader, sequence, invocation, slices, named) {
                return RingFound::Whole(held);
            }
            return RingFound::NotFound {
                lost: lost_now(reader, capacity),
            };
        }
        sequence -= 1;
    }
    RingFound::NotFound {
        lost: lost_now(reader, capacity),
    }
}

/// The records the ring read by `reader`, of `capacity` records, lost at the moment of the
/// answer: the newest read again, less the capacity. The ring may have turned during the read.
fn lost_now(reader: &RingReader<OutcomeRecord>, capacity: u64) -> u64 {
    reader.newest().saturating_sub(capacity)
}

#[cfg(test)]
std::thread_local! {
    /// What a test does between the read of a head and the read of its bits, once.
    static BEFORE_BITS: core::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { core::cell::RefCell::new(None) };
}

/// Reads the `slices` records of bits that follow the head at `head` for `invocation` into
/// `named`: whether each is whole and is that outcome's.
fn read_bits(
    reader: &RingReader<OutcomeRecord>,
    head: u64,
    invocation: u64,
    slices: u64,
    named: &mut [u64],
) -> bool {
    #[cfg(test)]
    if let Some(between) = BEFORE_BITS.with(|hook| hook.borrow_mut().take()) {
        between();
    }
    for slice in 0..slices {
        let RingRead::Record(record) = reader.get(head.saturating_add(slice).saturating_add(1))
        else {
            return false;
        };
        let expected = BITS_MARK | (slice << SLICE_SHIFT);
        if record.invocation() != invocation || record.0[1] != expected {
            return false;
        }
        let first = usize::try_from(slice)
            .unwrap_or(usize::MAX)
            .saturating_mul(BITS_WORDS);
        for (at, word) in record.0[RECORD_WORDS - BITS_WORDS..].iter().enumerate() {
            if let Some(slot) = named.get_mut(first.saturating_add(at)) {
                *slot = *word;
            }
        }
    }
    true
}

/// The table of the reasons of the blocks: each distinct reason once, for the life of the
/// process, read by its rank without a lock; and each capability missed, once, its name found by
/// the head of its hash, so that an outcome names it after the module is unblocked.
pub(crate) struct ReasonTable {
    reasons: boxcar::Vec<ErrorMessage>,
    /// The capabilities missed: the head of the hash of the name, and the name.
    capabilities: boxcar::Vec<(u64, &'static str)>,
    /// The most reasons kept (`module.blocked_reasons_kept`).
    most: usize,
    /// The reasons that could not be kept, the table full.
    not_kept: AtomicU64,
    /// The blocks whose capability name could not be kept, the list of names full.
    capabilities_not_kept: AtomicU64,
}

impl core::fmt::Debug for ReasonTable {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ReasonTable")
            .field("kept", &self.reasons.count())
            .field("most", &self.most)
            .field("not_kept", &self.not_kept())
            .field("capabilities_not_kept", &self.capabilities_not_kept())
            .finish()
    }
}

impl ReasonTable {
    /// A table of at most `most` reasons, empty.
    pub(crate) fn new(most: usize) -> Self {
        Self {
            reasons: boxcar::Vec::new(),
            capabilities: boxcar::Vec::new(),
            most,
            not_kept: AtomicU64::new(0),
            capabilities_not_kept: AtomicU64::new(0),
        }
    }

    /// Keeps the name `name` of a capability missed, found by `head`, the head of its hash:
    /// once, at most `most` names, apart from the reasons. Past it, a new name does not enter
    /// and the block is counted: never lost in silence. Written by the host alone, when a
    /// module says it blocked.
    pub(crate) fn keep_capability(&self, head: u64, name: &'static str) {
        if self.capability(head).is_some() {
            return;
        }
        if self.capabilities.count() >= self.most {
            self.capabilities_not_kept.fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.capabilities.push((head, name));
    }

    /// The name of the capability missed the head of whose hash is `head`, when it was kept.
    pub(crate) fn capability(&self, head: u64) -> Option<&'static str> {
        self.capabilities
            .iter()
            .find(|(_, (kept, _))| *kept == head)
            .map(|(_, (_, name))| *name)
    }

    /// The rank of `reason`, plus one: found equal, or added. `None` once the table holds its
    /// most, for a reason not found: counted, and said « not kept » by the outcome. A walk of
    /// the table, when a module says it blocked — a rare event, already in the journal.
    pub(crate) fn keep(&self, reason: &ErrorMessage) -> Option<u64> {
        // The index the table gives, the one `get` reads by.
        if let Some((rank, _)) = self.reasons.iter().find(|(_, kept)| *kept == reason) {
            return u64::try_from(rank).ok().map(|rank| rank + 1);
        }
        if self.reasons.count() >= self.most {
            self.not_kept.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        u64::try_from(self.reasons.push(reason.clone()))
            .ok()
            .map(|rank| rank + 1)
    }

    /// The reason of rank `rank` plus one.
    pub(crate) fn get(&self, rank: u64) -> Option<&ErrorMessage> {
        let rank = usize::try_from(rank.checked_sub(1)?).ok()?;
        self.reasons.get(rank)
    }

    /// The reasons that could not be kept.
    pub(crate) fn not_kept(&self) -> u64 {
        self.not_kept.load(Ordering::Relaxed)
    }

    /// The blocks whose capability name could not be kept.
    pub(crate) fn capabilities_not_kept(&self) -> u64 {
        self.capabilities_not_kept.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Direction, MODULES_PER_BITS_RECORD, OutcomeHead, OutcomeRing, ReasonTable, RingFound,
        SwitchDecision, SwitchKind, SwitchRequest, find_outcome, records_per_outcome,
        ring_capacity,
    };

    /// The number of each kind and of each decision is a format, kept in the words of a place
    /// and of an outcome: it never changes.
    #[test]
    fn every_kind_and_decision_keeps_its_number() {
        assert_eq!(SwitchKind::ALL.map(SwitchKind::rank), [0, 1, 2, 3]);
        assert_eq!(
            SwitchKind::ALL,
            [
                SwitchKind::Enable,
                SwitchKind::Disable,
                SwitchKind::DisableCascade,
                SwitchKind::Reopen
            ]
        );
        assert_eq!(SwitchDecision::ALL.map(SwitchDecision::rank), [0, 1, 2]);
        assert_eq!(
            SwitchDecision::ALL,
            [
                SwitchDecision::Done,
                SwitchDecision::Unchanged,
                SwitchDecision::Failed
            ]
        );
    }

    /// A head of an outcome, every field set; the module named on all of its sixteen bits and
    /// the cause on its whole byte, so that a field spilling onto another shows.
    fn head() -> OutcomeHead {
        OutcomeHead {
            kind: SwitchKind::DisableCascade,
            decision: SwitchDecision::Failed,
            cause: u8::MAX,
            unchanged: true,
            reason_not_kept: true,
            code: 77,
            capability: 88,
            reason: 3,
            module: 65_535,
        }
    }

    /// A request and a head go to words and come back whole.
    #[test]
    fn a_request_and_a_head_keep_their_fields() {
        let request = SwitchRequest {
            module: 507,
            kind: SwitchKind::Reopen,
            admin: true,
        };
        assert_eq!(SwitchRequest::of_word(request.word()), request);
        assert_eq!(request.kind.sense(), Direction::On);
        assert_eq!(SwitchKind::DisableCascade.sense(), Direction::Off);
        assert_eq!(OutcomeHead::of_held(head().held()), Some(head()));
        // Each field alone, the others empty: none reads into another.
        let fields_off = OutcomeHead {
            cause: 0,
            unchanged: false,
            reason_not_kept: false,
            ..head()
        };
        let module_off = OutcomeHead {
            module: 0,
            ..head()
        };
        for alone in [fields_off, module_off] {
            assert_eq!(OutcomeHead::of_held(alone.held()), Some(alone));
        }
        assert_eq!(OutcomeHead::of_held([0, 0, 0, 0]), None);
    }

    /// An outcome copied in the ring takes one head and one record of bits per slice of 192
    /// modules, and is found whole by its invocation, the newest first.
    #[test]
    fn an_outcome_is_found_whole_by_its_invocation() {
        let modules = MODULES_PER_BITS_RECORD + 1;
        assert_eq!(records_per_outcome(modules), 3);
        let mut ring = OutcomeRing::new(ring_capacity(1, modules));
        assert_eq!(
            ring.capacity(),
            6,
            "two whole outcomes, whatever the setting"
        );
        let words = crate::host::words_for(modules);
        let mut named = vec![0; words];
        named[0] = 0b101;
        named[words - 1] = 1;
        ring.copy(9, head().held(), &named, modules);
        let mut read = vec![0; words];
        assert_eq!(
            find_outcome(&ring.reader(), 9, modules, &mut read),
            RingFound::Whole(head().held())
        );
        assert_eq!(read, named);
        assert_eq!(
            find_outcome(&ring.reader(), 10, modules, &mut read),
            RingFound::NotFound { lost: 0 }
        );
        // Two newer outcomes overwrite it: not found, the records lost counted.
        ring.copy(10, head().held(), &named, modules);
        ring.copy(11, head().held(), &named, modules);
        assert_eq!(
            find_outcome(&ring.reader(), 9, modules, &mut read),
            RingFound::NotFound { lost: 3 }
        );
    }

    /// An outcome whose head is read, then whose bits two whole outcomes overwrite before they
    /// are read: not found, and the records lost are counted at the moment of the answer, the
    /// ring having turned during the read.
    #[test]
    fn an_outcome_overwritten_while_read_counts_what_was_lost() {
        let modules = 1;
        let mut ring = OutcomeRing::new(ring_capacity(4, modules));
        assert_eq!(ring.capacity(), 4);
        ring.copy(9, head().held(), &[1], modules);
        let reader = ring.reader();
        super::BEFORE_BITS.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move || {
                ring.copy(10, head().held(), &[1], modules);
                ring.copy(11, head().held(), &[1], modules);
            }));
        });
        assert_eq!(
            find_outcome(&reader, 9, modules, &mut [0]),
            RingFound::NotFound { lost: 2 }
        );
    }

    /// The names of the capabilities are bounded apart from the reasons: a table of bound 16
    /// keeps sixteen names; the seventeenth does not enter, is counted, and is not found.
    #[test]
    fn a_capability_name_past_the_bound_is_counted() {
        const NAMES: [&str; 17] = [
            "c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "c10", "c11", "c12", "c13",
            "c14", "c15", "c16",
        ];
        let table = ReasonTable::new(16);
        for (head, name) in (1_u64..).zip(NAMES) {
            table.keep_capability(head, name);
        }
        assert_eq!(table.capability(16), Some("c15"));
        assert_eq!(table.capability(17), None);
        assert_eq!(table.capabilities_not_kept(), 1);
        assert_eq!(table.not_kept(), 0, "the reasons have their own bound");
    }

    /// A reason is kept once; past the bound a new one is not kept, and counted.
    #[test]
    fn the_table_of_the_reasons_is_bounded() {
        let table = ReasonTable::new(1);
        let first = t3dd_base::message!("first reason");
        let second = t3dd_base::message!("second reason");
        assert_eq!(table.keep(&first), Some(1));
        assert_eq!(table.keep(&first), Some(1));
        assert_eq!(table.keep(&second), None);
        assert_eq!(table.not_kept(), 1);
        assert_eq!(table.get(1), Some(&first));
        assert_eq!(table.get(0), None);
    }
}
