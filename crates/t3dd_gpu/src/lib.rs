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
//! - **The module `gpu`** (`GpuModule`, made once by the crate of the module with the
//!   realizations of its platform, `Realization`): it declares, prepares off the frame, says
//!   itself blocked by its name when no adapter suits, installs the state its commands read,
//!   publishes the facts `gpu.*`, serves what its commands ask and stops.
//! - **The gate of the image** (`ImageAccess`, `ImageUse`): the one way a task of an image holds
//!   the device, closed and emptied by the watcher before the device ends; the case of the tapes
//!   of an output (`ImageTapesSlot`) and the nodes that lend and take back its list
//!   (`LendTapesTask`, `TakeBackTapesTask`), placed with `NativeEncodeTask` and `SubmitTask`.
//! - **The commands** `gpu.status`, `gpu.adapter.list`, `gpu.adapter.reread`,
//!   `gpu.capability.list`, `gpu.capability.get`, which the module declares itself.
//! - **The reference backend** (option `reference-backend`): on the processor, for the tests
//!   and the integration on a machine without a graphics card (`gpu.backend = reference`).

mod backend;
mod binding;
mod commands;
#[cfg(any(test, feature = "conformance"))]
pub mod conformance;
mod device;
mod encode;
mod facts;
mod handle_table;
mod image_gate;
mod memory {
    pub(crate) mod budget;
    pub(crate) mod heap;
    pub(crate) mod kinds;
    pub(crate) mod range_buffer;
    pub(crate) mod serve;
    pub(crate) mod suballoc;
    pub(crate) mod upload_bytes;
    pub(crate) mod upload_ring;
}
mod model {
    pub(crate) mod capability;
    pub(crate) mod error;
    pub(crate) mod handles;
    pub(crate) mod identity;
    pub(crate) mod path;
}
mod module;
mod pipeline;
mod queue;
mod readback;
#[cfg(any(test, feature = "reference-backend"))]
pub mod reference;
mod retire;
mod submit;
mod settings {
    pub(crate) mod base;
    pub(crate) mod memory;
    pub(crate) mod metal;
    pub(crate) mod pipeline;
    pub(crate) mod surface;
    pub(crate) mod tape;
    pub(crate) mod timing;
    pub(crate) mod validate;
    pub(crate) mod watch;
}
mod surface;
mod system;
mod timing;
mod tape {
    pub(crate) mod chunk_pool;
    pub(crate) mod cut;
    pub(crate) mod format;
    pub(crate) mod kept;
    pub(crate) mod recorder;
}
// The aids of the tests of the crate (`cfg(test)`), and the device and the surface of a test of a
// window for the programs of tests, under the two barriers of the rule of the test aids.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
// The graph of the images the tests of the crate and of its backends run (exception (4) of the
// rule of the test aids: the option `test-support` alone, see the head of the module).
#[cfg(any(test, feature = "test-support"))]
pub mod test_images;
mod verify;
mod watch;

