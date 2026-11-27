//! Command pools, native batches, their commands and their submission (`docs/design/gpu.md`
//! §3.10, §3.11; F15, F16a, F16h, F16i, F16o, F18 of the audit: P37, P38, P40, P53 to P57, P67 to
//! P69, P72 to P75; the marks P173 and P174 of the `unsafe` of structure).
//!
//! - A [`CommandPool`] is owned by one worker: under Metal 4, its command allocator, reset only
//!   once nothing it holds is open or in flight (P38); under both paths, the native parts of one
//!   batch, taken by [`crate::device::BridgeDevice::open_batch`] and given back once the batch is
//!   submitted ([`CommandPool::recycle`]).
//! - A [`NativeBatch`] holds its command buffer, its open encoder, its epoch guard and the marks
//!   of the readback slots it writes. It is `Send` and not `Sync`: one worker encodes it, then the
//!   submission takes it (P69, P173).
//! - Each command checks its slots (alive, of this device, of their generation, in the batch's
//!   guard: P68), their uses and their ranges (P53 to P57) before its native call, and reads each
//!   object for that call alone (invariant 5 (b)).
//! - [`crate::device::BridgeDevice::submit`] takes the queue's token (P75), signals the value the
//!   boundary gives (P73), records it, then closes the guard (§3.12 point 3).

use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTL4CommandAllocator, MTL4CommandBuffer, MTL4CommandEncoder, MTL4CommandQueue,
    MTL4ComputeCommandEncoder, MTL4RenderPassDescriptor, MTLBlitCommandEncoder, MTLBuffer,
    MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLEvent,
    MTLLoadAction, MTLOrigin, MTLRenderPassColorAttachmentDescriptor, MTLRenderPassDescriptor,
    MTLSize, MTLStoreAction, MTLTexture,
};

use crate::BridgeError;
use crate::device::{BridgeDevice, DeviceId};
use crate::epoch::{BatchKind, EpochGuard, KeptObjects, KeptVerifyError};
use crate::memory::{
    BufferObject, BufferUsage, MemoryKind, NativeObject, TextureObject, TextureUsage,
};
use crate::queue::{NativeQueue, NativeWait, QueueObject};
use crate::readback::{ReadSlot, WriteMark};
use crate::table::NativeSlot;

/// Fixed (standard): the multiple of bytes the offsets and the sizes of a copy between buffers keep
/// (the copy commands of the blit encoder, on macOS; A12, not read word for word today, read by
/// `metal-L1`). Kept on every system, which costs nothing and is never refused by a device.
pub(crate) const COPY_ALIGNMENT: u64 = 4;

/// Fixed (standard): the colour attachment a clearing pass writes: the first, which every device has.
const CLEARED_ATTACHMENT: usize = 0;

/// Fixed (structure): the slice of a 2D texture of this lot, which has one.
const ONLY_SLICE: usize = 0;

/// Fixed (structure): the level of a 2D texture of this lot, which has one.
const ONLY_LEVEL: usize = 0;

/// Fixed (structure): the depth of a 2D texture, in texels.
const ONE_DEEP: usize = 1;

/// Fixed (format): the channels of a clearing colour: red, green, blue, alpha.
const COLOUR_CHANNELS: usize = 4;

/// A clearing colour: red, green, blue, alpha.
pub type ClearColour = [f64; COLOUR_CHANNELS];

/// The encoder open in a batch, if any: copies follow each other in one encoder.
#[derive(Debug)]
enum OpenEncoder {
    None,
    Copy4(Retained<ProtocolObject<dyn MTL4ComputeCommandEncoder>>),
    Copy3(Retained<ProtocolObject<dyn MTLBlitCommandEncoder>>),
}

/// The native parts of a batch: its command buffer, its open encoder, its pass descriptor.
#[derive(Debug)]
enum Parts {
    Metal4 {
        buffer: Retained<ProtocolObject<dyn MTL4CommandBuffer>>,
        pass: Retained<MTL4RenderPassDescriptor>,
        /// The pass's cleared attachment, its actions set once.
        attachment: Retained<MTLRenderPassColorAttachmentDescriptor>,
    },
    Metal3 {
        buffer: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
        pass: Retained<MTLRenderPassDescriptor>,
        /// The pass's cleared attachment, its actions set once.
        attachment: Retained<MTLRenderPassColorAttachmentDescriptor>,
    },
}

/// The native parts of one batch, moved between threads (P173).
#[derive(Debug)]
struct BatchNative {
    parts: Parts,
    encoder: OpenEncoder,
}

