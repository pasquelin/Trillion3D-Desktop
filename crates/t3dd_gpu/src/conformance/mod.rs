//! The conformance suite (§3.23): the same tapes, played on a realization and on the reference
//! backend, whose results compare by footprint. Every realization plays it in its tests: copies,
//! fills and clears, cuts, the values of the queues, indirect batches, retirement, readings
//! back to the processor and the residency of a resource of its own allocation.
//!
//! A case makes its objects on the device it is given, records its tapes, encodes them into one
//! native batch outside any image, submits it, and reads what the card wrote through a ring of
//! reading back. It waits for the card only through the values its queues reached
//! (`completed`) and the readings of its cases (`read_slot`, `NotYet` read again), never through
//! the watcher, and never past the patience it is given. Its result is the footprint of the
//! bytes it read, rows taken tight, so that two realizations that pad their rows differently
//! agree. A case checks what it knows of its result too: the reference backend, played alone,
//! is held by the same checks.
//!
//! The sizes, words, colours and counts of the cases are fixed by the format of the suite
//! (`Fixed (format)`): its tapes are the same on every realization, so that their footprints
//! compare; none is a value of behaviour of the engine.
//!
//! Before its first encoding that follows a creation, a case plays a service point outside the
//! module (`service_point`), then holds every object it made ready: an object a realization
//! makes resident at the service point that follows its creation is named as a game names it.
//! One case alone encodes before, by its own way: the residency of an allocation of its own.
//!
//! Off the frame: a case allocates, makes and destroys its objects. The suite is compiled only
//! under the option `conformance`, which the tests of the realizations alone turn on, and for
//! the tests of this crate.

pub(crate) mod copies;
mod cuts;
mod indirect;
mod no_adapter;
mod opening;
mod readback;
mod residency;
mod retire;
mod service;
pub(crate) mod surface;
mod timelines;

pub use no_adapter::NO_ADAPTER_AT_THE_FLOOR;
pub use opening::{auto_adapter, open_auto_device};
pub use service::service_point;

use core::cell::Cell;
use core::time::Duration;
use std::time::Instant;

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::Fnv;
use t3dd_collections::{ContentHash, NameId, intern};

use crate::backend::BackendOptions;
use crate::backend::DeviceOptions;
use crate::backend::objects::{NativeQueue, NativeWait};
use crate::backend::submit::{
    BatchKind, BatchList, EncodeReport, HeadCuts, KeptBatch, NativeBatch, SkipReason,
};
use crate::conformance::cuts::AFTER_COPY;
use crate::device::GpuDevice;
use crate::memory::kinds::{
    BufferDesc, BufferUsage, DeviceObject, MemoryKind, ResourceState, TextureDesc, TextureFormat,
    TextureUsage,
};
use crate::memory::range_buffer::RangeBuffer;
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, TextureId};
use crate::queue::QueueRole;
use crate::readback::{ReadOutcome, ReadSource, ReadTicket, ReadbackRing};
use crate::reference::{REFERENCE_ADAPTER, REFERENCE_REALIZATION, ReferenceDevice};
use crate::system::GpuSystem;
use crate::tape::format::{BufferRange, BufferRef, EXTENT_AXES, RenderPassDesc};
use crate::tape::recorder::{CommandTape, PassHeader, PassRecorder, PassRegion};

/// A case of the suite.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ConformanceCase {
    /// Bytes uploaded, copied into a buffer filled before, then from it into another: the
    /// second holds the fill and the bytes, at their offset; a reading of zero bytes reads
    /// nothing.
    BufferCopy,
    /// Texels uploaded into a texture, copied into another texture, then read back row by row.
    TextureCopy,
    /// A buffer filled whole, then a range of it with another word.
    BufferFill,
    /// A colour attachment cleared by its render pass, then read back.
    TextureClear,
    /// Uploads of several sizes, each slice marked with its own byte, each copied into its own
    /// place: no slice overlaps another.
    UploadSlices,
    /// A new ring switched to, its first slice at its start; then the ring in use switched to
    /// while a slice of it is taken: refused by its name, the region kept open at its position,
    /// both slices counted and arriving.
    SwitchToTheRingInUse,
    /// A buffer filled whole with a word whose four bytes are alike: every word holds it.
    OneByteFill,
    /// A narrow texture written by a copy of rows, read back whole: each row at its step.
    NarrowTextureReadWhole,
    /// A buffer that ends with its last row of texels, no step after it, copied into a
    /// texture: the texels arrive; one byte less is refused.
    PackedLastRow,
    /// A range of a buffer of ranges written off the copy step, sent by copies between
    /// buffers: it arrives whole.
    RangeOffCopyStep,
    /// Copies of texels of each kind over an extent with no texel: nothing written, nothing
    /// skipped, the texels around them kept; a reading of a region with no texel reads nothing.
    EmptyTexelCopies,
    /// Copies between a buffer and a texture at an offset of one texel, at the step the device
    /// reads, and rows off the step of its rows: each refused by its fault or arrived whole, by
    /// the limits read; a texture of depth off the step, the fault before its path blocked.
    TextureCopyOffsetStep,
    /// A write, a cut, then a copy that reads what was written, in one batch; a texture whose
    /// layout a cut changes between its copies.
    CutBetweenWriteAndRead,
    /// Two submissions on each native queue: their values grow, and each queue reaches them.
    QueueValues,
    /// A fill on the main queue, then a copy of it on the copy queue after a wait for its value.
    WaitAcrossQueues,
    /// The count of an indirect batch written by the card before the batch: the batch reads it,
    /// never past its most; a batch whose records do not hold its most is skipped and counted.
    IndirectCount,
    /// One draw whose four arguments the card wrote in the same batch, read at its execution; a
    /// draw of no vertex draws nothing; arguments off their word, cut short, or in a buffer
    /// without the use `INDIRECT` are skipped and counted (`151-gpu-decision-062-a-reprendre.md`
    /// line 8 (b)).
    OneIndirectDraw,
    /// A buffer destroyed while submissions naming it on two queues may still run: it is never
    /// given back before each queue reached its submission, and always after.
    RetiredOutlivesItsQueue,
    /// A tape naming a buffer destroyed: the command is skipped and counted, its target left.
    UseAfterDestroy,
    /// A kept form naming a buffer destroyed since its encoding: refused at its verification.
    KeptFormAfterDestroy,
    /// A list holding the entry of a kept form given back since, whose place a new form took,
    /// discarded: the new form is still received and runs.
    DiscardedKeptEntry,
    /// A case of reading back is never lent before its writer is done, then once.
    ReadOnceWritten,
    /// A resource of an allocation of its own, named in the batch of its creation: executed,
    /// or skipped and counted as not resident yet; the case says which.
    OwnAllocationInItsCreationImage,
    /// A surface off screen acquires and presents a cleared output on `copy`: one time per
    /// present, at the number of its ticket.
    SurfacePresentsWithItsTimes,
    /// An image of a surface let go comes back at the next acquisition, the takes never
    /// growing.
    SurfaceImageLetGoComesBack,
    /// An image of a chain recreated is refused (`gpu.stale_handle`), never presented.
    SurfaceImageOfAChainPassedIsRefused,
    /// An output without the use of a source of copies or of another format is refused
    /// (`gpu.usage_mismatch`), one of another size too (`gpu.out_of_bounds`), the image held
    /// and taken back at the next acquisition.
    SurfaceOutputIsChecked,
    /// A number of images and a mode asked at the creation are kept, or refused by their name.
    SurfaceImagesAndModeAtCreation,
}

