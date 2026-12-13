//! The words of the records of the board, written once per kind of value (`frame.md` amendment
//! 53 point 7): each record and each of its parts is declared through `in_words!`, which lists
//! its fields once and writes them and reads them back in that order, a word each (an array of
//! counts, a word per count).

use super::word_of;
use crate::clock::{ClockMode, StepMode};
use crate::clock_source::ClockSourceKind;
use crate::conductor::{ViewRunState, WaitMethod};

/// Fixed (format): the word of an absent value. No step, instant, track or stage reaches it.
const ABSENT: u64 = u64::MAX;

/// Writes the words of a record, in their order.
pub(super) struct WordsOut<'a> {
    out: &'a mut [u64],
    at: usize,
}

impl<'a> WordsOut<'a> {
    /// Writes into `out`, from its first word.
    pub(super) fn new(out: &'a mut [u64]) -> Self {
        Self { out, at: 0 }
    }

    fn put(&mut self, word: u64) {
        if let Some(slot) = self.out.get_mut(self.at) {
            *slot = word;
        }
        self.at += 1;
    }
}

/// Reads the words of a record back, in the order they were written.
pub(super) struct WordsIn<'a> {
    words: &'a [u64],
    at: usize,
}

impl<'a> WordsIn<'a> {
    /// Reads `words`, from the first.
    pub(super) fn new(words: &'a [u64]) -> Self {
        Self { words, at: 0 }
    }

    fn take(&mut self) -> u64 {
        let word = self.words.get(self.at).copied().unwrap_or(ABSENT);
        self.at += 1;
        word
    }
}

/// A value kept in one word.
pub(super) trait Word: Sized {
    /// What a word that names no value reads as, in a field that is never absent: the greatest
    /// number, `false`, or, for a choice, the variant it names as its fallback in
    /// `choice_words!`.
    const MISFIT: Self;

    /// Its word.
    fn word(&self) -> u64;

    /// The value of `word`, if it names one.
    fn of_word(word: u64) -> Option<Self>;
}

/// A value kept in a fixed number of words, written and read back in their order.
pub(super) trait Words: Sized {
    /// Fixed (format): its words.
    const LEN: usize;

    /// Writes its words.
    fn put(&self, out: &mut WordsOut<'_>);

    /// Reads it back.
    fn take(words: &mut WordsIn<'_>) -> Self;
}

impl<T: Word> Words for T {
    /// Fixed (format): a value in one word.
    const LEN: usize = 1;

    fn put(&self, out: &mut WordsOut<'_>) {
        out.put(self.word());
    }

    fn take(words: &mut WordsIn<'_>) -> Self {
        T::of_word(words.take()).unwrap_or(T::MISFIT)
    }
}

/// An absent value is `ABSENT`; a word that names no value reads as absent.
impl<T: Word> Words for Option<T> {
    /// Fixed (format): a value or its absence in one word.
    const LEN: usize = 1;

    fn put(&self, out: &mut WordsOut<'_>) {
        out.put(self.as_ref().map_or(ABSENT, Word::word));
    }

    fn take(words: &mut WordsIn<'_>) -> Self {
        let word = words.take();
        (word != ABSENT).then_some(word).and_then(T::of_word)
    }
}

/// Counts by kind, a word each, in their order.
impl<const N: usize> Words for [u64; N] {
    const LEN: usize = N;

    fn put(&self, out: &mut WordsOut<'_>) {
        for count in self {
            out.put(*count);
        }
    }

    fn take(words: &mut WordsIn<'_>) -> Self {
        // Made in the order of the places, the first first.
        core::array::from_fn(|_| words.take())
    }
}

impl Word for u64 {
    const MISFIT: Self = u64::MAX;

    fn word(&self) -> u64 {
        *self
    }

    fn of_word(word: u64) -> Option<Self> {
        Some(word)
    }
}

impl Word for bool {
    const MISFIT: Self = false;

    fn word(&self) -> u64 {
        u64::from(*self)
    }

    fn of_word(word: u64) -> Option<Self> {
        Some(word != 0)
    }
}

/// The numbers narrower than a word: a word too wide for one names none, and reads as the
/// greatest in a field that is never absent.
macro_rules! narrow_words {
    ($($number:ty),* $(,)?) => {$(
        impl Word for $number {
            const MISFIT: Self = <$number>::MAX;

            fn word(&self) -> u64 {
                u64::from(*self)
            }

            fn of_word(word: u64) -> Option<Self> {
                <$number>::try_from(word).ok()
            }
        }
    )*};
}

narrow_words!(u16, u32);

/// The choices kept by their rank (`rank`, `from_rank`), each with the variant a word that names
/// none reads as.
macro_rules! choice_words {
    ($($choice:ty => $misfit:expr),* $(,)?) => {$(
        impl Word for $choice {
            const MISFIT: Self = $misfit;

            fn word(&self) -> u64 {
                word_of(self.rank())
            }

            fn of_word(word: u64) -> Option<Self> {
                usize::try_from(word).ok().and_then(<$choice>::from_rank)
            }
        }
    )*};
}

choice_words!(
    super::RoleWord => super::RoleWord::Authority,
    super::StateWord => super::StateWord::Awake,
    super::DueWord => super::DueWord::Now,
    StepMode => StepMode::Fixed,
    ClockMode => ClockMode::Realtime,
    WaitMethod => WaitMethod::Park,
    ViewRunState => ViewRunState::Closed,
    ClockSourceKind => ClockSourceKind::Test,
);

/// Declares a record of the board, or a part of one, with its words: its fields, listed once,
/// written and read back in their order (`Words`), each in the words of its kind.
macro_rules! in_words {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $(
                $(#[$field_meta:meta])*
                $field_vis:vis $field:ident: $kind:ty
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis struct $name {
            $(
                $(#[$field_meta])*
                $field_vis $field: $kind,
            )*
        }

        impl $crate::commands::board::words::Words for $name {
            const LEN: usize =
                0 $(+ <$kind as $crate::commands::board::words::Words>::LEN)*;

            fn put(&self, out: &mut $crate::commands::board::words::WordsOut<'_>) {
                $($crate::commands::board::words::Words::put(&self.$field, out);)*
            }

            fn take(words: &mut $crate::commands::board::words::WordsIn<'_>) -> Self {
                // A struct expression is evaluated in the order its fields are written: the
                // order they were put in.
                Self {
                    $($field: <$kind as $crate::commands::board::words::Words>::take(words),)*
                }
            }
        }
    };
}

pub(super) use in_words;

/// Makes each record a `FixedRecord` of its words.
macro_rules! fixed_records {
    ($($record:ty),* $(,)?) => {$(
        impl t3dd_collections::FixedRecord for $record {
            /// Fixed (format): the words of the record, a word for each of its values.
            const WORDS: usize = <$record as $crate::commands::board::words::Words>::LEN;
            type Words = [u64; Self::WORDS];
            const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

            fn to_words(&self, out: &mut [u64]) {
                $crate::commands::board::words::Words::put(
                    self,
                    &mut $crate::commands::board::words::WordsOut::new(out),
                );
            }

            fn from_words(words: &[u64]) -> Self {
                $crate::commands::board::words::Words::take(
                    &mut $crate::commands::board::words::WordsIn::new(words),
                )
            }
        }
    )*};
}

pub(super) use fixed_records;