// SAFETY: P173 — "only one thread of the processor may access a command buffer at a time" (Metal
// programming guide, read): the command buffer, its pass descriptor and its open encoder are owned
// by one batch, which one worker encodes, then moves whole to the submission, or by one pool, which
// one worker owns. They move between threads; nothing shares them by reference, so no `Sync`.
unsafe impl Send for BatchNative {}

/// The command allocator of Metal 4 of one pool (P174).
#[derive(Debug)]
struct PoolAllocator(Retained<ProtocolObject<dyn MTL4CommandAllocator>>);

// SAFETY: P174 — not verified (Apple's rule on an allocator used from several threads is not
// read, `metal-pont-L1`): the allocator is owned by its pool, which one worker owns (`WorkerLocal`);
// it moves with the pool, and only the pool's owner calls it, at the opening of a batch. No `Sync`.
unsafe impl Send for PoolAllocator {}

/// The command pool of one worker, for batches of one native queue.
#[derive(Debug)]
pub struct CommandPool {
    device: DeviceId,
    queue: NativeQueue,
    allocator: Option<PoolAllocator>,
    /// The native parts of the next batch, while no batch of this pool is out.
    spare: Option<BatchNative>,
    /// The marks and the waits of the next batch, reserved at the pool's creation.
    marks: Vec<WriteMark>,
    waits: Vec<NativeWait>,
    marks_capacity: usize,
    waits_capacity: usize,
    /// The value the last batch of this pool signals, on its queue.
    last: Option<u64>,
    /// Whether a batch of this pool is out: opened, and neither given back nor thrown away. A
    /// batch thrown away on another thread lowers it.
    out: Arc<AtomicBool>,
}

impl CommandPool {
    /// The queue of the pool's batches.
    pub fn queue(&self) -> NativeQueue {
        self.queue
    }

    /// Gives back the parts of a batch once submitted: the pool can open the next batch once the
    /// GPU reached the value it signals.
    pub fn recycle(&mut self, spent: SpentBatch) -> Result<(), BridgeError> {
        if spent.device != self.device || spent.queue != self.queue {
            return Err(BridgeError::WrongDevice);
        }
        let SpentBatch {
            native,
            mut marks,
            mut waits,
            value,
            ..
        } = spent;
        marks.clear();
        waits.clear();
        self.spare = Some(native);
        self.marks = marks;
        self.waits = waits;
        self.last = Some(value);
        // The pool's owner alone raises it, and the batch's death or this call lowers it.
        self.out.store(false, Ordering::Release);
        Ok(())
    }
}

/// A batch being encoded: its native command buffer, its epoch guard, the marks of the readback
/// slots it writes and the waits it was opened with. `Send`, not `Sync` (P69):
///
/// ```compile_fail
/// fn shared<T: Sync>() {}
/// shared::<t3dd_metal_bridge::encode::NativeBatch>();
/// ```
#[derive(Debug)]
pub struct NativeBatch {
    device: DeviceId,
    queue: NativeQueue,
    guard: EpochGuard,
    native: Option<BatchNative>,
    marks: Vec<WriteMark>,
    waits: Vec<NativeWait>,
    /// The flag of its pool, lowered if the batch is thrown away.
    pool_out: Arc<AtomicBool>,
}

/// What a submission gives back: the value it signals, and the parts of the batch for its pool.
#[derive(Debug)]
pub struct Submitted {
    /// The value the queue's event reaches once the batch is done.
    pub value: u64,
    /// The parts of the batch, for [`CommandPool::recycle`].
    pub spent: SpentBatch,
}

/// The parts of a submitted batch, given back to its pool.
#[derive(Debug)]
pub struct SpentBatch {
    device: DeviceId,
    queue: NativeQueue,
    native: BatchNative,
    marks: Vec<WriteMark>,
    waits: Vec<NativeWait>,
    value: u64,
}

/// A submission refused before any native call: the batch is given back, untouched.
#[derive(Debug)]
pub struct SubmitRefused {
    /// Why.
    pub error: BridgeError,
    /// The batch, boxed on this refused path only.
    pub batch: Box<NativeBatch>,
}

/// A copy between two buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferCopy {
    /// The buffer read.
    pub source: NativeSlot,
    /// Where the copy starts in it.
    pub source_offset: u64,
    /// The buffer written.
    pub destination: NativeSlot,
    /// Where the copy starts in it.
    pub destination_offset: u64,
    /// How many bytes.
    pub bytes: u64,
}

/// A copy of rows of a buffer into a whole 2D texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferToTexture {
    /// The buffer read.
    pub source: NativeSlot,
    /// Where its first row starts.
    pub source_offset: u64,
    /// The bytes from one row to the next.
    pub bytes_per_row: u64,
    /// The texture written, whole.
    pub destination: NativeSlot,
}