impl ConformanceCase {
    /// Fixed (structure): every case, in the order the suite plays them.
    pub const ALL: [Self; 28] = [
        Self::BufferCopy,
        Self::TextureCopy,
        Self::BufferFill,
        Self::TextureClear,
        Self::UploadSlices,
        Self::SwitchToTheRingInUse,
        Self::OneByteFill,
        Self::NarrowTextureReadWhole,
        Self::PackedLastRow,
        Self::RangeOffCopyStep,
        Self::EmptyTexelCopies,
        Self::TextureCopyOffsetStep,
        Self::CutBetweenWriteAndRead,
        Self::QueueValues,
        Self::WaitAcrossQueues,
        Self::IndirectCount,
        Self::OneIndirectDraw,
        Self::RetiredOutlivesItsQueue,
        Self::UseAfterDestroy,
        Self::KeptFormAfterDestroy,
        Self::DiscardedKeptEntry,
        Self::ReadOnceWritten,
        Self::OwnAllocationInItsCreationImage,
        Self::SurfacePresentsWithItsTimes,
        Self::SurfaceImageLetGoComesBack,
        Self::SurfaceImageOfAChainPassedIsRefused,
        Self::SurfaceOutputIsChecked,
        Self::SurfaceImagesAndModeAtCreation,
    ];

    /// Its name, as a report of the suite says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::BufferCopy => "a_buffer_copy_arrives_whole",
            Self::TextureCopy => "a_texture_copy_keeps_its_texels",
            Self::BufferFill => "a_fill_writes_every_word",
            Self::TextureClear => "a_clear_writes_its_colour",
            Self::UploadSlices => "upload_slices_never_overlap_on_every_backend",
            Self::SwitchToTheRingInUse => "a_switch_to_the_ring_in_use_is_refused",
            Self::OneByteFill => "a_fill_of_one_byte_value_writes_every_word",
            Self::NarrowTextureReadWhole => "a_narrow_texture_is_read_back_whole",
            Self::PackedLastRow => "a_packed_last_row_reaches_the_texture",
            Self::RangeOffCopyStep => "a_range_off_the_copy_step_arrives_whole",
            Self::EmptyTexelCopies => "an_empty_copy_of_texels_does_nothing",
            Self::TextureCopyOffsetStep => "an_offset_off_the_texture_copy_step_is_refused",
            Self::CutBetweenWriteAndRead => "a_cut_orders_a_write_before_its_read",
            Self::QueueValues => "queue_values_follow_their_submissions",
            Self::WaitAcrossQueues => "a_wait_orders_two_queues",
            Self::IndirectCount => "indirect_batch_count_from_gpu",
            Self::OneIndirectDraw => "one_indirect_draw_reads_its_arguments",
            Self::RetiredOutlivesItsQueue => "retired_resource_outlives_every_queue",
            Self::UseAfterDestroy => "use_after_destroy_is_skipped",
            Self::KeptFormAfterDestroy => "kept_tape_after_destroy_is_not_resubmitted",
            Self::DiscardedKeptEntry => "a_discarded_kept_entry_touches_only_its_token",
            Self::ReadOnceWritten => "a_slot_is_read_once_its_writer_is_done",
            Self::OwnAllocationInItsCreationImage => "own_allocation_named_in_its_creation_image",
            Self::SurfacePresentsWithItsTimes => "an_offscreen_surface_presents_with_its_times",
            Self::SurfaceImageLetGoComesBack => "an_image_let_go_comes_back",
            Self::SurfaceImageOfAChainPassedIsRefused => "an_image_of_a_chain_passed_is_refused",
            Self::SurfaceOutputIsChecked => "an_output_is_checked_before_its_copy",
            Self::SurfaceImagesAndModeAtCreation => "images_and_mode_kept_or_refused_by_name",
        }
    }

    /// Whether a realization may skip its commands for `reason` and count them, where the
    /// reference executes them: an allocation of its own is not resident before the service
    /// point that follows its creation on some APIs (§3.8); a realization that does not carry
    /// kept forms refuses them (`gpu.path_blocked`, the contract of `encode_kept`); a fill of a
    /// word whose bytes differ waits, under an API that fills by bytes, for the kernel that
    /// writes it, and is skipped by its path until then. A fill of one byte value never is.
    const fn may_be_skipped(self, reason: SkipReason) -> bool {
        matches!(
            (self, reason),
            (
                Self::OwnAllocationInItsCreationImage,
                SkipReason::NotResidentYet
            ) | (
                Self::KeptFormAfterDestroy | Self::DiscardedKeptEntry | Self::BufferFill,
                SkipReason::PathBlocked
            )
        )
    }

    /// Plays it on `stage`.
    fn play(self, stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
        match self {
            Self::BufferCopy => copies::buffer_copy(stage),
            Self::TextureCopy => copies::texture_copy(stage),
            Self::BufferFill => copies::buffer_fill(stage),
            Self::TextureClear => copies::texture_clear(stage),
            Self::UploadSlices => copies::upload_slices(stage),
            Self::SwitchToTheRingInUse => copies::switch_to_the_ring_in_use(stage),
            Self::OneByteFill => copies::one_byte_fill(stage),
            Self::NarrowTextureReadWhole => copies::narrow_texture_read_whole(stage),
            Self::PackedLastRow => copies::packed_last_row(stage),
            Self::RangeOffCopyStep => copies::range_off_the_copy_step(stage),
            Self::EmptyTexelCopies => copies::empty_texel_copies(stage),
            Self::TextureCopyOffsetStep => copies::texture_copy_offset_step(stage),
            Self::CutBetweenWriteAndRead => cuts::write_cut_read(stage),
            Self::QueueValues => timelines::queue_values(stage),
            Self::WaitAcrossQueues => timelines::wait_across_queues(stage),
            Self::IndirectCount => indirect::indirect_count(stage),
            Self::OneIndirectDraw => indirect::one_indirect_draw(stage),
            Self::RetiredOutlivesItsQueue => retire::retired_outlives_its_queue(stage),
            Self::UseAfterDestroy => retire::use_after_destroy(stage),
            Self::KeptFormAfterDestroy => retire::kept_form_after_destroy(stage),
            Self::DiscardedKeptEntry => retire::discarded_kept_entry(stage),
            Self::ReadOnceWritten => readback::read_once_written(stage),
            Self::OwnAllocationInItsCreationImage => residency::own_allocation(stage),
            Self::SurfacePresentsWithItsTimes => surface::presents_with_its_times(stage),
            Self::SurfaceImageLetGoComesBack => surface::image_let_go_comes_back(stage),
            Self::SurfaceImageOfAChainPassedIsRefused => surface::chain_passed_is_refused(stage),
            Self::SurfaceOutputIsChecked => surface::output_is_checked(stage),
            Self::SurfaceImagesAndModeAtCreation => surface::images_and_mode(stage),
        }
    }
}

