//! The queues of a device of Metal (`docs/design/gpu.md` §3.9): the native queue of the
//! boundary under each queue of the layer, by its rank, and the waits between them.

use t3dd_gpu::{GpuError, NativeQueue, NativeWait};
use t3dd_metal_bridge as bridge;

use crate::device::MetalDevice;
use crate::table::widen;

impl MetalDevice {
    /// The native queue of the boundary under the queue `queue` of the layer: one indexed read.
    ///
    /// # Errors
    ///
    /// `gpu.unknown_queue` for a queue the device has not.
    #[inline]
    pub(crate) fn native_queue(&self, queue: NativeQueue) -> Result<bridge::NativeQueue, GpuError> {
        self.queues
            .get(widen(queue.0))
            .copied()
            .ok_or(GpuError::UnknownQueue { queue: queue.0 })
    }

    /// The wait of the boundary for a wait of the layer.
    ///
    /// # Errors
    ///
    /// `gpu.unknown_queue` for a queue the device has not.
    pub(crate) fn native_wait(&self, wait: NativeWait) -> Result<bridge::NativeWait, GpuError> {
        Ok(bridge::NativeWait {
            queue: self.native_queue(wait.queue)?,
            value: wait.value,
        })
    }
}