/// What a readback copies into a readback slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadSource {
    /// A range of a buffer.
    Buffer {
        /// The buffer.
        buffer: NativeSlot,
        /// Where the range starts.
        offset: u64,
        /// How many bytes.
        bytes: u64,
    },
    /// A whole 2D texture, its rows packed one after the other.
    Texture {
        /// The texture.
        texture: NativeSlot,
    },
}

/// The range `offset .. offset + bytes` of a resource of `length` bytes, refused past it (P53).
#[inline]
fn range_inside(offset: u64, bytes: u64, length: u64) -> Result<(), BridgeError> {
    match offset.checked_add(bytes) {
        Some(end) if end <= length => Ok(()),
        _ => Err(BridgeError::OutOfBounds),
    }
}

#[inline]
fn aligned(value: u64) -> bool {
    value.is_multiple_of(COPY_ALIGNMENT)
}

#[inline]
fn to_native(value: u64) -> Result<usize, BridgeError> {
    usize::try_from(value).map_err(|_| BridgeError::OutOfBounds)
}

fn as_buffer(object: &NativeObject) -> Result<&BufferObject, BridgeError> {
    match object {
        NativeObject::Buffer(buffer) => Ok(buffer),
        _ => Err(BridgeError::UsageMismatch),
    }
}

fn as_texture(object: &NativeObject) -> Result<&TextureObject, BridgeError> {
    match object {
        NativeObject::Texture(texture) => Ok(texture),
        _ => Err(BridgeError::UsageMismatch),
    }
}

/// The size of a whole 2D texture, in the units of the copy commands.
fn texture_size(texture: &TextureObject) -> MTLSize {
    MTLSize {
        width: texture.width as usize,
        height: texture.height as usize,
        depth: ONE_DEEP,
    }
}

/// The bytes of the packed rows of a whole 2D texture, and of one row.
fn packed_bytes(texture: &TextureObject) -> Result<(u64, u64), BridgeError> {
    let row = u64::from(texture.width)
        .checked_mul(texture.format.texel_bytes())
        .ok_or(BridgeError::OutOfBounds)?;
    let all = row
        .checked_mul(u64::from(texture.height))
        .ok_or(BridgeError::OutOfBounds)?;
    Ok((all, row))
}

const ORIGIN: MTLOrigin = MTLOrigin { x: 0, y: 0, z: 0 };

impl BatchNative {
    /// Ends the open encoder, if any.
    fn end_encoder(&mut self) {
        match core::mem::replace(&mut self.encoder, OpenEncoder::None) {
            OpenEncoder::None => {}
            OpenEncoder::Copy4(encoder) => encoder.endEncoding(),
            OpenEncoder::Copy3(encoder) => encoder.endEncoding(),
        }
    }

    /// Opens a copy encoder, unless one is open: copies follow each other in it.
    fn copy_encoder(&mut self) -> Result<(), BridgeError> {
        if !matches!(self.encoder, OpenEncoder::None) {
            return Ok(());
        }
        self.encoder = match &self.parts {
            Parts::Metal4 { buffer, .. } => OpenEncoder::Copy4(
                buffer
                    .computeCommandEncoder()
                    .ok_or(BridgeError::NativeRefused)?,
            ),
            Parts::Metal3 { buffer, .. } => OpenEncoder::Copy3(
                buffer
                    .as_ref()
                    .and_then(|buffer| buffer.blitCommandEncoder())
                    .ok_or(BridgeError::NativeRefused)?,
            ),
        };
        Ok(())
    }

