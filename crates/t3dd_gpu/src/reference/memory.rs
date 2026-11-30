//! The objects of a device of the reference backend: the part of the contract that makes,
//! retires and releases them (its proof is in `retire.rs`), and what a test drives in place of
//! a GPU: the values submitted and reached on each native queue, and the budget the system
//! gives.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::backend::objects::{
    CreateRequest, Footprint, MemoryReading, NativeQueue, NativeSlot, NotYet, ObjectBackend,
    ResourceDesc,
};
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::{BindIndex, SamplerIndex};
use crate::queue::QueueMap;
use crate::reference::open::ReferenceDevice;
use crate::reference::retire::{CaseContent, ReferenceObjects};
use crate::settings::memory::ObjectOptions;

/// The number of the next device of the reference backend, in the process: what tells the
/// slots of two devices apart.
static NEXT_DEVICE: AtomicU32 = AtomicU32::new(1);

/// The objects of a device opened with `capabilities` and `options`.
pub(super) fn objects_of(
    capabilities: &GpuCapabilities,
    options: &ObjectOptions,
) -> ReferenceObjects {
    let profile = capabilities.profile();
    ReferenceObjects::new(
        NEXT_DEVICE.fetch_add(1, Ordering::Relaxed),
        QueueMap::of(capabilities).native_count(),
        &options.sizes(profile),
        profile.memory.budget_bytes,
    )
}

impl ObjectBackend for ReferenceDevice {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError> {
        self.objects.create(request)
    }

    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError> {
        self.objects.retire(slot)
    }

    fn release(&self, slot: NativeSlot) -> Result<(), NotYet> {
        self.objects.release(slot)
    }

    fn service(&self) {}

    fn is_ready(&self, _slot: NativeSlot) -> bool {
        true
    }

    fn completed(&self, queue: NativeQueue) -> u64 {
        self.objects.completed(queue)
    }

    fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError> {
        self.objects.footprint(resource)
    }

    fn memory(&self) -> MemoryReading {
        self.objects.memory()
    }
}

impl ReferenceDevice {
    /// Submits nothing on `queue`, as a submission would: the value it signals, one more than
    /// the last.
    pub fn simulate_submission(&self, queue: NativeQueue) -> u64 {
        self.objects.simulate_submission(queue)
    }

    /// The GPU reaches `value` on `queue`, at most the last value submitted there.
    pub fn simulate_progress(&self, queue: NativeQueue, value: u64) {
        self.objects.simulate_progress(queue, value);
    }

    /// The system gives `bytes` as the budget, read at the next service point.
    pub fn set_budget(&self, bytes: u64) {
        self.objects.set_budget(bytes);
    }

    /// What the case `index` of the resource table holds; `None` past the table.
    pub fn resource_case(&self, index: BindIndex) -> Option<CaseContent> {
        self.objects.resource_case(index)
    }

    /// What the case `index` of the sampler table holds; `None` past the table.
    pub fn sampler_case(&self, index: SamplerIndex) -> Option<CaseContent> {
        self.objects.sampler_case(index)
    }

    /// The bytes of its neutral buffer, read from `gpu.bind.neutral_buffer_bytes` at its
    /// opening.
    pub fn neutral_buffer_bytes(&self) -> u32 {
        self.objects.neutral_buffer_bytes()
    }
}
