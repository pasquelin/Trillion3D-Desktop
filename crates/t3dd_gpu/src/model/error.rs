//! The refusals of the layer: one code each, one meaning each, the Rust variant named alike.
//!
//! An error is small and `Copy`: it carries only static texts and numbers, so that giving it
//! back allocates nothing. Each code says what to do in its documentation; the commands carry
//! the same text to whoever called them.

use core::fmt;

use t3dd_alloc::AccountsFull;
use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_collections::NameError;

use t3dd_gpu_words::PathSet;

use crate::memory::kinds::DeviceObject;
use crate::model::handles::{AdapterAsked, AdapterId, TextureId};
use crate::queue::QueueRole;
use crate::settings::base::BackendChoice;
use crate::verify::LastAccess;

/// The codes of the domain `gpu` that the device and its adapters give, written once for the
/// layer and its boundaries.
pub use t3dd_gpu_words::codes;

/// A refusal of the layer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpuError {
    /// `gpu.adapter_below_floor`: the adapter misses what the floor asks.
    AdapterBelowFloor {
        /// The adapter refused.
        adapter: AdapterId,
        /// What it misses: a dotted path of the published fact and the value asked
        /// (`gpu.family.apple7`, `system.version`).
        missing: &'static str,
        /// Why, in words.
        reason: &'static str,
    },
    /// `gpu.adapter_not_found`: the list has no adapter of this rank or identifier.
    AdapterNotFound {
        /// The adapter asked for.
        asked: AdapterAsked,
    },
    /// `gpu.no_usable_adapter`: no adapter meets the floor and may be taken.
    NoUsableAdapter {
        /// The adapters listed.
        listed: u32,
        /// The adapters listed under the floor.
        below_floor: u32,
        /// The adapters at the floor that run on the processor, refused by
        /// `gpu.adapter.allow_software`.
        software_refused: u32,
    },
    /// `gpu.path_blocked`: a path the device does not carry or a setting turned off.
    PathBlocked {
        /// The capability, as the table of paths names it.
        capability: &'static str,
        /// Why (`BlockReason::text`).
        reason: &'static str,
    },
    /// `gpu.native_refused`: the API refused to make an object.
    NativeRefused {
        /// What the API was asked to make.
        object: &'static str,
    },
    /// `gpu.table_full`: a table of the device is full.
    TableFull {
        /// The table.
        table: &'static str,
        /// Its size.
        capacity: u32,
        /// The setting that fixes it.
        setting: &'static str,
    },
    /// `gpu.not_resident_yet`: a buffer view on a buffer that awaits its residency.
    NotResidentYet,
    /// `gpu.stale_handle`: the object is gone.
    StaleHandle {
        /// What the handle named.
        object: &'static str,
    },
    /// `gpu.already_retiring`: the object is destroyed already.
    AlreadyRetiring,
    /// `gpu.use_after_destroy`: the object is retiring.
    UseAfterDestroy {
        /// What was named.
        object: &'static str,
    },
    /// `gpu.out_of_bounds`: outside its resource, its table or its heap.
    OutOfBounds {
        /// What was outside.
        what: &'static str,
    },
    /// `gpu.invalid_description`: a description refused.
    InvalidDescription {
        /// Why.
        reason: &'static str,
    },
    /// `gpu.invalid_description`: a configuration of a surface asks more images than the
    /// surface was made with.
    MoreImagesThanMade {
        /// The images the surface was made with.
        made: u32,
    },
    /// `gpu.usage_mismatch`: a use the resource was not made for.
    UsageMismatch {
        /// The use asked.
        what: &'static str,
    },
    /// `gpu.case_taken`: the case holds an object already.
    CaseTaken,
    /// `gpu.upload_full`: the region of the upload ring of this image is full.
    UploadFull {
        /// The bytes asked.
        asked: u64,
        /// The bytes left in the region.
        left: u64,
    },
    /// `gpu.region_submitted`: a region of the upload ring written again after its image was
    /// submitted.
    RegionSubmitted,
    /// `gpu.retire_full`: every place of the queue of retirements is taken.
    RetireFull {
        /// Its size, `gpu.retire.capacity`.
        capacity: u32,
    },
    /// `gpu.backend_absent`: the realization asked is not in this binary.
    BackendAbsent {
        /// The value of `gpu.backend` that named it.
        asked: &'static str,
    },
    /// `gpu.name_refused`: the table of interned names refused a name of the layer.
    NameRefused {
        /// What could not be named.
        what: &'static str,
        /// Why the table refused it.
        error: NameError,
    },
    /// `gpu.account_refused`: the table of the accounts of the process refused an account the
    /// layer asked.
    AccountRefused {
        /// What had no account.
        what: &'static str,
        /// Why the table refused it.
        error: AccountsFull,
    },
    /// `gpu.processor_memory_refused`: the system refused the processor memory a part of the
    /// device keeps for itself; the API refused nothing.
    ProcessorMemoryRefused {
        /// What did not get its memory.
        what: &'static str,
        /// The bytes asked.
        bytes: u64,
    },
    /// `gpu.setting_out_of_range`: a size set outside the range of its setting.
    SettingOutOfRange {
        /// The key of the setting.
        key: &'static str,
        /// The value set.
        value: u64,
        /// The lowest value of its range.
        lowest: u64,
        /// The highest value of its range.
        highest: u64,
    },
    /// `gpu.setting_out_of_range`, naming `gpu.tape.chunks`: the reservoir of chunks set passes
    /// its ceiling, `gpu.tape.reservoir_max_bytes`; refused before it is made.
    ReservoirPastItsCeiling {
        /// `gpu.tape.chunks` × `gpu.tape.chunk_bytes`.
        bytes: u64,
        /// `gpu.tape.reservoir_max_bytes`.
        ceiling: u64,
    },
    /// `gpu.setting_out_of_range`, naming `gpu.tape.commands_per_image`: the reservoir the rules
    /// give for the worst image passes the memory allowed to the process.
    WorstImagePastMemory {
        /// The bytes of the reservoir of the rules.
        bytes: u64,
        /// `memory.allowed_bytes`.
        allowed: u64,
    },
    /// `gpu.tape_full`: the reservoir of chunks was empty while a pass recorded; the pass is
    /// refused whole.
    TapeFull {
        /// The commands the pass lost.
        dropped: u32,
        /// The chunks of the reservoir, set by `gpu.tape.chunks`.
        chunks: u32,
    },
    /// `gpu.queue_busy`: the submission token of the queue is held; nothing was submitted.
    QueueBusy,
    /// `gpu.wrong_device`: an object of another device.
    WrongDevice {
        /// What was given.
        object: &'static str,
    },
    /// `gpu.readback_full`: every case of the ring of reading back is taken.
    ReadbackFull {
        /// The cases of the ring.
        slots: u32,
    },
    /// `gpu.readback_in_use`: a case a writer or a reader holds.
    ReadbackInUse,
    /// `gpu.readback_not_requested`: a case nothing was asked of.
    ReadbackNotRequested,
    /// `gpu.readback_abandoned`: a case abandoned by its ticket.
    ReadbackAbandoned,
    /// `gpu.kept_tape_writes_readback`: a tape that writes a case of reading back, never kept.
    KeptTapeWritesReadback,
    /// `gpu.pool_exhausted`: a reservoir the image needs is empty; the image is skipped; or, at
    /// `create_surface`, the reserves of presentation at their bound (`present_reserves`),
    /// nothing made.
    PoolExhausted {
        /// The reservoir: `image_case`, the cases where an image deposits its batches;
        /// `present_reserves`, the reserves of presentation of the main queue.
        reservoir: &'static str,
        /// Its places.
        size: u32,
    },
    /// `gpu.kept_tape_names_upload_ring`: a tape that reads the upload ring, never kept.
    KeptTapeNamesUploadRing,
    /// `gpu.wait_in_frame`: a wait for the card asked on a thread of the image.
    WaitInFrame {
        /// What the thread is to the image.
        thread: &'static str,
    },
    /// `gpu.background_in_frame`: a submission outside an image asked on a thread of the image.
    BackgroundInFrame {
        /// What the thread is to the image.
        thread: &'static str,
    },
    /// `gpu.wait_timed_out`: the value waited for is not reached at the deadline.
    WaitTimedOut {
        /// The value waited for.
        value: u64,
        /// The value the queue reached at the deadline.
        reached: u64,
    },
    /// `gpu.unknown_queue`: a rank of queue the device has not.
    UnknownQueue {
        /// The rank given.
        queue: u32,
    },
    /// `gpu.wait_not_submitted`: a wait for a value not submitted yet on its queue.
    WaitNotSubmitted {
        /// The value waited for.
        value: u64,
        /// The last value submitted on the queue.
        submitted: u64,
    },
    /// `gpu.upload_region_busy`: every background region is leased or waits for its value.
    UploadRegionBusy {
        /// The background regions of the ring, `gpu.upload.background_regions`.
        regions: u32,
    },
    /// `gpu.not_main_thread`: a call that touches the display layer made off the main thread.
    NotMainThread {
        /// The call.
        what: &'static str,
    },
    /// `gpu.surface.window_unavailable`: the system took the native window back.
    SurfaceWindowUnavailable,
    /// `gpu.surface.window_kind_unsupported`: a window of a kind the realization does not take.
    SurfaceWindowKindUnsupported {
        /// The kind received, in lower case (`xlib`, `win32`).
        kind: &'static str,
    },
    /// `gpu.surface.copy_unsupported`: the surface refuses `copy`, and no other path is left.
    SurfaceCopyUnsupported {
        /// Why the surface refuses `copy`.
        reason: &'static str,
        /// The refusal of `direct`, when it was tried before.
        direct: Option<ErrorCode>,
        /// The refusal of `compose`, when it was tried.
        compose: Option<ErrorCode>,
    },
    /// `gpu.surface.image_stale`: an image whose size, format or path no longer match its chain.
    SurfaceImageStale,
    /// `gpu.surface.target_time_with_link`: a target time under a live display link.
    SurfaceTargetTimeWithLink,
    /// `gpu.surface.link_ended`: a control of a display link that ended.
    SurfaceLinkEnded,
    /// `gpu.surface.link_out_of_bounds`: a value of a display link outside what the API takes.
    SurfaceLinkOutOfBounds {
        /// The value, and its bounds, in words.
        what: &'static str,
    },
    /// `gpu.device_unwatched`: the watcher of the device does not run.
    DeviceUnwatched {
        /// Why, in words.
        why: &'static str,
    },
    /// `gpu.artifact_unsealed`: bytes or a table of shaders outside their seal.
    ArtifactUnsealed {
        /// The artifact, by its index in its package; `None` for the table of the package.
        artifact: Option<u32>,
    },
    /// `gpu.artifact_needs_unsupported`: an artifact needs what the device has not turned on.
    ArtifactNeedsUnsupported {
        /// The artifact, by its index in its package.
        artifact: u32,
        /// What it needs that the device does not carry at all.
        absent: PathSet,
        /// What it needs that the device carries without having turned it on at its opening:
        /// forcible by `gpu.path.force`, at the next opening.
        not_turned_on: PathSet,
    },
    /// `gpu.stencil_or_samples_unsupported`: a stencil or several samples asked of a
    /// realization that makes neither yet.
    StencilOrSamplesUnsupported,
    /// `gpu.pipeline_not_ready`: a pipeline recorded while it is pending or failed.
    PipelineNotReady {
        /// Whether its creation still runs; false once it failed.
        pending: bool,
    },
    /// `gpu.targets_beyond_limit`: more targets of color than the device carries.
    TargetsBeyondLimit {
        /// The targets the description writes.
        asked: u32,
        /// The targets the device carries.
        carried: u32,
    },
    /// `gpu.cut_missing`: a declared access not ordered after the last access of its resource.
    CutMissing {
        /// The pass, by its index in the submission.
        pass: u32,
        /// The access, by its index among the accesses its pass declares.
        access: u32,
        /// The last access of the resource it is not ordered after.
        last: LastAccess,
    },
    /// `gpu.access_undeclared`: a command names a resource its pass did not declare with a
    /// compatible access.
    AccessUndeclared {
        /// The resource, when the realization that skipped the command names it.
        resource: Option<DeviceObject>,
    },
    /// `gpu.access_records_full`: the table of the records of the declared accesses is full.
    AccessRecordsFull {
        /// The records of the table.
        capacity: u32,
    },
    /// `gpu.layout_mismatch`: a subresource used, or a cut `Layout` from, in another layout.
    LayoutMismatch {
        /// The pass, by its name in its header.
        pass: u32,
        /// The image.
        texture: TextureId,
    },
    /// `gpu.alias_still_live`: a resource accessed after another of its range without a cut.
    AliasStillLive {
        /// The pass, by its name in its header.
        pass: u32,
        /// The resource accessed.
        resource: DeviceObject,
        /// The resource of the same range accessed before it.
        other: DeviceObject,
    },
    /// `gpu.read_before_written`: a resource read before anything wrote it.
    ReadBeforeWritten {
        /// The pass, by its name in its header.
        pass: u32,
        /// The resource.
        resource: DeviceObject,
    },
    /// `gpu.retired_still_declared`: a pass declares a resource destroyed already.
    RetiredStillDeclared {
        /// The pass, by its name in its header.
        pass: u32,
        /// The resource.
        resource: DeviceObject,
    },
    /// `gpu.handoff_missing`: a resource passed to another queue without a cut `Handoff`.
    HandoffMissing {
        /// The pass, by its name in its header.
        pass: u32,
        /// The resource.
        resource: DeviceObject,
        /// The queue of its last access.
        from: QueueRole,
        /// The queue of the pass.
        to: QueueRole,
    },
    /// `gpu.pipeline_in_use`: a pipeline given back while its creation runs, or while a live
    /// pipeline names it as its fallback.
    PipelineInUse {
        /// Whether its creation still runs; false when a live pipeline falls back on it.
        pending: bool,
    },
}

