//! The commands that read the card back to the processor (§9, §3.13): `gpu.queue.wait`,
//! `gpu.resource.read` and `gpu.texture.export`. Each runs as a background job of the commands,
//! on the scheduler, never on a thread of the image: its preparation, at node S2, takes the
//! device of the module weakly; its job reaches it for the time of its one step.
//!
//! A read checks the resource before anything is made (its use `copy_source`, its format for a
//! file, its bytes against `gpu.read.max_bytes`), makes a ring of reading back of one case of
//! its own, records a pass of copy without a region, submits it off the image on the main queue
//! (`submit_background`), after the highest value submitted on each other native queue that the
//! card has not reached, so that it reads what every queue submitted before it, waits for its
//! value (`wait_until`), takes its bytes in a callback that copies the rows tight, and gives its
//! ring back. Every wait of the job is bounded by
//! `gpu.wait.max_ms`, counted once from its start.
//!
//! The last image of a surface reads whole whatever its size: past `gpu.read.max_bytes`, the card
//! copies it once into a texture of its own, which no image writes, and it comes back by bands of
//! rows of that many bytes at most.

use std::sync::{Arc, Weak};
use std::time::Instant;

use t3dd_base::{ErrorCode, HasErrorCode, MessageTemplate, NanoDuration};
use t3dd_command::{
    CommandError, ControlCtx, FileWrite, JobCtx, Prepared, StoragePath, StorageRoot,
};
use t3dd_math::color::{TransferCurve, TransferMath};
use t3dd_math::half::from_half;

use crate::commands::memory::{Described, handle_named, refusal_without_device};
use crate::commands::refusal_without_state;
use crate::commands::status::{CLOSED_DETAIL, GpuState};
use crate::device::GpuDevice;
use crate::memory::heap::account_and_name;
use crate::memory::kinds::{BufferUsage, DeviceObject, TextureDesc, TextureFormat, TextureUsage};
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, TextureId};
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::readback::{ReadOutcome, ReadSource, ReadTicket, ReadbackRing};
use crate::retire::widen;
use crate::submit::{BackgroundState, BackgroundSubmit};
use crate::tape::cut::{AccessMask, Layout, StageMask, SubresourceRange, SyncCut};
use crate::tape::format::{BufferRange, BufferRef, EXTENT_AXES, TextureCopy, TextureRegion};
use crate::tape::recorder::{CommandTape, PassHeader, PassRegion};

/// Fixed (structure): the name of the pass of copy of a read, in the reports of a skipped
/// command: the commands record no other pass.
const READ_PASS: u32 = 0;

/// Fixed (structure): the account and the name of the copy of an image read by bands.
const IMAGE_COPY_ACCOUNT: &str = "gpu.image_copy";

/// Fixed (structure): the bytes of a texel of the PNG file `gpu.texture.export` writes, eight
/// bits for each of red, green, blue and alpha.
const PNG_TEXEL_BYTES: usize = 4;

/// Fixed (format): the bytes of red and of blue in a texel of `bgra8_unorm`, swapped into the
/// order of a PNG file.
const SWAPPED_CHANNELS: (usize, usize) = (0, 2);

/// Fixed (format): the most a channel of eight bits of a PNG file holds.
const PNG_CHANNEL_MAX: f32 = 255.0;

/// Fixed (format): the bytes of a channel of a half float, and those of a texel of four of them.
const HALF_BYTES: usize = size_of::<u16>();
/// Derived: the bytes of a texel of `rgba16_float`.
const HALF_TEXEL_BYTES: usize = PNG_TEXEL_BYTES * HALF_BYTES;

/// Fixed (format): the longest handle of a resource or of a surface named in an argument of
/// the commands of the layer, in bytes: `<kind>:<index>v<generation>`, its kind a word and its
/// two numbers of 32 bits, holds under it.
pub(crate) const HANDLE_ARG_MAX_BYTES: u32 = 64;

/// Fixed (format): the longest path of a file named in an argument of the commands of the
/// layer, in bytes, the bound the commands of the base give their paths.
pub(crate) const PATH_ARG_MAX_BYTES: u32 = 4096;

/// A refusal of the layer, as a command answers it: its code, and its text.
static GPU_REFUSAL: MessageTemplate =
    MessageTemplate::checked("{refusal}", &["refusal"], None, None);

/// `error` as the answer of a command, its code kept.
pub(crate) fn gpu_refusal(error: &GpuError) -> CommandError {
    refusal_said(error.code(), error.to_string())
}

/// A refusal of code `code`, said by `text`.
fn refusal_said(code: ErrorCode, text: String) -> CommandError {
    CommandError::built(code, &GPU_REFUSAL, text, Vec::new())
}

/// What the preparation of a read hands to its job: the device of the module, weakly, which
/// keeps nothing alive.
struct DeviceOfJob(Weak<GpuDevice>);

/// The preparation of every command of this file, at node S2: the device of the module,
/// handed weakly to the job; without a state of the module or a device, the refusal of the
/// call, and no job.
pub(crate) fn hand_the_device(ctx: &mut ControlCtx<'_>) -> Result<Prepared, CommandError> {
    let device = ctx
        .with_module_state::<GpuState, _>(|state| {
            state
                .device()
                .map(|device| Arc::downgrade(&device))
                .map_err(|missing| refusal_without_device(missing, state))
        })
        .map_err(|missing| refusal_without_state(ctx.registry(), missing))??;
    Ok(Prepared::Job(Box::new(DeviceOfJob(device))))
}

/// The device the preparation handed to the job, for the time of its step; `unavailable` once
/// the module that owned it is gone.
pub(crate) fn device_of_job(ctx: &mut JobCtx<'_>) -> Result<Arc<GpuDevice>, CommandError> {
    ctx.handed()
        .and_then(|handed| handed.downcast_ref::<DeviceOfJob>())
        .and_then(|handed| handed.0.upgrade())
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!(
                    "{reason}",
                    reason = CLOSED_DETAIL;
                    hint_command = crate::commands::GpuStatusCommand::NAME
                ),
            )
        })
}

/// What a read copies back: a range of a buffer, or a place of a texture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReadWhat {
    /// `bytes` of `buffer` from `offset`.
    Buffer {
        /// The buffer.
        buffer: BufferId,
        /// The first byte.
        offset: u64,
        /// The bytes.
        bytes: u64,
    },
    /// The texels of `extent` from `from`, of `format`.
    Texture {
        /// The texture, its level, its layer and the corner.
        from: TextureRegion,
        /// A width and a height.
        extent: [u32; EXTENT_AXES],
        /// The format of the texture.
        format: TextureFormat,
    },
}