/// Why a case failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CaseFailure {
    /// What did not hold.
    pub what: &'static str,
    /// The refusal of the layer or of the realization behind it, if one was.
    pub refusal: Option<GpuError>,
}

impl CaseFailure {
    /// `what` did not hold, without a refusal.
    const fn because(what: &'static str) -> Self {
        Self {
            what,
            refusal: None,
        }
    }

    /// `what` was refused by `refusal`.
    const fn refused(what: &'static str, refusal: GpuError) -> Self {
        Self {
            what,
            refusal: Some(refusal),
        }
    }
}

/// What a case gave on a device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaseOutcome {
    /// Played and checked: the footprint of what it read.
    Played {
        /// The footprint of the bytes read, rows taken tight.
        footprint: u64,
    },
    /// Its commands skipped and counted for `reason`, as the design lets this realization do.
    SkippedAndCounted {
        /// Why they were skipped.
        reason: SkipReason,
    },
    /// Failed.
    Failed(CaseFailure),
    /// Not played on this build, for want of what it draws with (the sealed test shaders, or the
    /// key of the build they are signed by), said; never a result (spec
    /// `331-carte-graphique-metal-dessin-et-calcul` point 2).
    Unplayable {
        /// What is missing.
        why: &'static str,
    },
}

/// A case played on a realization and on the reference backend.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CaseComparison {
    /// The case.
    pub case: ConformanceCase,
    /// What the realization gave.
    pub played: CaseOutcome,
    /// What the reference backend gave.
    pub reference: CaseOutcome,
}

impl CaseComparison {
    /// Whether the realization conforms on this case: both played to the same footprint, or
    /// the realization skipped and counted where the case lets it, the reference having played.
    pub fn agrees(&self) -> bool {
        match (self.played, self.reference) {
            (
                CaseOutcome::Played { footprint },
                CaseOutcome::Played {
                    footprint: reference,
                },
            ) => footprint == reference,
            (CaseOutcome::SkippedAndCounted { reason }, CaseOutcome::Played { .. }) => {
                self.case.may_be_skipped(reason)
            }
            // Neither side drew: the build has nothing to draw with, said by both.
            (CaseOutcome::Unplayable { .. }, CaseOutcome::Unplayable { .. }) => true,
            _ => false,
        }
    }
}

/// Plays `case` on `device`, waiting for the card at most `patience`. The device is the
/// caller's alone for the time of the call: no image runs on it.
pub fn play(device: &GpuDevice, case: ConformanceCase, patience: Duration) -> CaseOutcome {
    let played = Stage::open(device, patience).and_then(|mut stage| case.play(&mut stage));
    played.unwrap_or_else(CaseOutcome::Failed)
}

/// Plays every case on `device`, then on a device of the reference backend opened with the
/// default options, each waiting for the card at most `patience`: the two outcomes of each
/// case, in the order of `ConformanceCase::ALL`.
///
/// # Errors
///
/// What the reference backend refused when its device opened.
pub fn play_against_reference(
    device: &GpuDevice,
    patience: Duration,
) -> Result<Vec<CaseComparison>, GpuError> {
    let reference = open_reference()?;
    Ok(ConformanceCase::ALL
        .iter()
        .map(|case| CaseComparison {
            case: *case,
            played: play(device, *case, patience),
            reference: play(&reference, *case, patience),
        })
        .collect())
}

