//! The ring of one writer and readers without number: each record gets a sequence number
//! as it is written, and any thread reads after a number, without a lock and without ever
//! waiting for the writer. When the ring is full the oldest record is overwritten; a reader
//! that comes too late learns it from the numbers.
//!
//! A slot is made of atomic words: a stamp, then the words of its record. A record holds no
//! reference, only words (`FixedRecord`): that is what makes a concurrent read safe without
//! `unsafe`. The stamp of the record numbered `n` is `2n - 1` while it is being written and
//! `2n` once it is whole. The writer stores the odd stamp, a release fence, the words, the
//! even stamp with a release store, then the newest number. A reader loads the stamp with
//! an acquire load, the words, an acquire fence, and the stamp again: the copy is kept only
//! if the stamp is the even one it asked for, both times. The writer's fence keeps a word
//! from being seen before the odd stamp; the reader's keeps a word from being read after the
//! second load of the stamp. A record that changed under the reader has been overwritten by
//! a newer one: the reader does not retry it, it moves on.

use core::fmt;
use core::marker::PhantomData;
use core::num::NonZeroUsize;
use core::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use t3dd_alloc::CacheAligned;

use crate::atomics::Word64;

/// A record of a fixed number of words, which turns into words and back. It holds no
/// reference: a text is copied into its words, a site or a module is written by its rank in
/// a table that only grows.
///
/// The record carries the buffer of its words, what the writer and each reader copy it
/// through on their stack: they reserve and clear its words, no more, and a record may have
/// as many words as it needs. The number is written once, in `WORDS`:
///
/// ```
/// use t3dd_collections::FixedRecord;
///
/// #[derive(Clone, Copy)]
/// struct Point {
///     x: u64,
///     y: u64,
/// }
///
/// impl FixedRecord for Point {
///     const WORDS: usize = 2;
///     type Words = [u64; Self::WORDS];
///     const EMPTY_WORDS: Self::Words = [0; Self::WORDS];
///
///     fn to_words(&self, out: &mut [u64]) {
///         out[0] = self.x;
///         out[1] = self.y;
///     }
///
///     fn from_words(words: &[u64]) -> Self {
///         Self { x: words[0], y: words[1] }
///     }
/// }
/// # let _ = Point::EMPTY_WORDS;
/// ```
///
/// A buffer of another length than `WORDS` makes the ring of the record refuse to compile:
///
/// ```compile_fail
/// use core::num::NonZeroUsize;
/// use t3dd_collections::{FixedRecord, SequencedRing};
///
/// #[derive(Clone, Copy)]
/// struct Short(u64);
///
/// impl FixedRecord for Short {
///     const WORDS: usize = 2;
///     type Words = [u64; 1];
///     const EMPTY_WORDS: Self::Words = [0];
///
///     fn to_words(&self, out: &mut [u64]) {
///         out[0] = self.0;
///     }
///
///     fn from_words(words: &[u64]) -> Self {
///         Self(words[0])
///     }
/// }
///
/// let ring = SequencedRing::<Short>::new(NonZeroUsize::MIN);
/// # let _ = ring;
/// ```
///
/// Nor does a buffer that is no array of words, whose view could hold another count of words
/// than its size:
///
/// ```compile_fail
/// use t3dd_collections::FixedRecord;
///
/// #[derive(Clone, Copy)]
/// struct Pair([u64; 2]);
///
/// impl AsMut<[u64]> for Pair {
///     fn as_mut(&mut self) -> &mut [u64] {
///         &mut self.0[..1]
///     }
/// }
///
/// #[derive(Clone, Copy)]
/// struct Wrong(u64, u64);
///
/// impl FixedRecord for Wrong {
///     const WORDS: usize = 2;
///     type Words = Pair;
///     const EMPTY_WORDS: Self::Words = Pair([0; 2]);
///
///     fn to_words(&self, out: &mut [u64]) {
///         out[0] = self.0;
///         out[1] = self.1;
///     }
///
///     fn from_words(words: &[u64]) -> Self {
///         Self(words[0], words[1])
///     }
/// }
/// ```
pub trait FixedRecord: Copy {
    /// The words of the record.
    const WORDS: usize;
    /// The buffer of the words of a record: `[u64; Self::WORDS]`, an array of words and
    /// nothing else, so that its view holds all its words. A ring refuses, when it is
    /// compiled, an array of another size.
    type Words: Copy + AsMut<[u64]> + words::ArrayOfWords;
    /// The buffer with every word zero: `[0; Self::WORDS]`.
    const EMPTY_WORDS: Self::Words;
    /// Writes the record into exactly `WORDS` words.
    fn to_words(&self, out: &mut [u64]);
    /// Reads a record back from exactly `WORDS` words, written whole by `to_words`.
    fn from_words(words: &[u64]) -> Self;
}