impl ReadWhat {
    /// The bytes of a row as the reader receives them, tight; the whole for a buffer.
    fn tight_row(self) -> u64 {
        match self {
            Self::Buffer { bytes, .. } => bytes,
            Self::Texture { extent, format, .. } => {
                u64::from(extent[0]).saturating_mul(format.texel_bytes())
            }
        }
    }

    /// The rows; one for a buffer.
    fn rows(self) -> u64 {
        match self {
            Self::Buffer { .. } => 1,
            Self::Texture { extent, .. } => u64::from(extent[1]),
        }
    }

    /// The bytes the case of its ring holds: for a texture, its rows at `step`, the step of the
    /// rows of a reading the recording computes (`GpuDevice::read_row_step`).
    fn case_bytes(self, step: u64) -> u64 {
        match self {
            Self::Buffer { bytes, .. } => bytes,
            Self::Texture { .. } => self
                .tight_row()
                .next_multiple_of(step.max(1))
                .saturating_mul(self.rows()),
        }
    }

    /// The source of its read back.
    fn source(self) -> ReadSource {
        match self {
            Self::Buffer {
                buffer,
                offset,
                bytes,
            } => ReadSource::Buffer(BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset,
                bytes,
            }),
            Self::Texture {
                from,
                extent,
                format,
            } => ReadSource::Texture {
                from,
                extent,
                format,
            },
        }
    }
}

/// The part of a resource a read asks: all of it, a range of a buffer, or a place of a texture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReadPart {
    /// A whole buffer, or the level `mip` of the layer `layer` of a texture, whole.
    Whole {
        /// The level of a texture.
        mip: u32,
        /// The layer of a texture.
        layer: u32,
    },
    /// `bytes` of a buffer from `offset`.
    Range {
        /// The first byte.
        offset: u64,
        /// The bytes.
        bytes: u64,
    },
    /// The texels of `extent` from `(x, y)` of the level `mip` of the layer `layer`.
    Region {
        /// The level.
        mip: u32,
        /// The layer.
        layer: u32,
        /// The corner.
        corner: [u32; EXTENT_AXES],
        /// A width and a height.
        extent: [u32; EXTENT_AXES],
    },
}

impl ReadPart {
    /// The first level of the first layer of a texture, whole; a whole buffer.
    pub(crate) const FIRST_LEVEL: Self = Self::Whole { mip: 0, layer: 0 };
}

/// What a read of `part` of `object` on `device` copies back, checked before anything is made:
/// the resource held, its use `copy_source`, the part inside it, and its bytes at most `limit`.
///
/// # Errors
///
/// `gpu.stale_handle` for a resource the device does not hold; `gpu.usage_mismatch`, naming
/// `copy_source`, for a resource made without it, or for a part of the other sort;
/// `gpu.out_of_bounds` for a part outside the resource, or past `limit`.
pub(crate) fn read_of(
    device: &GpuDevice,
    object: DeviceObject,
    part: ReadPart,
    limit: u64,
) -> Result<ReadWhat, GpuError> {
    let Some((entry, Some(described), _)) = device.described(object) else {
        return Err(GpuError::StaleHandle {
            object: "the resource read",
        });
    };
    let what = match (object, described, part) {
        (DeviceObject::Buffer(buffer), Described::Buffer(usage), part) => {
            if !usage.contains(BufferUsage::COPY_SOURCE) {
                return Err(GpuError::UsageMismatch {
                    what: "a read of a buffer made without copy_source",
                });
            }
            let (offset, bytes) = match part {
                ReadPart::Whole { .. } => (0, entry.bytes),
                ReadPart::Range { offset, bytes } => (offset, bytes),
                ReadPart::Region { .. } => {
                    return Err(GpuError::UsageMismatch {
                        what: "a region of texels in a buffer",
                    });
                }
            };
            if bytes == 0
                || offset
                    .checked_add(bytes)
                    .is_none_or(|end| end > entry.bytes)
            {
                return Err(GpuError::OutOfBounds {
                    what: "a range read outside its buffer",
                });
            }
            ReadWhat::Buffer {
                buffer,
                offset,
                bytes,
            }
        }
        (DeviceObject::Texture(texture), Described::Texture(shape), part) => {
            if !shape.usage.contains(TextureUsage::COPY_SOURCE) {
                return Err(GpuError::UsageMismatch {
                    what: "a read of a texture made without copy_source",
                });
            }
            let (mip, layer, corner, extent) = match part {
                ReadPart::Whole { mip, layer } => (
                    mip,
                    layer,
                    [0, 0],
                    [level_side(shape.width, mip), level_side(shape.height, mip)],
                ),
                ReadPart::Region {
                    mip,
                    layer,
                    corner,
                    extent,
                } => (mip, layer, corner, extent),
                ReadPart::Range { .. } => {
                    return Err(GpuError::UsageMismatch {
                        what: "a range of bytes in a texture",
                    });
                }
            };
            let inside = |axis: usize, side: u32| {
                corner[axis]
                    .checked_add(extent[axis])
                    .is_some_and(|end| extent[axis] > 0 && end <= level_side(side, mip))
            };
            if mip >= shape.mips
                || layer >= shape.layers
                || !inside(0, shape.width)
                || !inside(1, shape.height)
            {
                return Err(GpuError::OutOfBounds {
                    what: "a region read outside its texture",
                });
            }
            ReadWhat::Texture {
                from: TextureRegion {
                    texture,
                    mip,
                    layer,
                    x: corner[0],
                    y: corner[1],
                },
                extent,
                format: shape.format,
            }
        }
        _ => {
            return Err(GpuError::StaleHandle {
                object: "the resource read",
            });
        }
    };
    if what.case_bytes(device.read_row_step()) > limit {
        return Err(PAST_LIMIT);
    }
    Ok(what)
}

/// The refusal of a read past its bound.
const PAST_LIMIT: GpuError = GpuError::OutOfBounds {
    what: t3dd_base::joined_text!(
        "a read past ",
        crate::GpuReadSettings::MAX_BYTES_NAME,
        " or its limit_bytes"
    ),
};

/// The side of the level `mip` of a texture whose first level has `side` texels: halved per
/// level, one texel at least.
fn level_side(side: u32, mip: u32) -> u32 {
    side.checked_shr(mip).unwrap_or(0).max(1)
}

/// The time left before `until`; once it passed, `gpu.wait_timed_out` for `point`, the card at
/// `reached` on its queue.
fn left_before(
    until: Instant,
    point: TimelinePoint,
    reached: u64,
) -> Result<NanoDuration, GpuError> {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(GpuError::WaitTimedOut {
            value: point.value,
            reached,
        });
    }
    Ok(NanoDuration::from_duration(left))
}

