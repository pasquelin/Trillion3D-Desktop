//! What the command `gpu.queue.list` reads of a device: its logical queues, the native queue
//! under each or the one it is folded into, their priority and their counters.

use crate::backend::objects::NativeQueue;
use crate::device::GpuDevice;
use crate::queue::{QueueRole, QueueService};

/// How a logical queue runs beside the others.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QueuePriority {
    /// At the priority of the main queue.
    Normal,
    /// At a low priority of its own.
    Low,
    /// Folded into the main queue in bounded slices, after the image.
    Slices,
    /// Not served.
    Off,
}

impl QueuePriority {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Low => "low",
            Self::Slices => "slices",
            Self::Off => "off",
        }
    }
}

/// How `service` serves a logical queue, as `gpu.queue.list` says it (`native`, `folded`,
/// `off`), and the role of the queue it is folded into, when it is.
pub(crate) const fn service_text(service: QueueService) -> (&'static str, Option<QueueRole>) {
    match service {
        QueueService::Native => ("native", None),
        QueueService::Folded(into) => ("folded", Some(into)),
        QueueService::Off => ("off", None),
    }
}

/// A logical queue, as `gpu.queue.list` shows it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct QueueEntry {
    /// The logical queue.
    pub role: QueueRole,
    /// Native, folded into another logical queue, or off.
    pub service: QueueService,
    /// The native queue under it.
    pub native: NativeQueue,
    /// Its priority.
    pub priority: QueuePriority,
    /// The value the GPU reached on it.
    pub completed: u64,
    /// The highest value the layer submitted on its native queue since the opening; 0 for
    /// none.
    pub submitted: u64,
    /// The deposits of its native queue not submitted yet: background submissions and lists
    /// of images behind a held token.
    pub background_pending: u32,
}

impl GpuDevice {
    /// Its logical queues, in the order of their ranks.
    pub fn queue_report(&self) -> [QueueEntry; QueueRole::COUNT] {
        let queues = self.queues();
        QueueRole::ALL.map(|role| {
            let service = queues.service(role);
            let priority = match (role, service) {
                (_, QueueService::Off) => QueuePriority::Off,
                (QueueRole::Background, QueueService::Native) => QueuePriority::Low,
                (QueueRole::Background, QueueService::Folded(_)) => QueuePriority::Slices,
                _ => QueuePriority::Normal,
            };
            QueueEntry {
                role,
                service,
                native: queues.native(role),
                priority,
                completed: self.completed(role),
                submitted: self.last_submitted(queues.native(role)),
                background_pending: self.background_pending(role),
            }
        })
    }
}
