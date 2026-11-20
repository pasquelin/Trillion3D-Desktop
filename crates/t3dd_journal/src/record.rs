//! The two forms of a record: in the ring of the thread that writes it, Rust values with the
//! reference of its site; in the history, sixteen words with the rank of its site. Both are
//! 128 bytes. The service turns one into the other, never the writer.

use t3dd_base::{ArgKind, ENCODED_ARGS_SLOTS, ENCODED_ARGS_WORDS, EncodedArgs, Nanos};
use t3dd_collections::FixedRecord;

use crate::level::JournalLevel;
use crate::site::JournalSite;

/// The size of a record, in either form: an header of 24 bytes and 104 bytes of encoded
/// arguments. An invariant of the format: two lines of 64 bytes, one of 128, so that two
/// records never share a line.
pub const RECORD_BYTES: usize = 128;

/// The marks of a record: its level, whether it names a subject, whether it is a gap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Marks(u32);

impl Marks {
    /// The bits of the level: its number, 1 to 5.
    const LEVEL_MASK: u32 = 0b111;
    /// The record names a subject: its two first values are a handle and a step.
    const SUBJECT: u32 = 1 << 3;
    /// The record is a gap: the records a ring lost, by level, in its five values.
    const GAP: u32 = 1 << 4;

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
    /// The number of the thread that wrote it.
    pub(crate) thread: u32,
    /// Its marks.
    pub(crate) marks: Marks,
    /// Its values.
    pub(crate) args: EncodedArgs,
}

/// A record of the history: what the service stores, words only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HistoryRecord {
    /// When it was written.
    pub(crate) instant: Nanos,
    /// The rank of its site; zero for a gap.
    pub(crate) rank: u32,
    /// The number of the thread that wrote it; zero for records whose thread is unknown.
    pub(crate) thread: u32,
    /// Its marks.
    pub(crate) marks: Marks,
    /// Its values.
    pub(crate) args: EncodedArgs,
}

/// The words of the header of a record of the history: the instant, the rank and the thread,
/// the marks.
const HISTORY_HEADER_WORDS: usize = 3;

impl FixedRecord for HistoryRecord {
    const WORDS: usize = HISTORY_HEADER_WORDS + ENCODED_ARGS_WORDS;

    fn to_words(&self, out: &mut [u64]) {
        out[0] = self.instant.0;
        out[1] = u64::from(self.rank) | (u64::from(self.thread) << u32::BITS);
        out[2] = u64::from(self.marks.bits());
        out[HISTORY_HEADER_WORDS..].copy_from_slice(&self.args.to_words());
    }