/// A ring of reading back of a command, given back as it drops, whatever became of the read.
struct HeldRing<'d> {
    device: &'d GpuDevice,
    ring: ReadbackRing,
}

impl Drop for HeldRing<'_> {
    fn drop(&mut self) {
        // A case still written by the card (a read given up at a wait past `gpu.wait.max_ms`,
        // its ticket abandoned first) leaves the ring to a service point, which gives it back
        // once the copy ends. The ring is of this device and given back once, here: no other
        // refusal comes.
        let _ = self.device.release_readback_ring(&self.ring);
    }
}

/// The ticket of a read not taken, given up: its case comes back once its writer is done.
fn give_up(held: &HeldRing<'_>, ticket: ReadTicket) {
    if let Ok(ReadOutcome::NotYet(ticket)) = held.ring.try_take(held.device, ticket, &mut |_| ()) {
        let _ = held.ring.abandon(held.device, ticket);
    }
}

/// Reads `what` back from `device`, its rows tight, waiting at most until `until`: off the
/// image, on the thread of a job or of a tool.
///
/// # Errors
///
/// What the layer refused, with its code: the ring, the pass, the submission, the waits
/// (`gpu.wait_timed_out` past `until`); the code of a submission refused at its queue; a copy
/// skipped at its encoding (`gpu.stale_handle`, the resource gone); a device lost.
pub(crate) fn read_tight(
    device: &GpuDevice,
    what: ReadWhat,
    until: Instant,
) -> Result<Vec<u8>, CommandError> {
    let ring = device
        .create_readback_ring(1, what.case_bytes(device.read_row_step()))
        .map_err(|error| gpu_refusal(&error))?;
    let held = HeldRing { device, ring };
    // The ring made now and the resource read are named by the copy only once ready: under a
    // realization that makes them resident at a service point, each turn waits for the end of
    // the next one, then reads again (a service point in progress at the creation may not
    // reach them). A resource gone says so at once; the deadline passed, the wait timed out.
    while !source_ready(device, what)? || !held.ring.is_ready(device) {
        next_service_point(device, until)?;
    }
    let header = PassHeader::main(READ_PASS, PassRegion::without());
    let mut pass = device
        .begin_copy(&header)
        .map_err(|error| gpu_refusal(&error))?;
    let ticket = pass
        .read_back(&held.ring, what.source())
        .map_err(|error| gpu_refusal(&error))?;
    let tape = pass.finish().map_err(|error| gpu_refusal(&error))?;
    let point = match submitted(device, &tape, until) {
        Ok(point) => point,
        Err(error) => {
            give_up(&held, ticket);
            return Err(error);
        }
    };
    if let Err(error) = ended(device, point, until) {
        give_up(&held, ticket);
        return Err(gpu_refusal(&error));
    }
    let row_bytes = usize::try_from(ticket.row_bytes()).unwrap_or(usize::MAX);
    let tight_row = usize::try_from(what.tight_row()).unwrap_or(usize::MAX);
    let rows = usize::try_from(what.rows()).unwrap_or(usize::MAX);
    let mut tight = vec![0; tight_row.saturating_mul(rows)];
    let outcome = held.ring.try_take(device, ticket, &mut |case| {
        for (row, out) in tight.chunks_exact_mut(tight_row.max(1)).enumerate() {
            let start = row.saturating_mul(row_bytes);
            if let Some(read) = case.get(start..start.saturating_add(tight_row)) {
                out.copy_from_slice(read);
            }
        }
    });
    match outcome {
        Ok(ReadOutcome::Ready) => Ok(tight),
        Ok(ReadOutcome::NotYet(ticket)) => {
            give_up(&held, ticket);
            Err(gpu_refusal(&GpuError::WaitTimedOut {
                value: point.value,
                reached: device.completed(point.role),
            }))
        }
        Ok(ReadOutcome::Unwritten) => Err(gpu_refusal(&GpuError::StaleHandle {
            object: "the resource read, skipped at the encoding of its copy",
        })),
        Ok(ReadOutcome::Lost) => Err(lost()),
        Err(refused) => {
            give_up(&held, refused.ticket);
            Err(gpu_refusal(&refused.error))
        }
    }
}

/// Waits for the end of the copy of value `point`, at most until `until`; ended already, it is
/// taken whether the deadline passed or not.
fn ended(device: &GpuDevice, point: TimelinePoint, until: Instant) -> Result<(), GpuError> {
    let reached = device.completed(point.role);
    if reached >= point.value {
        return Ok(());
    }
    left_before(until, point, reached).and_then(|left| device.wait_until(point, left))
}

/// A copy of an image in a texture of its own, given back as it drops.
struct ImageCopy<'d> {
    device: &'d GpuDevice,
    texture: TextureId,
}

impl Drop for ImageCopy<'_> {
    fn drop(&mut self) {
        // Of this device and destroyed once, here. The list of the retirements full, the device
        // gives the texture back as it closes.
        let _ = self.device.destroy(DeviceObject::Texture(self.texture));
    }
}

impl<'d> ImageCopy<'d> {
    /// The copy of the `extent` texels of `format` at `from`, made by the card in one submission:
    /// what is read of it afterwards, in as many reads as it takes, is of one image. Waits for its
    /// end, at most until `until`.
    ///
    /// # Errors
    ///
    /// What the layer refused, as `read_tight`: the texture (its memory), the pass, the
    /// submission, the waits.
    fn of(
        device: &'d GpuDevice,
        from: TextureRegion,
        extent: [u32; EXTENT_AXES],
        format: TextureFormat,
        until: Instant,
    ) -> Result<Self, CommandError> {
        let refused = |error: GpuError| gpu_refusal(&error);
        let (account, name) = account_and_name(IMAGE_COPY_ACCOUNT).map_err(refused)?;
        let usage = TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION);
        let desc = TextureDesc::one_level(extent, format, usage, account, name);
        let texture = device.create_texture(&desc, None).map_err(refused)?;
        let copy = Self { device, texture };
        for texture in [from, TextureRegion::corner(texture)] {
            let what = ReadWhat::Texture {
                from: texture,
                extent,
                format,
            };
            while !source_ready(device, what)? {
                next_service_point(device, until)?;
            }
        }
        copy.fill(from, extent, format, until)?;
        Ok(copy)
    }

    /// Has the card copy the `extent` texels of `format` at `from` into this texture, and waits for
    /// the end, at most until `until`.
    ///
    /// # Errors
    ///
    /// What the layer refused, as `read_tight`; `gpu.stale_handle` or `gpu.use_after_destroy` when the image went before the
    /// encoding of its copy.
    fn fill(
        &self,
        from: TextureRegion,
        extent: [u32; EXTENT_AXES],
        format: TextureFormat,
        until: Instant,
    ) -> Result<(), CommandError> {
        let refused = |error: GpuError| gpu_refusal(&error);
        let Self { device, texture } = *self;
        let to = TextureRegion::corner(texture);
        let layout = |from, to| SyncCut::Layout {
            texture,
            range: SubresourceRange::FIRST_LEVEL,
            from,
            to,
        };
        let header = PassHeader::main(READ_PASS, PassRegion::without());
        let mut pass = device.begin_copy(&header).map_err(refused)?;
        pass.cuts(&[layout(Layout::Undefined, Layout::CopyDestination)]);
        pass.copy_texture(&TextureCopy::TextureToTexture { from, to, extent });
        pass.cuts(&[
            SyncCut::Stages {
                before: StageMask::COPY,
                after: StageMask::COPY,
                before_access: AccessMask::COPY_WRITE,
                after_access: AccessMask::COPY_READ,
            },
            layout(Layout::CopyDestination, Layout::CopySource),
        ]);
        let tape = pass.finish().map_err(refused)?;
        let point = submitted(device, &tape, until)?;
        ended(device, point, until).map_err(refused)?;
        // The image gone before the encoding of its copy, the card skipped it, and the copy holds
        // nothing: refused, never read. Still there now, it was there then.
        let source = ReadWhat::Texture {
            from,
            extent,
            format,
        };
        source_ready(device, source).map(|_| ())
    }
}

