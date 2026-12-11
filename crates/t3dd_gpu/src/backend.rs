//! The contract of a backend: a few trait objects, called at cold boundaries only, never per
//! command and never generic across crates. A realization (Metal, Vulkan, Direct3D 12, the
//! reference backend, a console's) implements them; everything else is common and written
//! once in this crate.

pub(crate) mod objects;
pub(crate) mod submit;
pub(crate) mod surface;

use core::any::Any;
use core::num::NonZeroU32;

use t3dd_base::DisplayKey;
use t3dd_collections::NameId;

use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::GpuAdapterInfo;
use crate::model::path::PathForces;
use crate::settings::base::{BackendChoice, MetalApi, VulkanBinding};
use crate::settings::memory::{GpuFlightSettings, ObjectOptions, within};
use crate::settings::surface::SurfaceOptions;
use crate::settings::tape::TapeOptions;
use crate::settings::watch::WatchOptions;

pub use objects::{
    CreateRequest, Footprint, MemoryReading, NativePlacement, NativeQueue, NativeSlot, NativeWait,
    NotYet, ObjectBackend, RegionOutcome, Released, ResourceDesc,
};
pub use submit::{
    ATTACHMENT_WITHOUT_TARGET_USE, BatchKind, BatchList, COPY_ACROSS_FORMATS, COPY_OFF_THE_PITCH,
    COPY_OFF_THE_STEP_FROM_TEXTURE, COPY_OFF_THE_STEP_TO_TEXTURE, COPY_OVERLAPPING,
    COPY_WITHOUT_DESTINATION_USE, COPY_WITHOUT_SOURCE_USE, EncodeReport, FILL_OFF_THE_WORD,
    FILL_WITHOUT_DESTINATION_USE, HeadCuts, KeptBatch, KeptEntry, KeptStale, NativeBatch,
    PASS_COMMAND_REFUSED, READ_OF_ANOTHER_FORMAT, ReadRingId, SkipReason, SkippedCommand, SlotRead,
    SubmitBackend, WaitOutcome, check_apart, check_copy_destination, check_copy_source, check_fill,
    check_rows_steps, faulty_command, misused_command,
};
pub use surface::{
    ChainImage, CopiedOutput, DeviceSurfaceBackend, DisplayLinkBackend, DisplayLinkDesc,
    DisplayLinkSink, FinalPath, FinalStep, FrameRateRange, HdrMetadata, LinkUpdate,
    OutputLastWrite, PresentMode, PresentedKind, PresentedTime, RuntimeImages, SurfaceBackend,
    SurfaceColorSpace, SurfaceCounters, SurfaceDesc, SurfaceFormat, SurfaceMaking, SurfaceTarget,
    SurfaceWindow, TargetTime, WindowKind, presented_history, presented_window,
    push_presented_time,
};

/// What a runtime of a headset imposes on the device, as plain values read by the module
/// `xr`: no type of the runtime's API enters this crate.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RuntimeConstraints {
    /// The extensions of the instance the runtime asks for.
    pub instance_extensions: Box<[NameId]>,
    /// The extensions of the device the runtime asks for.
    pub device_extensions: Box<[NameId]>,
    /// The bounds of the API version the runtime takes, lowest and highest, each as the API
    /// of the device numbers its versions.
    pub api_version: (u32, u32),
    /// The adapter the runtime imposes, if it imposes one.
    pub adapter: Option<AdapterId>,
}

/// How a device opens: the values of the settings it reads, taken once by the module.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DeviceOptions {
    /// What the settings force on the table of paths.
    pub paths: PathForces,
    /// Which Metal the device speaks (`gpu.metal.api`); read under Metal alone.
    pub metal_api: MetalApi,
    /// The way of binding under Vulkan (`gpu.vulkan.binding`); read under Vulkan alone.
    pub vulkan_binding: VulkanBinding,
    /// What a headset's runtime imposes, when the module `xr` opens the device.
    pub runtime: Option<RuntimeConstraints>,
    /// The sizes of its memory, its tables and its queue of retirements.
    pub objects: ObjectOptions,
    /// The sizes of its command tapes.
    pub tapes: TapeOptions,
    /// What the parts that watch the card read at its opening: the table of the rings of
    /// reading back.
    pub watch: WatchOptions,
    /// The table of its surfaces, and what a creation of a surface reads.
    pub surfaces: SurfaceOptions,
}

