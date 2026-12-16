//! The checks of the declared accesses of the passes (`docs/design/gpu.md` §3.9): what a
//! refusal of a missing cut names, and the declaration of a pass the encoding tests each
//! resource a command names directly against (`state`).

use crate::queue::QueueRole;
use crate::tape::cut::{AccessMask, StageMask};

#[cfg(any(test, feature = "reference-backend"))]
pub(crate) mod state;

pub(crate) mod birth;

pub(crate) mod entry;

pub(crate) mod replay;

/// The last access of a resource a declared access was not ordered after: what
/// `gpu.cut_missing` names beside the access declared (§3.9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LastAccess {
    /// The logical queue of its pass.
    pub queue: QueueRole,
    /// The value its submission signaled; [`LastAccess::PENDING`] for an access of the very
    /// submission being judged, whose value is not known yet.
    pub value: u64,
    /// Its stages: of the writer, or the stages read on that queue since it.
    pub stages: StageMask,
    /// Its accesses (none for reads, kept by their stages).
    pub access: AccessMask,
    /// Whether it wrote.
    pub write: bool,
}

impl LastAccess {
    /// Fixed (format): the value of an access of the submission being judged, not signaled yet.
    pub const PENDING: u64 = u64::MAX;
}