impl HasErrorCode for GpuError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::AdapterBelowFloor { .. } => codes::ADAPTER_BELOW_FLOOR,
            Self::AdapterNotFound { .. } => codes::ADAPTER_NOT_FOUND,
            Self::NoUsableAdapter { .. } => codes::NO_USABLE_ADAPTER,
            Self::PathBlocked { .. } => codes::PATH_BLOCKED,
            Self::NativeRefused { .. } => codes::NATIVE_REFUSED,
            Self::TableFull { .. } => codes::TABLE_FULL,
            Self::NotResidentYet => codes::NOT_RESIDENT_YET,
            Self::StaleHandle { .. } => codes::STALE_HANDLE,
            Self::AlreadyRetiring => codes::ALREADY_RETIRING,
            Self::UseAfterDestroy { .. } => codes::USE_AFTER_DESTROY,
            Self::OutOfBounds { .. } => codes::OUT_OF_BOUNDS,
            Self::InvalidDescription { .. } | Self::MoreImagesThanMade { .. } => {
                codes::INVALID_DESCRIPTION
            }
            Self::UsageMismatch { .. } => codes::USAGE_MISMATCH,
            Self::CaseTaken => codes::CASE_TAKEN,
            Self::UploadFull { .. } => codes::UPLOAD_FULL,
            Self::RegionSubmitted => codes::REGION_SUBMITTED,
            Self::RetireFull { .. } => codes::RETIRE_FULL,
            Self::BackendAbsent { .. } => codes::BACKEND_ABSENT,
            Self::NameRefused { .. } => codes::NAME_REFUSED,
            Self::AccountRefused { .. } => codes::ACCOUNT_REFUSED,
            Self::ProcessorMemoryRefused { .. } => codes::PROCESSOR_MEMORY_REFUSED,
            Self::SettingOutOfRange { .. }
            | Self::ReservoirPastItsCeiling { .. }
            | Self::WorstImagePastMemory { .. } => codes::SETTING_OUT_OF_RANGE,
            Self::TapeFull { .. } => codes::TAPE_FULL,
            Self::QueueBusy => codes::QUEUE_BUSY,
            Self::WrongDevice { .. } => codes::WRONG_DEVICE,
            Self::ReadbackFull { .. } => codes::READBACK_FULL,
            Self::ReadbackInUse => codes::READBACK_IN_USE,
            Self::ReadbackNotRequested => codes::READBACK_NOT_REQUESTED,
            Self::ReadbackAbandoned => codes::READBACK_ABANDONED,
            Self::KeptTapeWritesReadback => codes::KEPT_TAPE_WRITES_READBACK,
            Self::PoolExhausted { .. } => codes::POOL_EXHAUSTED,
            Self::KeptTapeNamesUploadRing => codes::KEPT_TAPE_NAMES_UPLOAD_RING,
            Self::WaitInFrame { .. } => codes::WAIT_IN_FRAME,
            Self::BackgroundInFrame { .. } => codes::BACKGROUND_IN_FRAME,
            Self::WaitTimedOut { .. } => codes::WAIT_TIMED_OUT,
            Self::UnknownQueue { .. } => codes::UNKNOWN_QUEUE,
            Self::WaitNotSubmitted { .. } => codes::WAIT_NOT_SUBMITTED,
            Self::UploadRegionBusy { .. } => codes::UPLOAD_REGION_BUSY,
            Self::NotMainThread { .. } => codes::NOT_MAIN_THREAD,
            Self::SurfaceWindowUnavailable => codes::SURFACE_WINDOW_UNAVAILABLE,
            Self::SurfaceWindowKindUnsupported { .. } => codes::SURFACE_WINDOW_KIND_UNSUPPORTED,
            Self::SurfaceCopyUnsupported { .. } => codes::SURFACE_COPY_UNSUPPORTED,
            Self::SurfaceImageStale => codes::SURFACE_IMAGE_STALE,
            Self::SurfaceTargetTimeWithLink => codes::SURFACE_TARGET_TIME_WITH_LINK,
            Self::SurfaceLinkEnded => codes::SURFACE_LINK_ENDED,
            Self::SurfaceLinkOutOfBounds { .. } => codes::SURFACE_LINK_OUT_OF_BOUNDS,
            Self::DeviceUnwatched { .. } => codes::DEVICE_UNWATCHED,
            Self::ArtifactUnsealed { .. } => codes::ARTIFACT_UNSEALED,
            Self::ArtifactNeedsUnsupported { .. } => codes::ARTIFACT_NEEDS_UNSUPPORTED,
            Self::StencilOrSamplesUnsupported => codes::STENCIL_OR_SAMPLES_UNSUPPORTED,
            Self::PipelineNotReady { .. } => codes::PIPELINE_NOT_READY,
            Self::TargetsBeyondLimit { .. } => codes::TARGETS_BEYOND_LIMIT,
            Self::CutMissing { .. } => codes::CUT_MISSING,
            Self::AccessUndeclared { .. } => codes::ACCESS_UNDECLARED,
            Self::AccessRecordsFull { .. } => codes::ACCESS_RECORDS_FULL,
            Self::LayoutMismatch { .. } => codes::LAYOUT_MISMATCH,
            Self::AliasStillLive { .. } => codes::ALIAS_STILL_LIVE,
            Self::ReadBeforeWritten { .. } => codes::READ_BEFORE_WRITTEN,
            Self::RetiredStillDeclared { .. } => codes::RETIRED_STILL_DECLARED,
            Self::HandoffMissing { .. } => codes::HANDOFF_MISSING,
            Self::PipelineInUse { .. } => codes::PIPELINE_IN_USE,
        }
    }
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Its code first, then its text after the separator of every code of the engine.
        t3dd_base::write_code_head(f, self.code())?;
        self.write_text(f)
    }
}

