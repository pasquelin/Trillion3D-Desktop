//! The contract of a backend: a few trait objects, called at cold boundaries only, never per
//! command and never generic across crates. A realization (Metal, Vulkan, Direct3D 12, the
//! reference backend, a console's) implements them; everything else is common and written
//! once in this crate.

pub(crate) mod objects;
pub(crate) mod submit;
pub(crate) mod surface;

use core::any::Any;
use core::num::NonZeroU32;

use t3dd_base::{DisplayKey, MonotonicClock};
use t3dd_collections::NameId;

use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::{DriverIdentity, GpuAdapterInfo};
use crate::model::path::PathForces;
use crate::pipeline::cache::CacheLoad;
use crate::pipeline::desc::{PipelineDesc, SIGNATURE_BYTES, SealedArtifact, VerifiedPackage};
use crate::settings::base::{BackendChoice, MetalApi, VulkanBinding};
use crate::settings::memory::{GpuFlightSettings, ObjectOptions, within};
use crate::settings::pipeline::{GpuPipelineCacheSettings, PipelineOptions};
use crate::settings::surface::SurfaceOptions;
use crate::settings::tape::TapeOptions;
use crate::settings::validate::GpuValidateSettings;
use crate::settings::watch::WatchOptions;
use crate::timing::{ClockSample, GpuTimestamp};