/// A device of the reference backend, on the one adapter of its realization, with the default
/// options.
///
/// # Errors
///
/// The refusal of the backend, of the system or of the opening.
pub fn open_reference() -> Result<GpuDevice, GpuError> {
    let backend = (REFERENCE_REALIZATION.make)(&BackendOptions::default())?;
    GpuSystem::new(backend, None)?.open(REFERENCE_ADAPTER, &DeviceOptions::default())
}

/// The footprint of `bytes`: the one FNV-1a of the engine.
fn footprint(bytes: &[u8]) -> u64 {
    Fnv::start().bytes(bytes).value()
}

/// Fixed (structure): the pass every tape of the suite names.
const PASS: u32 = 1;
/// Fixed (structure): the region of the upload ring the tapes of the suite upload into.
const UPLOAD_REGION: u32 = 0;
/// Fixed (structure): the cases of the ring of reading back of a case of the suite, the most
/// readings a case keeps in flight.
const READ_SLOTS: u32 = 4;
/// Fixed (structure): the bytes of a case of that ring, what the largest reading of the suite
/// takes with its rows padded on any alignment of the slices of the upload ring an API asks.
const READ_SLOT_BYTES: u64 = 16_384;
/// Fixed (structure): the ranges of the buffer of ranges of a case.
const RANGE_BUFFER_RANGES: u32 = 2;
/// Fixed (format): the name of the memory account of the objects of the suite.
const ACCOUNT: &str = "gpu.conformance";
/// Fixed (format): the name of the objects of the suite.
const OBJECT_NAME: &str = "conformance";
/// Fixed (format): the variable that names the folder of the sealed test shaders
/// (`057-workspace-decision-049-validation.md` point 5), which a case that draws reads.
pub const TEST_SHADERS_VARIABLE: &str = "T3DD_TEST_SHADERS";
/// Fixed (format): what a case that draws says without them.
pub const NO_TEST_SHADERS: &str = "no sealed test shaders under the key of this build (run cargo xtask call \
     dev.test_shaders.generate and export what it says)";
/// Fixed (format): the files of the package of the sealed test shaders a case draws with: its
/// signed table, its signature, the artifact of the triangle.
const TEST_SHADER_FILES: [&str; 3] = ["table", "signature", "triangle.metallib"];
/// Fixed (format): the functions of the triangle of the sealed test shaders.
const TRIANGLE_ENTRIES: [&str; 2] = ["triangle_vertex", "triangle_fragment"];
/// Fixed (format): the bytes of the block of pushed data the triangle reads, one colour.
const TRIANGLE_PUSH_BYTES: u32 = 16;

/// What a case plays on: its device, its deadline, its ring of reading back and the objects it
/// made, destroyed when it ends.
struct Stage<'d> {
    device: &'d GpuDevice,
    deadline: Instant,
    ring: ReadbackRing,
    made: Vec<DeviceObject>,
    /// Whether an object was made since the last service point the stage played, its ring of
    /// reading back included.
    unserved: Cell<bool>,
    account: MemoryAccount,
    name: NameId,
}

impl<'d> Stage<'d> {
    /// The stage of a case on `device`, whose waits end `patience` from now.
    fn open(device: &'d GpuDevice, patience: Duration) -> Result<Self, CaseFailure> {
        let account = declare_account(ACCOUNT)
            .map_err(|_| CaseFailure::because("the account of the suite is declared"))?;
        let name = intern(OBJECT_NAME)
            .map_err(|_| CaseFailure::because("the name of the suite is interned"))?;
        let ring = device
            .create_readback_ring(READ_SLOTS, READ_SLOT_BYTES)
            .map_err(|error| CaseFailure::refused("a ring of reading back is made", error))?;
        Ok(Self {
            device,
            deadline: Instant::now() + patience,
            ring,
            made: Vec::new(),
            // The ring of reading back is made: a service point before its first use.
            unserved: Cell::new(true),
            account,
            name,
        })
    }

    /// The native queue under `role`.
    fn native(&self, role: QueueRole) -> NativeQueue {
        self.device.queues().native(role)
    }