/// What a buffer of the words of a record may be: an array of words, the only type that has
/// it, so that a view of a buffer always holds every word of the buffer.
mod words {
    /// An array of words. Out of reach of the other crates: no other type takes it.
    pub trait ArrayOfWords {}

    impl<const N: usize> ArrayOfWords for [u64; N] {}
}

/// The writing end of the ring, held by its one writer; `reader` gives the reading ends.
pub struct SequencedRing<R: FixedRecord> {
    slots: Arc<Slots<Hardware>>,
    cursor: WriterCursor,
    _record: PhantomData<fn(R) -> R>,
}

/// A reading end: cloned at will, sent to any thread, read from several at once.
#[derive(Clone)]
pub struct RingReader<R: FixedRecord> {
    slots: Arc<Slots<Hardware>>,
    _record: PhantomData<fn(R) -> R>,
}

/// What reading one number found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RingRead<R> {
    /// The record, whole.
    Record(R),
    /// No record has this number yet (or the number is zero, which names none).
    NotYet,
    /// The record was overwritten by a newer one: the reader came too late.
    Overwritten,
}

/// What a read after a number did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReadAfter {
    /// The number to read after next time: the newest record when the read started, the
    /// record a bounded read stopped on, or the number asked if it was newer.
    pub last: u64,
    /// Records after the number asked that were overwritten before they could be read.
    pub missed: u64,
}

impl<R: FixedRecord> SequencedRing<R> {
    /// A ring of `capacity` records, every slot reserved now.
    pub fn new(capacity: NonZeroUsize) -> Self {
        const {
            assert!(
                size_of::<R::Words>() == R::WORDS * size_of::<u64>(),
                "the buffer of a record of a sequenced ring is its WORDS words"
            );
        }
        Self {
            slots: Arc::new(Slots::new(capacity, R::WORDS)),
            cursor: WriterCursor::new(),
            _record: PhantomData,
        }
    }

    /// Writes `record` over the oldest slot and returns its number, the first being 1.
    /// Never waits for a reader, never allocates.
    #[inline]
    pub fn push(&mut self, record: R) -> u64 {
        let mut buffer = R::EMPTY_WORDS;
        let words = buffer.as_mut();
        record.to_words(words);
        self.cursor.push(&self.slots, words)
    }

    /// A reading end, for any thread.
    pub fn reader(&self) -> RingReader<R> {
        RingReader {
            slots: Arc::clone(&self.slots),
            _record: PhantomData,
        }
    }

    /// The number of the newest record, zero before the first.
    pub fn newest(&self) -> u64 {
        self.cursor.next_sequence - 1
    }

    /// The records the ring holds at most.
    pub fn capacity(&self) -> usize {
        self.slots.capacity()
    }
}

impl<R: FixedRecord> RingReader<R> {
    /// The number of the newest whole record, zero before the first.
    pub fn newest(&self) -> u64 {
        self.slots.newest()
    }

    /// The records the ring holds at most.
    pub fn capacity(&self) -> usize {
        self.slots.capacity()
    }

    /// The record numbered `sequence`, if it is still in the ring.
    pub fn get(&self, sequence: u64) -> RingRead<R> {
        let mut buffer = R::EMPTY_WORDS;
        let words = buffer.as_mut();
        match self.slots.get(sequence, words) {
            SlotRead::Whole => RingRead::Record(R::from_words(words)),
            SlotRead::NotYet => RingRead::NotYet,
            SlotRead::Overwritten => RingRead::Overwritten,
        }
    }