    /// Copies `bytes` bytes between two buffers, every precondition checked by the caller.
    fn copy_buffers(
        &mut self,
        source: &ProtocolObject<dyn MTLBuffer>,
        source_offset: usize,
        destination: &ProtocolObject<dyn MTLBuffer>,
        destination_offset: usize,
        bytes: usize,
    ) -> Result<(), BridgeError> {
        self.copy_encoder()?;
        match &self.encoder {
            OpenEncoder::Copy4(encoder) => {
                // SAFETY: P53 — both ranges are inside their buffers and aligned (checked by
                // `copy_buffer` and `read_back`); P55 — in one buffer they do not overlap; P56 —
                // the uses are present; P68 — both buffers are live slots of this device, read in
                // the batch's open guard, so alive until the GPU is done (invariant 1); the
                // hazards between commands are the engine's cuts (resources are not tracked).
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(
                        source,
                        source_offset,
                        destination,
                        destination_offset,
                        bytes,
                    );
                }
            }
            OpenEncoder::Copy3(encoder) => {
                // SAFETY: as above (P53, P55, P56, P68), on the blit encoder of Metal 3.
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(
                        source,
                        source_offset,
                        destination,
                        destination_offset,
                        bytes,
                    );
                }
            }
            OpenEncoder::None => return Err(BridgeError::NativeRefused),
        }
        Ok(())
    }

    /// Copies a whole 2D texture into packed rows of a buffer, every precondition checked by the
    /// caller.
    fn copy_texture_to_buffer(
        &mut self,
        texture: &TextureObject,
        destination: &ProtocolObject<dyn MTLBuffer>,
        destination_offset: usize,
        bytes_per_row: usize,
        bytes_per_image: usize,
    ) -> Result<(), BridgeError> {
        self.copy_encoder()?;
        let source: &ProtocolObject<dyn MTLTexture> = &texture.native.0;
        let size = texture_size(texture);
        match &self.encoder {
            OpenEncoder::Copy4(encoder) => {
                // SAFETY: P53 — the size is the texture's own, slice and level its only ones; the
                // destination range holds the packed rows (checked by `read_back`); P56 — the
                // texture has the use; P68 — the texture is a live slot read in the open guard,
                // the destination buffer the device's readback ring, alive with the device.
                unsafe {
                    encoder.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
                        source, ONLY_SLICE, ONLY_LEVEL, ORIGIN, size, destination,
                        destination_offset, bytes_per_row, bytes_per_image,
                    );
                }
            }
            OpenEncoder::Copy3(encoder) => {
                // SAFETY: as above (P53, P56, P68), on the blit encoder of Metal 3.
                unsafe {
                    encoder.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
                        source, ONLY_SLICE, ONLY_LEVEL, ORIGIN, size, destination,
                        destination_offset, bytes_per_row, bytes_per_image,
                    );
                }
            }
            OpenEncoder::None => return Err(BridgeError::NativeRefused),
        }
        Ok(())
    }

    /// Copies packed rows of a buffer into a whole 2D texture, every precondition checked by the
    /// caller.
    fn copy_buffer_to_texture(
        &mut self,
        source: &ProtocolObject<dyn MTLBuffer>,
        source_offset: usize,
        bytes_per_row: usize,
        bytes_per_image: usize,
        texture: &TextureObject,
    ) -> Result<(), BridgeError> {
        self.copy_encoder()?;
        let destination: &ProtocolObject<dyn MTLTexture> = &texture.native.0;
        let size = texture_size(texture);
        match &self.encoder {
            OpenEncoder::Copy4(encoder) => {
                // SAFETY: P53 — the source range holds every row of the texture at the given
                // pitch, and the size is the texture's own (checked by `copy_buffer_to_texture`);
                // P56 — the uses are present; P68 — both are live slots read in the open guard.
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                        source, source_offset, bytes_per_row, bytes_per_image, size,
                        destination, ONLY_SLICE, ONLY_LEVEL, ORIGIN,
                    );
                }
            }
            OpenEncoder::Copy3(encoder) => {
                // SAFETY: as above (P53, P56, P68), on the blit encoder of Metal 3.
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                        source, source_offset, bytes_per_row, bytes_per_image, size,
                        destination, ONLY_SLICE, ONLY_LEVEL, ORIGIN,
                    );
                }
            }
            OpenEncoder::None => return Err(BridgeError::NativeRefused),
        }
        Ok(())
    }

    /// A pass that clears `texture` to `color` and stores it (F16a, F16i): the pass is opened and
    /// ended at once.
    fn clear(&mut self, texture: &TextureObject, color: ClearColour) -> Result<(), BridgeError> {
        self.end_encoder();
        let [red, green, blue, alpha] = color;
        let target: &ProtocolObject<dyn MTLTexture> = &texture.native.0;
        let attachment = match &self.parts {
            Parts::Metal4 { attachment, .. } | Parts::Metal3 { attachment, .. } => attachment,
        };
        attachment.setTexture(Some(target));
        attachment.setClearColor(MTLClearColor {
            red,
            green,
            blue,
            alpha,
        });
        let encoder = match &self.parts {
            Parts::Metal4 { buffer, pass, .. } => buffer
                .renderCommandEncoderWithDescriptor(pass)
                .map(|encoder| encoder.endEncoding()),
            Parts::Metal3 { buffer, pass, .. } => buffer
                .as_ref()
                .and_then(|buffer| buffer.renderCommandEncoderWithDescriptor(pass))
                .map(|encoder| encoder.endEncoding()),
        };
        // The descriptor keeps no texture past the pass.
        attachment.setTexture(None);
        encoder.ok_or(BridgeError::NativeRefused)
    }
}