/// Whether the resource `what` reads may be named by a tape now; `gpu.stale_handle` for a
/// resource gone.
fn source_ready(device: &GpuDevice, what: ReadWhat) -> Result<bool, CommandError> {
    let objects = &device.objects;
    let live = match what {
        ReadWhat::Buffer { buffer, .. } => objects.buffers.live(buffer.raw(), "buffer"),
        ReadWhat::Texture { from, .. } => objects.textures.live(from.texture.raw(), "texture"),
    };
    let (_, native) = live.map_err(|error| gpu_refusal(&error))?;
    Ok(device.backend_ref().is_ready(native))
}

/// What a read answers on a device lost.
fn lost() -> CommandError {
    CommandError::new(
        t3dd_command::codes::UNAVAILABLE,
        t3dd_base::message!("the device is lost: the read did not take place"; hint_command = crate::commands::GpuStatusCommand::NAME),
    )
}

/// What the copy of a read waits for, written into `waits`: for each role whose native queue is
/// not the main one, the highest value the layer submitted on that queue while the card has not
/// reached it, so that the copy reads what every queue submitted before it (§9). At most the
/// roles less one; none when those queues have nothing in flight. Two roles on one native queue
/// give the same point, which `submit_background` keeps once.
fn other_queues_in_flight<'a>(
    device: &GpuDevice,
    waits: &'a mut [TimelinePoint; QueueRole::COUNT],
) -> &'a [TimelinePoint] {
    let queues = device.queues();
    let main = queues.native(QueueRole::Main);
    let mut count = 0;
    for role in QueueRole::ALL {
        let native = queues.native(role);
        let point = TimelinePoint {
            role,
            value: device.last_submitted(native),
        };
        if native != main
            && !device.reached(point)
            && let Some(wait) = waits.get_mut(count)
        {
            *wait = point;
            count += 1;
        }
    }
    waits.get(..count).unwrap_or(&[])
}

/// Submits `tape` off the image on the main queue, after the highest value submitted on each
/// other native queue that the card has not reached, and gives the point of its value; queued
/// behind a token held, waits for service points until it leaves, at most until `until`. A
/// background reservoir empty, or no case of ticket free, is tried again after the next service
/// point, the tape never encoded twice.
fn submitted(
    device: &GpuDevice,
    tape: &CommandTape,
    until: Instant,
) -> Result<TimelinePoint, CommandError> {
    let mut waits = [TimelinePoint {
        role: QueueRole::Main,
        value: 0,
    }; QueueRole::COUNT];
    let waits = other_queues_in_flight(device, &mut waits);
    let ticket = loop {
        match device.submit_background(QueueRole::Main, &[tape], waits, None) {
            Ok(BackgroundSubmit::Submitted(point)) => return Ok(point),
            Ok(BackgroundSubmit::Queued(ticket)) => break ticket,
            Err(GpuError::PoolExhausted { .. } | GpuError::QueueBusy) => {
                next_service_point(device, until)?;
            }
            Err(error) => return Err(gpu_refusal(&error)),
        }
    };
    loop {
        match device
            .background_state(ticket)
            .map_err(|error| gpu_refusal(&error))?
        {
            BackgroundState::Submitted(point) => return Ok(point),
            BackgroundState::Pending => next_service_point(device, until)?,
            BackgroundState::Refused(code) => return Err(refused_at_queue(code)),
            BackgroundState::Lost => return Err(lost()),
        }
    }
}

/// Waits for the end of the next service point of `device`, at most until `until`; the box of
/// the waits full, the refusal ends the read at once (`gpu.table_full`).
pub(crate) fn next_service_point(device: &GpuDevice, until: Instant) -> Result<(), CommandError> {
    let nothing = TimelinePoint {
        role: QueueRole::Main,
        value: 0,
    };
    let left = left_before(until, nothing, 0).map_err(|error| gpu_refusal(&error))?;
    device
        .wait_service_point(left)
        .map_err(|error| gpu_refusal(&error))?;
    Ok(())
}

/// A submission refused at its queue, with the code its case says.
fn refused_at_queue(code: ErrorCode) -> CommandError {
    CommandError::new(
        code,
        t3dd_base::message!("the copy of the read was refused at its queue"; hint_command = crate::commands::GpuStatusCommand::NAME),
    )
}

/// The texels of a whole level of a texture of `format`, one a PNG file of eight bits holds
/// ([`png_holds`], checked before), as rows of red, green, blue and alpha of eight bits, from
/// `tight`, its rows tight in its format, and the texels bounded on the way: the channels swapped
/// in place for `bgra8_unorm`; for `rgba16_float`, `rgba_of_halves`.
fn rgba_of(format: TextureFormat, mut tight: Vec<u8>) -> (Vec<u8>, u64) {
    match format {
        TextureFormat::Rgba16Float => return rgba_of_halves(&tight),
        TextureFormat::Bgra8Unorm => {
            for texel in tight.as_chunks_mut::<PNG_TEXEL_BYTES>().0 {
                texel.swap(SWAPPED_CHANNELS.0, SWAPPED_CHANNELS.1);
            }
        }
        _ => {}
    }
    (tight, 0)
}

