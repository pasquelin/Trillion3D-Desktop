//! The access layer to the graphics card: one model, written once in safe Rust, that the
//! realizations of each API (Metal, Vulkan, Direct3D 12) fill through a few trait objects
//! called at cold boundaries.
//!
//! - **The model** (`model`): the names of adapters, displays and objects; who an adapter is
//!   (`GpuAdapterInfo`, `DriverIdentity`, `FloorVerdict`); what a device carries
//!   (`CapabilityProfile`, `GpuCapabilities`); the table of paths, one state per capability,
//!   taken, forced or blocked with its reason (`PathState`, `GpuCapabilities::select`); the
//!   refusals and their codes (`GpuError`).
//! - **The contract of a backend** (`GpuBackend`, `DeviceBackend`): list, open, and the cold
//!   access to the realization (`as_any`); `DeviceOptions` and what a headset's runtime
//!   imposes (`RuntimeConstraints`).
//! - **The system and its devices** (`GpuSystem`, `GpuDevice`): the adapters listed off the
//!   frame, an adapter under the floor named and never chosen, devices opened side by side
//!   without any global state.
//! - **The base settings** (`GpuSettings` and the sets of `gpu.adapter`, `gpu.metal`,
//!   `gpu.vulkan`, `gpu.queue`, `gpu.tile`, `gpu.mesh`, `gpu.rays`, `gpu.indirect`,
//!   `gpu.path`) and what they force on the table of paths (`PathSettingValues`).
//! - **The reference backend** (option `reference-backend`): on the processor, for the tests.

mod backend;
mod binding;
mod commands {
    pub(crate) mod memory;
    pub(crate) mod queue;
}
mod device;
mod memory {
    pub(crate) mod budget;
    pub(crate) mod heap;
    pub(crate) mod kinds;
    pub(crate) mod range_buffer;
    pub(crate) mod suballoc;
    pub(crate) mod upload_ring;
}
mod model {
    pub(crate) mod capability;
    pub(crate) mod error;
    pub(crate) mod handles;
    pub(crate) mod identity;
    pub(crate) mod path;
}
mod queue;
#[cfg(any(test, feature = "reference-backend"))]
pub mod reference;
mod retire;
mod settings {
    pub(crate) mod base;
    pub(crate) mod memory;
}
mod system;

pub use backend::{
    CreateRequest, Footprint, MemoryReading, NativePlacement, NativeQueue, NativeSlot, NativeWait,
    NotYet, ObjectBackend, RegionOutcome, ResourceDesc,
};
pub use backend::{DeviceBackend, DeviceOptions, GpuBackend, RuntimeConstraints};
pub use binding::{SamplerAddress, SamplerDesc, SamplerFilter, ViewDesc, ViewResource};
pub use commands::memory::{
    MemoryGroup, MemoryGrouping, MemoryReport, ResourceEntry, ResourceSort,
};
pub use commands::queue::{QueueEntry, QueuePriority};
pub use device::GpuDevice;
pub use memory::budget::{BudgetChange, MemoryPressure, MemoryStatus};
pub use memory::heap::TrimReport;
pub use memory::kinds::{
    BufferDesc, BufferUsage, DeviceObject, HeapDesc, MemoryKind, Placement, ResourceState,
    TextureDesc, TextureFormat, TextureUsage,
};
pub use memory::range_buffer::{RangeBuffer, RangeId};
pub use memory::upload_ring::{UploadChunk, UploadRing};
pub use model::capability::{AdapterMemory, CapabilityProfile, GpuCapabilities, GpuLimits};
pub use model::error::{GpuError, codes};
pub use model::handles::{
    AccelId, AdapterAsked, AdapterId, BindIndex, BufferId, HeapId, PipelineId, SamplerIndex,
    TextureId,
};
pub use model::identity::{
    AdapterKind, ApiFamily, DriverIdentity, FloorVerdict, GpuAdapterInfo, GpuApiLevel, OsVersion,
};
pub use model::path::{
    BlockReason, Link, LinkSet, PathForces, PathId, PathRow, PathState, Technique,
};
pub use queue::timeline::TimelinePoint;
pub use queue::{QueueMap, QueueRole, QueueService};
pub use retire::ServiceReport;
pub use settings::base::{
    ADAPTER_CHOICE_AUTO, AutoOffChoice, BackendChoice, BackgroundQueueChoice, GpuAdapterSettings,
    GpuIndirectSettings, GpuMeshSettings, GpuMetalSettings, GpuPathSettings, GpuQueueSettings,
    GpuRaysSettings, GpuSettings, GpuTileSettings, GpuVulkanSettings, HeadlessChoice,
    INDIRECT_MAX_LEVEL_HIGHEST, INDIRECT_MAX_LEVEL_LOWEST, INDIRECT_MAX_LEVEL_RULE_CAP, MetalApi,
    OnOffChoice, PATH_FORCE_KEYS, PathForceChoice, PathSettingValues, QueueChoice, VulkanBinding,
};
pub use settings::memory::{
    BLOCK_BYTES_HIGHEST, BLOCK_BYTES_LOWEST, BLOCKS_PER_BUDGET_DEFAULT, BLOCKS_PER_BUDGET_HIGHEST,
    BLOCKS_PER_BUDGET_LOWEST, DEDICATED_MIN_HIGHEST, DEDICATED_MIN_LOWEST,
    DEDICATED_SHARE_OF_BLOCK, GpuBindSettings, GpuFlightSettings, GpuHandleSettings,
    GpuHeapSettings, GpuMemorySettings, GpuRetireSettings, GpuTableSettings, GpuUploadSettings,
    IMAGES_IN_FLIGHT_HIGHEST, IMAGES_IN_FLIGHT_LOWEST, NEUTRAL_BUFFER_HIGHEST,
    NEUTRAL_BUFFER_LOWEST, NEUTRAL_BUFFER_STEP, OBJECTS_HIGHEST, OBJECTS_LOWEST,
    OBJECTS_PIPELINES_AND_ACCELS, ObjectOptions, ObjectSizes, PRESSURE_PERMILLE_HIGHEST,
    PRESSURE_PERMILLE_LOWEST, RESOURCE_SLOTS_HIGHEST, RESOURCE_SLOTS_LOWEST,
    RETIRE_CAPACITY_HIGHEST, RETIRE_CAPACITY_LOWEST, SAMPLER_SLOTS_HIGHEST, SAMPLER_SLOTS_LOWEST,
    TABLE_PERMILLE_HIGHEST, TABLE_PERMILLE_LOWEST, UPLOAD_BYTES_HIGHEST, UPLOAD_BYTES_LOWEST,
    UPLOAD_CHUNK_DEFAULT, UPLOAD_CHUNK_HIGHEST, UPLOAD_CHUNK_LOWEST, UPLOAD_PERMILLE_HIGHEST,
    UPLOAD_PERMILLE_LOWEST,
};
pub use system::{AdapterChange, AdapterChoice, GpuSystem};