impl NativeBatch {
    /// The device of the batch.
    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// The queue the batch is submitted on.
    pub fn queue(&self) -> NativeQueue {
        self.queue
    }

    fn check(&self, device: &BridgeDevice) -> Result<(), BridgeError> {
        if device.id() == self.device {
            Ok(())
        } else {
            Err(BridgeError::WrongDevice)
        }
    }

    /// Notes the objects a kept form names, in this batch's guard (F17): `R` is read first, then
    /// each object is checked live. Off the image: it allocates the list once.
    pub fn keep_objects(
        &self,
        device: &BridgeDevice,
        objects: &[NativeSlot],
    ) -> Result<KeptObjects, BridgeError> {
        self.check(device)?;
        KeptObjects::new(&self.guard, device.table(), objects)
    }

    /// Checks a kept form before this batch executes it again (F17 `verify`; P71, P78): in this
    /// batch's open guard, so in an open epoch, which the type holds.
    pub fn verify_kept(
        &self,
        device: &BridgeDevice,
        kept: &KeptObjects,
    ) -> Result<(), KeptVerifyError> {
        if self.check(device).is_err() {
            return Err(KeptVerifyError::WrongDevice);
        }
        kept.verify(&self.guard, device.table())
    }

    /// Clears the texture of `target` to `color` (F16a, F16i; P40, P57): a live texture of this
    /// device, a colour render target. One read of the table, held for the pass.
    pub fn clear(
        &mut self,
        device: &BridgeDevice,
        target: NativeSlot,
        color: ClearColour,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let read = device.table().read(&self.guard, target)?;
        let texture = as_texture(&read)?;
        if !texture.usage.contains(TextureUsage::RENDER_TARGET) || texture.format.is_depth() {
            return Err(BridgeError::UsageMismatch);
        }
        let native = self.native.as_mut().ok_or(BridgeError::NativeRefused)?;
        native.clear(texture, color)
    }

    /// Copies between two buffers (F16h; P53 to P56): both live, of this device, with the uses,
    /// the ranges inside them and aligned, disjoint in one buffer, the destination never memory
    /// the processor writes for upload. Two reads of the table, held for the native call.
    pub fn copy_buffer(
        &mut self,
        device: &BridgeDevice,
        copy: &BufferCopy,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let table = device.table();
        let source = table.read(&self.guard, copy.source)?;
        let destination = table.read(&self.guard, copy.destination)?;
        let (source, destination) = (as_buffer(&source)?, as_buffer(&destination)?);
        if !source.usage.contains(BufferUsage::COPY_SOURCE)
            || !destination.usage.contains(BufferUsage::COPY_DESTINATION)
            || destination.kind == MemoryKind::Upload
        {
            return Err(BridgeError::UsageMismatch);
        }
        range_inside(copy.source_offset, copy.bytes, source.bytes)?;
        range_inside(copy.destination_offset, copy.bytes, destination.bytes)?;
        let all_aligned =
            aligned(copy.source_offset) && aligned(copy.destination_offset) && aligned(copy.bytes);
        if copy.bytes == 0 || !all_aligned {
            return Err(BridgeError::OutOfBounds);
        }
        let same = copy.source == copy.destination;
        let apart = copy.source_offset + copy.bytes <= copy.destination_offset
            || copy.destination_offset + copy.bytes <= copy.source_offset;
        if same && !apart {
            return Err(BridgeError::OutOfBounds);
        }
        let (from, to, bytes) = (
            to_native(copy.source_offset)?,
            to_native(copy.destination_offset)?,
            to_native(copy.bytes)?,
        );
        let native = self.native.as_mut().ok_or(BridgeError::NativeRefused)?;
        native.copy_buffers(&source.native.0, from, &destination.native.0, to, bytes)
    }

    /// Copies packed rows of a buffer into a whole 2D texture (F16h; P53, P56): the rows at least
    /// as long as the texture's, a multiple of a texel, every row inside the buffer; the texture
    /// not a depth one. Two reads of the table.
    pub fn copy_buffer_to_texture(
        &mut self,
        device: &BridgeDevice,
        copy: &BufferToTexture,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let table = device.table();
        let source = table.read(&self.guard, copy.source)?;
        let destination = table.read(&self.guard, copy.destination)?;
        let (source, texture) = (as_buffer(&source)?, as_texture(&destination)?);
        if !source.usage.contains(BufferUsage::COPY_SOURCE)
            || !texture.usage.contains(TextureUsage::COPY_DESTINATION)
            || texture.format.is_depth()
        {
            return Err(BridgeError::UsageMismatch);
        }
        let (_, row) = packed_bytes(texture)?;
        let texel = texture.format.texel_bytes();
        if copy.bytes_per_row < row || !copy.bytes_per_row.is_multiple_of(texel) {
            return Err(BridgeError::OutOfBounds);
        }
        let image = copy
            .bytes_per_row
            .checked_mul(u64::from(texture.height))
            .ok_or(BridgeError::OutOfBounds)?;
        range_inside(copy.source_offset, image, source.bytes)?;
        if !aligned(copy.source_offset) {
            return Err(BridgeError::OutOfBounds);
        }
        let (offset, pitch, image) = (
            to_native(copy.source_offset)?,
            to_native(copy.bytes_per_row)?,
            to_native(image)?,
        );
        let native = self.native.as_mut().ok_or(BridgeError::NativeRefused)?;
        native.copy_buffer_to_texture(&source.native.0, offset, pitch, image, texture)
    }