    /// The device of the reference backend under the stage; `None` on any other realization.
    fn reference(&self) -> Option<&'d ReferenceDevice> {
        self.device.realization().downcast_ref()
    }

    /// A buffer of `bytes` bytes of `usage`, destroyed when the case ends.
    fn buffer(&mut self, bytes: u64, usage: BufferUsage) -> Result<BufferId, CaseFailure> {
        let desc = BufferDesc {
            bytes,
            kind: MemoryKind::Device,
            usage,
            account: self.account,
            name: self.name,
        };
        let buffer = self
            .device
            .create_buffer(&desc, None)
            .map_err(|error| CaseFailure::refused("a buffer is made", error))?;
        self.made.push(DeviceObject::Buffer(buffer));
        self.unserved.set(true);
        Ok(buffer)
    }

    /// A buffer of ranges of `bytes` bytes, at most two ranges, that copies write and read: the
    /// case destroys it.
    fn range_buffer(&mut self, bytes: u64) -> Result<RangeBuffer, CaseFailure> {
        let desc = BufferDesc {
            bytes,
            kind: MemoryKind::Device,
            usage: BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
            account: self.account,
            name: self.name,
        };
        let ranges = self
            .device
            .create_range_buffer(&desc, RANGE_BUFFER_RANGES)
            .map_err(|error| CaseFailure::refused("a buffer of ranges is made", error))?;
        self.unserved.set(true);
        Ok(ranges)
    }

    /// A buffer of `bytes` bytes that copies, fills and reads back take as source and target.
    fn copy_buffer(&mut self, bytes: u64) -> Result<BufferId, CaseFailure> {
        self.buffer(
            bytes,
            BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
        )
    }

    /// A texture of `width` × `height` texels of `format` and `usage`, destroyed when the case
    /// ends.
    fn texture(
        &mut self,
        [width, height]: [u32; EXTENT_AXES],
        format: TextureFormat,
        usage: TextureUsage,
    ) -> Result<TextureId, CaseFailure> {
        let desc = TextureDesc::one_level([width, height], format, usage, self.account, self.name);
        let texture = self
            .device
            .create_texture(&desc, None)
            .map_err(|error| CaseFailure::refused("a texture is made", error))?;
        self.made.push(DeviceObject::Texture(texture));
        self.unserved.set(true);
        Ok(texture)
    }

    /// A pipeline of render that draws the triangle of the sealed test shaders into one target of
    /// `format`, made now on the calling thread (`GpuDevice::create_pipeline_now`); `None`, the
    /// case then unplayable, without the folder of the package, a file of it, or under a key of
    /// the build that is not its own. The case gives it back (`release_pipeline`).
    fn drawing_pipeline(
        &self,
        format: TextureFormat,
    ) -> Result<Option<crate::model::handles::PipelineId>, CaseFailure> {
        use crate::pipeline::desc::{
            FixedState, PipelineDesc, PipelineKind, SIGNATURE_BYTES, SealedArtifact, StageEntry,
            TARGET_SHAPE_COLORS, TargetBlend, TargetShape,
        };
        let Some(folder) = std::env::var_os(TEST_SHADERS_VARIABLE) else {
            return Ok(None);
        };
        let folder = std::path::PathBuf::from(folder);
        let [table, signature, triangle] =
            TEST_SHADER_FILES.map(|name| std::fs::read(folder.join(name)).ok());
        let (Some(table), Some(signature), Some(triangle)) = (table, signature, triangle) else {
            return Ok(None);
        };
        let Ok(signature) = <[u8; SIGNATURE_BYTES]>::try_from(signature) else {
            return Ok(None);
        };
        let Ok(package) = self.device.verify_package(&table, &signature) else {
            return Ok(None);
        };
        // The rank of the triangle in the table, by its hash.
        let hash = ContentHash::of(&triangle);
        let mut rank = None;
        let mut at = 0_u32;
        let read = t3dd_gpu_words::SealTable::open(&table).and_then(|head| {
            head.read(&mut |entry| {
                if entry.hash == hash {
                    rank.get_or_insert(at);
                }
                at = at.saturating_add(1);
            })
        });
        let (Some(()), Some(index)) = (read, rank) else {
            return Ok(None);
        };
        let artifact = SealedArtifact {
            bytes: &triangle,
            package: &package,
            index,
        };
        let entry = |name| {
            intern(name).map_err(|_| CaseFailure::because("the name of a function is interned"))
        };
        let [vertex, fragment] = TRIANGLE_ENTRIES;
        let mut colors = [None; TARGET_SHAPE_COLORS];
        colors[0] = Some(format);
        let desc = PipelineDesc {
            name: self.name,
            kind: PipelineKind::Render {
                vertex: StageEntry {
                    artifact,
                    entry: entry(vertex)?,
                },
                fragment: Some(StageEntry {
                    artifact,
                    entry: entry(fragment)?,
                }),
            },
            constants: &[],
            fixed: FixedState {
                raster: crate::pipeline::desc::RasterState::default(),
                depth: None,
                stencil: None,
                blend: [TargetBlend {
                    blend: None,
                    write_mask: t3dd_gpu_words::WRITE_ALL,
                }; TARGET_SHAPE_COLORS],
                topology: t3dd_gpu_words::PrimitiveKind::Triangles,
                samples: 1,
                alpha_to_coverage: false,
            },
            targets: TargetShape::Fixed {
                colors,
                depth: None,
            },
            push_bytes: TRIANGLE_PUSH_BYTES,
            reads: crate::pipeline::desc::PipelineReads::default(),
            pieces: crate::pipeline::desc::PieceUse::Whole,
            fallbacks: crate::pipeline::desc::PipelineFallbacks::default(),
            account: self.account,
        };
        let id = self.device.create_pipeline_now(&desc);
        match self.device.pipeline_state(id) {
            crate::pipeline::state::PipelineState::Ready => Ok(Some(id)),
            crate::pipeline::state::PipelineState::Failed { error } => Err(CaseFailure::refused(
                "the pipeline of the triangle is made",
                error,
            )),
            crate::pipeline::state::PipelineState::Pending => Err(CaseFailure::because(
                "the pipeline of the triangle is made at once",
            )),
        }
    }

    /// Opens the region of the upload ring the tapes of the suite upload into.
    fn open_uploads(&self) -> Result<(), CaseFailure> {
        match self.device.begin_upload_region(UPLOAD_REGION) {
            Ok(crate::backend::objects::RegionOutcome::Opened) => Ok(()),
            Ok(_) => Err(CaseFailure::because("the region of the upload ring opens")),
            Err(error) => Err(CaseFailure::refused(
                "the region of the upload ring opens",
                error,
            )),
        }
    }

    /// The header of a pass of the suite on `role`.
    const fn header(role: QueueRole) -> PassHeader<'static> {
        PassHeader::on(PASS, role, PassRegion::image(UPLOAD_REGION))
    }

    /// The tape of a pass of copies on `role`, what `record` writes.
    fn copies(
        &self,
        role: QueueRole,
        record: impl FnOnce(&mut PassRecorder<'_>) -> Result<(), CaseFailure>,
    ) -> Result<CommandTape, CaseFailure> {
        self.pass_of_copies(role, record).map(|(tape, ())| tape)
    }

    /// The tape of a pass of copies on `role`, what `record` writes, then the reading of
    /// `source` into a case of the ring of the stage: the tape and the ticket of the reading.
    fn copies_read(
        &self,
        role: QueueRole,
        source: ReadSource,
        record: impl FnOnce(&mut PassRecorder<'_>) -> Result<(), CaseFailure>,
    ) -> Result<(CommandTape, ReadTicket), CaseFailure> {
        self.pass_of_copies(role, |pass| {
            record(pass)?;
            pass.read_back(&self.ring, source)
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))
        })
    }

    /// The tape of a pass of copies on `role`, what `record` writes, and what it gives.
    fn pass_of_copies<R>(
        &self,
        role: QueueRole,
        record: impl FnOnce(&mut PassRecorder<'_>) -> Result<R, CaseFailure>,
    ) -> Result<(CommandTape, R), CaseFailure> {
        let mut recorder = self
            .device
            .begin_copy(&Self::header(role))
            .map_err(|error| CaseFailure::refused("a pass of copies begins", error))?;
        let recorded = record(&mut recorder)?;
        let tape = recorder
            .finish()
            .map_err(|error| CaseFailure::refused("a pass ends", error))?;
        Ok((tape, recorded))
    }

    /// The bytes of `range`, read back on the main queue by a pass of its own, after a cut
    /// behind the copies before it, once the card reached it.
    fn read_buffer(&self, range: BufferRange) -> Result<Vec<u8>, CaseFailure> {
        let source = ReadSource::Buffer(range);
        let (tape, ticket) = self.copies_read(QueueRole::Main, source, |pass| {
            pass.cuts(&[AFTER_COPY]);
            Ok(())
        })?;
        let value = self.run(QueueRole::Main, &[&tape])?;
        self.reach(QueueRole::Main, value)?;
        self.read(ticket, range.bytes)
    }

    /// The tape of the render pass `pass` on the main queue, what `record` writes.
    fn render(
        &self,
        pass: &RenderPassDesc<'_>,
        record: impl FnOnce(&mut PassRecorder<'_>),
    ) -> Result<CommandTape, CaseFailure> {
        let mut recorder = self
            .device
            .begin_render(pass, &Self::header(QueueRole::Main))
            .map_err(|error| CaseFailure::refused("a render pass begins", error))?;
        record(&mut recorder);
        recorder
            .finish()
            .map_err(|error| CaseFailure::refused("a pass ends", error))
    }

    /// Encodes `tapes`, in their order, into one native batch outside any image, for `role`:
    /// the batch and the report of the encoding. An object made since the last service point
    /// the stage played: a service point first, then every object made ready, as a game names
    /// them.
    fn encode(
        &self,
        role: QueueRole,
        tapes: &[&CommandTape],
    ) -> Result<(NativeBatch, EncodeReport), CaseFailure> {
        self.serve_made()?;
        self.encode_unserved(role, tapes)
    }

    /// An object made since the last service point the stage played: a service point, then
    /// every object made ready, as a game names them; nothing otherwise.
    fn serve_made(&self) -> Result<(), CaseFailure> {
        if self.unserved.get() {
            service_point(self.device).map_err(|error| {
                CaseFailure::refused("a service point outside the module is played", error)
            })?;
            self.unserved.set(false);
            let ready = |object: &DeviceObject| match *object {
                DeviceObject::Buffer(buffer) => self.device.buffer_state(buffer),
                DeviceObject::Texture(texture) => self.device.texture_state(texture),
                _ => ResourceState::Ready,
            };
            holds(
                self.made
                    .iter()
                    .all(|object| ready(object) == ResourceState::Ready),
                "made resident by the service point that follows its creation",
            )?;
        }
        Ok(())
    }

    /// Makes the kept form of `tape` for the main queue, as a game makes one after its objects
    /// are served (`serve_made`): the realization's answer, or a failure of the stage.
    fn encode_kept(&self, tape: &CommandTape) -> Result<Result<KeptBatch, GpuError>, CaseFailure> {
        self.serve_made()?;
        Ok(self.device.backend_ref().encode_kept(
            tape,
            &self.device.handles(),
            self.native(QueueRole::Main),
        ))
    }

    /// Encodes `tapes` as `encode` does, without the service point that follows a creation:
    /// the way of the case of the residency alone.
    fn encode_unserved(
        &self,
        role: QueueRole,
        tapes: &[&CommandTape],
    ) -> Result<(NativeBatch, EncodeReport), CaseFailure> {
        let mut batch = NativeBatch::empty(BatchKind::Background, self.native(role));
        let report = self.device.backend_ref().encode(
            tapes,
            &self.device.handles(),
            0,
            HeadCuts::NONE,
            &mut batch,
        );
        if let Some(refused) = report.refused {
            return Err(CaseFailure::refused("a batch is encoded", refused));
        }
        Ok((batch, report))
    }

    /// Submits `batch` alone on `role`, after `waits`: the value it signals.
    fn submit(
        &self,
        role: QueueRole,
        batch: NativeBatch,
        waits: &[NativeWait],
    ) -> Result<u64, CaseFailure> {
        let mut list = BatchList::with_places(1, 0);
        if list.push(batch).is_err() {
            return Err(CaseFailure::because("a list of one batch holds it"));
        }
        self.device
            .backend_ref()
            .submit(self.native(role), &mut list, waits)
            .map_err(|error| CaseFailure::refused("a batch is submitted", error))
    }

    /// Ends `batch` without submitting it, and fails as `failure` says.
    fn discard(&self, batch: NativeBatch, failure: CaseFailure) -> CaseFailure {
        let mut list = BatchList::with_places(1, 0);
        if list.push(batch).is_ok() {
            // A batch of this device, of its live generation: never refused.
            let _ = self.device.backend_ref().discard(&mut list);
        }
        failure
    }

    /// Encodes `tapes` on `role`, every command encoded: the batch, or the batch discarded and
    /// the first refusal.
    fn encode_whole(
        &self,
        role: QueueRole,
        tapes: &[&CommandTape],
    ) -> Result<NativeBatch, CaseFailure> {
        let (batch, report) = self.encode(role, tapes)?;
        match report.first_skip {
            Some(skipped) => Err(self.discard(
                batch,
                CaseFailure::refused("every command is encoded", skipped),
            )),
            None => Ok(batch),
        }
    }

    /// Encodes and submits `tapes` on `role`, every command encoded: the value it signals.
    fn run(&self, role: QueueRole, tapes: &[&CommandTape]) -> Result<u64, CaseFailure> {
        let batch = self.encode_whole(role, tapes)?;
        self.submit(role, batch, &[])
    }

    /// Whether the deadline of the case passed.
    fn late(&self) -> bool {
        Instant::now() >= self.deadline
    }

    /// Returns once `role` reached `value`, reading its value again, never past the deadline.
    fn reach(&self, role: QueueRole, value: u64) -> Result<(), CaseFailure> {
        while self.device.completed(role) < value {
            if self.late() {
                return Err(CaseFailure::because("the card reaches the value submitted"));
            }
            std::thread::yield_now();
        }
        Ok(())
    }

    /// The bytes of `ticket`, once its writer is done, read again on `NotYet`, never past the
    /// deadline: its rows taken tight, `row` bytes each (all of them for a buffer).
    fn read(&self, mut ticket: ReadTicket, row: u64) -> Result<Vec<u8>, CaseFailure> {
        let row_bytes = ticket.row_bytes();
        loop {
            let mut read = Vec::new();
            let outcome = self
                .ring
                .try_take(self.device, ticket, &mut |bytes| {
                    read = tight_rows(bytes, row_bytes, row);
                })
                .map_err(|refused| CaseFailure::refused("a reading is taken", refused.error))?;
            match outcome {
                ReadOutcome::Ready => return Ok(read),
                ReadOutcome::NotYet(again) => ticket = again,
                ReadOutcome::Unwritten => {
                    return Err(CaseFailure::because("a reading asked is written"));
                }
                ReadOutcome::Lost => return Err(CaseFailure::because("the device is not lost")),
            }
            if self.late() {
                return Err(CaseFailure::because(
                    "a reading is written before the deadline",
                ));
            }
            std::thread::yield_now();
        }
    }

    /// Holds `role` when the device is one of the reference backend, which reaches the value of
    /// a submission at its end: its submissions execute and reach their values only once the
    /// hold is let go, so that the window a card leaves between a submission and its end is
    /// there too. `None` on any other realization, whose card leaves it by itself.
    fn hold(&self, role: QueueRole) -> Option<HeldQueue<'d>> {
        let reference = self.reference()?;
        let queue = self.native(role);
        reference.hold_queue(queue, true);
        Some(HeldQueue { reference, queue })
    }

    /// Takes the objects it made back: destroyed, then served once, so that what every queue
    /// passed already is given back.
    fn destroy_made(&mut self) {
        for object in self.made.drain(..) {
            // An object a case destroyed itself is refused here, and that is what it asked.
            let _ = self.device.destroy(object);
        }
        self.device.serve_objects();
    }
}

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        self.destroy_made();
        // Every reading of a case is read before it ends: the ring is free and given back. A
        // case that failed with a reading in flight leaves its ring to a service point, which
        // gives it back once the copy ends. The ring is of this device and given back once,
        // here: no other refusal comes.
        let _ = self.device.release_readback_ring(&self.ring);
    }
}

