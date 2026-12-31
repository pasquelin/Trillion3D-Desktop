//! The queues of a device of Metal (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9): the native queue of the
//! boundary under each queue of the layer, by its rank, and the waits between them.

use t3dd_gpu::{GpuError, NativeQueue, NativeWait};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, refusal};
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

    /// The refusal of the layer for a refusal of the boundary on a call that waited for `waits`:
    /// a wait not submitted says the one of them furthest past the last value submitted on its
    /// queue, and that value. Submitted on another thread since the refusal, none is past it any
    /// more: no wait is named, since none read is the cause, and no value is said
    /// (`gpu.invalid_description`).
    pub(crate) fn wait_refusal(
        &self,
        error: bridge::BridgeError,
        waits: &[bridge::NativeWait],
    ) -> GpuError {
        if error != bridge::BridgeError::WaitNotSubmitted {
            return refusal(error);
        }
        let read = |wait: &bridge::NativeWait| (wait.value, self.bridge().submitted(wait.queue));
        waits
            .iter()
            .map(read)
            .filter(|(value, submitted)| value > submitted)
            .max_by_key(|(value, submitted)| value - submitted)
            .map_or(refusal(error), |(value, submitted)| {
                GpuError::WaitNotSubmitted { value, submitted }
            })
    }
}
