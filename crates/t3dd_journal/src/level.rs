//! The levels of a record, from the most talkative to the most serious.

use core::fmt;

/// Fixed (format): how much a record matters, each level numbered from 1 for `Trace` to 5
/// for `Error`: the number the marks of a record of the history keep in their low bits, and
/// the one a channel keeps its level as. A channel keeps the records of its level and above.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum JournalLevel {
    /// The detail of a computation, for whoever follows it step by step.
    Trace = 1,
    /// What helps a developer understand a behaviour.
    Debug = 2,
    /// What happened: a module started, a file was read.
    Info = 3,
    /// Something is off, the engine goes on.
    Warning = 4,
    /// Something failed.
    Error = 5,
}

/// Fixed (structure): the number of levels, the variants of `JournalLevel`.
pub const LEVEL_COUNT: usize = 5;

/// The short word of `Warning`, as `journal!` takes it.
const WARNING_SHORT: &str = "warn";

impl JournalLevel {
    /// Every level, from `Trace` to `Error`.
    pub const ALL: [JournalLevel; LEVEL_COUNT] = [
        Self::Trace,
        Self::Debug,
        Self::Info,
        Self::Warning,
        Self::Error,
    ];

    /// Its text: `trace`, `debug`, `info`, `warning`, `error`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// The level written `text`, as `as_str` writes it; `warn` too, the word of `journal!`.
    pub fn from_text(text: &str) -> Option<Self> {
        if text == WARNING_SHORT {
            return Some(Self::Warning);
        }
        Self::ALL.into_iter().find(|level| level.as_str() == text)
    }

    /// Its rank among the levels, from 0 for `Trace`.
    pub(crate) const fn index(self) -> usize {
        self as usize - 1
    }

    /// Its number, from 1 for `Trace`: what the marks of a record and the gate of a site keep.
    pub(crate) const fn number(self) -> u8 {
        self as u8
    }

    /// The level numbered `number`, as `number` gives it: `ALL` holds each level at its
    /// number less one.
    pub(crate) fn from_number(number: u32) -> Option<Self> {
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        Self::ALL.get(index).copied()
    }
}

impl fmt::Display for JournalLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The level of a name written in `journal!`: `trace`, `debug`, `info`, `warn` (or
/// `warning`) and `error`.
#[doc(hidden)]
#[macro_export]
macro_rules! journal_level {
    (trace) => {
        $crate::JournalLevel::Trace
    };
    (debug) => {
        $crate::JournalLevel::Debug
    };
    (info) => {
        $crate::JournalLevel::Info
    };
    (warn) => {
        $crate::JournalLevel::Warning
    };
    (warning) => {
        $crate::JournalLevel::Warning
    };
    (error) => {
        $crate::JournalLevel::Error
    };
}

#[cfg(test)]
mod tests {
    use super::{JournalLevel, LEVEL_COUNT};

    #[test]
    fn levels_are_ordered_and_read_back() {
        t3dd_base::test_support::lists_every_variant(
            JournalLevel::Trace,
            &JournalLevel::ALL,
            |level| match level {
                JournalLevel::Trace => Some(JournalLevel::Debug),
                JournalLevel::Debug => Some(JournalLevel::Info),
                JournalLevel::Info => Some(JournalLevel::Warning),
                JournalLevel::Warning => Some(JournalLevel::Error),
                JournalLevel::Error => None,
            },
        );
        for (at, level) in JournalLevel::ALL.into_iter().enumerate() {
            assert_eq!(level.index(), at);
            assert_eq!(JournalLevel::from_text(level.as_str()), Some(level));
            assert_eq!(
                JournalLevel::from_number(u32::from(level.number())),
                Some(level)
            );
            assert_eq!(level.to_string(), level.as_str());
        }
        assert!(JournalLevel::Trace < JournalLevel::Error);
        assert_eq!(JournalLevel::ALL.len(), LEVEL_COUNT);
        assert_eq!(JournalLevel::from_text("warn"), Some(JournalLevel::Warning));
        assert_eq!(JournalLevel::from_text("warnings"), None);
        assert_eq!(JournalLevel::from_number(0), None);
        assert_eq!(JournalLevel::from_number(6), None);
    }

    /// The numbers of the levels are a format: the marks of the records of the history keep
    /// them. They are written out here, so that a level moved or added is seen.
    #[test]
    fn the_numbers_of_the_levels_are_fixed() {
        assert_eq!(JournalLevel::ALL.map(JournalLevel::number), [1, 2, 3, 4, 5]);
    }
}