/// A native queue of the reference backend held by a case.
struct HeldQueue<'d> {
    reference: &'d ReferenceDevice,
    queue: NativeQueue,
}

impl Drop for HeldQueue<'_> {
    /// Lets the queue go: it reaches every value submitted on it.
    fn drop(&mut self) {
        self.reference.hold_queue(self.queue, false);
        self.reference.simulate_progress(self.queue, u64::MAX);
    }
}

/// `bytes`, rows of `row_bytes` each, every row cut to its first `row` bytes.
fn tight_rows(bytes: &[u8], row_bytes: u64, row: u64) -> Vec<u8> {
    let (Ok(row_bytes), Ok(row)) = (usize::try_from(row_bytes), usize::try_from(row)) else {
        return Vec::new();
    };
    if row_bytes == 0 {
        return Vec::new();
    }
    bytes
        .chunks(row_bytes)
        .flat_map(|each| each.get(..row).unwrap_or(each))
        .copied()
        .collect()
}

/// The whole of `buffer`, `bytes` long.
pub(crate) const fn whole(buffer: BufferId, bytes: u64) -> BufferRange {
    BufferRange {
        buffer: BufferRef::Buffer(buffer),
        offset: 0,
        bytes,
    }
}

/// Whether every word of `bytes` is `word`, and there is one at least.
pub(crate) fn every_word_is(bytes: &[u8], word: u32) -> bool {
    let (words, rest) = bytes.as_chunks::<{ size_of::<u32>() }>();
    rest.is_empty() && !words.is_empty() && words.iter().all(|each| *each == word.to_le_bytes())
}

