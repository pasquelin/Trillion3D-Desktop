//! The four logical queues of a device and the native queue that serves each. A logical queue
//! the device has no native queue for is folded into another one; no calling code changes
//! whether the queues are real or folded.

pub(crate) mod fold;
pub(crate) mod timeline;

use crate::backend::objects::NativeQueue;

/// A logical queue.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QueueRole {
    /// Graphics, compute and copies.
    Main,
    /// Asynchronous compute.
    Compute,
    /// Transfers.
    Copy,
    /// Compute in the background, at low priority.
    Background,
}

impl QueueRole {
    /// Fixed (structure): the logical queues of the model.
    pub const COUNT: usize = 4;

    /// Every logical queue, in the order of its rank.
    pub const ALL: [QueueRole; QueueRole::COUNT] = [
        QueueRole::Main,
        QueueRole::Compute,
        QueueRole::Copy,
        QueueRole::Background,
    ];

    /// Its rank in `ALL`.
    pub const fn rank(self) -> usize {
        self as usize
    }

    /// The text form, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Compute => "compute",
            Self::Copy => "copy",
            Self::Background => "background",
        }
    }
}

/// How a logical queue is served.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QueueService {
    /// By a native queue of its own.
    Native,
    /// Folded into the native queue of another logical queue.
    Folded(QueueRole),
    /// Not at all: the work it would take is refused (`gpu.queue.background = off`); its
    /// counter is the one of the main queue, so that a wait on it never hangs.
    Off,
}

/// For each logical queue, how it is served and the native queue under it: chosen once at the
/// opening from the capabilities, the same for the layer and its realization.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct QueueMap {
    services: [QueueService; QueueRole::COUNT],
    natives: [NativeQueue; QueueRole::COUNT],
    native_count: u32,
}

impl QueueMap {
    /// How `role` is served.
    pub fn service(&self, role: QueueRole) -> QueueService {
        self.services[role.rank()]
    }

    /// The native queue under `role`: its own, or the one it is folded into. One indexed load.
    #[inline]
    pub fn native(&self, role: QueueRole) -> NativeQueue {
        self.natives[role.rank()]
    }

    /// The native queues the device opens: one per logical queue served natively.
    pub fn native_count(&self) -> u32 {
        self.native_count
    }
}
