//! The history of the modules of a host (`docs/design/core.md` §3.6): each change of state and
//! its cause, in a ring of `module.history_records` records, read without a lock by
//! `module.list_changes`. A record holds the place of the module in the order of the start,
//! never its name.

use t3dd_base::Nanos;
use t3dd_collections::FixedRecord;

use crate::state::ModuleState;

/// Why the state of a module changed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChangeCause {
    /// The start of the host: the state asked by the project and the launch profile.
    HostStart,
    /// A command, by its invocation.
    Command {
        /// The number of the invocation.
        invocation: u64,
    },
    /// A step of the module failed.
    Failure,
    /// The stop of the host.
    HostStop,
}

impl ChangeCause {
    /// The text form, as the commands write it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HostStart => "host_start",
            Self::Command { .. } => "command",
            Self::Failure => "failure",
            Self::HostStop => "host_stop",
        }
    }

    /// The number of the kind of the cause: its place in the order `host_start`, `command`,
    /// `failure`, `host_stop`, as a record and the events of the changes carry it.
    pub(crate) const fn kind_number(self) -> u64 {
        self.kind() as u64
    }

    /// The kind of the cause, as a record holds it.
    const fn kind(self) -> CauseKind {
        match self {
            Self::HostStart => CauseKind::HostStart,
            Self::Command { .. } => CauseKind::Command,
            Self::Failure => CauseKind::Failure,
            Self::HostStop => CauseKind::HostStop,
        }
    }

    /// The cause of the kind numbered `number`, with the invocation of a command; a number no
    /// cause writes reads as the start of the host.
    pub(crate) fn of_number(number: u64, invocation: u64) -> Self {
        let kind = usize::try_from(number)
            .ok()
            .and_then(|at| CauseKind::ALL.get(at).copied())
            .unwrap_or(CauseKind::HostStart);
        match kind {
            CauseKind::HostStart => Self::HostStart,
            CauseKind::Command => Self::Command { invocation },
            CauseKind::Failure => Self::Failure,
            CauseKind::HostStop => Self::HostStop,
        }
    }
}

/// The kind of a cause, numbered by its place in `CauseKind::ALL` in a record.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum CauseKind {
    HostStart,
    Command,
    Failure,
    HostStop,
}

impl CauseKind {
    /// Fixed (format): every kind, at the place of its number.
    const ALL: [Self; 4] = [
        Self::HostStart,
        Self::Command,
        Self::Failure,
        Self::HostStop,
    ];
}

/// The states a record holds: a transition or a resting state, never a module absent.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RecordedState {
    /// Switched off.
    Off,
    /// Switched on.
    On,
}

impl RecordedState {
    /// As a state of a module.
    pub const fn state(self) -> ModuleState {
        match self {
            Self::Off => ModuleState::Off,
            Self::On => ModuleState::On,
        }
    }
}

/// One change of state of a module.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ModuleChange {
    /// The place of the module in the order of the start.
    pub place: u32,
    /// Its new state.
    pub state: RecordedState,
    /// Why.
    pub cause: ChangeCause,
    /// When, on the clock of the engine.
    pub at: Nanos,
}

/// Fixed (format): the bits of the place of a module in the first word of a record.
const PLACE_BITS: u32 = 32;
/// Fixed (format): the bits of the state, above the place.
const STATE_SHIFT: u32 = PLACE_BITS;
/// Fixed (format): the bits of the cause, above the state.
const CAUSE_SHIFT: u32 = STATE_SHIFT + u8::BITS;
/// Fixed (format): the mask of one byte of the first word.
const BYTE_MASK: u64 = 0xff;

/// Fixed (format): the words of a record: the place, the state and the cause; the invocation;
/// the instant.
const RECORD_WORDS: usize = 3;

impl FixedRecord for ModuleChange {
    const WORDS: usize = RECORD_WORDS;
    type Words = [u64; RECORD_WORDS];
    const EMPTY_WORDS: Self::Words = [0; RECORD_WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let state = u64::from(self.state == RecordedState::On);
        let invocation = match self.cause {
            ChangeCause::Command { invocation } => invocation,
            ChangeCause::HostStart | ChangeCause::Failure | ChangeCause::HostStop => 0,
        };
        let words = [
            u64::from(self.place)
                | (state << STATE_SHIFT)
                | (u64::from(self.cause.kind() as u8) << CAUSE_SHIFT),
            invocation,
            self.at.0,
        ];
        for (slot, word) in out.iter_mut().zip(words) {
            *slot = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let mut read = [0; RECORD_WORDS];
        for (slot, word) in read.iter_mut().zip(words) {
            *slot = *word;
        }
        let [head, invocation, at] = read;
        let place = t3dd_base::noise::saturated_u32_of(head & u64::from(u32::MAX));
        let state = if (head >> STATE_SHIFT) & BYTE_MASK == 0 {
            RecordedState::Off
        } else {
            RecordedState::On
        };
        Self {
            place,
            state,
            cause: ChangeCause::of_number((head >> CAUSE_SHIFT) & BYTE_MASK, invocation),
            at: Nanos(at),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_reads_back_as_written() {
        let changes = [
            ModuleChange {
                place: 0,
                state: RecordedState::On,
                cause: ChangeCause::HostStart,
                at: Nanos(17),
            },
            ModuleChange {
                place: u32::MAX,
                state: RecordedState::Off,
                cause: ChangeCause::Command { invocation: 99 },
                at: Nanos(u64::MAX),
            },
            ModuleChange {
                place: 5,
                state: RecordedState::Off,
                cause: ChangeCause::Failure,
                at: Nanos(3),
            },
            ModuleChange {
                place: 6,
                state: RecordedState::Off,
                cause: ChangeCause::HostStop,
                at: Nanos(4),
            },
        ];
        for change in changes {
            let mut words = ModuleChange::EMPTY_WORDS;
            change.to_words(&mut words);
            assert_eq!(ModuleChange::from_words(&words), change);
        }
    }
}