/// The text of a refusal of the layer without its code, as a refusal told as an error of the
/// engine carries it beside its code (`GpuError::text`).
pub(crate) struct GpuErrorText<'a>(&'a GpuError);

impl fmt::Display for GpuErrorText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_text(f)
    }
}

impl GpuError {
    /// Its text without its code: the words its `Display` writes after the head of the code.
    pub(crate) const fn text(&self) -> GpuErrorText<'_> {
        GpuErrorText(self)
    }

    /// Writes its text, without its code.
    fn write_text(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AdapterBelowFloor {
                adapter,
                missing,
                reason,
            } => write!(
                f,
                "adapter {adapter} misses {missing} ({reason}); choose an adapter that meets the floor"
            ),
            Self::AdapterNotFound { asked } => write!(
                f,
                "no adapter {asked}; read the adapters again and choose one of the list"
            ),
            Self::NoUsableAdapter {
                listed,
                below_floor,
                software_refused,
            } => write!(
                f,
                "{listed} listed, {below_floor} under the floor, {software_refused} refused as software"
            ),
            Self::PathBlocked { capability, reason } => {
                write!(f, "{capability} is blocked: {reason}")
            }
            Self::NativeRefused { object } => {
                write!(f, "the API refused to make {object}")
            }
            Self::TableFull {
                table,
                capacity,
                setting,
            } => write!(
                f,
                "the table of {table} is full ({capacity}, set by {setting}); give objects back or raise the setting"
            ),
            Self::NotResidentYet => write!(
                f,
                "the buffer awaits its residency; make the view again once buffer_state says ready"
            ),
            Self::StaleHandle { object } => write!(f, "the {object} is gone"),
            Self::AlreadyRetiring => write!(f, "the object is destroyed already"),
            Self::UseAfterDestroy { object } => {
                write!(f, "the {object} is named after its destruction")
            }
            Self::OutOfBounds { what } => write!(f, "{what} is out of bounds"),
            Self::InvalidDescription { reason } => {
                write!(f, "the description is refused: {reason}")
            }
            Self::MoreImagesThanMade { made } => write!(
                f,
                "the description is refused: more images than the {made} the surface was made with; make the surface again to go past {made}"
            ),
            Self::UsageMismatch { what } => {
                write!(f, "{what} asks a use the resource was not made for")
            }
            Self::CaseTaken => write!(f, "the case holds an object already"),
            Self::UploadFull { asked, left } => write!(
                f,
                "{asked} bytes asked, {left} left in the region of this image"
            ),
            Self::RegionSubmitted => write!(
                f,
                "the region was submitted already, nothing written; write into the region of the image in progress"
            ),
            Self::RetireFull { capacity } => write!(
                f,
                "the queue of retirements is full ({capacity}, set by {setting}); destroy again after the next service point",
                setting = crate::GpuRetireSettings::CAPACITY_NAME
            ),
            Self::BackendAbsent { asked } if *asked == BackendChoice::Auto.as_str() => write!(
                f,
                "no realization of its platform is in this binary, and auto takes only those"
            ),
            Self::BackendAbsent { asked } => {
                write!(f, "the realization {asked} is not in this binary")
            }
            Self::NameRefused { what, error } => {
                write!(f, "{what} could not be named ({}: {error})", error.code())
            }
            Self::AccountRefused { what, error } => write!(
                f,
                "{what} has no account of the memory ({}: {error})",
                error.code()
            ),
            Self::ProcessorMemoryRefused { what, bytes } => write!(
                f,
                "the system refused {bytes} bytes of processor memory for {what}; its \
                 error is in the journal, channel {channel}",
                channel = crate::module::GPU_CHANNEL
            ),
            Self::SettingOutOfRange {
                key,
                value,
                lowest,
                highest,
            } => write!(
                f,
                "{key} = {value} is outside its range, {lowest} to {highest}; set it inside"
            ),
            Self::ReservoirPastItsCeiling { bytes, ceiling } => write!(
                f,
                "{chunks} × {chunk_bytes} is {bytes} bytes, above {reservoir_max} ({ceiling} bytes); read it with setting.get, lower {chunks}",
                chunks = crate::GpuTapeSettings::CHUNKS_NAME,
                chunk_bytes = crate::GpuTapeSettings::CHUNK_BYTES_NAME,
                reservoir_max = crate::GpuTapeSettings::RESERVOIR_MAX_BYTES_NAME
            ),
            Self::WorstImagePastMemory { bytes, allowed } => write!(
                f,
                "{setting} gives a reservoir of {bytes} bytes for the worst image, above the memory allowed to the process ({allowed} bytes); lower it",
                setting = crate::GpuTapeSettings::COMMANDS_PER_IMAGE_NAME
            ),
            Self::TapeFull { dropped, chunks } => write!(
                f,
                "the pass is refused whole, {dropped} commands lost; the reservoir of {chunks} chunks is set by {setting}",
                setting = crate::GpuTapeSettings::CHUNKS_NAME
            ),
            Self::QueueBusy => write!(
                f,
                "the submission token of the queue is held, nothing submitted; submit again once it is given back"
            ),
            Self::WrongDevice { object } => write!(
                f,
                "the {object} is of another device; give it to the device that made it"
            ),
            Self::ReadbackFull { slots } => write!(
                f,
                "the {slots} cases of the ring are taken; read or abandon a ticket, or make the ring larger"
            ),
            Self::ReadbackInUse => write!(
                f,
                "the case is written, borrowed or abandoned while its copy runs; read or abandon its ticket"
            ),
            Self::ReadbackNotRequested => {
                write!(f, "nothing was asked of the case, or it was read already")
            }
            Self::ReadbackAbandoned => {
                write!(f, "the case was abandoned; drop the ticket")
            }
            Self::KeptTapeWritesReadback => write!(
                f,
                "a tape that reads back to the processor is recorded at each image, never kept"
            ),
            Self::PoolExhausted { reservoir, size } => write!(
                f,
                "the reservoir {reservoir} of {size} places is empty; the image is skipped, nothing recorded nor submitted"
            ),
            Self::KeptTapeNamesUploadRing => write!(
                f,
                "a tape that reads the upload ring is never kept; send the lasting bytes once into a buffer of your own and keep the tape that reads it"
            ),
            Self::WaitInFrame { thread } => write!(
                f,
                "a GPU wait asked on {thread}; ask it from a background job or a tool"
            ),
            Self::BackgroundInFrame { thread } => write!(
                f,
                "a submission outside an image asked on {thread}; make it from a background job or a tool"
            ),
            Self::WaitTimedOut { value, reached } => write!(
                f,
                "the value {value} is not reached at the deadline ({reached} reached); not a hang, which {hang} says; wait again, or ask a longer delay, up to {wait_max}",
                hang = crate::GpuWatchSettings::HANG_MS_NAME,
                wait_max = crate::GpuWaitSettings::MAX_MS_NAME
            ),
            Self::UnknownQueue { queue } => write!(
                f,
                "the device has no queue of rank {queue}; name a queue of gpu.queue.list"
            ),
            Self::WaitNotSubmitted { value, submitted } => write!(
                f,
                "the value {value} is not submitted on its queue (the last is {submitted}); it would never come"
            ),
            Self::UploadRegionBusy { regions } => write!(
                f,
                "the {regions} background regions are leased or wait for their value; try again after the next service point, or raise {setting}",
                setting = crate::GpuUploadSettings::BACKGROUND_REGIONS_NAME
            ),
            Self::NotMainThread { what } => write!(
                f,
                "{what} touches the display layer off the main thread; call it from the main thread"
            ),
            Self::SurfaceWindowUnavailable => write!(
                f,
                "the system took the window of the surface back, nothing executed; destroy the surface and make it again when the window comes back"
            ),
            Self::SurfaceWindowKindUnsupported { kind } => write!(
                f,
                "a window of kind {kind} is not taken by this realization; give the window of the platform"
            ),
            Self::SurfaceCopyUnsupported {
                reason,
                direct,
                compose,
            } => {
                write!(f, "the surface refuses copy ({reason})")?;
                if let Some(direct) = direct {
                    write!(f, "; direct tried, refused by {direct}")?;
                }
                match compose {
                    Some(compose) => write!(f, "; compose tried, refused by {compose}")?,
                    None => write!(f, "; compose not tried")?,
                }
                write!(
                    f,
                    "; no path left, nothing made; choose a path the surface takes in {setting}",
                    setting = crate::GpuSurfaceSettings::FINAL_COPY_NAME
                )
            }
            Self::SurfaceImageStale => write!(
                f,
                "the size or the format of the image are no longer those of its chain; it is let go, acquire again"
            ),
            Self::SurfaceTargetTimeWithLink => write!(
                f,
                "a target time and a live display link exclude each other; present without a time, or end the link"
            ),
            Self::SurfaceLinkEnded => write!(
                f,
                "the display link ended (its surface destroyed or its link replaced); use the control of the live link"
            ),
            Self::SurfaceLinkOutOfBounds { what } => {
                write!(f, "{what} is outside what the API takes")
            }
            Self::DeviceUnwatched { why } => write!(
                f,
                "the device gives no gate of the image, {why}; start its watcher, or ask the device the module holds now"
            ),
            Self::ArtifactUnsealed {
                artifact: Some(artifact),
            } => write!(
                f,
                "the artifact {artifact} of its package is outside its seal; seal the shaders again with the key of the build"
            ),
            Self::ArtifactUnsealed { artifact: None } => write!(
                f,
                "the table of the package is outside its seal (its signature, its form, or no key in the build); seal the shaders again with the key of the build"
            ),
            Self::ArtifactNeedsUnsupported {
                artifact,
                absent,
                not_turned_on,
            } => {
                write!(f, "the artifact {artifact} needs")?;
                if absent.is_empty() && not_turned_on.is_empty() {
                    return f.write_str(
                        " what the device has not turned on, without naming it; read the needs of its table",
                    );
                }
                if !absent.is_empty() {
                    write!(f, " [{absent}], which the device does not carry")?;
                }
                if !absent.is_empty() && !not_turned_on.is_empty() {
                    f.write_str(", and")?;
                }
                if !not_turned_on.is_empty() {
                    write!(
                        f,
                        " [{not_turned_on}], which it carries turned off; force those at the next opening"
                    )?;
                }
                Ok(())
            }
            Self::StencilOrSamplesUnsupported => write!(
                f,
                "a stencil, or several samples, before the realization makes them; draw without a stencil and with one sample"
            ),
            Self::PipelineNotReady { pending: true } => write!(
                f,
                "the pipeline is still being made, nothing recorded; skip the draw or bind its fallback"
            ),
            Self::PipelineNotReady { pending: false } => write!(
                f,
                "the pipeline failed, nothing recorded; bind its fallback and read its error in the list of the pipelines"
            ),
            Self::TargetsBeyondLimit { asked, carried } => write!(
                f,
                "{asked} targets of color asked, the device carries {carried}; write at most {carried}"
            ),
            Self::CutMissing { pass, access, last } => {
                write!(
                    f,
                    "the access {access} of the pass {pass} is not ordered after the last {kind} of its resource, on the queue {queue}",
                    kind = if last.write { "write" } else { "read" },
                    queue = last.queue.as_str(),
                )?;
                if last.value != LastAccess::PENDING {
                    write!(f, " at the value {value}", value = last.value)?;
                }
                f.write_str("; declare the cut at the border of the pass, or the wait across queues, that orders them")
            }
            Self::AccessUndeclared {
                resource: Some(resource),
            } => write!(
                f,
                "a command names {resource:?}, which its pass did not declare with a compatible access; the command is skipped, declare the access in the header of its pass"
            ),
            Self::AccessUndeclared { resource: None } => write!(
                f,
                "a command names a resource its pass did not declare with a compatible access; the command is skipped, declare the access in the header of its pass"
            ),
            Self::AccessRecordsFull { capacity } => write!(
                f,
                "the {capacity} records of the declared accesses are taken, the resource is not made; give resources back or raise {setting}",
                setting = crate::GpuValidateSettings::ACCESS_MEMORY_PERMILLE_NAME
            ),
            Self::LayoutMismatch { pass, texture } => write!(
                f,
                "the pass {pass} uses {texture:?} in another layout than its own; declare the cut Layout that brings it"
            ),
            Self::AliasStillLive {
                pass,
                resource,
                other,
            } => write!(
                f,
                "the pass {pass} accesses {resource:?} after {other:?}, placed on the same range, without a cut Alias; declare it"
            ),
            Self::ReadBeforeWritten { pass, resource } => write!(
                f,
                "the pass {pass} reads {resource:?}, which nothing wrote yet; write it first"
            ),
            Self::RetiredStillDeclared { pass, resource } => write!(
                f,
                "the pass {pass} declares {resource:?}, destroyed already; take it out of its declaration"
            ),
            Self::HandoffMissing {
                pass,
                resource,
                from,
                to,
            } => write!(
                f,
                "the pass {pass} uses {resource:?} on the queue {to} after the queue {from} without a cut Handoff; declare it",
                from = from.as_str(),
                to = to.as_str(),
            ),
            Self::PipelineInUse { pending: true } => write!(
                f,
                "the pipeline is still being made, nothing given back; give it back once its creation ended"
            ),
            Self::PipelineInUse { pending: false } => write!(
                f,
                "a live pipeline falls back on this one, nothing given back; give that pipeline back first"
            ),
        }
    }
}