/// The texels of `halves`, four half floats each, linear, as eight bits: each channel bounded
/// between 0 and 1 (a value that is not a number gives 0), the colour then encoded by the function
/// of sRGB, the alpha left linear; and the texels a channel of which was bounded, what the image
/// lost. No tone mapping: that of the screen is the final pass's.
fn rgba_of_halves(halves: &[u8]) -> (Vec<u8>, u64) {
    let mut rgba = Vec::with_capacity(halves.len() / HALF_BYTES);
    let mut clamped = 0;
    for texel in halves.as_chunks::<HALF_TEXEL_BYTES>().0 {
        let mut bounded = false;
        let channels = texel.as_chunks::<HALF_BYTES>().0;
        for (rank, bits) in channels.iter().enumerate() {
            let value = from_half(u16::from_le_bytes(*bits));
            let linear = if value >= 0.0 { value.min(1.0) } else { 0.0 };
            // A value that is not a number is in no range: lost too.
            bounded |= !(0.0..=1.0).contains(&value);
            let encoded = if rank + 1 == channels.len() {
                linear
            } else {
                TransferCurve::Srgb.encode(linear)
            };
            rgba.push((encoded * PNG_CHANNEL_MAX).round() as u8);
        }
        clamped += u64::from(bounded);
    }
    (rgba, clamped)
}

/// Whether a PNG file of eight bits holds the texels of `format`, those of `rgba16_float` bounded
/// and encoded (`rgba_of_halves`).
///
/// # Errors
///
/// `gpu.invalid_description` for a format other than `rgba8_unorm`, `bgra8_unorm` and
/// `rgba16_float`.
fn png_holds(format: TextureFormat) -> Result<(), GpuError> {
    match format {
        TextureFormat::Rgba8Unorm | TextureFormat::Bgra8Unorm | TextureFormat::Rgba16Float => {
            Ok(())
        }
        TextureFormat::Rgba32Float
        | TextureFormat::R32Float
        | TextureFormat::Depth32Float
        | TextureFormat::R32Uint => Err(GpuError::InvalidDescription {
            reason: "a PNG file of eight bits holds rgba8_unorm, bgra8_unorm and rgba16_float only",
        }),
    }
}

/// The PNG file of `part` of `texture` on `device`, read back tight, waiting at most until `until`;
/// its width and height; the texels bounded between 0 and 1, which the file does not hold as they
/// were (`rgba_of`).
///
/// # Errors
///
/// Those of `read_of` and of `read_tight`; `gpu.invalid_description` for a format a PNG file of
/// eight bits does not hold, before anything is made; `command.internal` for an encoding the
/// PNG writer refused.
pub(crate) fn texture_png(
    device: &GpuDevice,
    texture: TextureId,
    part: ReadPart,
    until: Instant,
) -> Result<(Vec<u8>, [u32; EXTENT_AXES], u64), CommandError> {
    let (rgba, extent, clamped) = texture_rgba(device, texture, part, until)?;
    Ok((png_of(extent, &rgba)?, extent, clamped))
}

/// [`texture_png`] of an image a surface presented, whatever its size: past `gpu.read.max_bytes`,
/// it is read by bands ([`image_rgba`]).
///
/// # Errors
///
/// Those of [`image_rgba`]; `command.internal` for an encoding the PNG writer refused.
pub(crate) fn image_png(
    device: &GpuDevice,
    texture: TextureId,
    part: ReadPart,
    until: Instant,
) -> Result<(Vec<u8>, [u32; EXTENT_AXES], u64), CommandError> {
    let (rgba, extent, clamped) = image_rgba(device, texture, part, u32::MAX, until)?;
    Ok((png_of(extent, &rgba)?, extent, clamped))
}

/// [`png_file`], its refusal said as the answer of a command.
pub(crate) fn png_of(extent: [u32; EXTENT_AXES], rgba: &[u8]) -> Result<Vec<u8>, CommandError> {
    png_file(extent, rgba)
        .map_err(|error| refusal_said(t3dd_command::codes::INTERNAL, error.to_string()))
}

/// The texels of `part` of `texture` on `device`, read back tight, waiting at most until `until`,
/// as rows of red, green, blue and alpha of eight bits; their width and height; the texels bounded
/// between 0 and 1 (`rgba_of`).
///
/// # Errors
///
/// Those of `read_of` and of `read_tight`; `gpu.invalid_description` for a format eight bits do
/// not hold, before anything is made.
pub(crate) fn texture_rgba(
    device: &GpuDevice,
    texture: TextureId,
    part: ReadPart,
    until: Instant,
) -> Result<(Vec<u8>, [u32; EXTENT_AXES], u64), CommandError> {
    let limit = device.watch.read_max_bytes();
    let (from, extent, format) = png_place(device, texture, part, limit)?;
    let what = ReadWhat::Texture {
        from,
        extent,
        format,
    };
    let (rgba, clamped) = rgba_of(format, read_tight(device, what, until)?);
    Ok((rgba, extent, clamped))
}

/// The place, the width and height and the format of `part` of `texture` on `device`, whose rows
/// hold in `limit` bytes and whose texels hold in eight bits.
///
/// # Errors
///
/// Those of `read_of`; `gpu.invalid_description` for a format eight bits do not hold.
fn png_place(
    device: &GpuDevice,
    texture: TextureId,
    part: ReadPart,
    limit: u64,
) -> Result<(TextureRegion, [u32; EXTENT_AXES], TextureFormat), CommandError> {
    let what = read_of(device, DeviceObject::Texture(texture), part, limit)
        .map_err(|error| gpu_refusal(&error))?;
    let ReadWhat::Texture {
        from,
        extent,
        format,
    } = what
    else {
        return Err(gpu_refusal(&GpuError::StaleHandle {
            object: "the texture exported",
        }));
    };
    png_holds(format).map_err(|error| gpu_refusal(&error))?;
    Ok((from, extent, format))
}

