//! The opening of a device of the reference backend.

use core::any::Any;

use crate::backend::{DeviceBackend, DeviceOptions, RuntimeConstraints};
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::GpuAdapterInfo;
use crate::queue::QueueMap;
use crate::reference::execute::ReferenceExecution;
use crate::reference::memory::{ReferenceRing, objects_of};
use crate::reference::readback::ReferenceReadback;
use crate::reference::retire::ReferenceObjects;
use crate::system::find_adapter;

/// A device of the reference backend: the adapter it simulates, the capabilities it was
/// opened with and the options it read. Each holds its own state; nothing is shared between
/// two of them.
#[derive(Debug)]
pub struct ReferenceDevice {
    /// Its native objects, their counters and their cases: given back before its own state.
    pub(super) objects: ReferenceObjects,
    /// Its upload ring.
    pub(super) ring: ReferenceRing,
    /// What executes its batches and wakes its waits.
    pub(super) execution: ReferenceExecution,
    /// Its rings of reading back.
    pub(super) readback: ReferenceReadback,
    adapter: AdapterId,
    capabilities: GpuCapabilities,
    runtime: Option<RuntimeConstraints>,
}

impl ReferenceDevice {
    /// The adapter it simulates.
    pub fn adapter(&self) -> AdapterId {
        self.adapter
    }

    /// The capabilities it opened: what the system chose, exactly.
    pub fn capabilities(&self) -> &GpuCapabilities {
        &self.capabilities
    }

    /// What a headset's runtime imposed at its opening.
    pub fn runtime(&self) -> Option<&RuntimeConstraints> {
        self.runtime.as_ref()
    }
}

impl DeviceBackend for ReferenceDevice {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn set_watch_slice(&self, _slice_us: u32) {
        // The reference never waits by slices: its waits are woken by the queues they await.
    }
}

/// Opens a device on `adapter`, one of `adapters`, as `capabilities` chose it.
pub(super) fn open(
    adapters: &[GpuAdapterInfo],
    adapter: AdapterId,
    capabilities: &GpuCapabilities,
    options: &DeviceOptions,
) -> Result<Box<dyn DeviceBackend>, GpuError> {
    find_adapter(adapters, adapter)?;
    let max_rings = options.watch.max_rings()?;
    let (objects, ring, sizes) = objects_of(capabilities, &options.objects, max_rings)?;
    // The ranks of the execution are those of the table of native objects, one writing.
    let execution = ReferenceExecution::new(
        QueueMap::of(capabilities).native_count(),
        objects.capacity(),
        sizes.images_in_flight,
        options.tapes.max_per_queue()?,
        options.tapes.background_reserves()?,
        options.tapes.kept_tapes()?,
    );
    Ok(Box::new(ReferenceDevice {
        objects,
        ring,
        execution,
        readback: ReferenceReadback::new(max_rings),
        adapter,
        capabilities: *capabilities,
        runtime: options.runtime.clone(),
    }))
}