impl std::error::Error for GpuError {}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_gpu_words::PathId;

    use crate::model::handles::BufferId;

    use super::*;

    #[test]
    fn each_refusal_gives_its_own_code() {
        let refusals = [
            GpuError::AdapterBelowFloor {
                adapter: AdapterId(1),
                missing: "gpu.family.apple7",
                reason: "Mac with an Intel processor (family Mac2)",
            },
            GpuError::AdapterNotFound {
                asked: AdapterAsked::Id(AdapterId(1)),
            },
            GpuError::NoUsableAdapter {
                listed: 3,
                below_floor: 2,
                software_refused: 1,
            },
            GpuError::PathBlocked {
                capability: "alias",
                reason: "not_carried",
            },
            GpuError::NativeRefused { object: "device" },
            GpuError::TableFull {
                table: "views",
                capacity: 1_024,
                setting: crate::GpuTableSettings::RESOURCE_SLOTS_NAME,
            },
            GpuError::NotResidentYet,
            GpuError::StaleHandle { object: "buffer" },
            GpuError::AlreadyRetiring,
            GpuError::UseAfterDestroy { object: "buffer" },
            GpuError::OutOfBounds {
                what: "a placement in its heap",
            },
            GpuError::InvalidDescription {
                reason: "a buffer has bytes",
            },
            GpuError::UsageMismatch {
                what: "a view a shader writes through",
            },
            GpuError::CaseTaken,
            GpuError::UploadFull { asked: 2, left: 1 },
            GpuError::RegionSubmitted,
            GpuError::RetireFull { capacity: 1_024 },
            GpuError::BackendAbsent { asked: "metal" },
            GpuError::NameRefused {
                what: "the name of an adapter",
                error: NameError::TableFull,
            },
            GpuError::AccountRefused {
                what: "the upload ring",
                error: AccountsFull,
            },
            GpuError::ProcessorMemoryRefused {
                what: "the copy of a buffer of ranges",
                bytes: 4_096,
            },
            GpuError::SettingOutOfRange {
                key: crate::GpuRetireSettings::CAPACITY_NAME,
                value: 4,
                lowest: 1_024,
                highest: 16_777_216,
            },
            GpuError::TapeFull {
                dropped: 3,
                chunks: 16,
            },
            GpuError::QueueBusy,
            GpuError::WrongDevice { object: "batch" },
            GpuError::ReadbackFull { slots: 64 },
            GpuError::ReadbackInUse,
            GpuError::ReadbackNotRequested,
            GpuError::ReadbackAbandoned,
            GpuError::KeptTapeWritesReadback,
            GpuError::PoolExhausted {
                reservoir: "image_case",
                size: 3,
            },
            GpuError::KeptTapeNamesUploadRing,
            GpuError::WaitInFrame {
                thread: "a frame worker",
            },
            GpuError::BackgroundInFrame {
                thread: "the conductor",
            },
            GpuError::WaitTimedOut {
                value: 4,
                reached: 3,
            },
            GpuError::UnknownQueue { queue: 9 },
            GpuError::WaitNotSubmitted {
                value: 5,
                submitted: 4,
            },
            GpuError::UploadRegionBusy { regions: 1 },
            GpuError::NotMainThread {
                what: "resize_layer",
            },
            GpuError::SurfaceWindowUnavailable,
            GpuError::SurfaceWindowKindUnsupported { kind: "xlib" },
            GpuError::SurfaceCopyUnsupported {
                reason: "the layer is a target of rendering only",
                direct: None,
                compose: Some(codes::PATH_BLOCKED),
            },
            GpuError::SurfaceImageStale,
            GpuError::SurfaceTargetTimeWithLink,
            GpuError::SurfaceLinkEnded,
            GpuError::SurfaceLinkOutOfBounds {
                what: "a latency of 4 images (1 to 2)",
            },
            GpuError::DeviceUnwatched {
                why: "its watcher does not run",
            },
            GpuError::ArtifactUnsealed { artifact: Some(2) },
            GpuError::ArtifactNeedsUnsupported {
                artifact: 1,
                absent: PathSet::EMPTY.with(PathId::DXR),
                not_turned_on: PathSet::EMPTY.with(PathId::MESH_SHADER),
            },
            GpuError::StencilOrSamplesUnsupported,
            GpuError::PipelineNotReady { pending: true },
            GpuError::TargetsBeyondLimit {
                asked: 9,
                carried: 8,
            },
            GpuError::CutMissing {
                pass: 2,
                access: 1,
                last: LastAccess {
                    queue: crate::QueueRole::Compute,
                    value: 7,
                    stages: crate::StageMask::COMPUTE,
                    access: crate::AccessMask::SHADER_WRITE,
                    write: true,
                },
            },
            GpuError::AccessUndeclared { resource: None },
            GpuError::AccessRecordsFull { capacity: 4_096 },
            GpuError::LayoutMismatch {
                pass: 1,
                texture: TextureId::from_raw(t3dd_base::RawHandle::new(3, NonZeroU32::MIN)),
            },
            GpuError::AliasStillLive {
                pass: 1,
                resource: DeviceObject::Buffer(BufferId::from_raw(t3dd_base::RawHandle::new(
                    1,
                    NonZeroU32::MIN,
                ))),
                other: DeviceObject::Buffer(BufferId::from_raw(t3dd_base::RawHandle::new(
                    2,
                    NonZeroU32::MIN,
                ))),
            },
            GpuError::ReadBeforeWritten {
                pass: 1,
                resource: DeviceObject::Buffer(BufferId::from_raw(t3dd_base::RawHandle::new(
                    1,
                    NonZeroU32::MIN,
                ))),
            },
            GpuError::RetiredStillDeclared {
                pass: 1,
                resource: DeviceObject::Buffer(BufferId::from_raw(t3dd_base::RawHandle::new(
                    1,
                    NonZeroU32::MIN,
                ))),
            },
            GpuError::HandoffMissing {
                pass: 1,
                resource: DeviceObject::Buffer(BufferId::from_raw(t3dd_base::RawHandle::new(
                    1,
                    NonZeroU32::MIN,
                ))),
                from: crate::QueueRole::Main,
                to: crate::QueueRole::Copy,
            },
            GpuError::PipelineInUse { pending: false },
        ];
        // The panic of a node is the fault of its run, never a refusal of the layer.
        let codes: Vec<_> = codes::ALL
            .iter()
            .filter(|code| ***code != codes::NODE_PANICKED)
            .collect();
        assert_eq!(refusals.len(), codes.len());
        for (refusal, code) in refusals.iter().zip(codes) {
            assert_eq!(refusal.code(), **code);
            assert!(refusal.to_string().starts_with(code.as_str()));
        }
        let rank = GpuError::AdapterNotFound {
            asked: AdapterAsked::Rank(4),
        };
        assert_eq!(
            rank.to_string(),
            "gpu.adapter_not_found: no adapter rank:4; read the adapters again and choose one of the list"
        );
        let none_named = GpuError::ArtifactNeedsUnsupported {
            artifact: 3,
            absent: PathSet::EMPTY,
            not_turned_on: PathSet::EMPTY,
        };
        assert_eq!(
            none_named.to_string(),
            "gpu.artifact_needs_unsupported: the artifact 3 needs what the device has not turned on, without naming it; read the needs of its table"
        );
        let absent_only = GpuError::ArtifactNeedsUnsupported {
            artifact: 1,
            absent: PathSet::EMPTY.with(PathId::DXR),
            not_turned_on: PathSet::EMPTY,
        };
        assert_eq!(
            absent_only.to_string(),
            "gpu.artifact_needs_unsupported: the artifact 1 needs [dxr], which the device does not carry"
        );
        assert_eq!(
            refusals[2].to_string(),
            "gpu.no_usable_adapter: 3 listed, 2 under the floor, 1 refused as software"
        );
    }
}
