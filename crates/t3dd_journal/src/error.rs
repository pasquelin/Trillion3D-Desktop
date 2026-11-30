//! The error codes of the domain `journal`, and the errors of this crate.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

/// The codes of the domain `journal`, owned by this crate: a closed list, and `ALL` holds it.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// The journal already has its clock: given once, or started by a first record.
        pub CLOCK_ALREADY_SET = "journal.clock_already_set"
    );
    t3dd_base::error_code!(
        /// The waker of the idle loop is held already, by the host that runs: one host runs at
        /// a time in a process.
        pub IDLE_WAKER_ALREADY_SET = "journal.idle_waker_already_set"
    );
    t3dd_base::error_code!(
        /// The journal already has the observer of its records: it is given once.
        pub OBSERVER_ALREADY_SET = "journal.observer_already_set"
    );
    t3dd_base::error_code!(
        /// The thread cannot hold a ring: it is ending, its local storage is gone.
        pub THREAD_WITHOUT_RING = "journal.thread_without_ring"
    );
    t3dd_base::error_code!(
        /// The channels were frozen already: their list is given once, at the freeze.
        pub CHANNELS_ALREADY_FROZEN = "journal.channels_already_frozen"
    );
    t3dd_base::error_code!(
        /// Two declarations name the same channel.
        pub CHANNEL_DECLARED_TWICE = "journal.channel_declared_twice"
    );
    t3dd_base::error_code!(
        /// No channel of that name was declared, or the channels are not frozen yet.
        pub CHANNEL_UNKNOWN = "journal.channel_unknown"
    );

    /// Every code of the domain `journal`.
    pub static ALL: &[&ErrorCode] = &[
        &CLOCK_ALREADY_SET,
        &IDLE_WAKER_ALREADY_SET,
        &OBSERVER_ALREADY_SET,
        &THREAD_WITHOUT_RING,
        &CHANNELS_ALREADY_FROZEN,
        &CHANNEL_DECLARED_TWICE,
        &CHANNEL_UNKNOWN,
    ];
}

/// The errors of the journal. Each gives its stable code and carries only fixed-size
/// values: it never allocates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JournalError {
    /// `journal.clock_already_set`: the origin of the records already written stays.
    ClockAlreadySet,
    /// `journal.idle_waker_already_set`.
    IdleWakerAlreadySet {
        /// Who holds the waker: the host that runs, by its kind and profile.
        holder: &'static str,
    },
    /// `journal.observer_already_set`.
    ObserverAlreadySet,
    /// `journal.thread_without_ring`.
    ThreadWithoutRing,
    /// `journal.channels_already_frozen`.
    ChannelsAlreadyFrozen,
    /// `journal.channel_declared_twice`.
    ChannelDeclaredTwice {
        /// The channel declared twice.
        name: &'static str,
    },
    /// `journal.channel_unknown`.
    ChannelUnknown,
}

impl HasErrorCode for JournalError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::ClockAlreadySet => codes::CLOCK_ALREADY_SET,
            Self::IdleWakerAlreadySet { .. } => codes::IDLE_WAKER_ALREADY_SET,
            Self::ObserverAlreadySet => codes::OBSERVER_ALREADY_SET,
            Self::ThreadWithoutRing => codes::THREAD_WITHOUT_RING,
            Self::ChannelsAlreadyFrozen => codes::CHANNELS_ALREADY_FROZEN,
            Self::ChannelDeclaredTwice { .. } => codes::CHANNEL_DECLARED_TWICE,
            Self::ChannelUnknown => codes::CHANNEL_UNKNOWN,
        }
    }
}

impl fmt::Display for JournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClockAlreadySet => f.write_str(
                "the journal has its clock already; the records keep the origin they were written with",
            ),
            Self::IdleWakerAlreadySet { holder } => {
                write!(f, "the waker of the idle loop is held already, by `{holder}`")
            }
            Self::ObserverAlreadySet => {
                f.write_str("the journal has the observer of its records already")
            }
            Self::ThreadWithoutRing => {
                f.write_str("this thread is ending: it can no longer hold a ring of the journal")
            }
            Self::ChannelsAlreadyFrozen => f.write_str("the channels of the journal are frozen already"),
            Self::ChannelDeclaredTwice { name } => {
                write!(f, "the channel `{name}` of the journal is declared twice")
            }
            Self::ChannelUnknown => f.write_str("no channel of the journal has that name"),
        }
    }
}

impl std::error::Error for JournalError {}

#[cfg(test)]
mod tests {
    use t3dd_base::HasErrorCode;

    use super::{JournalError, codes};

    #[test]
    fn journal_codes_are_distinct_and_in_their_domain() {
        for (at, code) in codes::ALL.iter().enumerate() {
            assert_eq!(code.domain(), "journal", "{code}");
            assert!(
                codes::ALL[..at].iter().all(|earlier| earlier != code),
                "{code} declared twice"
            );
        }
        let every = [
            JournalError::ClockAlreadySet,
            JournalError::IdleWakerAlreadySet {
                holder: "game, development",
            },
            JournalError::ObserverAlreadySet,
            JournalError::ThreadWithoutRing,
            JournalError::ChannelsAlreadyFrozen,
            JournalError::ChannelDeclaredTwice { name: "ai" },
            JournalError::ChannelUnknown,
        ];
        for error in every {
            assert!(codes::ALL.contains(&&error.code()), "{error:?}");
            assert!(!error.to_string().is_empty());
        }
        assert_eq!(every.len(), codes::ALL.len());
    }
}