/// The texels of `part` of `texture`, an image a surface presented, made smaller until its longest
/// side holds `side_most` pixels at most, waiting at most until `until`; their width and height; the
/// texels bounded between 0 and 1. Past `gpu.read.max_bytes`, the card copies the part once into a
/// texture of its own ([`ImageCopy`]), read by bands of rows of that many bytes at most, each made
/// smaller as it comes: only the bands and the result stand in the memory of the processor.
///
/// # Errors
///
/// Those of [`texture_rgba`], but a part past `gpu.read.max_bytes` only when the rows that make
/// one row of the result do not hold in them; those of [`ImageCopy::of`].
pub(crate) fn image_rgba(
    device: &GpuDevice,
    texture: TextureId,
    part: ReadPart,
    side_most: u32,
    until: Instant,
) -> Result<(Vec<u8>, [u32; EXTENT_AXES], u64), CommandError> {
    let (from, extent, format) = png_place(device, texture, part, u64::MAX)?;
    let step = step_to(extent, side_most);
    let band = |from, rows| ReadWhat::Texture {
        from,
        extent: [extent[0], rows],
        format,
    };
    let limit = device.watch.read_max_bytes();
    let row_step = device.read_row_step();
    if band(from, extent[1]).case_bytes(row_step) <= limit {
        let (rgba, clamped) = rgba_of(format, read_tight(device, band(from, extent[1]), until)?);
        let (rgba, extent) = reduced(rgba, extent, step);
        return Ok((rgba, extent, clamped));
    }
    // Whole squares of the reduction in each band: the bands made smaller are the image made
    // smaller.
    let rows = t3dd_base::saturated_u32_of(limit / band(from, 1).case_bytes(row_step).max(1));
    let rows = rows - rows % step;
    if rows == 0 {
        return Err(gpu_refusal(&PAST_LIMIT));
    }
    let copy = ImageCopy::of(device, from, extent, format, until)?;
    let made = extent.map(|side| side.div_ceil(step));
    let mut out = Vec::with_capacity(widen(made[0]) * widen(made[1]) * PNG_TEXEL_BYTES);
    let mut clamped = 0;
    for top in (0..extent[1]).step_by(widen(rows)) {
        let rows = rows.min(extent[1] - top);
        let from = TextureRegion {
            y: top,
            ..TextureRegion::corner(copy.texture)
        };
        let (rgba, bounded) = rgba_of(format, read_tight(device, band(from, rows), until)?);
        out.extend_from_slice(&reduced(rgba, [extent[0], rows], step).0);
        clamped += bounded;
    }
    Ok((out, made, clamped))
}

/// The least whole step that brings the longest side of `extent` to `side_most` at most.
fn step_to(extent: [u32; EXTENT_AXES], side_most: u32) -> u32 {
    extent[0].max(extent[1]).div_ceil(side_most.max(1)).max(1)
}

/// `rgba`, rows of `extent[0]` texels, `extent[1]` of them, made smaller by `step`: each texel the
/// mean of a square of `step` by `step`, cut at the edges. Given back as it is for a step of one.
fn reduced(rgba: Vec<u8>, extent: [u32; EXTENT_AXES], step: u32) -> (Vec<u8>, [u32; EXTENT_AXES]) {
    if step == 1 {
        return (rgba, extent);
    }
    let made = extent.map(|side| side.div_ceil(step));
    let texels = rgba.as_chunks::<PNG_TEXEL_BYTES>().0;
    let mut out = Vec::with_capacity(widen(made[0]) * widen(made[1]) * PNG_TEXEL_BYTES);
    for top in (0..extent[1]).step_by(widen(step)) {
        for left in (0..extent[0]).step_by(widen(step)) {
            let (mut sums, mut count) = ([0u64; PNG_TEXEL_BYTES], 0u64);
            for y in top..extent[1].min(top + step) {
                let row = widen(y) * widen(extent[0]);
                let from = row + widen(left);
                let to = row + widen(extent[0].min(left + step));
                for texel in texels.get(from..to).unwrap_or_default() {
                    for (sum, channel) in sums.iter_mut().zip(texel) {
                        *sum += u64::from(*channel);
                    }
                    count += 1;
                }
            }
            out.extend(sums.map(|sum| (sum / count.max(1)) as u8));
        }
    }
    (out, made)
}

/// `rgba`, rows of `extent[0]` texels, `extent[1]` of them, as a PNG file of eight bits.
fn png_file(extent: [u32; EXTENT_AXES], rgba: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, extent[0], extent[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(file)
}

/// The plan of an export of `what` as a PNG file at the path `text` names.
pub(crate) fn png_export_plan(
    what: core::fmt::Arguments<'_>,
    text: &str,
) -> Result<t3dd_command::Plan, CommandError> {
    let path = export_path(text)?;
    Ok(t3dd_command::Plan {
        summary: format!(
            "{what} would be written as a PNG file at {}; a file present there kept in the common store of copies",
            path.to_text()
        ),
        ..t3dd_command::Plan::default()
    })
}

/// The path `text` names: `<root>:<path>`, or a path in the project.
pub(crate) fn export_path(text: &str) -> Result<StoragePath, CommandError> {
    StoragePath::parse(text)
        .or_else(|| StoragePath::new(StorageRoot::Project, text))
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "the path {path} climbs out of its root or is empty",
                    path = text
                ),
            )
        })
}

/// The resource a command names by `handle`.
fn named(handle: &str) -> Result<DeviceObject, CommandError> {
    handle_named(handle).ok_or_else(|| {
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "the handle {handle} is not of the form <buffer|texture>:<index>v<generation>",
                handle = handle;
                hint_command = crate::commands::memory::GpuResourceListCommand::NAME
            ),
        )
    })
}

/// The logical queue `name` says.
fn role_named(name: &str) -> Result<QueueRole, CommandError> {
    QueueRole::ALL
        .into_iter()
        .find(|role| role.as_str() == name)
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "no logical queue is named {name}",
                    name = name;
                    hint_command = crate::commands::memory::GpuQueueListCommand::NAME
                ),
            )
        })
}

/// The instant past which a job of `device` stops waiting: `gpu.wait.max_ms` from now.
pub(crate) fn deadline_of(device: &GpuDevice) -> Instant {
    let now = Instant::now();
    now.checked_add(core::time::Duration::from_nanos(device.watch.wait_max().0))
        .unwrap_or(now)
}

/// What an export into a PNG file wrote.
pub(crate) struct PngExported {
    /// The path written; empty in a dry run.
    pub(crate) path: String,
    /// The width of the image.
    pub(crate) width: u32,
    /// The height of the image.
    pub(crate) height: u32,
    /// The bytes of the file.
    pub(crate) bytes: u64,
    /// The hash of the content of the file.
    pub(crate) hash: String,
    /// The texels bounded between 0 and 1.
    pub(crate) clamped: u64,
}

