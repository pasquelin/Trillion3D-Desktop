//! The reference backend: it runs on the processor, compiles everywhere, and serves the tests
//! alone (option `reference-backend`). It lists the adapters it is given, with the profile
//! each simulates, so that every path of the table is taken on a machine that does not carry
//! it, and it opens as many devices as asked, side by side, without any global state.

mod memory;
mod open;
mod retire;

use core::any::Any;

use t3dd_collections::{NameError, intern};

use crate::backend::{DeviceBackend, DeviceOptions, GpuBackend};
use crate::model::capability::{AdapterMemory, CapabilityProfile, GpuCapabilities, GpuLimits};
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::{
    AdapterKind, ApiFamily, DriverIdentity, FloorVerdict, GpuAdapterInfo, GpuApiLevel,
};
use crate::model::path::{LinkSet, Technique};
use crate::settings::memory::{
    BLOCK_BYTES_LOWEST, BLOCKS_PER_BUDGET_DEFAULT, RESOURCE_SLOTS_LOWEST, SAMPLER_SLOTS_LOWEST,
};

pub use open::ReferenceDevice;
pub use retire::CaseContent;

/// The reference backend over a list of simulated adapters.
#[derive(Clone, Debug, Default)]
pub struct ReferenceBackend {
    adapters: Vec<GpuAdapterInfo>,
}

impl ReferenceBackend {
    /// A backend that lists `adapters`, each with the profile it simulates.
    pub fn new(adapters: Vec<GpuAdapterInfo>) -> Self {
        Self { adapters }
    }
}

impl GpuBackend for ReferenceBackend {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError> {
        Ok(self.adapters.clone())
    }

    fn open(
        &mut self,
        adapter: AdapterId,
        capabilities: &GpuCapabilities,
        options: &DeviceOptions,
    ) -> Result<Box<dyn DeviceBackend>, GpuError> {
        open::open(&self.adapters, adapter, capabilities, options)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Fixed (format): the name of every simulated adapter, and its family.
const SIMULATED_NAME: &str = "reference";

/// Every link of every cell carried.
pub const ALL_LINKS: [LinkSet; Technique::COUNT] = [LinkSet::ALL; Technique::COUNT];

/// The budget of a simulated adapter: the smallest the settings of the memory admit, the
/// smallest block of a heap times the blocks the budget is cut in by default, so that the
/// tables a simulated device reserves at its opening stay the smallest ones.
const SIMULATED_BUDGET_BYTES: u64 = BLOCK_BYTES_LOWEST * BLOCKS_PER_BUDGET_DEFAULT as u64;

/// A simulated profile of the column `column` that carries `links`: the paths of that column,
/// on the processor. Its limits are those of no hardware, the most each field holds (Fixed
/// (structure): the reference backend has no limit of its own), WebGPU's simulated profile
/// included, until its limits are those the WebGPU specification guarantees; but its memory
/// and its tables are the smallest the settings admit (`SIMULATED_BUDGET_BYTES`, the lowest
/// bounds of `gpu.table.*`), so that a device a test opens reserves little; the size of a
/// descriptor is 0, the processor writing none.
pub fn simulated_profile(
    column: ApiFamily,
    links: [LinkSet; Technique::COUNT],
) -> CapabilityProfile {
    CapabilityProfile {
        column,
        family: SIMULATED_NAME,
        links,
        tile_based: false,
        render_pass_tier: None,
        memory: AdapterMemory {
            device_bytes: SIMULATED_BUDGET_BYTES,
            budget_bytes: SIMULATED_BUDGET_BYTES,
        },
        limits: GpuLimits {
            resource_slots: RESOURCE_SLOTS_LOWEST,
            sampler_slots: SAMPLER_SLOTS_LOWEST,
            max_buffer_bytes: u64::MAX,
            max_texture_2d_side: u32::MAX,
            max_group_threads: u32::MAX,
            descriptor_bytes: 0,
        },
    }
}

/// A simulated adapter `id` of `kind`, with its verdict and its profile; it speaks the
/// generation `reference`.
///
/// # Errors
///
/// When the table of interned names is full.
pub fn simulated_adapter(
    id: AdapterId,
    kind: AdapterKind,
    floor: FloorVerdict,
    profile: CapabilityProfile,
) -> Result<GpuAdapterInfo, NameError> {
    Ok(GpuAdapterInfo {
        id,
        kind,
        name: intern(SIMULATED_NAME)?,
        driver: DriverIdentity {
            vendor: 0,
            device: 0,
            driver_version: 0,
            os_version: 0,
            api: GpuApiLevel::Reference,
        },
        unified_memory: true,
        floor,
        displays: Box::default(),
        profile,
    })
}
