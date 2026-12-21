//! The words of the records of the board, written once per kind of value (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment
//! 53 point 9): each record and each of its parts is declared through `in_words!`, which lists
//! its fields once and writes them and reads them back in that order, a word each (an array of
//! counts, a word per count, a rate in two words, an absent part in as many absent words).

use t3dd_base::{NAME_KEY_MAX_BYTES, NameKey, Rate};

use crate::clock::{ClockMode, StepMode};
use crate::clock_source::ClockSourceKind;
use crate::conductor::{ViewRunState, WaitMethod};

/// Fixed (format): the word of an absent value. No step, instant, track or stage reaches it,
/// and a part of several words held in an `Option` begins with a word that cannot be it
/// (`Words::FIRST_BOUNDED`, required at compile time).
const ABSENT: u64 = u64::MAX;

/// Fixed (format): what two words that name no rate read as, in a field that is never absent:
/// one a second. A rate the board wrote always names one.
const MISFIT_RATE: Rate = Rate::whole(1);

/// Writes the words of a record, in their order.
pub(crate) struct WordsOut<'a> {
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
pub(crate) struct WordsIn<'a> {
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

    /// The next word, not taken.
    fn next(&self) -> u64 {
        self.words.get(self.at).copied().unwrap_or(ABSENT)
    }

    /// Passes over `count` words.
    fn pass(&mut self, count: usize) {
        self.at += count;
    }
}

/// A value kept in one word.
pub(crate) trait Word: Sized {
    /// Whether its word never reaches `ABSENT`, whatever its value: a number narrower than a
    /// word, a yes or no, or a choice by its rank.
    const BOUNDED: bool;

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
pub(crate) trait Words: Sized {
    /// Fixed (format): its words.
    const LEN: usize;

    /// Whether its first word never reaches `ABSENT`, whatever its value: what a value of
    /// several words needs to be held in an `Option`, whose absence that word alone tells.
    const FIRST_BOUNDED: bool;