    /// Visits, oldest first, every record numbered after `after` and up to the newest when
    /// the read starts, with its number; counts those overwritten before they were read.
    /// Never waits for the writer, never allocates.
    pub fn read_after(&self, after: u64, mut visit: impl FnMut(u64, R)) -> ReadAfter {
        self.read_after_while(after, |sequence, record| {
            visit(sequence, record);
            ControlFlow::Continue(())
        })
    }

    /// Visits, oldest first, the records numbered after `after`, up to the newest when the
    /// read starts, until `visit` breaks: the record it breaks on is the last read, and
    /// `ReadAfter::last` names it. Counts the records overwritten before they were read, up to
    /// there. Never waits for the writer, never allocates.
    pub fn read_after_while(
        &self,
        after: u64,
        mut visit: impl FnMut(u64, R) -> ControlFlow<()>,
    ) -> ReadAfter {
        let mut buffer = R::EMPTY_WORDS;
        let words = buffer.as_mut();
        self.slots.read_after(after, words, |sequence, whole| {
            visit(sequence, R::from_words(whole))
        })
    }
}

impl<R: FixedRecord> fmt::Debug for SequencedRing<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_ring::<R>(f, "SequencedRing", self.newest(), self.capacity())
    }
}

impl<R: FixedRecord> fmt::Debug for RingReader<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_ring::<R>(f, "RingReader", self.newest(), self.capacity())
    }
}

/// What the ring and its reader show of the ring: its newest number, its capacity and the words
/// of a record of `R`.
fn debug_ring<R: FixedRecord>(
    f: &mut fmt::Formatter<'_>,
    name: &str,
    newest: u64,
    capacity: usize,
) -> fmt::Result {
    f.debug_struct(name)
        .field("newest", &newest)
        .field("capacity", &capacity)
        .field("record_words", &R::WORDS)
        .finish()
}

/// The atomics and the fence the ring is written with: the machine's, or, in the tests, a
/// model checker's that explores every interleaving.
trait MemoryModel {
    type Word: Word64;
    fn fence(order: Ordering);
}

/// The machine's atomics.
struct Hardware;

impl MemoryModel for Hardware {
    type Word = AtomicU64;

    #[inline]
    fn fence(order: Ordering) {
        std::sync::atomic::fence(order);
    }
}

/// The stamp of the whole record numbered `sequence`; the one being written is one less.
/// Numbers stay under 2^63, which a ring written a billion times a second reaches in three
/// centuries.
#[inline]
const fn whole_stamp(sequence: u64) -> u64 {
    sequence << 1
}

/// The slots of a ring: each a stamp followed by the words of its record, side by side, and
/// the number of the newest whole record.
struct Slots<M: MemoryModel> {
    cells: Box<[M::Word]>,
    /// Words per slot: the stamp, then the record.
    stride: usize,
    /// Slots, each holding one record.
    slot_count: usize,
    /// The number of the newest whole record: the writer stores it at each record, so it
    /// lives alone on its cache line, away from the fields every reader reads.
    newest: CacheAligned<M::Word>,
}

/// What reading one slot found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SlotRead {
    Whole,
    NotYet,
    Overwritten,
}

impl<M: MemoryModel> Slots<M> {
    fn new(capacity: NonZeroUsize, record_words: usize) -> Self {
        let stride = record_words + 1;
        let cells = (0..capacity.get().saturating_mul(stride))
            .map(|_| M::Word::new(0))
            .collect();
        Self {
            cells,
            stride,
            slot_count: capacity.get(),
            newest: CacheAligned(M::Word::new(0)),
        }
    }

    fn capacity(&self) -> usize {
        self.slot_count
    }

    #[inline]
    fn newest(&self) -> u64 {
        self.newest.load(Ordering::Acquire)
    }

    /// The slot of the record numbered `sequence`, from 1.
    #[inline]
    fn slot_of(&self, sequence: u64) -> usize {
        ((sequence - 1) % self.slot_count as u64) as usize
    }

    /// The stamp and the words of slot `slot`.
    #[inline]
    fn slot(&self, slot: usize) -> (&M::Word, &[M::Word]) {
        let start = slot * self.stride;
        let (stamp, words) = self.cells[start..start + self.stride].split_at(1);
        (&stamp[0], words)
    }

