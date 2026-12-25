//! The counters of the logical queues: 64 bits each, they only grow. The realization holds the
//! value the GPU reached on each native queue; a logical queue reads the one under it.

use crate::device::GpuDevice;
use crate::queue::{QueueMap, QueueRole};

/// A value of the counter of a logical queue: what a submission waits for, what a retirement
/// is ordered by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimelinePoint {
    /// The logical queue.
    pub role: QueueRole,
    /// The value of its counter.
    pub value: u64,
}

impl GpuDevice {
    /// The highest value the GPU reached on `role`: the counter of the native queue under it,
    /// one indexed load and one atomic load of the realization, no lock.
    #[inline]
    pub fn completed(&self, role: QueueRole) -> u64 {
        self.backend_ref()
            .completed(self.objects.queues.native(role))
    }

    /// Whether the GPU reached `point`.
    #[inline]
    pub fn reached(&self, point: TimelinePoint) -> bool {
        self.completed(point.role) >= point.value
    }

    /// The last point submitted on `role`; the value zero before any. One atomic load, no lock.
    #[inline]
    pub fn last_point(&self, role: QueueRole) -> TimelinePoint {
        TimelinePoint {
            role,
            value: self.last_submitted(self.objects.queues.native(role)),
        }
    }

    /// Its logical queues and the native queues under them.
    pub fn queues(&self) -> &QueueMap {
        &self.objects.queues
    }
}