/// Plays `check`: `Ok` when it holds, the failure `what` otherwise.
fn holds(check: bool, what: &'static str) -> Result<(), CaseFailure> {
    if check {
        Ok(())
    } else {
        Err(CaseFailure::because(what))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The patience of a case is the bound of a wait handed to the card: the reference reaches
    // every value at the end of its submission, so a wait lost fails the case, never holds it.
    use crate::test_support::TEST_DEVICE_WAIT_LIMIT;

    /// Whether `outcome` of `case` on the reference is played, or a case that draws said
    /// unplayable on a build without the sealed test shaders.
    fn played_or_said(case: ConformanceCase, outcome: CaseOutcome) -> bool {
        match outcome {
            CaseOutcome::Played { .. } => true,
            CaseOutcome::Unplayable { why } if case == ConformanceCase::OneIndirectDraw => {
                eprintln!("skipped: {}: {why}", case.name());
                true
            }
            _ => false,
        }
    }

    /// Plays `case` on a device of the reference backend: it is played.
    pub(crate) fn played_on_the_reference(case: ConformanceCase) {
        let device = open_reference().unwrap_or_else(|error| panic!("a device: {error}"));
        let outcome = play(&device, case, TEST_DEVICE_WAIT_LIMIT);
        assert!(
            played_or_said(case, outcome),
            "{}: {outcome:?}",
            case.name()
        );
    }

    #[test]
    fn a_stage_serves_its_ring_before_its_first_batch() {
        let device = open_reference().unwrap_or_else(|error| panic!("a device: {error}"));
        let stage = Stage::open(&device, TEST_DEVICE_WAIT_LIMIT)
            .unwrap_or_else(|error| panic!("a stage: {error:?}"));
        // Its ring of reading back made, no other object: the first batch follows a service
        // point all the same, which opens the background regions.
        let tape = stage
            .copies(QueueRole::Main, |_| Ok(()))
            .unwrap_or_else(|error| panic!("a tape: {error:?}"));
        let (batch, _) = stage
            .encode(QueueRole::Main, &[&tape])
            .unwrap_or_else(|error| panic!("a batch: {error:?}"));
        assert!(device.begin_background_region().is_ok());
        assert!(stage.submit(QueueRole::Main, batch, &[]).is_ok());
    }

    #[test]
    fn a_stage_serves_its_objects_before_a_kept_form() {
        let device = open_reference().unwrap_or_else(|error| panic!("a device: {error}"));
        let mut stage = Stage::open(&device, TEST_DEVICE_WAIT_LIMIT)
            .unwrap_or_else(|error| panic!("a stage: {error:?}"));
        let filled = stage
            .copy_buffer(16)
            .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
        let tape = stage
            .copies(QueueRole::Main, |pass| {
                pass.fill_buffer(whole(filled, 16), 0);
                Ok(())
            })
            .unwrap_or_else(|error| panic!("a tape: {error:?}"));
        // A kept form follows a service point, as a batch does: the background regions open.
        let kept = stage
            .encode_kept(&tape)
            .unwrap_or_else(|error| panic!("the stage: {error:?}"))
            .unwrap_or_else(|error| panic!("a kept form: {error}"));
        assert!(device.begin_background_region().is_ok());
        let backend = device.backend_ref();
        assert!(backend.retire(kept.slot()).is_ok());
    }

    #[test]
    fn only_the_fill_of_a_word_waits_for_a_fill_of_words() {
        let device = open_reference().unwrap_or_else(|error| panic!("a device: {error}"));
        let Some(reference) = device.realization().downcast_ref::<ReferenceDevice>() else {
            panic!("a device of the reference backend");
        };
        // A realization that fills by bytes: the fill of words of differing bytes is skipped by
        // its path, as the design lets it; a case that only fills to prepare its bytes is played.
        reference.fill_by_bytes(true);
        assert_eq!(
            play(&device, ConformanceCase::BufferFill, TEST_DEVICE_WAIT_LIMIT),
            CaseOutcome::SkippedAndCounted {
                reason: SkipReason::PathBlocked
            }
        );
        for case in ConformanceCase::ALL
            .into_iter()
            .filter(|case| *case != ConformanceCase::BufferFill)
        {
            let outcome = play(&device, case, TEST_DEVICE_WAIT_LIMIT);
            assert!(
                played_or_said(case, outcome),
                "{}: {outcome:?}",
                case.name()
            );
        }
    }

    #[test]
    fn every_case_agrees_with_the_reference() {
        let device = open_reference().unwrap_or_else(|error| panic!("a device: {error}"));
        let comparisons = play_against_reference(&device, TEST_DEVICE_WAIT_LIMIT)
            .unwrap_or_else(|error| panic!("the reference opens: {error}"));
        assert_eq!(comparisons.len(), ConformanceCase::ALL.len());
        for comparison in comparisons {
            // The reference plays every case: none is skipped on it.
            assert!(
                played_or_said(comparison.case, comparison.reference),
                "{}: {:?}",
                comparison.case.name(),
                comparison.reference
            );
            assert!(
                comparison.agrees(),
                "{}: {comparison:?}",
                comparison.case.name()
            );
        }
    }

    #[test]
    fn a_footprint_apart_disagrees() {
        let played = |footprint| CaseComparison {
            case: ConformanceCase::BufferCopy,
            played: CaseOutcome::Played { footprint },
            reference: CaseOutcome::Played { footprint: 1 },
        };
        assert!(played(1).agrees());
        assert!(!played(2).agrees());
        let skipped = |case| CaseComparison {
            case,
            played: CaseOutcome::SkippedAndCounted {
                reason: SkipReason::NotResidentYet,
            },
            reference: CaseOutcome::Played { footprint: 1 },
        };
        assert!(skipped(ConformanceCase::OwnAllocationInItsCreationImage).agrees());
        assert!(!skipped(ConformanceCase::BufferCopy).agrees());
    }

    /// `the_copies_of_texels_play_under_stepped_rows` (`docs/design/gpu.md` amendment 29 line 2
    /// (b) and (c)): under a profile whose rows of a copy of texels step at 256 bytes, past the
    /// slices of its upload ring, then under that of Direct3D 12 without unrestricted pitches,
    /// its slices on the step of a copy to a texture, every case of copies of texels is played.
    /// Fault seen failing: the rows of a case laid on `upload_align` alone, the copy of its rows
    /// is refused off the pitch of a copy.
    #[test]
    fn the_copies_of_texels_play_under_stepped_rows() {
        use crate::retire::tests::{
            STEPPED_ROWS_TEXEL_STEPS, STRICT_TEXEL_STEPS, device_with_uploads_on_texel_steps,
        };

        for steps in [STEPPED_ROWS_TEXEL_STEPS, STRICT_TEXEL_STEPS] {
            let device = device_with_uploads_on_texel_steps(steps, &DeviceOptions::default());
            for case in [
                ConformanceCase::TextureCopy,
                ConformanceCase::NarrowTextureReadWhole,
                ConformanceCase::PackedLastRow,
                ConformanceCase::EmptyTexelCopies,
                ConformanceCase::TextureCopyOffsetStep,
            ] {
                let outcome = play(&device, case, TEST_DEVICE_WAIT_LIMIT);
                assert!(
                    matches!(outcome, CaseOutcome::Played { .. }),
                    "{steps:?}, {}: {outcome:?}",
                    case.name()
                );
            }
        }
    }

    #[test]
    fn rows_are_taken_tight() {
        assert_eq!(tight_rows(&[1, 2, 0, 0, 3, 4, 0, 0], 4, 2), [1, 2, 3, 4]);
        assert_eq!(tight_rows(&[1, 2, 3], 4, 4), [1, 2, 3]);
    }
}