    /// Writes `words` as the record numbered `sequence` into slot `slot`, then publishes it.
    /// One writer only.
    #[inline]
    fn write(&self, slot: usize, sequence: u64, words: &[u64]) {
        let (stamp, cells) = self.slot(slot);
        let whole = whole_stamp(sequence);
        stamp.store(whole - 1, Ordering::Relaxed);
        M::fence(Ordering::Release);
        for (cell, &word) in cells.iter().zip(words) {
            cell.store(word, Ordering::Relaxed);
        }
        stamp.store(whole, Ordering::Release);
        self.newest.store(sequence, Ordering::Release);
    }

    /// Copies the record numbered `sequence` of slot `slot` into `out`, kept only if whole.
    #[inline]
    fn read_slot(&self, slot: usize, sequence: u64, out: &mut [u64]) -> SlotRead {
        let (stamp, cells) = self.slot(slot);
        let whole = whole_stamp(sequence);
        let before = stamp.load(Ordering::Acquire);
        if before != whole {
            return if before > whole {
                SlotRead::Overwritten
            } else {
                SlotRead::NotYet
            };
        }
        for (word, cell) in out.iter_mut().zip(cells) {
            *word = cell.load(Ordering::Relaxed);
        }
        M::fence(Ordering::Acquire);
        if stamp.load(Ordering::Relaxed) == before {
            SlotRead::Whole
        } else {
            SlotRead::Overwritten
        }
    }

    /// Reads the record numbered `sequence` into `out`.
    fn get(&self, sequence: u64, out: &mut [u64]) -> SlotRead {
        if sequence == 0 || sequence > self.newest() {
            return SlotRead::NotYet;
        }
        self.read_slot(self.slot_of(sequence), sequence, out)
    }

    /// Visits every whole record after `after`, up to the newest when the read starts, until
    /// `visit` breaks.
    fn read_after(
        &self,
        after: u64,
        out: &mut [u64],
        mut visit: impl FnMut(u64, &[u64]) -> ControlFlow<()>,
    ) -> ReadAfter {
        let newest = self.newest();
        if after >= newest {
            return ReadAfter {
                last: after,
                missed: 0,
            };
        }
        // The oldest record the ring may still hold.
        let oldest = newest.saturating_sub(self.slot_count as u64 - 1).max(1);
        let first = (after + 1).max(oldest);
        let mut missed = first - (after + 1);
        let mut slot = self.slot_of(first);
        for sequence in first..=newest {
            match self.read_slot(slot, sequence, out) {
                SlotRead::Whole => {
                    if visit(sequence, out).is_break() {
                        return ReadAfter {
                            last: sequence,
                            missed,
                        };
                    }
                }
                SlotRead::NotYet | SlotRead::Overwritten => missed += 1,
            }
            slot += 1;
            if slot == self.slot_count {
                slot = 0;
            }
        }
        ReadAfter {
            last: newest,
            missed,
        }
    }
}

/// Where the one writer of a ring stands: the next number and the slot it goes to.
struct WriterCursor {
    next_sequence: u64,
    next_slot: usize,
}

impl WriterCursor {
    const fn new() -> Self {
        Self {
            next_sequence: 1,
            next_slot: 0,
        }
    }

