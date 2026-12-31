//! The errors of this crate: small, `Copy`, each with its stable code.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::class::{ClassRefusal, ThreadClass};
use crate::codes;

/// What went wrong reading, building or posing. Carries only fixed-size values: it never
/// allocates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TopologyError {
    /// `task.topology_invalid`: the description cannot be a machine.
    Invalid {
        /// What is wrong with it.
        reason: &'static str,
    },
    /// `task.class_refused`: the class was not posed.
    ClassRefused {
        /// The class asked.
        class: ThreadClass,
        /// Why it was not posed.
        refusal: ClassRefusal,
    },
}

impl HasErrorCode for TopologyError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Invalid { .. } => codes::TOPOLOGY_INVALID,
            Self::ClassRefused { .. } => codes::CLASS_REFUSED,
        }
    }
}

impl fmt::Display for TopologyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { reason } => {
                write!(f, "this topology cannot describe a machine: {reason}")
            }
            Self::ClassRefused { class, refusal } => {
                write!(
                    f,
                    "the class `{}` was not posed: {}",
                    class.name(),
                    refusal.words()
                )
            }
        }
    }
}

impl std::error::Error for TopologyError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_give_their_code_and_their_reason() {
        let invalid = TopologyError::Invalid { reason: "no level" };
        assert_eq!(invalid.code(), codes::TOPOLOGY_INVALID);
        assert!(invalid.to_string().ends_with("no level"));
        let refused = TopologyError::ClassRefused {
            class: ThreadClass::RealtimeAudio,
            refusal: ClassRefusal::UnavailableOnPlatform,
        };
        assert_eq!(refused.code(), codes::CLASS_REFUSED);
        assert!(refused.to_string().contains("realtime_audio"));
    }
}