pub use backend::objects::{EpochHold, GrowthRefusal, NativeTableReading, ServiceNote};
pub use backend::{
    ARGUMENTS_OFF_THEIR_WORD, ARGUMENTS_WITHOUT_INDIRECT, ATTACHMENT_WITHOUT_TARGET_USE,
    BackendOptions, BatchKind, BatchList, COMPUTE_PIPELINE_OUTSIDE_ITS_PASS, COPY_ACROSS_FORMATS,
    COPY_INSIDE_RENDER_PASS, COPY_OVERLAPPING, COPY_WITHOUT_DESTINATION_USE,
    COPY_WITHOUT_SOURCE_USE, ChainImage, CopiedOutput, CreateRequest, DECLARED_ACCESSES_TABLE,
    DECLARED_WAITS, DRAW_WITHOUT_PIPELINE, DeclaredPass, DeclaredUse, DeclaredView, DeclaredWait,
    DeviceBackend, DeviceOptions, DeviceSurfaceBackend, DisplayLinkBackend, DisplayLinkDesc,
    DisplayLinkSink, EncodeReport, EntryPlaces, FinalPath, FinalStep, Footprint, FrameRateRange,
    GpuBackend, HdrMetadata, HeadCuts, INDIRECT_ALIGN, INTEGER_CLEAR_PAST_ZERO, KeptBatch,
    KeptEntry, KeptStale, LinkUpdate, MemoryReading, NativeBatch, NativePlacement, NativeQueue,
    NativeSlot, NativeWait, NotYet, OUTSIDE_ITS_RESOURCE, ObjectBackend, OutputLastWrite,
    PASS_COMMAND_REFUSED, PIPELINE_ON_ANOTHER_OBJECT, PresentMode, PresentModes, PresentedKind,
    PresentedTime, READ_OF_ANOTHER_FORMAT, RENDER_PIPELINE_OUTSIDE_ITS_PASS, ReadRingId,
    Realization, RegionOutcome, Released, ResourceDesc, RuntimeConstraints, RuntimeImages,
    SKIPPED_CUT_BEFORE_NEXT_TAPE, SKIPPED_OUTSIDE_ITS_RESOURCE, SkipReason, SkippedCommand,
    SlotRead, SubmitBackend, SurfaceBackend, SurfaceColorSpace, SurfaceCounters, SurfaceDesc,
    SurfaceFormat, SurfaceMaking, SurfaceTarget, SurfaceWindow, TargetTime, WaitOutcome,
    WindowKind, check_apart, check_clear, check_copy_destination, check_copy_source, check_fill,
    check_inside, check_rows_hold, check_rows_steps, faulty_command, misused_command,
    presented_history, presented_window, push_presented_time,
};
pub use binding::{
    SamplerAddress, SamplerDesc, SamplerFilter, SamplerId, ViewDesc, ViewId, ViewResource,
};
pub use commands::memory::{
    MemoryGroup, MemoryGrouping, MemoryReport, ResourceEntry, ResourceSort,
};
pub use commands::queue::{QueueEntry, QueuePriority};
pub use commands::status::{ModuleDevices, module_device, module_devices};
pub use commands::surface::{output_image, prepare_output_image};
pub use device::GpuDevice;
pub use encode::{ImageTape, ImageTapes, NativeEncodeTask};
pub use handle_table::{HandleTable, PushedHome, Resolved};
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use image_gate::CardStep;
pub use image_gate::{
    DeviceId, ImageAccess, ImageShortfall, ImageTapesOutcome, ImageTapesReport, ImageTapesSlot,
    ImageUse, LendTapesTask, TakeBackTapesTask,
};
pub use memory::budget::{BudgetChange, MemoryPressure, MemoryStatus};
pub use memory::heap::TrimReport;
pub use memory::kinds::{
    BufferDesc, BufferUsage, DeviceObject, HeapDesc, MemoryKind, Placement, ResourceState,
    TextureDesc, TextureFormat, TextureUsage,
};
pub use memory::range_buffer::{RangeBuffer, RangeId, SendSpan};
pub use memory::upload_bytes::UploadBytes;
pub use memory::upload_ring::{
    BackgroundRegion, RingGrowth, RingLook, UploadChunk, UploadRing, UploadSpan,
};
pub use model::capability::{AdapterMemory, CapabilityProfile, GpuCapabilities, GpuLimits};
pub use model::error::{GpuError, codes};
pub use model::handles::{
    AccelId, AdapterAsked, AdapterId, BindIndex, BufferId, HeapId, PipelineId, SamplerIndex,
    TextureId,
};
pub use model::identity::{
    AdapterKind, ApiFamily, DriverIdentity, FloorVerdict, GpuAdapterInfo, GpuApiLevel, OsVersion,
    intern_adapter_name,
};
pub use model::path::{
    BlockReason, Link, LinkSet, PathForces, PathId, PathRow, PathState, Technique,
};
pub use module::{GPU_CHANNEL, GpuModule, MODULE_NAME, RefusedWhy, say_refused_adapter};
pub use pipeline::cache::{CacheLoad, CacheRefusal};
pub use pipeline::desc::{
    CompareOp, ConstantValue, CullMode, DepthBias, DepthState, FieldSource, FillMode, FixedState,
    FrontFace, PieceUse, PipelineDesc, PipelineFallbacks, PipelineKind, PipelineReads,
    PipelineSort, RasterState, ReadField, SIGNATURE_BYTES, SealedArtifact, ShaderStages,
    StageEntry, StencilFace, StencilOp, StencilState, TARGET_SHAPE_COLORS, TargetBlend,
    TargetShape, VerifiedPackage,
};
pub use pipeline::key::{DynamicStates, PipelineKey};
pub use pipeline::shape_list::{
    OwnerHead, OwnerKey, SHAPE_PIPELINES_DEPOT, ShapePipelines, ShapeReleased,
};
pub use pipeline::state::{PipelineCountsReading, PipelineEnds, PipelineState};
pub use queue::timeline::TimelinePoint;
pub use queue::{QueueMap, QueueRole, QueueService};
pub use readback::{ReadOutcome, ReadRefused, ReadSource, ReadTicket, ReadbackRing};
pub use retire::ServiceReport;
pub use settings::base::{
    ADAPTER_CHOICE_AUTO, AutoOffChoice, BackendChoice, BackgroundQueueChoice, GpuAdapterSettings,
    GpuIndirectSettings, GpuMeshSettings, GpuMetalSettings, GpuPathSettings, GpuQueueSettings,
    GpuRaysSettings, GpuSettings, GpuTileSettings, GpuVulkanSettings, HeadlessChoice,
    INDIRECT_MAX_LEVEL_HIGHEST, INDIRECT_MAX_LEVEL_LOWEST, INDIRECT_MAX_LEVEL_RULE_CAP, MetalApi,
    PATH_FORCE_KEYS, PathForceChoice, PathSettingValues, QueueChoice, VulkanBinding,
};
pub use settings::memory::{
    BLOCKS_PER_BUDGET_DEFAULT, CardLimited, DEDICATED_PERMILLE_DEFAULT, GpuBindSettings,
    GpuFlightSettings, GpuHandleSettings, GpuHeapSettings, GpuMemorySettings, GpuRetireSettings,
    GpuTableSettings, GpuUploadSettings, OBJECTS_PIPELINES_AND_ACCELS, ObjectOptions, ObjectSizes,
    SAMPLER_SLOTS_LOWEST,
};
pub use settings::metal::{GpuMetalTimesSettings, PresentedTimes};
pub use settings::pipeline::{GpuPipelineCacheSettings, GpuPipelineSettings, PipelineOptions};
pub use settings::surface::{FinalCopyChoice, GpuSurfaceSettings, SurfaceOptions, WINDOW_MAX};
pub use settings::tape::{
    GpuEncodeSettings, GpuKeptSettings, GpuPoolSettings, GpuPushSettings, GpuTapeSettings,
    PUSH_DATA_BYTES, PUSH_DATA_DEFAULT, PUSH_DATA_HIGHEST, PoolCounts, TapeOptions, TapeSizes,
};
pub use settings::timing::{GpuTimingSettings, TimingScopes};
pub use settings::validate::GpuValidateSettings;
pub use settings::watch::{
    GpuDeviceSettings, GpuEpochSettings, GpuReadSettings, GpuReadbackSettings, GpuWaitSettings,
    GpuWatchSettings, MetalWatchMode, WatchOptions,
};
pub use submit::{BackgroundState, BackgroundSubmit, BackgroundTicket, SubmitTask};
pub use surface::{DisplayLinkControl, GpuSurface, MainThreadToken, PresentTicket, SurfaceImage};
pub use system::{AdapterChange, AdapterChoice, GpuSystem};
// The hash a package of shaders is known by, which a realization gives
// `VerifiedPackage::from_proof` (spec `331-carte-graphique-metal-dessin-et-calcul` point 3).
pub use t3dd_collections::ContentHash;
pub use t3dd_gpu_words::{
    BlendFactor, BlendOp, BlendState, BlendTerm, PathSet, PrimitiveKind, WRITE_ALL, WRITE_ALPHA,
    WRITE_BLUE, WRITE_GREEN, WRITE_RED,
};
pub use tape::cut::{
    AccessMask, DECLARED_READS, DrawStart, Layout, PassKinds, RenderCuts, StageMask,
    SubresourceRange, SyncCut, draws, read_cuts,
};
pub use tape::format::{
    AccelBuild, BufferCopy, BufferRange, BufferRef, BufferTexels, CHANNELS, ColorAttachment,
    CommandWords, CopyKind, DRAW_ARGS_BYTES, DepthAttachment, DrawArgs, EXTENT_AXES, FILL_ALIGN,
    GROUP_AXES, HandleKind, HandleWord, IndirectBatch, LoadAction, Opcode, PLACE_FIELDS, ReadKind,
    RenderCounts, RenderPassDesc, StoreAction, TextureCopy, TextureRegion, TimingLabel,
    places_overlap, ranges_overlap,
};
pub use tape::kept::KeptTape;
pub use tape::recorder::{
    CommandTape, DeclaredAccess, DeclaredAccesses, PassHeader, PassKind, PassRecorder, PassRegion,
    TapeChunks, TapeReader,
};
pub use timing::{
    CardImage, CardPass, CardTimes, ClockSample, GpuImageTime, GpuTimestamp, NumberedImage,
    RecordedTiming, TickPeriod, TimedRange, TimestampMark, TimingCounts, Untimed,
};
pub use verify::LastAccess;
pub use verify::entry::declared_entry_places;
pub use watch::ReserveCount;
