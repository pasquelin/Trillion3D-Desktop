//! The two forms of a record: in the ring of the thread that writes it, Rust values with the
//! reference of its site; in the history, sixteen words with the rank of its site. Both are
//! 128 bytes. The service turns one into the other, never the writer.

use t3dd_alloc::{CACHE_ALIGNMENT_BYTES, CacheAligned};
use t3dd_base::{ENCODED_ARGS_WORDS, EncodedArgs, Nanos, high_half, low_half, word_of_halves};
use t3dd_collections::FixedRecord;

use crate::level::JournalLevel;
use crate::site::JournalSite;

/// Fixed (format): the size of a record, in either form: a header of 24 bytes and 104 bytes
/// of encoded arguments. An invariant of the format: two lines of 64 bytes, one of 128, so
/// that two records never share a line.
pub const RECORD_BYTES: usize = 128;

/// The marks of a record: its level, whether it names a subject, whether it is a gap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Marks(u32);

impl Marks {
    /// Fixed (format): the bits of the level, its number, 1 to 5, in the three low bits.
    const LEVEL_MASK: u32 = 0b111;
    /// Fixed (format): the bit above the level that says the record names a subject: its two
    /// first values are a handle and a step.
    const SUBJECT: u32 = 1 << 3;
    /// Fixed (format): the bit above it that says the record is a gap: the records a ring
    /// lost, by level, in its five values.
    const GAP: u32 = 1 << 4;
    /// Fixed (structure): the bit above it, in the ring of a writer only, that says the record is
    /// the first its thread wrote after it went from one of its two rings to the other: it comes
    /// after a record of the other of the same instant.
    const CHANGES_RING: u32 = 1 << 5;

    /// The marks of a record of `level`.
    pub(crate) const fn of(level: JournalLevel) -> Self {
        Self(level.number() as u32)
    }

    /// The same marks, saying a subject is there.
    pub(crate) const fn with_subject(self) -> Self {
        Self(self.0 | Self::SUBJECT)
    }

    /// The same marks, saying the record is a gap.
    pub(crate) const fn as_gap(self) -> Self {
        Self(self.0 | Self::GAP)
    }

    /// The same marks, saying the thread of the record went to its other ring to write it.
    pub(crate) const fn changing_ring(self) -> Self {
        Self(self.0 | Self::CHANGES_RING)
    }

    /// Whether the thread of the record went to its other ring to write it.
    pub(crate) const fn changes_ring(self) -> bool {
        self.0 & Self::CHANGES_RING != 0
    }

    /// The marks the history keeps: without those that only order the rings.
    pub(crate) const fn for_the_history(self) -> Self {
        Self(self.0 & !Self::CHANGES_RING)
    }

    /// The level of the record.
    pub(crate) fn level(self) -> Option<JournalLevel> {
        JournalLevel::from_number(self.0 & Self::LEVEL_MASK)
    }

    /// Whether the record names a subject.
    pub(crate) const fn has_subject(self) -> bool {
        self.0 & Self::SUBJECT != 0
    }

    /// Whether the record is a gap.
    pub(crate) const fn is_gap(self) -> bool {
        self.0 & Self::GAP != 0
    }

    /// The marks as a word of the history.
    pub(crate) const fn bits(self) -> u32 {
        self.0
    }

    /// The marks read back from a word of the history.
    pub(crate) const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }
}

/// A record in the ring of the thread that writes it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WriterRecord {
    /// The site that wrote it.
    pub(crate) site: &'static JournalSite,
    /// When it was written, by the journal's monotonic clock.
    pub(crate) instant: Nanos,
    /// Its marks. The thread is not written: the service knows it by the ring.
    pub(crate) marks: Marks,
    /// Its values.
    pub(crate) args: EncodedArgs,
}

/// A slot of the ring of a writer: a record aligned on the cache line, so that it starts a
/// line and two records never share one; the writer and the service draining just behind it
/// never touch the same line.
pub(crate) type RingSlot = CacheAligned<WriterRecord>;

/// A record of the history: what the service stores, words only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HistoryRecord {
    /// When it was written.
    pub(crate) instant: Nanos,
    /// The rank of its site; zero for a gap.
    pub(crate) rank: u32,
    /// The number of the thread that wrote it; `NO_THREAD` for a gap of records no ring held.
    pub(crate) thread: u32,
    /// Its marks.
    pub(crate) marks: Marks,
    /// Its values.
    pub(crate) args: EncodedArgs,
}

/// Fixed (format): the words of the header of a record of the history: the instant, the rank
/// and the thread, the marks.
const HISTORY_HEADER_WORDS: usize = 3;

impl FixedRecord for HistoryRecord {
    const WORDS: usize = HISTORY_HEADER_WORDS + ENCODED_ARGS_WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        out[0] = self.instant.0;
        out[1] = word_of_halves(self.rank, self.thread);
        out[2] = u64::from(self.marks.bits());
        out[HISTORY_HEADER_WORDS..].copy_from_slice(&self.args.to_words());
    }

    fn from_words(words: &[u64]) -> Self {
        let (rank, thread) = (low_half(words[1]), high_half(words[1]));
        let marks = low_half(words[2]);
        let mut args = [0; ENCODED_ARGS_WORDS];
        args.copy_from_slice(&words[HISTORY_HEADER_WORDS..]);
        Self {
            instant: Nanos(words[0]),
            rank,
            thread,
            marks: Marks::from_bits(marks),
            args: EncodedArgs::from_words(&args),
        }
    }
}

// Sixteen words: the 128 bytes of the format.
const _: () = assert!(HistoryRecord::WORDS * size_of::<u64>() == RECORD_BYTES);
// In the ring of a writer, on a target of 64-bit pointers: 8 bytes of reference, 8 of
// instant, 4 of marks, 104 of values, and the 4 bytes of the thread's place left empty.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<WriterRecord>() == RECORD_BYTES);
// A slot of a writer's ring starts a cache line, and takes the 128 bytes of the format on
// every target: one line where the line is 128 bytes, two where it is 64; on a target of
// 32-bit pointers, the record's 120 bytes are padded to them.
const _: () = assert!(align_of::<RingSlot>() as u64 == CACHE_ALIGNMENT_BYTES as u64);
const _: () = assert!(size_of::<RingSlot>() == RECORD_BYTES);

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::handle_at_generation;
    use t3dd_base::{EncodeArg, EncodedArgs, Nanos, TickIndex};
    use t3dd_collections::FixedRecord;

    use super::{HistoryRecord, Marks};
    use crate::level::JournalLevel;

    fn written(values: &[&dyn EncodeArg]) -> EncodedArgs {
        let mut args = EncodedArgs::EMPTY;
        args.writer().write_all(values);
        args
    }

    #[test]
    fn a_record_of_the_history_turns_into_words_and_back() {
        let record = HistoryRecord {
            instant: Nanos(u64::MAX - 3),
            rank: 7,
            thread: u32::MAX,
            marks: Marks::of(JournalLevel::Warning).with_subject(),
            args: written(&[
                &handle_at_generation(17, 3),
                &TickIndex(9),
                &"text",
                &1.5_f64,
            ]),
        };
        let mut words = [0; HistoryRecord::WORDS];
        record.to_words(&mut words);
        assert_eq!(HistoryRecord::from_words(&words), record);
        assert_eq!(record.marks.level(), Some(JournalLevel::Warning));
        assert!(record.marks.has_subject());
        assert!(!record.marks.is_gap());
        assert!(Marks::of(JournalLevel::Error).as_gap().is_gap());
    }
}