    fn from_words(words: &[u64]) -> Self {
        let (rank, thread) = halves(words[1]);
        let (marks, _) = halves(words[2]);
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
const _: () = assert!(HistoryRecord::WORDS * 8 == RECORD_BYTES);
// In the ring of a writer, on a target of 64-bit pointers: 8 bytes of reference, 8 of
// instant, 4 of thread, 4 of marks, 104 of values.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<WriterRecord>() == RECORD_BYTES);

/// The low and high 32 bits of a word.
fn halves(word: u64) -> (u32, u32) {
    let [b0, b1, b2, b3, b4, b5, b6, b7] = word.to_le_bytes();
    (
        u32::from_le_bytes([b0, b1, b2, b3]),
        u32::from_le_bytes([b4, b5, b6, b7]),
    )
}

/// The bits of the kind of one slot, in the word of the kinds of `EncodedArgs`, the kind of
/// slot 0 lowest (`core.md` §4: a 4-bit kind per slot).
const KIND_BITS: usize = 4;
const KIND_MASK: u64 = (1 << KIND_BITS) - 1;
/// The bits of the kinds of every slot; the bits above them are the buffer's own marks,
/// kept as they are.
const KINDS_MASK: u64 = (1 << (KIND_BITS * ENCODED_ARGS_SLOTS)) - 1;

/// The slots the first `values` values of `args` take: one each, and the `Continuation`
/// slots that follow a value of 128 bits or a long text.
fn leading_slots(args: &EncodedArgs, values: usize) -> usize {
    let kinds = args.to_words()[0];
    let kind_of = |slot: usize| (kinds >> (KIND_BITS * slot)) & KIND_MASK;
    let continuation = ArgKind::Continuation as u64;
    let mut slot = 0;
    for _ in 0..values {
        if slot >= ENCODED_ARGS_SLOTS {
            break;
        }
        slot += 1;
        while slot < ENCODED_ARGS_SLOTS && kind_of(slot) == continuation {
            slot += 1;
        }
    }
    slot
}

/// `args` without its first `values` values: the slots after them move to the front, with
/// their kinds; a text keeps its bytes and its mark of a cut, the buffer its own marks.
pub(crate) fn without_leading_values(args: &EncodedArgs, values: usize) -> EncodedArgs {
    let skip = leading_slots(args, values);
    if skip == 0 {
        return *args;
    }
    let words = args.to_words();
    let mut moved = [0; ENCODED_ARGS_WORDS];
    let kinds = words[0];
    moved[0] = ((kinds & KINDS_MASK) >> (KIND_BITS * skip)) | (kinds & !KINDS_MASK);
    let kept = ENCODED_ARGS_SLOTS - skip;
    moved[1..=kept].copy_from_slice(&words[1 + skip..]);
    EncodedArgs::from_words(&moved)
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::{
        ArgValue, EncodeArg, EncodedArgs, Nanos, NoNames, RawHandle, StableId, TickIndex,
        write_formatted,
    };
    use t3dd_collections::FixedRecord;

    use super::{HistoryRecord, Marks, without_leading_values};
    use crate::level::JournalLevel;

    fn handle() -> RawHandle {
        RawHandle::new(17, NonZeroU32::MIN.saturating_add(2))
    }

    fn written(values: &[&dyn EncodeArg]) -> EncodedArgs {
        let mut args = EncodedArgs::EMPTY;
        args.writer().write_all(values);
        args
    }

    fn formatted(template: &str, args: &EncodedArgs) -> String {
        let mut out = String::new();
        let written = write_formatted(template, &[], args.view(), &NoNames, &mut out);
        assert!(written.is_ok());
        out
    }

    #[test]
    fn a_record_of_the_history_turns_into_words_and_back() {
        let record = HistoryRecord {
            instant: Nanos(u64::MAX - 3),
            rank: 7,
            thread: u32::MAX,
            marks: Marks::of(JournalLevel::Warning).with_subject(),
            args: written(&[&handle(), &TickIndex(9), &"text", &1.5_f64]),
        };
        let mut words = [0; HistoryRecord::WORDS];
        record.to_words(&mut words);
        assert_eq!(HistoryRecord::from_words(&words), record);
        assert_eq!(record.marks.level(), Some(JournalLevel::Warning));
        assert!(record.marks.has_subject());
        assert!(!record.marks.is_gap());
        assert!(Marks::of(JournalLevel::Error).as_gap().is_gap());
    }

    #[test]
    fn the_subject_is_taken_off_the_values_of_the_message() {
        let id = StableId::from_parts(0x3f2a, 0x17);
        let long = "é".repeat(60);
        let args = written(&[&handle(), &TickIndex(9), &long.as_str(), &id, &3_u32]);
        let message = without_leading_values(&args, 2);
        let values: Vec<_> = message.view().values().collect();
        assert_eq!(values.len(), 3);
        // The text kept what it had, its mark of a cut included.
        assert!(matches!(
            values[0],
            ArgValue::Text {
                truncated: true,
                ..
            }
        ));
        assert_eq!(values[1], ArgValue::StableId(id));
        assert_eq!(values[2], ArgValue::Unsigned(3));
        let ArgValue::Text { text, .. } = values[0] else {
            panic!("the first value of the message is its text");
        };
        assert_eq!(formatted("{} {} {}", &message), format!("{text}… {id} 3"));
        // Nothing to take off, or everything.
        assert_eq!(without_leading_values(&args, 0), args);
        assert!(without_leading_values(&args, 5).view().is_empty());
    }

    #[test]
    fn a_dropped_mark_stays_when_the_subject_is_taken_off() {
        let subject = handle();
        let tick = TickIndex(1);
        let mut values: Vec<&dyn EncodeArg> = vec![&subject, &tick];
        let numbers: Vec<u8> = (1..=12).collect();
        values.extend(numbers.iter().map(|number| number as &dyn EncodeArg));
        let args = written(&values);
        assert!(args.view().dropped());
        let message = without_leading_values(&args, 2);
        assert!(message.view().dropped());
        assert_eq!(message.view().values().count(), 10);
        assert_eq!(formatted("{}", &message), "1");
    }
}