    /// Copies into the readback slot `slot` (F16o; P67): marks the slot written by this batch
    /// first (`Free → Writing`, refused while it is borrowed or written), then encodes the copy,
    /// the range inside the slot. The mark is kept by the batch: the submission turns it into
    /// `Written`, a batch thrown away frees the slot.
    pub fn read_back(
        &mut self,
        device: &BridgeDevice,
        from: ReadSource,
        slot: ReadSlot,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        if self.marks.len() == self.marks.capacity() {
            return Err(BridgeError::ReadbackMarksFull);
        }
        let ring = device.readback_slots();
        let (offset, room) = ring.range_of(slot)?;
        let table = device.table();
        match from {
            ReadSource::Buffer {
                buffer,
                offset: from_offset,
                bytes,
            } => {
                let read = table.read(&self.guard, buffer)?;
                let source = as_buffer(&read)?;
                if !source.usage.contains(BufferUsage::COPY_SOURCE) {
                    return Err(BridgeError::UsageMismatch);
                }
                range_inside(from_offset, bytes, source.bytes)?;
                if bytes == 0 || bytes > room || !aligned(from_offset) || !aligned(bytes) {
                    return Err(BridgeError::OutOfBounds);
                }
                let mark = device.readback_slots().begin_write(slot, device)?;
                let (from_offset, to_offset, bytes) = (
                    to_native(from_offset)?,
                    to_native(offset)?,
                    to_native(bytes)?,
                );
                let native = self.native.as_mut().ok_or(BridgeError::NativeRefused)?;
                native.copy_buffers(
                    &source.native.0,
                    from_offset,
                    ring.buffer()?,
                    to_offset,
                    bytes,
                )?;
                self.marks.push(mark);
            }
            ReadSource::Texture { texture } => {
                let read = table.read(&self.guard, texture)?;
                let source = as_texture(&read)?;
                if !source.usage.contains(TextureUsage::COPY_SOURCE) || source.format.is_depth() {
                    return Err(BridgeError::UsageMismatch);
                }
                let (all, row) = packed_bytes(source)?;
                if all > room {
                    return Err(BridgeError::OutOfBounds);
                }
                let mark = device.readback_slots().begin_write(slot, device)?;
                let (to_offset, row, all) = (to_native(offset)?, to_native(row)?, to_native(all)?);
                let native = self.native.as_mut().ok_or(BridgeError::NativeRefused)?;
                native.copy_texture_to_buffer(source, ring.buffer()?, to_offset, row, all)?;
                self.marks.push(mark);
            }
        }
        Ok(())
    }
}

impl Drop for NativeBatch {
    /// A batch thrown away: its encoder and its command buffer are ended, never submitted; its
    /// marks free their slots; its guard closes.
    fn drop(&mut self) {
        if let Some(native) = self.native.as_mut() {
            native.end_encoder();
            if let Parts::Metal4 { buffer, .. } = &native.parts {
                buffer.endCommandBuffer();
            }
            // Never submitted: the pool may open its next batch, with new parts. `Release`:
            // the end of the command buffer happens before the pool's next opening.
            self.pool_out.store(false, Ordering::Release);
        }
    }
}