    /// Writes its words.
    fn put(&self, out: &mut WordsOut<'_>);

    /// Reads it back.
    fn take(words: &mut WordsIn<'_>) -> Self;

    /// Reads it back where it may be absent: none when its words name no value. By default,
    /// a value always.
    fn take_some(words: &mut WordsIn<'_>) -> Option<Self> {
        Some(Self::take(words))
    }
}

impl<T: Word> Words for T {
    /// Fixed (format): a value in one word.
    const LEN: usize = 1;
    const FIRST_BOUNDED: bool = T::BOUNDED;

    fn put(&self, out: &mut WordsOut<'_>) {
        out.put(self.word());
    }

    fn take(words: &mut WordsIn<'_>) -> Self {
        Self::take_some(words).unwrap_or(T::MISFIT)
    }

    fn take_some(words: &mut WordsIn<'_>) -> Option<Self> {
        T::of_word(words.take())
    }
}

/// An absent value is as many `ABSENT` words as the value has, its first one read alone; a
/// value whose words name none reads as absent, whatever word names none. A value in one word
/// is absent in one word, which its kind never reaches (`ABSENT`); a value of several words is
/// held in an `Option` only if its first word cannot be `ABSENT` (`FIRST_BOUNDED`): otherwise
/// the record does not compile.
impl<T: Words> Words for Option<T> {
    /// Fixed (format): a value or its absence in the words of the value.
    const LEN: usize = {
        assert!(
            T::LEN == 1 || T::FIRST_BOUNDED,
            "a value of several words held in an Option begins with a bounded word"
        );
        T::LEN
    };
    /// Its first word is `ABSENT` when it is absent.
    const FIRST_BOUNDED: bool = false;

    fn put(&self, out: &mut WordsOut<'_>) {
        match self {
            Some(value) => value.put(out),
            None => {
                for _ in 0..T::LEN {
                    out.put(ABSENT);
                }
            }
        }
    }

    fn take(words: &mut WordsIn<'_>) -> Self {
        if words.next() == ABSENT {
            words.pass(T::LEN);
            return None;
        }
        T::take_some(words)
    }
}

/// A rate, its numerator then its denominator.
impl Words for Rate {
    /// Fixed (format): two words, its terms.
    const LEN: usize = 2;
    /// Its numerator is narrower than a word.
    const FIRST_BOUNDED: bool = true;

    fn put(&self, out: &mut WordsOut<'_>) {
        out.put(u64::from(self.num()));
        out.put(u64::from(self.den()));
    }

    fn take(words: &mut WordsIn<'_>) -> Self {
        Self::take_some(words).unwrap_or(MISFIT_RATE)
    }

    fn take_some(words: &mut WordsIn<'_>) -> Option<Self> {
        // Both terms taken, in their order, whether they name a rate or not.
        let (num, den) = (words.take(), words.take());
        Rate::new(u32::try_from(num).ok()?, u32::try_from(den).ok()?).ok()
    }
}

/// Fixed (format): the bytes of a word.
const WORD_BYTES: usize = 8;

/// A short name, its bytes in place, zeros after its text, eight to a word: no text, no heap.
impl Words for NameKey {
    /// Fixed (format): the words its bytes fill.
    const LEN: usize = NAME_KEY_MAX_BYTES.div_ceil(WORD_BYTES);
    /// Its first byte, a letter or a zero, never fills a word with ones.
    const FIRST_BOUNDED: bool = true;

    fn put(&self, out: &mut WordsOut<'_>) {
        let bytes = self.padded_bytes();
        for chunk in bytes.chunks(WORD_BYTES) {
            let mut word = [0u8; WORD_BYTES];
            word[..chunk.len()].copy_from_slice(chunk);
            out.put(u64::from_le_bytes(word));
        }
    }

    fn take(words: &mut WordsIn<'_>) -> Self {
        Self::take_some(words).unwrap_or(crate::conductor::MAIN_OUTPUT)
    }

    fn take_some(words: &mut WordsIn<'_>) -> Option<Self> {
        let mut bytes = [0u8; NAME_KEY_MAX_BYTES];
        // Every word taken, in their order, whether they name a key or not.
        for chunk in bytes.chunks_mut(WORD_BYTES) {
            let word = words.take().to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
        let used = bytes
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(bytes.len());
        NameKey::new(core::str::from_utf8(&bytes[..used]).ok()?).ok()
    }
}

/// Counts by kind, a word each, in their order.
impl<const N: usize> Words for [u64; N] {
    const LEN: usize = N;
    const FIRST_BOUNDED: bool = false;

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
    const BOUNDED: bool = false;
    const MISFIT: Self = u64::MAX;

    fn word(&self) -> u64 {
        *self
    }

    fn of_word(word: u64) -> Option<Self> {
        Some(word)
    }
}

impl Word for bool {
    const BOUNDED: bool = true;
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
            const BOUNDED: bool = true;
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

/// The choices kept by their rank (`wide_word`, `from_wide_word`), each with the variant a word
/// that names none reads as.
macro_rules! choice_words {
    ($($choice:ty => $misfit:expr),* $(,)?) => {$(
        impl Word for $choice {
            const BOUNDED: bool = true;
            const MISFIT: Self = $misfit;

            fn word(&self) -> u64 {
                self.wide_word()
            }

            fn of_word(word: u64) -> Option<Self> {
                <$choice>::from_wide_word(word)
            }
        }
    )*};
}

choice_words!(
    super::RoleWord => super::RoleWord::Authority,
    super::StateWord => super::StateWord::Awake,
    super::DueWord => super::DueWord::Now,
    super::HoldWord => super::HoldWord::Free,
    StepMode => StepMode::Fixed,
    ClockMode => ClockMode::Realtime,
    WaitMethod => WaitMethod::Park,
    ViewRunState => ViewRunState::Closed,
    ClockSourceKind => ClockSourceKind::Test,
);

/// Declares a record of the board, or a part of one, with its words: its fields, listed once,
/// written and read back in their order (`Words`), each in the words of its kind. Where it may
/// be absent, it reads as none as soon as one of its fields names no value.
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

        impl $crate::commands::Words for $name {
            const LEN: usize = 0 $(+ <$kind as $crate::commands::Words>::LEN)*;
            // Its first field's, or none for a part without a field.
            const FIRST_BOUNDED: bool =
                [$(<$kind as $crate::commands::Words>::FIRST_BOUNDED,)* false][0];

            fn put(&self, out: &mut $crate::commands::WordsOut<'_>) {
                $($crate::commands::Words::put(&self.$field, out);)*
            }

            fn take(words: &mut $crate::commands::WordsIn<'_>) -> Self {
                // A struct expression is evaluated in the order its fields are written: the
                // order they were put in.
                Self {
                    $($field: <$kind as $crate::commands::Words>::take(words),)*
                }
            }

            fn take_some(words: &mut $crate::commands::WordsIn<'_>) -> Option<Self> {
                // Every field taken, in their order, whether each names a value or not; then
                // none if one does not.
                $(let $field = <$kind as $crate::commands::Words>::take_some(words);)*
                Some(Self { $($field: $field?,)* })
            }
        }
    };
}

pub(crate) use in_words;

/// Makes each record a `FixedRecord` of its words.
macro_rules! fixed_records {
    ($($record:ty),* $(,)?) => {$(
        impl t3dd_collections::FixedRecord for $record {
            /// Fixed (format): the words of the record, a word for each of its values.
            const WORDS: usize = <$record as $crate::commands::Words>::LEN;
            type Words = [u64; Self::WORDS];
            const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

            fn to_words(&self, out: &mut [u64]) {
                $crate::commands::Words::put(self, &mut $crate::commands::WordsOut::new(out));
            }

            fn from_words(words: &[u64]) -> Self {
                $crate::commands::Words::take(&mut $crate::commands::WordsIn::new(words))
            }
        }
    )*};
}

pub(super) use fixed_records;