    /// Writes `words` as the next record and returns its number.
    #[inline]
    fn push<M: MemoryModel>(&mut self, slots: &Slots<M>, words: &[u64]) -> u64 {
        let sequence = self.next_sequence;
        slots.write(self.next_slot, sequence, words);
        self.next_sequence += 1;
        self.next_slot += 1;
        if self.next_slot == slots.capacity() {
            self.next_slot = 0;
        }
        sequence
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use core::ops::ControlFlow;
    use std::sync::atomic::Ordering;

    use super::{
        FixedRecord, MemoryModel, ReadAfter, RingRead, RingReader, SequencedRing, SlotRead, Slots,
        WriterCursor,
    };

    /// A record whose two words say the same number in two ways: a record copied half from
    /// one write and half from another never passes for whole.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Pair(u64);

    impl FixedRecord for Pair {
        const WORDS: usize = 2;
        type Words = [u64; Self::WORDS];
        const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

        fn to_words(&self, out: &mut [u64]) {
            out[0] = self.0;
            out[1] = !self.0;
        }

        fn from_words(words: &[u64]) -> Self {
            assert_eq!(words[0], !words[1], "a torn record was taken for whole");
            Self(words[0])
        }
    }

    fn capacity(slots: usize) -> NonZeroUsize {
        NonZeroUsize::new(slots).unwrap_or(NonZeroUsize::MIN)
    }

    /// A record of 40 words, past the 32 the ring once took at most: each word says its rank
    /// and the record's value.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Wide([u64; 40]);

    impl Wide {
        fn of(value: u64) -> Self {
            Self(core::array::from_fn(|rank| (value << 8) | rank as u64))
        }
    }

    impl FixedRecord for Wide {
        const WORDS: usize = 40;
        type Words = [u64; Self::WORDS];
        const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

        fn to_words(&self, out: &mut [u64]) {
            out.copy_from_slice(&self.0);
        }

        fn from_words(words: &[u64]) -> Self {
            let mut record = Self::EMPTY_WORDS;
            record.copy_from_slice(words);
            Self(record)
        }
    }

    #[test]
    fn a_record_of_more_than_32_words_is_written_and_read_back() {
        let mut ring = SequencedRing::<Wide>::new(capacity(2));
        let reader = ring.reader();
        for value in 1..=3 {
            ring.push(Wide::of(value));
        }
        assert_eq!(reader.get(1), RingRead::Overwritten);
        assert_eq!(reader.get(2), RingRead::Record(Wide::of(2)));
        assert_eq!(reader.get(3), RingRead::Record(Wide::of(3)));
        let mut seen = Vec::new();
        reader.read_after(0, |sequence, record| seen.push((sequence, record)));
        assert_eq!(seen, [(2, Wide::of(2)), (3, Wide::of(3))]);
    }

    #[test]
    fn records_are_numbered_and_overwritten_oldest_first() {
        let mut ring = SequencedRing::<Pair>::new(capacity(3));
        let reader = ring.reader();
        assert_eq!(reader.newest(), 0);
        assert_eq!(reader.get(0), RingRead::NotYet);
        assert_eq!(reader.get(1), RingRead::NotYet);
        for value in 1..=5 {
            assert_eq!(ring.push(Pair(value * 10)), value);
        }
        assert_eq!(ring.newest(), 5);
        assert_eq!(reader.newest(), 5);
        assert_eq!(reader.get(2), RingRead::Overwritten);
        assert_eq!(reader.get(3), RingRead::Record(Pair(30)));
        assert_eq!(reader.get(5), RingRead::Record(Pair(50)));
        assert_eq!(reader.get(6), RingRead::NotYet);
    }

    /// A ring of four records pushed the records 1 to 10, the first six overwritten, and a
    /// reader of it.
    fn overwritten_ring() -> (SequencedRing<Pair>, RingReader<Pair>) {
        let mut ring = SequencedRing::<Pair>::new(capacity(4));
        let reader = ring.reader();
        for value in 1..=10 {
            ring.push(Pair(value));
        }
        (ring, reader)
    }

    #[test]
    fn a_late_reader_counts_what_it_missed() {
        let (_ring, reader) = overwritten_ring();
        let mut seen = Vec::new();
        let read = reader.read_after(2, |sequence, record| seen.push((sequence, record.0)));
        assert_eq!(
            read,
            ReadAfter {
                last: 10,
                missed: 4
            }
        );
        assert_eq!(seen, [(7, 7), (8, 8), (9, 9), (10, 10)]);
        seen.clear();
        let read = reader.read_after(8, |sequence, record| seen.push((sequence, record.0)));
        assert_eq!(
            read,
            ReadAfter {
                last: 10,
                missed: 0
            }
        );
        assert_eq!(seen, [(9, 9), (10, 10)]);
        let read = reader.read_after(10, |_, _| seen.push((0, 0)));
        assert_eq!(
            read,
            ReadAfter {
                last: 10,
                missed: 0
            }
        );
        let read = reader.read_after(12, |_, _| seen.push((0, 0)));
        assert_eq!(
            read,
            ReadAfter {
                last: 12,
                missed: 0
            }
        );
        assert_eq!(seen.len(), 2);
    }

    #[test]
    fn a_read_stops_where_its_visit_breaks() {
        let (_ring, reader) = overwritten_ring();
        let mut seen = Vec::new();
        // Records 1 to 6 were overwritten; the read stops on the second record it takes.
        let read = reader.read_after_while(0, |sequence, record| {
            seen.push((sequence, record.0));
            if seen.len() == 2 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        assert_eq!(read, ReadAfter { last: 8, missed: 6 });
        assert_eq!(seen, [(7, 7), (8, 8)]);
        // Going on from there reads the rest, and nothing missed.
        seen.clear();
        let read = reader.read_after_while(read.last, |sequence, record| {
            seen.push((sequence, record.0));
            ControlFlow::Continue(())
        });
        assert_eq!(
            read,
            ReadAfter {
                last: 10,
                missed: 0
            }
        );
        assert_eq!(seen, [(9, 9), (10, 10)]);
        // A break on the first record read names it.
        let read = reader.read_after_while(8, |_, _| ControlFlow::Break(()));
        assert_eq!(read, ReadAfter { last: 9, missed: 0 });
    }

    #[test]
    fn the_newest_number_is_alone_on_its_line() {
        // Starting a line and filling it, the number leaves no room on it for another field.
        let slots = Slots::<super::Hardware>::new(capacity(4), Pair::WORDS);
        let line = t3dd_alloc::CACHE_ALIGNMENT_BYTES as usize;
        assert_eq!(align_of_val(&slots.newest), line);
        assert_eq!(size_of_val(&slots.newest), line);
    }

    #[test]
    fn a_reader_outlives_its_writer() {
        let mut ring = SequencedRing::<Pair>::new(capacity(2));
        ring.push(Pair(1));
        let reader = ring.reader().clone();
        drop(ring);
        assert_eq!(reader.get(1), RingRead::Record(Pair(1)));
        assert_eq!(reader.capacity(), 2);
    }

    /// The atomics of the model checker: every interleaving of the threads, and the values a
    /// relaxed load may see, are explored.
    struct Explored;

    impl MemoryModel for Explored {
        type Word = loom::sync::atomic::AtomicU64;

        fn fence(order: Ordering) {
            loom::sync::atomic::fence(order);
        }
    }

    /// The words of the record numbered `sequence`, as `Pair` writes them.
    fn pair_words(sequence: u64) -> [u64; 2] {
        [sequence, !sequence]
    }

    /// How many times the model checker may switch threads where a thread could have gone
    /// on, in one execution, when `LOOM_MAX_PREEMPTIONS` does not say: two keeps the test
    /// within seconds; a deeper exploration is `LOOM_MAX_PREEMPTIONS=3 cargo test --release
    /// -p t3dd_collections readers_never_take`.
    const PREEMPTION_BOUND: usize = 2;

    /// One writer and two readers on a ring of two slots, under the model checker: the
    /// writer goes once around and a half, one reader reads after zero, the other reads each
    /// number. No interleaving explored ever lets a reader take a record that is not whole,
    /// or a record under another's number.
    #[test]
    fn readers_never_take_a_half_written_record() {
        let mut model = loom::model::Builder::new();
        if model.preemption_bound.is_none() {
            model.preemption_bound = Some(PREEMPTION_BOUND);
        }
        model.check(|| {
            let slots = loom::sync::Arc::new(Slots::<Explored>::new(capacity(2), Pair::WORDS));
            let after_zero = {
                let slots = loom::sync::Arc::clone(&slots);
                loom::thread::spawn(move || {
                    let mut out = [0_u64; 2];
                    let mut last = 0;
                    let read = slots.read_after(0, &mut out, |sequence, words| {
                        assert_eq!(words, pair_words(sequence));
                        assert!(sequence > last);
                        last = sequence;
                        ControlFlow::Continue(())
                    });
                    assert!(read.last >= last);
                })
            };
            let each_number = {
                let slots = loom::sync::Arc::clone(&slots);
                loom::thread::spawn(move || {
                    let mut out = [0_u64; 2];
                    for sequence in 1..=3 {
                        if slots.get(sequence, &mut out) == SlotRead::Whole {
                            assert_eq!(out, pair_words(sequence));
                        }
                    }
                })
            };
            let mut cursor = WriterCursor::new();
            for sequence in 1..=3 {
                assert_eq!(cursor.push(&slots, &pair_words(sequence)), sequence);
            }
            assert!(after_zero.join().is_ok());
            assert!(each_number.join().is_ok());
        });
    }
}