pub use objects::{
    CreateRequest, Footprint, MemoryReading, NativePlacement, NativeQueue, NativeSlot, NativeWait,
    NotYet, ObjectBackend, RegionOutcome, Released, ResourceDesc,
};
pub use submit::{
    ARGUMENTS_OFF_THEIR_WORD, ARGUMENTS_WITHOUT_INDIRECT, ATTACHMENT_WITHOUT_TARGET_USE, BatchKind,
    BatchList, COMPUTE_PIPELINE_OUTSIDE_ITS_PASS, COPY_ACROSS_FORMATS, COPY_INSIDE_RENDER_PASS,
    COPY_OVERLAPPING, COPY_WITHOUT_DESTINATION_USE, COPY_WITHOUT_SOURCE_USE,
    DECLARED_ACCESSES_TABLE, DECLARED_WAITS, DRAW_WITHOUT_PIPELINE, DeclaredPass, DeclaredUse,
    DeclaredView, DeclaredWait, EncodeReport, EntryPlaces, HeadCuts, INDIRECT_ALIGN,
    INTEGER_CLEAR_PAST_ZERO, KeptBatch, KeptEntry, KeptStale, NativeBatch, OUTSIDE_ITS_RESOURCE,
    PASS_COMMAND_REFUSED, PIPELINE_ON_ANOTHER_OBJECT, READ_OF_ANOTHER_FORMAT,
    RENDER_PIPELINE_OUTSIDE_ITS_PASS, ReadRingId, SKIPPED_CUT_BEFORE_NEXT_TAPE,
    SKIPPED_OUTSIDE_ITS_RESOURCE, SkipReason, SkippedCommand, SlotRead, SubmitBackend, WaitOutcome,
    check_apart, check_clear, check_copy_destination, check_copy_source, check_fill, check_inside,
    check_rows_hold, check_rows_steps, faulty_command, misused_command,
};
pub use surface::{
    ChainImage, CopiedOutput, DeviceSurfaceBackend, DisplayLinkBackend, DisplayLinkDesc,
    DisplayLinkSink, FinalPath, FinalStep, FrameRateRange, HdrMetadata, LinkUpdate,
    OutputLastWrite, PresentMode, PresentModes, PresentedKind, PresentedTime, RuntimeImages,
    SurfaceBackend, SurfaceColorSpace, SurfaceCounters, SurfaceDesc, SurfaceFormat, SurfaceMaking,
    SurfaceTarget, SurfaceWindow, TargetTime, WindowKind, presented_history, presented_window,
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
    /// How its pipelines are made, and the folder of the cache of its driver.
    pub pipelines: PipelineOptions,
    /// The check of the declared accesses its boundary reserves at the opening.
    pub validate: GpuValidateSettings,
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
    /// the display (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): `Some` where the API answers display by
    /// display (Metal), `None` where it cannot say, the layer then reading the displays the
    /// listing gave. Off the image: when a surface is made.
    fn drives_display(&self, _display: DisplayKey) -> Option<bool> {
        None
    }

    /// Whether the validation of its API is in force (`gpu.validate.api`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 12): read once at its opening; under Metal, the process launched with
    /// its layer of validation. `false` for a realization without one.
    fn api_validation(&self) -> bool {
        false
    }

    /// Whether it judges the declared accesses of each submission itself, its check on
    /// (`gpu.validate.declared_accesses`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9): the strict verifier then
    /// does not judge a missing cut again. `false` for a realization without that check.
    fn judges_declared_accesses(&self) -> bool {
        false
    }

    /// Whether its API has layouts of images: `false` where a layout mismatch is invisible to
    /// the API (Metal, the reference), which the strict verifier then refuses (§3.9).
    fn has_layouts(&self) -> bool {
        true
    }

    /// Verifies the signed table of a package of shaders by the boundary (§3.14, F8): the
    /// signature under the key of the build, then the table read; the package it gives carries
    /// the proof of the boundary, which `create_pipeline` reads back. No native call; off the
    /// image, once per package. By default, the realization verifies none yet.
    ///
    /// # Errors
    ///
    /// `gpu.artifact_unsealed`; by default `gpu.path_blocked`.
    fn verify_package(
        &self,
        _table: &[u8],
        _signature: &[u8; SIGNATURE_BYTES],
    ) -> Result<VerifiedPackage, GpuError> {
        Err(not_carried_yet("shader_seal"))
    }

    /// Makes the native object of the pipeline `desc` describes (§3.14): each stage compared with
    /// the table of its package (its bytes, what it needs against what the device turned on at its
    /// opening) before any native call. On a work of service of the module, as one indivisible
    /// step, never on a worker of the image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 7). By default, the realization
    /// makes none yet.
    ///
    /// # Errors
    ///
    /// `gpu.artifact_unsealed`, `gpu.artifact_needs_unsupported`,
    /// `gpu.stencil_or_samples_unsupported`, `gpu.native_refused`; by default `gpu.path_blocked`.
    fn create_pipeline(&self, _desc: &PipelineDesc<'_>) -> Result<NativeSlot, GpuError> {
        Err(not_carried_yet("pipelines"))
    }

    /// The bytes of memory the pipeline of `native` holds, when the API says it (`gpu.pipeline.list`,
    /// §3.14, §9); `None` where it does not: Metal gives no size of a pipeline state. Off the image,
    /// once per creation. By default, none.
    fn pipeline_bytes(&self, _native: NativeSlot) -> Option<u64> {
        None
    }

    /// Gives the API an archive of pipelines prepared off the game, sealed as an artifact (F27,
    /// P118): its bytes compared with its table first. Off the image. By default, none is read.
    ///
    /// # Errors
    ///
    /// `gpu.artifact_unsealed`; by default `gpu.path_blocked`.
    fn load_sealed_archive(&self, _archive: &SealedArtifact<'_>) -> Result<(), GpuError> {
        Err(not_carried_yet("pipeline_archive"))
    }

    /// Whether the device makes a pipeline from pieces made apart (§3.14, T-GPU-13). By default,
    /// it does not.
    fn carries_pipeline_pieces(&self) -> bool {
        false
    }

    /// Whether the realization makes a pipeline that tests a stencil or draws several samples per
    /// pixel (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (d)): until it does, the layer refuses such a description before
    /// any native call (`gpu.stencil_or_samples_unsupported`). By default, it makes neither.
    fn makes_stencil_and_samples(&self) -> bool {
        false
    }

    /// Reads the cache of the driver of `identity` (F27, P102, P117): the realization names its
    /// file under the folder it received at its opening and reads it itself; a file it refuses
    /// leaves the cache empty. At the opening, off the image. By default, it reads none.
    fn load_pipeline_cache(
        &self,
        _identity: &DriverIdentity,
        _settings: &GpuPipelineCacheSettings,
    ) -> CacheLoad {
        CacheLoad::Unsupported
    }

    /// Writes the cache of the driver of `identity` with what its API gives now (F27, P103): no
    /// creation runs on the cache meanwhile, the layer holding it. Its bytes written. By default,
    /// it writes none.
    ///
    /// # Errors
    ///
    /// `gpu.native_refused` when the API or the system refused; by default `gpu.path_blocked`.
    fn store_pipeline_cache(
        &self,
        _identity: &DriverIdentity,
        _settings: &GpuPipelineCacheSettings,
    ) -> Result<u64, GpuError> {
        Err(not_carried_yet("native_pipeline_cache"))
    }

    /// Reads the clock of the card between two readings of `clock` (F24, §3.21): Vulkan by its
    /// calibrated timestamps, Direct3D 12 by the calibration of its queue, Metal by sampling
    /// its timestamps; with the period of a tick its API states. At the service point of the
    /// module, once per `gpu.timing.calibration_ms`, off the image. By default, the realization
    /// calibrates nothing yet, and no range of timing is read.
    ///
    /// # Errors
    ///
    /// By default `gpu.path_blocked`; the layer then asks no more.
    fn calibrate_clocks(&self, _clock: &MonotonicClock) -> Result<ClockSample, GpuError> {
        Err(not_carried_yet("timing"))
    }

    /// Moves into `out` the timestamps the card wrote at the `begin_timing` and `end_timing`
    /// of the batches that ended, oldest first on each native queue, never one of a batch not
    /// ended: their count. At the service point of the module, off the image, called again while
    /// it fills `out`. No wait, no allocation but what the native interface gives for the reading,
    /// released before the return. By default, none.
    ///
    /// **A submission whole.** Once a submission ended, every timestamp of it is handed back
    /// within the calls of one service point, never some at one and the rest at a later one:
    /// the layer publishes the time of an image at the end of the service point that read its
    /// ranges. All three interfaces give that: the results of the queries of a submission are
    /// all available once it completed (Vulkan, after its fence; Direct3D 12, resolved in the
    /// same list, read after its fence; Metal, the counter samples resolved once the command
    /// buffer completed). A timestamp the realization cannot keep is counted
    /// (`timestamps_lost`), and the rest of its submission dropped with it: a lost end never
    /// pairs with the beginning of an outer range.
    fn take_timestamps(&self, _out: &mut [GpuTimestamp]) -> usize {
        0
    }

    /// The timestamps the realization lost since the opening (a place missing where the card
    /// wrote them), with the rest of their submission. By default, none.
    fn timestamps_lost(&self) -> u64 {
        0
    }
}

/// The refusal of a method of the contract a realization does not write yet (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 2 and 35): blocked by its name.
fn not_carried_yet(capability: &'static str) -> GpuError {
    GpuError::PathBlocked {
        capability,
        reason: "the realization does not carry it yet",
    }
}
