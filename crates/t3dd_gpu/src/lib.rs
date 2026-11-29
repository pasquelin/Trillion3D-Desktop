//! The access layer to the graphics card: one model, written once in safe Rust, that the
//! realizations of each API (Metal, Vulkan, Direct3D 12) fill through a few trait objects
//! called at cold boundaries.
//!
//! - **The model** (`model`): the names of adapters, displays and objects; who an adapter is
//!   (`GpuAdapterInfo`, `DriverIdentity`, `FloorVerdict`); what a device carries
//!   (`CapabilityProfile`, `GpuCapabilities`); the table of paths, one state per capability,
//!   taken, forced or blocked with its reason (`PathState`, `select_paths`); the refusals and
//!   their codes (`GpuError`).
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
mod device;
mod model {
    pub(crate) mod capability;
    pub(crate) mod error;
    pub(crate) mod handles;
    pub(crate) mod identity;
    pub(crate) mod path;
}
#[cfg(any(test, feature = "reference-backend"))]
pub mod reference;
mod settings {
    pub(crate) mod base;
}
mod system;

pub use backend::{DeviceBackend, DeviceOptions, GpuBackend, RuntimeConstraints};
pub use device::GpuDevice;
pub use model::capability::{AdapterMemory, CapabilityProfile, GpuCapabilities, GpuLimits};
pub use model::error::{GpuError, codes};
pub use model::handles::{
    AccelId, AdapterId, BindIndex, BufferId, DisplayId, HeapId, PipelineId, SamplerIndex, TextureId,
};
pub use model::identity::{
    AdapterKind, ApiFamily, DriverIdentity, FloorVerdict, GpuAdapterInfo, GpuApiLevel, OsVersion,
};
pub use model::path::{
    FOLLOW_NAME, INDIRECT_LEVEL_SETTING, INDIRECT_LEVELS, PATH_FORCE_SETTING, PATH_TABLE,
    PathForce, PathForces, PathId, PathRow, PathState, REASON_FORCED_NOT_CARRIED,
    REASON_NOT_CARRIED, Technique, TechniqueSet, select_paths,
};
pub use settings::base::{
    ADAPTER_CHOICE_AUTO, ADAPTER_CHOICE_MAX_BYTES, AutoOffChoice, BackendChoice,
    BackgroundQueueChoice, GpuAdapterSettings, GpuIndirectSettings, GpuMeshSettings,
    GpuMetalSettings, GpuPathSettings, GpuQueueSettings, GpuRaysSettings, GpuSettings,
    GpuTileSettings, GpuVulkanSettings, HeadlessChoice, INDIRECT_MAX_LEVEL_HIGHEST,
    INDIRECT_MAX_LEVEL_LOWEST, INDIRECT_MAX_LEVEL_RULE_CAP, MetalApi, OnOffChoice, PATH_FORCE_KEYS,
    PathForceChoice, PathSettingValues, QueueChoice, VulkanBinding, path_force_keys,
};
pub use system::{AdapterChange, AdapterChoice, GpuSystem};