impl DeviceOptions {
    /// The bound of the cases of image, B: the parts whose reserves of image have their places
    /// in `gpu.pools.max_per_queue`, the inverse of its rule (at the rule, `task.max_participants`;
    /// at most 4 096), and never under `gpu.pools.image_cases`. What a realization makes its
    /// cells of cases for at its opening, and the most parts `claim_image_cases` asks. Read by the
    /// preparation of the module and by every opening, off the frame.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value outside its range; for a
    /// `gpu.pools.max_per_queue` whose places hold fewer than `gpu.pools.image_cases` parts,
    /// naming it; for reservoirs whose places pass its highest bound, naming
    /// `gpu.pools.max_growth_factor` (`gpu.pools.spare` or `gpu.pools.background` when no growth
    /// is left to take).
    pub fn image_case_bound(&self) -> Result<NonZeroU32, GpuError> {
        let images = within(
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY,
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_RANGE,
            self.objects.flight.images_in_flight_capacity,
        )?;
        let surfaces = self.surfaces.max_surfaces()?.get();
        self.tapes.case_bound_within(images, surfaces)
    }
}

/// What a realization reads before it lists any adapter: one field per part of the layer that
/// needs one, each with its default.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BackendOptions {}

/// A realization the module may make its system on: which value of `gpu.backend` names it, and
/// how it is made. A plain function, called off the frame when the module is prepared.
#[derive(Clone, Copy, Debug)]
pub struct Realization {
    /// The value of `gpu.backend` that names it.
    pub backend: BackendChoice,
    /// Makes its backend.
    pub make: fn(&BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError>,
}

/// The system's side of a backend: lists the adapters and opens devices. Called at start,
/// when the list of adapters changes, and at each opening: never in a frame.
pub trait GpuBackend: Send {
    /// Lists the adapters, their capabilities and identities. Off the frame, may allocate.
    /// `driver.os_version` is left 0: the system writes it from the fact `os.version`.
    ///
    /// # Errors
    ///
    /// What the API refused, by its code.
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError>;

    /// Opens a device on `adapter`, exactly as `capabilities` chose it: the generation, the
    /// link of binding, the queues native or folded.
    ///
    /// # Errors
    ///
    /// `gpu.adapter_not_found` when the adapter left; what the API refused, by its code.
    fn open(
        &mut self,
        adapter: AdapterId,
        capabilities: &GpuCapabilities,
        options: &DeviceOptions,
    ) -> Result<Box<dyn DeviceBackend>, GpuError>;

    /// The realization itself, read through `GpuSystem::realization` only: cold, so that a
    /// realization's own free functions reach their concrete type; never the trait.
    fn as_any(&self) -> &dyn Any;
}

/// The device's side of a backend: what an open device asks of its realization. It grows by
/// supertraits, one trait per part of the layer, so that it stays one trait object and every
/// method one indirect call.
pub trait DeviceBackend:
    Send + Sync + ObjectBackend + SubmitBackend + DeviceSurfaceBackend
{
    /// The realization's device itself, read through `GpuDevice::realization` only: cold,
    /// never on the path of an image.
    fn as_any(&self) -> &dyn Any;

    /// Takes `slice_us`, the new value of `gpu.watch.metal_slice_us`, the slice of a wait of
    /// its watcher in its fallback by slices: called at the service point of the module, once
    /// per change, never per image; the next wait by slices reads it. A realization that never
    /// waits by slices does nothing with it.
    fn set_watch_slice(&self, slice_us: u32);

    /// Whether its adapter drives the display `display` now, by the identifier the system gives
    /// the display (`docs/design/gpu.md` amendment 50): `Some` where the API answers display by
    /// display (Metal), `None` where it cannot say, the layer then reading the displays the
    /// listing gave. Off the image: when a surface is made.
    fn drives_display(&self, _display: DisplayKey) -> Option<bool> {
        None
    }
}
