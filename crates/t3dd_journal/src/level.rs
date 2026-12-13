//! The levels of a record, from the most talkative to the most serious.

use core::fmt;

t3dd_base::define_choice_table! {
    /// Fixed (format): how much a record matters, each level numbered from 1 for `Trace` to 5
    /// for `Error` (`number`, its rank plus one): the number the marks of a record of the history
    /// keep in their low bits, and the one a channel keeps its level as. A channel keeps the
    /// records of its level and above.
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
    pub enum JournalLevel {
        /// The detail of a computation, for whoever follows it step by step.
        Trace,
        /// What helps a developer understand a behaviour.
        Debug,
        /// What happened: a module started, a file was read.
        Info,
        /// Something is off, the engine goes on.
        Warning,
        /// Something failed.
        Error,
    }
    read docs
}

/// Fixed (structure): the number of levels, the variants of `JournalLevel`.
pub const LEVEL_COUNT: usize = JournalLevel::ALL.len();

/// The short word of `Warning`, as `journal!` takes it.
const WARNING_SHORT: &str = "warn";

impl JournalLevel {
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

    /// Its number, its rank plus one, from 1 for `Trace`: what the marks of a record and the
    /// gate of a site keep, 0 standing for none.
    pub(crate) const fn number(self) -> u8 {
        // Every rank plus one fits a byte (checked below `JournalLevel`).
        self.rank() as u8 + 1
    }

    /// The level numbered `number`, as `number` gives it: its rank less one.
    pub(crate) fn from_number(number: u32) -> Option<Self> {
        Self::from_rank(usize::try_from(number.checked_sub(1)?).ok()?)
    }
}

// Every rank plus one fits a byte: `number` never wraps.
const _: () = assert!(JournalLevel::ALL.len() < t3dd_base::CHOICE_RANKS);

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
    use super::JournalLevel;

    #[test]
    fn levels_are_ordered_and_read_back() {
        for level in JournalLevel::ALL {
            assert_eq!(JournalLevel::from_text(level.as_str()), Some(level));
            assert_eq!(
                JournalLevel::from_number(u32::from(level.number())),
                Some(level)
            );
            assert_eq!(level.to_string(), level.as_str());
        }
        assert!(JournalLevel::Trace < JournalLevel::Error);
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
