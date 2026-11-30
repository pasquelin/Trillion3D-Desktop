//! The objects of an open device and their lifetime: a destroyed object is given back only
//! after the counters of every queue passed it. `t3dd_gpu` keeps the order; the realization
//! keeps the proof.

use crate::backend::{DeviceBackend, DeviceOptions};
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::queue::QueueMap;

/// The part of a device that holds its objects: its queues, made once at the opening.
pub(crate) struct DeviceObjects {
    /// Its logical queues and the native queues under them.
    pub(crate) queues: QueueMap,
}

impl DeviceObjects {
    /// The objects of a device opened with `capabilities` and `options` on `backend`.
    pub(crate) fn new(
        capabilities: &GpuCapabilities,
        _options: &DeviceOptions,
        _backend: &dyn DeviceBackend,
    ) -> Result<Self, GpuError> {
        Ok(Self {
            queues: QueueMap::of(capabilities),
        })
    }
}