impl BridgeDevice {
    /// A command pool for batches of `queue` (F15): under Metal 4, its own command allocator.
    /// Its marks and waits are reserved here, `marks` and `waits` per batch. Off the image.
    pub fn create_pool(
        &self,
        queue: NativeQueue,
        marks: usize,
        waits: usize,
    ) -> Result<CommandPool, BridgeError> {
        self.timelines().queue(queue.index())?;
        let allocator = match self.queue_object(queue)? {
            QueueObject::Metal4(_) => Some(PoolAllocator(
                self.native()
                    .newCommandAllocator()
                    .ok_or(BridgeError::NativeRefused)?,
            )),
            QueueObject::Metal3(_) => None,
        };
        Ok(CommandPool {
            device: self.id(),
            queue,
            allocator,
            spare: None,
            marks: Vec::with_capacity(marks),
            waits: Vec::with_capacity(waits),
            marks_capacity: marks,
            waits_capacity: waits,
            last: None,
            out: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Opens a batch in `pool` (F15): refused while a batch of the pool is out, or while the GPU
    /// has not reached the last one it submitted (P38: the allocator is reset only then; the
    /// worker takes a spare pool instead, without waiting). `waits` are the values of other
    /// queues the batch waits for, each already submitted (P74), at most the pool's reserve.
    ///
    /// Cost on the path of an image: the guard's three atomic operations; under Metal 4, the
    /// allocator's reset and the command buffer's begin, two messages; under Metal 3, the new
    /// command buffer, one message, and one per wait.
    pub fn open_batch(
        &self,
        pool: &mut CommandPool,
        kind: BatchKind,
        waits: &[NativeWait],
    ) -> Result<NativeBatch, BridgeError> {
        if pool.device != self.id() {
            return Err(BridgeError::WrongDevice);
        }
        // `Acquire`: pairs with the `Release` of a batch thrown away on another thread.
        if pool.out.load(Ordering::Acquire) {
            return Err(BridgeError::PoolBusy);
        }
        if let Some(last) = pool.last
            && self.completed(pool.queue) < last
        {
            return Err(BridgeError::PoolBusy);
        }
        if waits.len() > pool.waits_capacity {
            return Err(BridgeError::WaitsFull);
        }
        // After a batch thrown away, its reserves went with it: made again, once.
        if pool.marks.capacity() < pool.marks_capacity {
            pool.marks = Vec::with_capacity(pool.marks_capacity);
        }
        if pool.waits.capacity() < pool.waits_capacity {
            pool.waits = Vec::with_capacity(pool.waits_capacity);
        }
        for &wait in waits {
            self.timelines().check_wait(wait)?;
        }
        let native = match pool.spare.take() {
            Some(native) => native,
            None => self.new_batch_parts(pool.queue)?,
        };
        let mut native = native;
        match (&mut native.parts, self.queue_object(pool.queue)?) {
            (Parts::Metal4 { buffer, .. }, QueueObject::Metal4(_)) => {
                let allocator = pool.allocator.as_ref().ok_or(BridgeError::NativeRefused)?;
                // Nothing the allocator holds is open or in flight: no batch of the pool is out,
                // and the GPU reached the last one (P38).
                allocator.0.reset();
                buffer.beginCommandBufferWithAllocator(&allocator.0);
            }
            (Parts::Metal3 { buffer, .. }, QueueObject::Metal3(queue)) => {
                let made = queue
                    .commandBufferWithUnretainedReferences()
                    .ok_or(BridgeError::NativeRefused)?;
                for wait in waits {
                    let event = self
                        .events()
                        .event(wait.queue)
                        .ok_or(BridgeError::UnknownQueue)?;
                    made.encodeWaitForEvent_value(ProtocolObject::from_ref(event), wait.value);
                }
                *buffer = Some(made);
            }
            _ => return Err(BridgeError::NativeRefused),
        }
        let mut batch_waits = core::mem::take(&mut pool.waits);
        batch_waits.extend_from_slice(waits);
        pool.out.store(true, Ordering::Relaxed);
        Ok(NativeBatch {
            device: self.id(),
            queue: pool.queue,
            guard: self.epochs().open(kind),
            native: Some(native),
            marks: core::mem::take(&mut pool.marks),
            waits: batch_waits,
            pool_out: Arc::clone(&pool.out),
        })
    }

    /// The native parts of a batch, made once per pool (or again after a batch was thrown away).
    fn new_batch_parts(&self, queue: NativeQueue) -> Result<BatchNative, BridgeError> {
        let parts = match self.queue_object(queue)? {
            QueueObject::Metal4(_) => {
                let pass = MTL4RenderPassDescriptor::new();
                // SAFETY: P40 — the first colour attachment exists on every device: the index is
                // inside the array.
                let attachment = unsafe {
                    pass.colorAttachments()
                        .objectAtIndexedSubscript(CLEARED_ATTACHMENT)
                };
                Parts::Metal4 {
                    buffer: self
                        .native()
                        .newCommandBuffer()
                        .ok_or(BridgeError::NativeRefused)?,
                    attachment: clearing(attachment),
                    pass,
                }
            }
            QueueObject::Metal3(_) => {
                let pass = MTLRenderPassDescriptor::new();
                // SAFETY: P40 — the first colour attachment exists on every device.
                let attachment = unsafe {
                    pass.colorAttachments()
                        .objectAtIndexedSubscript(CLEARED_ATTACHMENT)
                };
                Parts::Metal3 {
                    buffer: None,
                    attachment: clearing(attachment),
                    pass,
                }
            }
        };
        Ok(BatchNative {
            parts,
            encoder: OpenEncoder::None,
        })
    }

    /// Submits `batch` on its queue (F18; P72 to P75): takes the queue's token, refused while
    /// another submitter holds it; ends the batch; makes the queue wait the batch's waits (Metal
    /// 4), commits, signals the value the boundary gives and records it; turns the batch's marks
    /// into `Written`; closes its guard, after the value is recorded. The batch is consumed (P72:
    /// submitted once).
    ///
    /// Cost on the path of an image: one swap of the token, and under Metal 4 one message per
    /// wait, the end of the command buffer, one commit and one signal; under Metal 3, the signal
    /// encoded and one commit; one store of the value, one swap per mark, the guard's closing.
    pub fn submit(&self, mut batch: NativeBatch) -> Result<Submitted, SubmitRefused> {
        if batch.device != self.id() {
            return Err(SubmitRefused {
                error: BridgeError::WrongDevice,
                batch: Box::new(batch),
            });
        }
        let queue = batch.queue;
        let (object, event) = match (self.queue_object(queue), self.events().event(queue)) {
            (Ok(object), Some(event)) => (object, event),
            _ => {
                return Err(SubmitRefused {
                    error: BridgeError::UnknownQueue,
                    batch: Box::new(batch),
                });
            }
        };
        let mut token = match self.timelines().take_token(queue) {
            Ok(token) => token,
            Err(error) => {
                return Err(SubmitRefused {
                    error,
                    batch: Box::new(batch),
                });
            }
        };
        let Some(mut native) = batch.native.take() else {
            return Err(SubmitRefused {
                error: BridgeError::NativeRefused,
                batch: Box::new(batch),
            });
        };
        native.end_encoder();
        let event: &ProtocolObject<dyn MTLEvent> = ProtocolObject::from_ref(event);
        let value = token.next_value();
        match (&native.parts, object) {
            (Parts::Metal4 { buffer, .. }, QueueObject::Metal4(queue)) => {
                for wait in &batch.waits {
                    if let Some(other) = self.events().event(wait.queue) {
                        queue.waitForEvent_value(ProtocolObject::from_ref(other), wait.value);
                    }
                }
                buffer.endCommandBuffer();
                commit_one(queue, buffer);
                queue.signalEvent_value(event, value.value());
            }
            (
                Parts::Metal3 {
                    buffer: Some(buffer),
                    ..
                },
                QueueObject::Metal3(_),
            ) => {
                buffer.encodeSignalEvent_value(event, value.value());
                buffer.commit();
            }
            _ => {
                batch.native = Some(native);
                return Err(SubmitRefused {
                    error: BridgeError::NativeRefused,
                    batch: Box::new(batch),
                });
            }
        }
        let signalled = value.value();
        token.record(value);
        drop(token);
        if let Parts::Metal3 { buffer, .. } = &mut native.parts {
            *buffer = None;
        }
        let mut marks = core::mem::take(&mut batch.marks);
        for mark in marks.drain(..) {
            mark.submitted(queue, signalled);
        }
        let waits = core::mem::take(&mut batch.waits);
        // The guard closes with the batch, after the value is recorded (§3.12 point 3).
        drop(batch);
        Ok(Submitted {
            value: signalled,
            spent: SpentBatch {
                device: self.id(),
                queue,
                native,
                marks,
                waits,
                value: signalled,
            },
        })
    }
}

/// The attachment of a clearing pass: cleared at its load, stored at its end, set once.
fn clearing(
    attachment: Retained<MTLRenderPassColorAttachmentDescriptor>,
) -> Retained<MTLRenderPassColorAttachmentDescriptor> {
    attachment.setLoadAction(MTLLoadAction::Clear);
    attachment.setStoreAction(MTLStoreAction::Store);
    attachment
}

/// Commits one command buffer of Metal 4 on its queue.
fn commit_one(
    queue: &ProtocolObject<dyn MTL4CommandQueue>,
    buffer: &ProtocolObject<dyn MTL4CommandBuffer>,
) {
    let mut buffers = [NonNull::from(buffer)];
    let count = buffers.len();
    // SAFETY: P72 — the command buffer is ended, of this device, and committed once: its batch
    // is consumed by `submit`; the pointer is to an array of `count` command buffers, alive for
    // the call (the batch holds the buffer); P75 — the caller holds the queue's token.
    unsafe { queue.commit_count(NonNull::from(&mut buffers).cast(), count) };
}
