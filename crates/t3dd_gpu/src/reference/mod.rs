//! The reference backend: it runs on the processor, compiles everywhere, and serves the tests
//! and the integration on a machine without a graphics card (option `reference-backend`,
//! named by `gpu.backend = reference`). It lists the adapters it is given, with the profile
//! each simulates, so that every path of the table is taken on a machine that does not carry
//! it, and it opens as many devices as asked, side by side; they share nothing but the
//! number the process gives each at its opening, which tells the native slots of two devices
//! apart.

mod execute;
mod memory;
mod open;
mod pipeline;
mod readback;
mod retire;
pub(crate) mod seal;
mod surface;
mod timing;

#[cfg(test)]
pub(crate) use surface::CopyStep;

use core::any::Any;

use t3dd_collections::NameError;

use crate::backend::{BackendOptions, DeviceBackend, DeviceOptions, GpuBackend, Realization};
use crate::memory::kinds::TextureFormat;
use crate::model::capability::{AdapterMemory, CapabilityProfile, GpuCapabilities, GpuLimits};
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::{
    AdapterKind, ApiFamily, DriverIdentity, FloorVerdict, GpuAdapterInfo, GpuApiLevel,
    intern_adapter_name,
};
use crate::model::path::{LinkSet, Technique};
use crate::settings::base::BackendChoice;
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

/// The reference backend as a realization of the module, named by `gpu.backend = reference`:
/// it lists one simulated adapter (`REFERENCE_ADAPTER`) that runs on the processor, meets the
/// floor, and carries every link of the column the platform takes (`ApiFamily::PLATFORM`).
/// `gpu.adapter.allow_software` must be true for the rule of `auto` to choose it. A test that
/// wants another column takes `reference_of`; another profile, it makes its `ReferenceBackend`
/// itself.
pub const REFERENCE_REALIZATION: Realization = Realization {
    backend: BackendChoice::Reference,
    make: make_reference,
};

/// Fixed (format): the identifier of the one adapter of `REFERENCE_REALIZATION`.
pub(crate) const REFERENCE_ADAPTER: AdapterId = AdapterId(0);

/// Fixed (format): what the reference backend could not name when the table of interned names
/// refuses.
const ADAPTER_NAME_OBJECT: &str = "the simulated adapter";

/// The refusal of the table of interned names, `error`, as the reference backend gives it:
/// its own code, the API having refused nothing.
fn adapter_name_refused(error: NameError) -> GpuError {
    GpuError::NameRefused {
        what: ADAPTER_NAME_OBJECT,
        error,
    }
}

/// Makes the backend of `REFERENCE_REALIZATION`. Off the frame, at the preparation of the
/// module; it reads nothing of `_options`.
fn make_reference(_options: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    reference_of(ApiFamily::PLATFORM)
}

/// The reference backend, its one adapter carrying every link of `column`: what the layers above
/// do for the API of another platform, layouts of images included, runs on every machine.
///
/// # Errors
///
/// `gpu.name_refused` when the table of interned names refuses the names of the adapter.
pub fn reference_of(column: ApiFamily) -> Result<Box<dyn GpuBackend>, GpuError> {
    let adapter = simulated_adapter(
        REFERENCE_ADAPTER,
        AdapterKind::Software,
        FloorVerdict::Meets,
        simulated_profile(column, ALL_LINKS),
    )
    .map_err(adapter_name_refused)?;
    Ok(Box::new(ReferenceBackend::new(vec![adapter])))
}

/// Fixed (format): the name of every simulated adapter, and its family.
const SIMULATED_NAME: &str = "reference";

/// Every link of every cell carried.
pub const ALL_LINKS: [LinkSet; Technique::COUNT] = [LinkSet::ALL; Technique::COUNT];

/// The budget of a simulated adapter: the smallest the settings of the memory admit, the
/// smallest block of a heap times the blocks the budget is cut in by default, so that the
/// tables a simulated device reserves at its opening stay the smallest ones.
pub(crate) const SIMULATED_BUDGET_BYTES: u64 =
    BLOCK_BYTES_LOWEST * BLOCKS_PER_BUDGET_DEFAULT as u64;

/// Fixed (standard): the alignment of a copy between buffers, the strictest the APIs ask: the
/// offsets and the sizes of such a copy are multiples of 4 bytes.
const BUFFER_COPY_ALIGNMENT: u64 = 4;

/// The alignment of a slice of the upload ring of a simulated adapter: the least common
/// multiple of a copy between buffers and of the texels of every format of the model,
/// computed, never written.
const SIMULATED_UPLOAD_ALIGN: u32 = TextureFormat::texel_alignment(BUFFER_COPY_ALIGNMENT);

/// Fixed (structure): the steps of the copies between a buffer and a texture of a simulated
/// adapter, the offsets both ways and the rows, the widest of every API (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): the reference refuses only what every API refuses, and checks the
/// limits of its profile as a realization does.
const SIMULATED_TEXEL_COPY_STEP: u32 = 1;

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
            upload_align_bytes: SIMULATED_UPLOAD_ALIGN,
            texture_to_buffer_align_bytes: SIMULATED_TEXEL_COPY_STEP,
            buffer_to_texture_align_bytes: SIMULATED_TEXEL_COPY_STEP,
            copy_row_pitch_align_bytes: SIMULATED_TEXEL_COPY_STEP,
            // No limit of its own: a test that bounds a view gives its own.
            buffer_view_bytes: u64::MAX,
            buffer_view_align_bytes: 1,
            // The most targets a description holds: the reference keeps no target of its own.
            color_targets: crate::pipeline::desc::TARGET_SHAPE_COLORS_U32,
            // It encodes no state at a draw: a test that folds gives its own.
            dynamic_states: crate::pipeline::key::DynamicStates::NONE,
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
        name: intern_adapter_name(SIMULATED_NAME)?,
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

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::HasErrorCode;

    #[test]
    fn reference_adapter_takes_the_target_column() {
        assert_eq!(REFERENCE_REALIZATION.backend, BackendChoice::Reference);
        let mut backend = (REFERENCE_REALIZATION.make)(&BackendOptions::default())
            .unwrap_or_else(|error| panic!("the reference backend is made: {error}"));
        let listed = backend
            .adapters()
            .unwrap_or_else(|error| panic!("its adapters are listed: {error}"));
        let [adapter] = listed.as_slice() else {
            panic!("one adapter, listed {}", listed.len());
        };
        assert_eq!(adapter.id, REFERENCE_ADAPTER);
        assert_eq!(adapter.kind, AdapterKind::Software);
        assert_eq!(adapter.floor, FloorVerdict::Meets);
        assert_eq!(adapter.profile.column, ApiFamily::PLATFORM);
        assert_eq!(adapter.profile.links, ALL_LINKS);
    }

    #[test]
    fn a_name_the_table_refuses_is_named_by_its_own_code() -> core::fmt::Result {
        let too_long = NameError::TooLong {
            bytes: 300,
            max_bytes: 256,
        };
        for refused in [NameError::TableFull, too_long] {
            let error = adapter_name_refused(refused);
            // Its own code, never the one of a refusal of the API.
            assert_eq!(error.code(), crate::codes::NAME_REFUSED);
            // The message says what could not be named and the code of the table.
            let said = error.to_string();
            let mut head = String::new();
            t3dd_base::write_code_head(&mut head, crate::codes::NAME_REFUSED)?;
            assert!(said.starts_with(&head), "{said}");
            assert!(said.contains(ADAPTER_NAME_OBJECT), "{said}");
            assert!(said.contains(refused.code().as_str()), "{said}");
        }
        Ok(())
    }
}