/// Writes what `file` reads of `device` ([`texture_png`], [`image_png`]) into a PNG file at `path`,
/// by `ctx`, waiting at most `gpu.wait.max_ms`: the device let go before the file is written, which
/// never holds it.
///
/// # Errors
///
/// Those of `file`, then those of the writing of the file.
pub(crate) fn export_png(
    device: Arc<GpuDevice>,
    file: impl FnOnce(&GpuDevice, Instant) -> Result<(Vec<u8>, [u32; EXTENT_AXES], u64), CommandError>,
    path: &StoragePath,
    ctx: &mut JobCtx<'_>,
) -> Result<PngExported, CommandError> {
    let (file, [width, height], clamped) = file(&device, deadline_of(&device))?;
    drop(device);
    let written = ctx.replace_files(&[FileWrite { path, bytes: &file }])?;
    let (bytes, hash) = written.files.first().map_or((0, String::new()), |file| {
        (file.bytes, file.hash.to_string())
    });
    Ok(PngExported {
        path: if written.dry_run {
            String::new()
        } else {
            path.to_text()
        },
        width,
        height,
        bytes,
        hash,
        clamped,
    })
}

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{CommandError, ControlCtx, JobCtx, JobStep, ObserveCtx, Plan, Prepared};

    use t3dd_base::NanoDuration;

    use super::{
        DeviceObject, HANDLE_ARG_MAX_BYTES, PATH_ARG_MAX_BYTES, PngExported, ReadPart, deadline_of,
        device_of_job, export_path, export_png, gpu_refusal, hand_the_device, named, read_of,
        read_tight, role_named, texture_png,
    };
    use crate::model::error::GpuError;
    use crate::queue::QueueRole;
    use crate::queue::timeline::TimelinePoint;

    /// Fixed (format): the longest name of a logical queue (`QueueRole::as_str`), in bytes, read
    /// off the queues at compile time: the bound of a queue named in an argument, narrowed
    /// exactly.
    const QUEUE_NAME_MAX_BYTES: u32 = {
        let mut longest = 0;
        let mut rank = 0;
        while rank < QueueRole::ALL.len() {
            let bytes = QueueRole::ALL[rank].as_str().len();
            if bytes > longest {
                longest = bytes;
            }
            rank += 1;
        }
        t3dd_base::exact_u32_of_usize(longest)
    };

    /// The arguments of `gpu.queue.wait`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.queue_wait_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct QueueWaitArgs {
        /// The logical queue, as `gpu.queue.list` names it.
        #[reflect(length(1..=QUEUE_NAME_MAX_BYTES))]
        pub(crate) queue: String,
        /// The value waited for; the last submitted on its native queue when absent.
        pub(crate) value: Option<u64>,
        /// How long the wait lasts at most, in milliseconds; at most `gpu.wait.max_ms`.
        pub(crate) timeout_ms: u32,
    }

    /// What `gpu.queue.wait` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.queue_wait_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct QueueWaitResult {
        /// Whether the card reached the value before the delay passed.
        pub(crate) reached: bool,
        /// The value waited for.
        pub(crate) value: u64,
        /// The value the card reached on the queue at the end of the wait.
        pub(crate) completed: u64,
    }

    /// Wait until the card reaches a value of a queue, at most a delay; answers whether it did.
    ///
    /// A background job, never on a thread of the image: it waits asleep for the value given,
    /// or the last submitted on the native queue under the logical one, at most `timeout_ms`,
    /// itself at most `gpu.wait.max_ms`. The delay passed is an answer, not a failure.
    #[command(
        name = "gpu.queue.wait",
        effect = observe,
        phase = background,
        scope = global,
        priority = interactive,
        requires(gpu),
        prepared_at_boundary = queue_wait_prepare,
        example(args = "{\"queue\":\"main\",\"timeout_ms\":1000}"),
    )]
    pub(crate) fn gpu_queue_wait(
        args: &QueueWaitArgs,
        result: &mut QueueWaitResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let device = device_of_job(ctx)?;
        let role = role_named(&args.queue)?;
        let native = device.queues().native(role);
        let value = args.value.unwrap_or_else(|| device.last_submitted(native));
        let timeout = NanoDuration::from_millis(u64::from(args.timeout_ms));
        result.reached = match device.wait_until(TimelinePoint { role, value }, timeout) {
            Ok(()) => true,
            Err(GpuError::WaitTimedOut { .. }) => false,
            Err(error) => return Err(gpu_refusal(&error)),
        };
        result.value = value;
        result.completed = device.completed(role);
        Ok(JobStep::Done)
    }

    fn queue_wait_prepare(
        _args: &QueueWaitArgs,
        _result: &mut QueueWaitResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        hand_the_device(ctx)
    }

    /// A range of a buffer, as `gpu.resource.read` takes it.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.read_range", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ReadRange {
        /// The first byte.
        pub(crate) offset: u64,
        /// The bytes.
        pub(crate) bytes: u64,
    }

    /// A place of a texture, as `gpu.resource.read` takes it.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.read_region", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ReadRegion {
        /// The level of detail.
        pub(crate) mip: u32,
        /// The layer.
        pub(crate) layer: u32,
        /// The left of the corner, in texels.
        pub(crate) x: u32,
        /// The top of the corner, in texels.
        pub(crate) y: u32,
        /// The width, in texels.
        pub(crate) width: u32,
        /// The height, in texels.
        pub(crate) height: u32,
    }

    /// The arguments of `gpu.resource.read`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.resource_read_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ResourceReadArgs {
        /// The buffer or the texture, as `gpu.resource.list` writes its handle.
        #[reflect(length(1..=HANDLE_ARG_MAX_BYTES))]
        pub(crate) handle: String,
        /// A range of a buffer; the whole buffer when absent.
        pub(crate) range: Option<ReadRange>,
        /// A place of a texture; its first level and layer, whole, when absent.
        pub(crate) region: Option<ReadRegion>,
        /// The most bytes read; `gpu.read.max_bytes` when absent, and never past it.
        pub(crate) limit_bytes: Option<u64>,
    }

    /// What `gpu.resource.read` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.resource_read_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ResourceReadResult {
        /// The bytes read; for a texture, its rows one after the other, tight.
        pub(crate) bytes: Vec<u8>,
        /// The bytes of a row; all of them for a buffer.
        pub(crate) row_bytes: u64,
    }

    /// Read the bytes of a buffer or of a texture back from the card, once its copy is done.
    ///
    /// A background job, never on a thread of the image: the resource checked (made with
    /// `copy_source`, the part inside it, its bytes at most `limit_bytes` and
    /// `gpu.read.max_bytes`) before anything is made, a copy submitted off the image on the main
    /// queue behind what is submitted there, its value waited for at most `gpu.wait.max_ms`,
    /// then its bytes; a texture's rows tight, in its format.
    #[command(
        name = "gpu.resource.read",
        effect = observe,
        phase = background,
        scope = global,
        priority = interactive,
        requires(gpu),
        prepared_at_boundary = resource_read_prepare,
        example(args = "{\"handle\":\"buffer:0v1\"}"),
        example(args = "{\"handle\":\"texture:0v1\",\"region\":{\"width\":4,\"height\":4}}"),
    )]
    pub(crate) fn gpu_resource_read(
        args: &ResourceReadArgs,
        result: &mut ResourceReadResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let device = device_of_job(ctx)?;
        let object = named(&args.handle)?;
        let part = match (&args.range, &args.region) {
            (Some(_), Some(_)) => {
                return Err(CommandError::new(
                    t3dd_command::codes::INVALID_ARGUMENTS,
                    t3dd_base::message!(
                        "a read takes a range of a buffer or a region of a texture, not both"
                    ),
                ));
            }
            (Some(range), None) => ReadPart::Range {
                offset: range.offset,
                bytes: range.bytes,
            },
            (None, Some(region)) => ReadPart::Region {
                mip: region.mip,
                layer: region.layer,
                corner: [region.x, region.y],
                extent: [region.width, region.height],
            },
            (None, None) => ReadPart::FIRST_LEVEL,
        };
        let most = device.watch.read_max_bytes();
        let limit = args.limit_bytes.map_or(most, |asked| asked.min(most));
        let what = read_of(&device, object, part, limit).map_err(|error| gpu_refusal(&error))?;
        result.bytes = read_tight(&device, what, deadline_of(&device))?;
        result.row_bytes = what.tight_row();
        Ok(JobStep::Done)
    }

    fn resource_read_prepare(
        _args: &ResourceReadArgs,
        _result: &mut ResourceReadResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        hand_the_device(ctx)
    }

    /// The format of the file `gpu.texture.export` writes.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.export_format", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) enum ExportFormat {
        /// A PNG file of eight bits per channel.
        #[default]
        Png,
    }

    /// The texels of a level `gpu.texture.export` writes.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.export_region", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ExportRegion {
        /// The left of the corner, in texels.
        pub(crate) x: u32,
        /// The top of the corner, in texels.
        pub(crate) y: u32,
        /// The width, in texels.
        pub(crate) width: u32,
        /// The height, in texels.
        pub(crate) height: u32,
    }

    /// The arguments of `gpu.texture.export`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.texture_export_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TextureExportArgs {
        /// The texture, as `gpu.resource.list` writes its handle.
        #[reflect(length(1..=HANDLE_ARG_MAX_BYTES))]
        pub(crate) handle: String,
        /// Where the file is written: `<root>:<path>`, or a path in the project.
        #[reflect(length(1..=PATH_ARG_MAX_BYTES))]
        pub(crate) path: String,
        /// The format of the file.
        pub(crate) format: ExportFormat,
        /// The level of detail written.
        pub(crate) mip: u32,
        /// The layer written.
        pub(crate) layer: u32,
        /// The texels written; the whole level when absent. The image of a view covers a corner of
        /// its texture, which keeps a margin (`render_graph.extent.headroom_permille`).
        pub(crate) region: Option<ExportRegion>,
    }

    /// What `gpu.texture.export` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.texture_exported", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TextureExported {
        /// The path written; empty in a dry run.
        pub(crate) path: String,
        /// The width of the image, in texels.
        pub(crate) width: u32,
        /// The height of the image, in texels.
        pub(crate) height: u32,
        /// The bytes of the file.
        pub(crate) bytes: u64,
        /// The hash of the content of the file.
        pub(crate) hash: String,
        /// The texels of a texture of half floats a channel of which was bounded between 0 and 1:
        /// what the image lost; 0 for the other formats.
        pub(crate) clamped: u64,
    }

    /// The scopes of a write at the path given: its class, and a person for a file of settings.
    fn texture_export_check(
        registry: &t3dd_command::Registry,
        args: &TextureExportArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        t3dd_command::write_waits_at(registry, t3dd_command::Effect::Persist, &args.path, grants)
    }

    /// Write a level of a texture, or a region of it, into a PNG file, once it is read back.
    ///
    /// A background job, never on a thread of the image: the texture checked (made with
    /// `copy_source`, of `rgba8_unorm`, `bgra8_unorm` or `rgba16_float`, its bytes at most
    /// `gpu.read.max_bytes`)
    /// before anything is made, its level copied off the image on the main queue, its value
    /// waited for at most `gpu.wait.max_ms`, its rows taken tight, then the file written; a
    /// file present at the path is kept in the common store of copies. The linear values of a
    /// texture of half floats are bounded between 0 and 1, counted in `clamped`, then encoded by
    /// the function of sRGB, without tone mapping.
    #[command(
        name = "gpu.texture.export",
        effect = persist,
        checked_by = texture_export_check,
        undone_by = t3dd_command::BACKUP_RESTORE,
        phase = background,
        scope = global,
        priority = background,
        requires(gpu),
        prepared_at_boundary = texture_export_prepare,
        example(args = "{\"handle\":\"texture:0v1\",\"path\":\"project:capture.png\"}"),
        example(args = "{\"handle\":\"texture:0v1\",\"path\":\"project:capture.png\",\"region\":{\"width\":4,\"height\":4}}"),
    )]
    pub(crate) fn gpu_texture_export(
        args: &TextureExportArgs,
        result: &mut TextureExported,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let path = export_path(&args.path)?;
        let device = device_of_job(ctx)?;
        let DeviceObject::Texture(texture) = named(&args.handle)? else {
            return Err(gpu_refusal(&GpuError::UsageMismatch {
                what: "an export of a resource that is not a texture",
            }));
        };
        let PngExported {
            path,
            width,
            height,
            bytes,
            hash,
            clamped,
        } = export_png(
            device,
            |device, until| texture_png(device, texture, export_part(args), until),
            &path,
            ctx,
        )?;
        *result = TextureExported {
            path,
            width,
            height,
            bytes,
            hash,
            clamped,
        };
        Ok(JobStep::Done)
    }

    /// The part of the texture `args` asks.
    pub(super) fn export_part(args: &TextureExportArgs) -> ReadPart {
        let (mip, layer) = (args.mip, args.layer);
        match &args.region {
            Some(region) => ReadPart::Region {
                mip,
                layer,
                corner: [region.x, region.y],
                extent: [region.width, region.height],
            },
            None => ReadPart::Whole { mip, layer },
        }
    }

    fn texture_export_prepare(
        args: &TextureExportArgs,
        _result: &mut TextureExported,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        export_path(&args.path)?;
        hand_the_device(ctx)
    }

    /// What `gpu.texture.export` would write: the path; the texture is read only by the call.
    #[plan]
    fn gpu_texture_export_plan(
        args: &TextureExportArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        super::png_export_plan(
            format_args!(
                "the level {} of the layer {} of {}",
                args.mip, args.layer, args.handle
            ),
            &args.path,
        )
    }
}

pub(crate) use set::SET;
#[cfg(test)]
pub(crate) use set::{GpuQueueWaitCommand, GpuResourceReadCommand, GpuTextureExportCommand};

#[cfg(test)]
pub(crate) use set::{QueueWaitResult, ResourceReadResult, TextureExported};

#[cfg(test)]
pub(crate) mod tests;

/// The public names of the commands that read the device of the module `gpu` back, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 3] = ["gpu.queue.wait", "gpu.resource.read", "gpu.texture.export"];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}
