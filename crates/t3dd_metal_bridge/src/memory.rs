//! The memory of the device: buffers, textures, heaps and placement, views and their cases in the
//! table of resources (`docs/design/gpu.md` §3.7, §3.8; P7 to P17 of the audit; the marks P171
//! and P172 of the `unsafe` of structure).
//!
//! **What a worker may do with a resource.** Metal lets an object be used from several threads
//! *without being changed*; no page read today says it (P171, not verified): the
//! boundary keeps to that. From the workers, only messages that change nothing are sent to a
//! resource held by the table (passed as an argument, its address or its length read). No
//! message that changes one is sent once it is published: there is none today, and a later
//! one would be refused by its name (`gpu.object_shared`) unless the object is not shared
//! (`Arc::get_mut` before the publication, `Arc::try_unwrap` after the retirement).
//!
//! **What a heap is.** Never in the table, never named by a batch: residency is set by heap, in
//! one residency set. A heap passes from hand to hand, one thread at a time (P172): made by
//! [`crate::device::BridgeDevice::create_heap`], made resident by the service point
//! ([`crate::residency::ServicePoint::make_resident`]), then placed in by its one
//! [`HeapCreator`], and given back to the service point for its release.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, TrySendError};

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLAllocation, MTLBuffer, MTLCPUCacheMode, MTLDevice, MTLHazardTrackingMode, MTLHeap,
    MTLHeapDescriptor, MTLHeapType, MTLPixelFormat, MTLResourceOptions, MTLStorageMode, MTLTexture,
    MTLTextureDescriptor, MTLTextureType, MTLTextureUsage,
};

use crate::access::AccessLease;
use crate::argument_table::Binding;
use crate::device::{BridgeDevice, ObjectKind};
use crate::pipeline::PUSH_DATA_MOST_BYTES;
use crate::residency::ServiceHome;
use crate::table::{NativeSlot, NativeTable, ViewWait};
use crate::{BridgeError, keep_forever};

/// Fixed (format): the bytes of one case of the table of resources: the identifier of a texture
/// (`MTLResourceID`) or the address of a buffer (`MTLGPUAddress`), 64 bits each.
pub(crate) const CASE_BYTES: usize = size_of::<u64>();

/// Fixed (structure): the side, in texels, of the neutral texture whose identifier an empty case
/// holds: the smallest texture there is.
const NEUTRAL_TEXTURE_SIDE: u32 = 1;

/// Fixed (structure): the native objects a table of resources keeps: its buffer, its neutral
/// texture, its neutral buffer, its block of push data of zeros, its block of samplers of zeros.
const KEPT_BY_A_BIND_TABLE: usize = 5;

/// Fixed (structure): the cases of samplers a pass binds as zeros until the table of the samplers
/// exists (amendment 65 line 4 (e)): the fewest cases of that table, the lower bound of
/// `gpu.table.sampler_slots` (`t3dd_gpu::SAMPLER_SLOTS_LOWEST`, held equal to it by an assertion
/// at compilation in `t3dd_gpu_metal`), so that a shader that reads within the smallest table
/// reads within this block.
pub const SAMPLER_CASES_LEAST: u32 = 16;

/// Fixed (format): the case that says "none": the end of the stack of the cases waiting for
/// residency. The cases of a table stay below it.
const NO_CASE: u32 = u32::MAX;

/// The kind of memory of a resource (`docs/design/gpu.md` §3.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryKind {
    /// Read by the GPU, the fastest: private to the GPU.
    Device,
    /// Written by the processor, read by the GPU: shared, write-combined.
    Upload,
    /// Written by the GPU, read by the processor: shared, cached. Only the readback slots of the
    /// boundary have it: a buffer of this kind is made by the boundary alone.
    Readback,
    /// Memory of the GPU the processor writes directly: shared, on a unified memory.
    DeviceVisible,
}

impl MemoryKind {
    /// Whether the processor sees this memory: no shader may write it (invariant 2).
    #[inline]
    pub(crate) fn visible_to_processor(self) -> bool {
        !matches!(self, Self::Device)
    }

    fn storage_mode(self) -> MTLStorageMode {
        match self {
            Self::Device => MTLStorageMode::Private,
            Self::Upload | Self::Readback | Self::DeviceVisible => MTLStorageMode::Shared,
        }
    }

    fn cache_mode(self) -> MTLCPUCacheMode {
        match self {
            Self::Upload | Self::DeviceVisible => MTLCPUCacheMode::WriteCombined,
            Self::Device | Self::Readback => MTLCPUCacheMode::DefaultCache,
        }
    }

    /// The options of a resource of this kind. No resource is tracked by the driver: the order
    /// between two commands that touch it is the engine's, by the cuts of §3.9 (EX-15) the caller
    /// gives a batch (F16j, P139).
    pub(crate) fn options(self) -> MTLResourceOptions {
        let storage = match self.storage_mode() {
            MTLStorageMode::Private => MTLResourceOptions::StorageModePrivate,
            _ => MTLResourceOptions::StorageModeShared,
        };
        let cache = match self.cache_mode() {
            MTLCPUCacheMode::WriteCombined => MTLResourceOptions::CPUCacheModeWriteCombined,
            _ => MTLResourceOptions::CPUCacheModeDefaultCache,
        };
        storage | cache | MTLResourceOptions::HazardTrackingModeUntracked
    }
}

/// What a buffer is used for, compared with each use in a command (class: kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BufferUsage(u32);

impl BufferUsage {
    /// The source of a copy.
    pub const COPY_SOURCE: Self = Self(1);
    /// The destination of a copy.
    pub const COPY_DESTINATION: Self = Self(1 << 1);
    /// Read by a shader, through its case in the table.
    pub const SHADER_READ: Self = Self(1 << 2);
    /// Written by a shader, through its case in the table.
    pub const SHADER_WRITE: Self = Self(1 << 3);
    /// The arguments of an indirect draw or dispatch, read by the GPU (P214; `docs/design/gpu.md`
    /// amendment 62 line 5 (b)): Metal has no use of a buffer, so the boundary translates it into
    /// nothing; it compares it.
    pub const INDIRECT: Self = Self(1 << 4);

    /// Both sets of uses.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every use of `other` is in this set.
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// What a texture is used for, compared with each use in a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextureUsage(u32);

impl TextureUsage {
    /// The source of a copy.
    pub const COPY_SOURCE: Self = Self(1);
    /// The destination of a copy.
    pub const COPY_DESTINATION: Self = Self(1 << 1);
    /// Read by a shader.
    pub const SHADER_READ: Self = Self(1 << 2);
    /// Written by a shader.
    pub const SHADER_WRITE: Self = Self(1 << 3);
    /// A target of a render pass.
    pub const RENDER_TARGET: Self = Self(1 << 4);

    /// Both sets of uses.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every use of `other` is in this set.
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    fn native(self) -> MTLTextureUsage {
        let mut usage = MTLTextureUsage::empty();
        if self.contains(Self::SHADER_READ) {
            usage |= MTLTextureUsage::ShaderRead;
        }
        if self.contains(Self::SHADER_WRITE) {
            usage |= MTLTextureUsage::ShaderWrite;
        }
        if self.contains(Self::RENDER_TARGET) {
            usage |= MTLTextureUsage::RenderTarget;
        }
        usage
    }
}

/// Fixed (format): the channels of a format named `RGBA` or `BGRA`.
const FOUR_CHANNELS: usize = 4;

/// Fixed (format): the channels of a format of one channel (`R`, depth).
const ONE_CHANNEL: usize = 1;

/// The formats of textures the boundary takes; any other is refused before any native call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureFormat {
    /// Four channels of 8 bits, normalized.
    Rgba8Unorm,
    /// Four channels of 8 bits, normalized, in the order of the presentation layer.
    Bgra8Unorm,
    /// Four channels of 16-bit floats.
    Rgba16Float,
    /// Four channels of 32-bit floats.
    Rgba32Float,
    /// One channel of a 32-bit float.
    R32Float,
    /// Depth, a 32-bit float.
    Depth32Float,
}

impl TextureFormat {
    /// Fixed (structure): every format admitted, the variants of this type.
    const ALL: [Self; 6] = [
        Self::Rgba8Unorm,
        Self::Bgra8Unorm,
        Self::Rgba16Float,
        Self::Rgba32Float,
        Self::R32Float,
        Self::Depth32Float,
    ];

    /// The bytes of the largest pixel of the formats admitted.
    pub(crate) const LARGEST_TEXEL: u64 = {
        let mut largest = 0;
        let mut index = 0;
        while index < Self::ALL.len() {
            let bytes = Self::ALL[index].texel_bytes();
            if bytes > largest {
                largest = bytes;
            }
            index += 1;
        }
        largest
    };

    /// The least common multiple of `bytes` and of the bytes of a texel of every format admitted:
    /// an offset that is a multiple of it is a multiple of `bytes` and suits a copy from a buffer
    /// to a texture of any format. No power of two is assumed. `bytes` is not zero.
    pub(crate) const fn texel_multiple(bytes: u64) -> u64 {
        /// The greatest common divisor of `a` and `b`, by Euclid's algorithm.
        const fn divisor(mut a: u64, mut b: u64) -> u64 {
            while b != 0 {
                let rest = a % b;
                a = b;
                b = rest;
            }
            a
        }
        let mut multiple = bytes;
        let mut index = 0;
        while index < Self::ALL.len() {
            let texel = Self::ALL[index].texel_bytes();
            multiple = multiple / divisor(multiple, texel) * texel;
            index += 1;
        }
        multiple
    }

    /// Whether the bytes of a texel of every format admitted divide `bytes`: an offset that is a
    /// multiple of `bytes` suits a copy from a buffer to a texture of any format.
    pub(crate) const fn every_texel_divides(bytes: u64) -> bool {
        let mut index = 0;
        while index < Self::ALL.len() {
            if !bytes.is_multiple_of(Self::ALL[index].texel_bytes()) {
                return false;
            }
            index += 1;
        }
        true
    }

    /// The bytes of one texel (each format's definition).
    pub(crate) const fn texel_bytes(self) -> u64 {
        const fn bytes_of<T>(channels: usize) -> u64 {
            (size_of::<T>() * channels) as u64
        }
        match self {
            Self::Rgba8Unorm | Self::Bgra8Unorm => bytes_of::<u8>(FOUR_CHANNELS),
            Self::Rgba16Float => bytes_of::<u16>(FOUR_CHANNELS),
            Self::Rgba32Float => bytes_of::<f32>(FOUR_CHANNELS),
            Self::R32Float | Self::Depth32Float => bytes_of::<f32>(ONE_CHANNEL),
        }
    }

    /// Whether the format is a depth format.
    pub(crate) fn is_depth(self) -> bool {
        matches!(self, Self::Depth32Float)
    }

    pub(crate) fn native(self) -> MTLPixelFormat {
        match self {
            Self::Rgba8Unorm => MTLPixelFormat::RGBA8Unorm,
            Self::Bgra8Unorm => MTLPixelFormat::BGRA8Unorm,
            Self::Rgba16Float => MTLPixelFormat::RGBA16Float,
            Self::Rgba32Float => MTLPixelFormat::RGBA32Float,
            Self::R32Float => MTLPixelFormat::R32Float,
            Self::Depth32Float => MTLPixelFormat::Depth32Float,
        }
    }
}

/// The description of a buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferDesc {
    /// Its length, in bytes; not zero, at most what the device takes.
    pub bytes: u64,
    /// Its kind of memory.
    pub kind: MemoryKind,
    /// Its uses.
    pub usage: BufferUsage,
    /// The mark of an upload ring (F6; invariant 2, P17, P30): the processor writes the buffer by
    /// slices, so the GPU never does, whatever its kind. Only the upload ring of the engine sets
    /// it. A marked buffer is of a kind the processor sees (`Upload` or `DeviceVisible`, else
    /// `gpu.invalid_description`), and is refused at its creation if it asks a use the GPU writes
    /// by (the destination of a copy, a write by a shader: `gpu.usage_mismatch`).
    pub upload_ring: bool,
}

/// The description of a 2D texture: one level, one layer, one sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureDesc {
    /// Its width in texels; not zero, at most what the device takes.
    pub width: u32,
    /// Its height in texels; not zero, at most what the device takes.
    pub height: u32,
    /// Its format.
    pub format: TextureFormat,
    /// Its uses.
    pub usage: TextureUsage,
    /// Its kind of memory.
    pub kind: MemoryKind,
}

/// The description of a heap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeapDesc {
    /// Its size, in bytes; not zero.
    pub bytes: u64,
    /// The kind of memory of every resource placed in it.
    pub kind: MemoryKind,
}

/// The description of a view: the resource it names, the case of the table it is written in,
/// and whether a shader may write through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewDesc {
    /// The buffer or the texture.
    pub resource: NativeSlot,
    /// The case of the table of resources.
    pub case: u32,
    /// Whether a shader writes through the view: refused on memory the processor sees (P17).
    pub writable: bool,
}

/// A buffer of Metal held by the table, or by the device.
///
/// P171 (not verified: no page of Apple read today says the rule): Metal lets a resource be used
/// from several threads without being changed. The boundary sends it, from any thread, only
/// messages that change nothing (its length, its address, its contents pointer, the buffer as an
/// argument); a message that changes it would be sent only while it is not shared.
#[derive(Debug)]
pub(crate) struct SharedBuffer(pub(crate) Retained<ProtocolObject<dyn MTLBuffer>>);

// SAFETY: P171 — not verified (Apple's rule on a resource used from several threads is not read):
// the mark covers every buffer the boundary holds: those of the table of the native objects, the
// buffer of the readback slots, the buffer of the cases and the neutral buffer of the table of
// resources, the buffer an upload ring holds alive (its memory is written through the pointer of
// P190). Each moves to another thread only as an object used there without being changed (the
// rule above); `objc2-metal` leaves the mark to the caller.
unsafe impl Send for SharedBuffer {}
// SAFETY: P171 — the same buffers: several threads hold one at once only to pass it to native
// calls and to read its length and its addresses, none of which changes the object.
unsafe impl Sync for SharedBuffer {}

/// A texture of Metal held by the table, or by the device. P171, as [`SharedBuffer`].
#[derive(Debug)]
pub(crate) struct SharedTexture(pub(crate) Retained<ProtocolObject<dyn MTLTexture>>);

// SAFETY: P171 — not verified, as for `SharedBuffer`: the mark covers every texture the boundary
// holds: those of the table of the native objects (the textures of the layers its surfaces
// inscribe among them), the views of textures, the neutral texture of the table of resources, the
// textures a surface keeps to know its inscriptions again. Each moves to another thread only as an
// object used there without being changed (its identifier, its size read; passed as an argument;
// its address compared).
unsafe impl Send for SharedTexture {}
// SAFETY: P171 — the same textures: several threads hold one at once only for messages that
// change nothing.
unsafe impl Sync for SharedTexture {}

/// A heap of Metal, held by one thread at a time (P172).
#[derive(Debug)]
pub(crate) struct OwnedHeap(pub(crate) Retained<ProtocolObject<dyn MTLHeap>>);

// SAFETY: P172 — the heap passes from hand to hand by moves: its maker, the service point that
// makes it resident, its one `HeapCreator`, the service point that releases it. Two threads never
// hold it at once, so no `Sync`; Apple's rule on a heap used from several threads is not read
// (not verified), and the boundary never does it.
unsafe impl Send for OwnedHeap {}

impl OwnedHeap {
    /// The allocation of the heap, for the residency set.
    pub(crate) fn allocation(&self) -> &ProtocolObject<dyn MTLAllocation> {
        ProtocolObject::from_ref(&*self.0)
    }
}

/// A buffer, with what the boundary checks against at each use.
#[derive(Debug)]
pub(crate) struct BufferObject {
    pub(crate) native: SharedBuffer,
    /// Its address on the GPU, read once at its making: fixed for its life.
    pub(crate) gpu_address: u64,
    pub(crate) bytes: u64,
    pub(crate) kind: MemoryKind,
    pub(crate) usage: BufferUsage,
    /// Placed in a heap: its residency is the heap's.
    pub(crate) placed: bool,
    /// Its record of the check of the declared accesses, when the check is reserved and the
    /// caller made it (§3.9): given back with it.
    pub(crate) access: Option<AccessLease>,
}

impl BufferObject {
    /// The same buffer, holding the record `access`.
    pub(crate) fn with_access(self, access: Option<AccessLease>) -> Self {
        Self { access, ..self }
    }
}

/// A texture, with what the boundary checks against at each use.
#[derive(Debug)]
pub(crate) struct TextureObject {
    pub(crate) native: SharedTexture,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: TextureFormat,
    pub(crate) kind: MemoryKind,
    pub(crate) usage: TextureUsage,
    /// Placed in a heap: its residency is the heap's.
    pub(crate) placed: bool,
    /// Its record of the check of the declared accesses, as [`BufferObject::access`].
    pub(crate) access: Option<AccessLease>,
}

impl TextureObject {
    /// The same texture, holding the record `access`.
    pub(crate) fn with_access(self, access: Option<AccessLease>) -> Self {
        Self { access, ..self }
    }
}

/// What a slot of the table holds.
#[derive(Debug)]
pub(crate) enum NativeObject {
    /// A buffer.
    Buffer(BufferObject),
    /// A texture.
    Texture(TextureObject),
    /// A view of a texture, and its case.
    TextureView {
        /// The view itself, held for its life: Metal reads it through its case only.
        _view: SharedTexture,
        case: u32,
    },
    /// A view of a buffer: its address is in its case, no native object of its own.
    BufferView { case: u32 },
    /// The anchor of a heap: no object, only the count of the resources placed in it.
    HeapAnchor,
    /// A texture of the layer of a surface on the path `compose`, inscribed by its surface
    /// (`docs/design/gpu.md` amendment 16 line 16 (b)): named by a batch as any texture, a render
    /// target only. The layer makes it and the boundary never destroys it: its slot holds one
    /// count of it. Counted against no limit of the device, and never in the residency set of the
    /// device (under Metal 4, the layer's own set holds the images of the layer, P180). No view of
    /// it is made: a view would name it past the presentation of its image.
    LayerTexture(TextureObject),
    /// A pipeline of render (`docs/design/gpu.md` amendment 62 line 3 (a)).
    RenderPipeline(crate::pipeline::RenderPipelineObject),
    /// A pipeline of compute.
    ComputePipeline(crate::pipeline::ComputePipelineObject),
    /// A state of depth and stencil (amendment 62 line 3 (b)).
    DepthStencil(crate::depth_stencil::DepthStencilObject),
}

impl NativeObject {
    /// The kind it is counted as against its limit: a view counts with its resource. A texture of
    /// a layer is counted against none ([`Self::counted_kind`]).
    pub(crate) fn kind(&self) -> ObjectKind {
        match self {
            Self::Buffer(_) | Self::BufferView { .. } => ObjectKind::Buffer,
            Self::Texture(_) | Self::TextureView { .. } | Self::LayerTexture(_) => {
                ObjectKind::Texture
            }
            Self::HeapAnchor => ObjectKind::Heap,
            Self::RenderPipeline(_) | Self::ComputePipeline(_) | Self::DepthStencil(_) => {
                ObjectKind::Pipeline
            }
        }
    }

    /// The kind whose count its release gives back: its [`Self::kind`], but for a texture of a
    /// layer, whose inscription took no count.
    pub(crate) fn counted_kind(&self) -> Option<ObjectKind> {
        match self {
            Self::LayerTexture(_) => None,
            _ => Some(self.kind()),
        }
    }

    /// Whether it holds a native object of its own: a view of a buffer and the anchor of a heap
    /// hold none; a texture of a layer is its layer's, which the device does not count as kept at
    /// its destruction (`kept_at_close`).
    pub(crate) fn holds_native(&self) -> bool {
        matches!(
            self,
            Self::Buffer(_)
                | Self::Texture(_)
                | Self::TextureView { .. }
                | Self::RenderPipeline(_)
                | Self::ComputePipeline(_)
                | Self::DepthStencil(_)
        )
    }

    /// The case of a view.
    pub(crate) fn case(&self) -> Option<u32> {
        match self {
            Self::TextureView { case, .. } | Self::BufferView { case } => Some(*case),
            _ => None,
        }
    }

    /// The allocation the residency set holds for this object, if it is its own (not placed).
    pub(crate) fn own_allocation(&self) -> Option<&ProtocolObject<dyn MTLAllocation>> {
        match self {
            Self::Buffer(buffer) if !buffer.placed => {
                Some(ProtocolObject::from_ref(&*buffer.native.0))
            }
            Self::Texture(texture) if !texture.placed => {
                Some(ProtocolObject::from_ref(&*texture.native.0))
            }
            _ => None,
        }
    }
}

/// The limits read on the device that a creation is compared with (class: creation).
#[derive(Debug, Clone, Copy)]
pub(crate) struct MemoryLimits {
    /// `maxBufferLength`.
    pub(crate) max_buffer_bytes: u64,
    /// The largest side of a 2D texture of the family (P9).
    pub(crate) max_texture_side: u32,
}

/// Checks a buffer description (P9): not empty, within the device's limit, of a kind the caller
/// may ask; marked as an upload ring, of a kind the processor sees and without a use the GPU
/// writes by (F6, P30). Off the image: the only comparison the mark costs, the encoding then
/// refuses any write by the GPU to the buffer by the comparison of uses it makes already (P56).
fn check_buffer(desc: &BufferDesc, limits: &MemoryLimits) -> Result<(), BridgeError> {
    if desc.bytes == 0 || desc.bytes > limits.max_buffer_bytes || desc.kind == MemoryKind::Readback
    {
        return Err(BridgeError::InvalidDescription);
    }
    if desc.upload_ring {
        if !desc.kind.visible_to_processor() {
            return Err(BridgeError::InvalidDescription);
        }
        if desc.usage.contains(BufferUsage::COPY_DESTINATION)
            || desc.usage.contains(BufferUsage::SHADER_WRITE)
        {
            return Err(BridgeError::UsageMismatch);
        }
    }
    Ok(())
}

/// The length and the options of a buffer of `desc`, its description checked (P9): what its
/// making, its placement and its footprint give the device alike.
fn buffer_shape(
    desc: &BufferDesc,
    limits: &MemoryLimits,
) -> Result<(usize, MTLResourceOptions), BridgeError> {
    check_buffer(desc, limits)?;
    let length = usize::try_from(desc.bytes).map_err(|_| BridgeError::InvalidDescription)?;
    Ok((length, desc.kind.options()))
}

/// Checks a texture description (P9): not empty, within the family's limits; a render target
/// only on memory private to the GPU; a depth format only as a render target, which no shader
/// writes.
pub(crate) fn check_texture(desc: &TextureDesc, limits: &MemoryLimits) -> Result<(), BridgeError> {
    let sides_fit = desc.width != 0
        && desc.height != 0
        && desc.width <= limits.max_texture_side
        && desc.height <= limits.max_texture_side;
    let kind_fits = desc.kind != MemoryKind::Readback
        && (!desc.usage.contains(TextureUsage::RENDER_TARGET) || desc.kind == MemoryKind::Device);
    let depth_fits = !desc.format.is_depth()
        || (desc.usage.contains(TextureUsage::RENDER_TARGET)
            && !desc.usage.contains(TextureUsage::SHADER_WRITE));
    if !sides_fit || !kind_fits || !depth_fits {
        return Err(BridgeError::InvalidDescription);
    }
    Ok(())
}

/// The native description of a texture, its every field checked (P9) by [`check_texture`].
fn texture_descriptor(desc: &TextureDesc) -> Retained<MTLTextureDescriptor> {
    let native = MTLTextureDescriptor::new();
    native.setTextureType(MTLTextureType::Type2D);
    native.setPixelFormat(desc.format.native());
    // SAFETY: P9 — the width is not zero and at most the family's largest side
    // (`check_texture`).
    unsafe { native.setWidth(desc.width as usize) };
    // SAFETY: P9 — the height is not zero and at most the family's largest side
    // (`check_texture`).
    unsafe { native.setHeight(desc.height as usize) };
    native.setUsage(desc.usage.native());
    native.setResourceOptions(desc.kind.options());
    native
}

/// The native description of a texture of `desc`, its description checked (P9) first: what its
/// making, its placement and its footprint give the device alike.
fn texture_shape(
    desc: &TextureDesc,
    limits: &MemoryLimits,
) -> Result<Retained<MTLTextureDescriptor>, BridgeError> {
    check_texture(desc, limits)?;
    Ok(texture_descriptor(desc))
}

/// Makes a buffer of its own allocation, its description checked.
pub(crate) fn new_buffer(
    device: &ProtocolObject<dyn MTLDevice>,
    desc: &BufferDesc,
    limits: &MemoryLimits,
) -> Result<BufferObject, BridgeError> {
    let (length, options) = buffer_shape(desc, limits)?;
    let native = device
        .newBufferWithLength_options(length, options)
        .ok_or(BridgeError::NativeRefused)?;
    Ok(BufferObject {
        gpu_address: native.gpuAddress(),
        native: SharedBuffer(native),
        bytes: desc.bytes,
        kind: desc.kind,
        usage: desc.usage,
        placed: false,
        access: None,
    })
}

/// Makes a texture of its own allocation, its description checked.
pub(crate) fn new_texture(
    device: &ProtocolObject<dyn MTLDevice>,
    desc: &TextureDesc,
    limits: &MemoryLimits,
) -> Result<TextureObject, BridgeError> {
    let shape = texture_shape(desc, limits)?;
    let native = device
        .newTextureWithDescriptor(&shape)
        .ok_or(BridgeError::NativeRefused)?;
    Ok(texture_object(native, desc, false))
}

fn texture_object(
    native: Retained<ProtocolObject<dyn MTLTexture>>,
    desc: &TextureDesc,
    placed: bool,
) -> TextureObject {
    TextureObject {
        native: SharedTexture(native),
        width: desc.width,
        height: desc.height,
        format: desc.format,
        kind: desc.kind,
        usage: desc.usage,
        placed,
        access: None,
    }
}

/// The buffer of the readback slots: shared, cached for the processor, the one buffer of the
/// `Readback` kind (only the boundary makes one).
pub(crate) fn new_readback_buffer(
    device: &ProtocolObject<dyn MTLDevice>,
    bytes: u64,
    limits: &MemoryLimits,
) -> Result<SharedBuffer, BridgeError> {
    if bytes == 0 || bytes > limits.max_buffer_bytes {
        return Err(BridgeError::InvalidDescription);
    }
    let length = usize::try_from(bytes).map_err(|_| BridgeError::InvalidDescription)?;
    device
        .newBufferWithLength_options(length, MemoryKind::Readback.options())
        .map(SharedBuffer)
        .ok_or(BridgeError::NativeRefused)
}

/// The neutral texture, whose identifier an empty texture case holds (§3.7: a stale index reads
/// it, never a resource given back).
pub(crate) fn new_neutral_texture(
    device: &ProtocolObject<dyn MTLDevice>,
    limits: &MemoryLimits,
) -> Result<TextureObject, BridgeError> {
    new_texture(
        device,
        &TextureDesc {
            width: NEUTRAL_TEXTURE_SIDE,
            height: NEUTRAL_TEXTURE_SIDE,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsage::SHADER_READ,
            kind: MemoryKind::Device,
        },
        limits,
    )
}

/// The neutral buffer of `bytes` bytes (`gpu.bind.neutral_buffer_bytes`), whose address the case
/// of a view of a buffer holds once emptied (§3.7, §3.8: a shader that reads a stale index reads
/// it, never a resource given back). Its creation fills it with zeros (Apple's page of
/// `makeBuffer(length:options:)`); nothing writes it after, but a view a shader writes through.
/// Private to the GPU; held under the mark P171 (`SharedBuffer`), as the neutral texture.
fn new_neutral_buffer(
    device: &ProtocolObject<dyn MTLDevice>,
    bytes: u64,
    limits: &MemoryLimits,
) -> Result<BufferObject, BridgeError> {
    new_buffer(
        device,
        &BufferDesc {
            bytes,
            kind: MemoryKind::Device,
            usage: BufferUsage::SHADER_READ.with(BufferUsage::SHADER_WRITE),
            upload_ring: false,
        },
        limits,
    )
}

/// A heap made, not yet resident: the service point makes it resident and gives its
/// [`HeapCreator`]. A heap whose residency is refused goes back whole, its anchor and its count
/// with it, by [`crate::BridgeDevice::give_back_new_heap`]: let go otherwise, they are lost.
#[derive(Debug)]
#[must_use = "a new heap is made resident, or given back by `give_back_new_heap`"]
pub struct NewHeap {
    pub(crate) heap: OwnedHeap,
    pub(crate) anchor: NativeSlot,
    pub(crate) desc: HeapDesc,
    /// The bytes Metal made, read once at its making.
    pub(crate) made_bytes: u64,
    pub(crate) home: SyncSender<ReturnedHeap>,
}

impl NewHeap {
    /// The bytes Metal made for the heap (`allocatedSize`, read once at its making): at least the
    /// bytes asked, Metal rounding the size of a heap (`docs/design/gpu.md` amendment 21 line 8
    /// (d)).
    pub fn bytes(&self) -> u64 {
        self.made_bytes
    }
}

/// A heap its placer let go, on its way back to the service point (P182).
#[derive(Debug)]
pub(crate) struct ReturnedHeap {
    pub(crate) heap: OwnedHeap,
    pub(crate) anchor: NativeSlot,
}

/// The one placer of a heap: it creates the resources placed in it, one at a time (`&mut`), and
/// goes back to the service point for its release. Not `Sync`.
///
/// Let go (P182), it never gives its heap back, since the GPU may still read a resource placed in
/// it, and no page read says that such a resource holds its heap: a count of the heap goes back to
/// the service point, which retires its anchor and gives it back in two steps, once nothing
/// placed in it lives and its epoch is reached, after it left the residency set (P82).
#[derive(Debug)]
pub struct HeapCreator {
    pub(crate) heap: OwnedHeap,
    pub(crate) anchor: NativeSlot,
    pub(crate) desc: HeapDesc,
    /// The bytes Metal made, read once at its making.
    pub(crate) made_bytes: u64,
    /// The way back to the service point; `None` once the heap is given back by
    /// `release_heap`, which sends nothing.
    pub(crate) home: Option<SyncSender<ReturnedHeap>>,
    /// What the device shares with its service point: the heaps announced on the way back, and
    /// the verdict of its destruction, read once the way back is closed.
    pub(crate) device_home: Arc<ServiceHome>,
}

impl Drop for HeapCreator {
    /// Sends a count of the heap back to the service point (P182), at most once, never once
    /// `release_heap` gave it back: announced first (`ServiceHome::announce_heap`), then sent
    /// (`HeapCreator::send_home`). The way back kept by the destruction of the device while the
    /// GPU worked: the heap is kept until the end of the process (P4) and counted
    /// ([`crate::kept_at_close`]), never sent. No wait, no allocation.
    fn drop(&mut self) {
        if self.home.is_none() {
            return;
        }
        let kept = if self.device_home.announce_heap() {
            self.send_home()
        } else {
            keep_forever(&self.heap.0);
            1
        };
        crate::device::count_kept(kept);
    }
}

impl HeapCreator {
    /// Sends the heap, announced, to the way back by `try_send`, without waiting nor allocating:
    /// the way back holds a place for every heap the device may have. The objects kept here.
    /// Sent: the next service point takes it, or, the way back kept since by the destruction of
    /// the device, it stays in it, counted by the destruction (P4, P183). The way back closed: the
    /// device was destroyed once the GPU reached every value, and the heap is given back. Full
    /// (impossible by its places): kept, and counted here unless the destruction counted it.
    pub(crate) fn send_home(&mut self) -> usize {
        let Some(home) = self.home.take() else {
            return 0;
        };
        let returned = ReturnedHeap {
            heap: OwnedHeap(Retained::clone(&self.heap.0)),
            anchor: self.anchor,
        };
        match home.try_send(returned) {
            Ok(()) => 0,
            Err(TrySendError::Disconnected(refused)) if self.device_home.closed_done() => {
                drop(refused);
                0
            }
            Err(TrySendError::Full(refused) | TrySendError::Disconnected(refused)) => {
                keep_forever(&refused.heap.0);
                usize::from(self.device_home.withdraw_heap())
            }
        }
    }

    /// The heap is given back by `release_heap`: its death sends nothing to the way back.
    pub(crate) fn disarm(&mut self) {
        self.home = None;
    }

    /// A weak reference to the heap, for the tests that watch its life.
    #[cfg(test)]
    pub(crate) fn watch_heap(&self) -> objc2::rc::Weak<objc2::runtime::AnyObject> {
        let heap: &objc2::runtime::AnyObject = (*self.heap.0).as_ref();
        objc2::rc::Weak::new(heap)
    }

    /// The bytes Metal made for the heap, as [`NewHeap::bytes`] says them: at least the bytes
    /// asked, which bound its placements.
    pub fn bytes(&self) -> u64 {
        self.made_bytes
    }

    /// The kind of memory of the heap.
    pub fn kind(&self) -> MemoryKind {
        self.desc.kind
    }
}

/// Makes a placement heap, its description checked (P7, P8: a placement heap exists on every
/// family of the floor).
pub(crate) fn new_heap(
    device: &ProtocolObject<dyn MTLDevice>,
    desc: &HeapDesc,
) -> Result<OwnedHeap, BridgeError> {
    let bytes = usize::try_from(desc.bytes).map_err(|_| BridgeError::InvalidDescription)?;
    if bytes == 0 || desc.kind == MemoryKind::Readback {
        return Err(BridgeError::InvalidDescription);
    }
    let native = MTLHeapDescriptor::new();
    native.setType(MTLHeapType::Placement);
    native.setSize(bytes);
    native.setStorageMode(desc.kind.storage_mode());
    native.setCpuCacheMode(desc.kind.cache_mode());
    native.setHazardTrackingMode(MTLHazardTrackingMode::Untracked);
    let heap = device
        .newHeapWithDescriptor(&native)
        .ok_or(BridgeError::NativeRefused)?;
    Ok(OwnedHeap(heap))
}

/// A resource whose room in a heap is asked (F6 `resource_footprint`): a buffer or a 2D texture,
/// as its placement would describe it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceDesc {
    /// A buffer.
    Buffer(BufferDesc),
    /// A 2D texture.
    Texture(TextureDesc),
}

/// The room a resource takes in a heap (F6, P10), as the device gives it: its bytes, and the
/// multiple its offset keeps, a power of two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Footprint {
    /// The bytes it takes from its offset.
    pub bytes: u64,
    /// The multiple of bytes its offset keeps.
    pub align: u64,
}

impl BridgeDevice {
    /// The room a resource of `desc` takes in a heap, before it is placed (F6; P9, P10): its
    /// description checked as its placement checks it (`gpu.invalid_description`), then the size
    /// and the alignment the device gives for it, the very two a placement compares its offset
    /// with. An alignment the device would give that is not a power of two is refused
    /// (`gpu.native_refused`). Off the image.
    ///
    /// Cost: one message to the device; for a texture, its native description made first.
    pub fn resource_footprint(&self, desc: &ResourceDesc) -> Result<Footprint, BridgeError> {
        let limits = self.memory_limits();
        let need = match desc {
            ResourceDesc::Buffer(buffer) => {
                let (length, options) = buffer_shape(buffer, limits)?;
                self.native()
                    .heapBufferSizeAndAlignWithLength_options(length, options)
            }
            ResourceDesc::Texture(texture) => {
                let shape = texture_shape(texture, limits)?;
                self.native().heapTextureSizeAndAlignWithDescriptor(&shape)
            }
        };
        let bytes = u64::try_from(need.size).map_err(|_| BridgeError::NativeRefused)?;
        let align = u64::try_from(need.align).map_err(|_| BridgeError::NativeRefused)?;
        if !align.is_power_of_two() {
            return Err(BridgeError::NativeRefused);
        }
        Ok(Footprint { bytes, align })
    }
}

/// Checks a placement (P10): the offset aligned on what the device asks for this resource, and
/// the resource inside the heap. Two comparisons, an addition checked against overflow.
fn check_placement(
    offset: u64,
    size: usize,
    align: usize,
    heap_bytes: u64,
) -> Result<usize, BridgeError> {
    let offset = usize::try_from(offset).map_err(|_| BridgeError::OutOfBounds)?;
    let heap_bytes = usize::try_from(heap_bytes).map_err(|_| BridgeError::OutOfBounds)?;
    let aligned = align != 0 && offset % align == 0;
    let inside = offset
        .checked_add(size)
        .is_some_and(|end| end <= heap_bytes);
    if !aligned || !inside {
        return Err(BridgeError::OutOfBounds);
    }
    Ok(offset)
}

/// Places a buffer at `offset` of the heap of `creator`, its description and its placement
/// checked (P9, P10). The heap is alive and of this device: `creator` owns it (P11).
pub(crate) fn place_buffer(
    device: &ProtocolObject<dyn MTLDevice>,
    creator: &mut HeapCreator,
    desc: &BufferDesc,
    offset: u64,
    limits: &MemoryLimits,
) -> Result<BufferObject, BridgeError> {
    let (length, options) = buffer_shape(desc, limits)?;
    if desc.kind != creator.desc.kind {
        return Err(BridgeError::InvalidDescription);
    }
    let need = device.heapBufferSizeAndAlignWithLength_options(length, options);
    let offset = check_placement(offset, need.size, need.align, creator.desc.bytes)?;
    // SAFETY: P10 — `offset` is a multiple of the alignment the device gives for this length and
    // these options, and `offset + size` is inside the heap (`check_placement`); P11 — the heap
    // is alive and of this device, owned by `creator`, the one placer.
    let native = unsafe {
        creator
            .heap
            .0
            .newBufferWithLength_options_offset(length, options, offset)
    }
    .ok_or(BridgeError::NativeRefused)?;
    Ok(BufferObject {
        gpu_address: native.gpuAddress(),
        native: SharedBuffer(native),
        bytes: desc.bytes,
        kind: desc.kind,
        usage: desc.usage,
        placed: true,
        access: None,
    })
}

/// Places a texture at `offset` of the heap of `creator`, as [`place_buffer`] does.
pub(crate) fn place_texture(
    device: &ProtocolObject<dyn MTLDevice>,
    creator: &mut HeapCreator,
    desc: &TextureDesc,
    offset: u64,
    limits: &MemoryLimits,
) -> Result<TextureObject, BridgeError> {
    if desc.kind != creator.desc.kind {
        return Err(BridgeError::InvalidDescription);
    }
    let native = texture_shape(desc, limits)?;
    let need = device.heapTextureSizeAndAlignWithDescriptor(&native);
    let offset = check_placement(offset, need.size, need.align, creator.desc.bytes)?;
    // SAFETY: P10 — `offset` is a multiple of the alignment the device gives for this
    // description, and `offset + size` is inside the heap (`check_placement`); P9 — every field
    // of the description is checked (`check_texture`); P11 — the heap is alive, of this device,
    // owned by `creator`.
    let texture = unsafe {
        creator
            .heap
            .0
            .newTextureWithDescriptor_offset(&native, offset)
    }
    .ok_or(BridgeError::NativeRefused)?;
    Ok(texture_object(texture, desc, true))
}

/// Fixed (structure): the bindings a pass poses at its start: the resources, the samplers, the
/// push data (amendment 65 line 4 (c)).
const PASS_BINDINGS: usize = 3;

/// The table of resources the shaders read by index (§3.7, Metal 4: a buffer of identifiers),
/// written by the boundary alone. Each case is written by the view that holds it, and holds the
/// neutral resource of the kind of its view while empty: the identifier of the neutral texture
/// (every case at the opening), or the address of the neutral buffer.
#[derive(Debug)]
pub(crate) struct BindTable {
    /// The cases, in memory the GPU reads and the processor writes.
    buffer: SharedBuffer,
    /// Their address on the GPU, posed at the start of each pass (P138).
    cases_address: u64,
    /// Whether a view holds each case.
    taken: Box<[AtomicBool]>,
    /// The cases whose view waits for its resource to be resident (P180): a stack without a lock,
    /// chained in the cases, its top here, or [`NO_CASE`].
    waiting: AtomicU32,
    /// Each case's link to the next case of the stack of the waiting cases.
    waiting_next: Box<[AtomicU32]>,
    /// Each waiting case's value, written once its resource is resident.
    waiting_value: Box<[AtomicU64]>,
    /// Each waiting case's view, its rank and its generation, checked live before the write.
    waiting_view: Box<[AtomicU64]>,
    /// The identifier an empty texture case holds.
    neutral_texture: u64,
    /// The neutral texture itself, alive as long as the table.
    neutral_texture_object: SharedTexture,
    /// The address an empty buffer case holds.
    neutral_buffer: u64,
    /// The neutral buffer itself, alive as long as the table.
    neutral_buffer_object: SharedBuffer,
    /// The block of push data a pass binds until a block is bound: [`PUSH_DATA_MOST_BYTES`]
    /// bytes of zeros, made at the opening, which no case names and nothing writes, so that no
    /// pipeline reads past it whatever the size of the neutral buffer (amendment 65 line 4 (d)).
    push_zero: SharedBuffer,
    /// Its address on the GPU.
    push_zero_address: u64,
    /// The block of samplers a pass binds until the table of the samplers exists:
    /// [`SAMPLER_CASES_LEAST`] cases of zeros, made at the opening, which no case names and
    /// nothing writes, whatever the size of the neutral buffer (amendment 65 line 4 (e)).
    sampler_zero: SharedBuffer,
    /// Its address on the GPU.
    sampler_zero_address: u64,
}

impl BindTable {
    /// A table of `cases` cases, all empty, and its neutral buffer of `neutral_buffer_bytes`
    /// bytes. Allocates once, at the opening.
    pub(crate) fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        cases: usize,
        neutral_buffer_bytes: u64,
        limits: &MemoryLimits,
    ) -> Result<Self, BridgeError> {
        if u32::try_from(cases).is_err() || cases == NO_CASE as usize {
            return Err(BridgeError::InvalidDescription);
        }
        let bytes = cases
            .checked_mul(CASE_BYTES)
            .and_then(|bytes| u64::try_from(bytes).ok())
            .ok_or(BridgeError::InvalidDescription)?;
        let buffer = new_buffer(
            device,
            &BufferDesc {
                bytes,
                kind: MemoryKind::DeviceVisible,
                usage: BufferUsage::SHADER_READ,
                upload_ring: false,
            },
            limits,
        )?;
        let neutral = new_neutral_texture(device, limits)?;
        let neutral_texture = neutral.native.0.gpuResourceID().to_raw();
        let neutral_buffer = new_neutral_buffer(device, neutral_buffer_bytes, limits)?;
        let push_zero = new_neutral_buffer(device, u64::from(PUSH_DATA_MOST_BYTES), limits)?;
        let sampler_bytes = u64::from(SAMPLER_CASES_LEAST) * CASE_BYTES as u64;
        let sampler_zero = new_neutral_buffer(device, sampler_bytes, limits)?;
        let table = Self {
            buffer: buffer.native,
            cases_address: buffer.gpu_address,
            taken: (0..cases).map(|_| AtomicBool::new(false)).collect(),
            waiting: AtomicU32::new(NO_CASE),
            waiting_next: (0..cases).map(|_| AtomicU32::new(NO_CASE)).collect(),
            waiting_value: (0..cases).map(|_| AtomicU64::new(0)).collect(),
            waiting_view: (0..cases).map(|_| AtomicU64::new(0)).collect(),
            neutral_texture,
            neutral_texture_object: neutral.native,
            neutral_buffer: neutral_buffer.native.0.gpuAddress(),
            neutral_buffer_object: neutral_buffer.native,
            push_zero_address: push_zero.gpu_address,
            push_zero: push_zero.native,
            sampler_zero_address: sampler_zero.gpu_address,
            sampler_zero: sampler_zero.native,
        };
        table.write_each((0..cases).map(|case| (case, neutral_texture)))?;
        Ok(table)
    }

    /// Keeps the buffer of the cases and the neutral resources until the end of the process (P4).
    pub(crate) fn keep(&self) -> usize {
        keep_forever(&self.buffer.0);
        keep_forever(&self.neutral_texture_object.0);
        keep_forever(&self.neutral_buffer_object.0);
        keep_forever(&self.push_zero.0);
        keep_forever(&self.sampler_zero.0);
        KEPT_BY_A_BIND_TABLE
    }

    /// The allocations of the buffer of the cases and of the neutral resources, for the residency
    /// set.
    pub(crate) fn allocations(&self) -> [&ProtocolObject<dyn MTLAllocation>; KEPT_BY_A_BIND_TABLE] {
        [
            ProtocolObject::from_ref(&*self.buffer.0),
            ProtocolObject::from_ref(&*self.neutral_texture_object.0),
            ProtocolObject::from_ref(&*self.neutral_buffer_object.0),
            ProtocolObject::from_ref(&*self.push_zero.0),
            ProtocolObject::from_ref(&*self.sampler_zero.0),
        ]
    }

    /// What a pass of render or of compute binds at its start (§3.7, P138), the buffer and its
    /// address: at the binding of the resources, the buffer of the cases; at the binding of the
    /// samplers until the table of the samplers exists (`docs/design/gpu.md` amendment 62 line 3
    /// (c)), the block of zeros of [`SAMPLER_CASES_LEAST`] cases; at the binding of the push data
    /// until a block is bound, the block of zeros of [`PUSH_DATA_MOST_BYTES`] bytes.
    pub(crate) fn pass_bindings(
        &self,
    ) -> [(Binding, &ProtocolObject<dyn MTLBuffer>, u64); PASS_BINDINGS] {
        [
            (Binding::Resources, &*self.buffer.0, self.cases_address),
            (
                Binding::Samplers,
                &*self.sampler_zero.0,
                self.sampler_zero_address,
            ),
            (Binding::Push, &*self.push_zero.0, self.push_zero_address),
        ]
    }

    /// Takes the case `case` for a view (P15): refused past the table or if a view holds it.
    /// `Acquire` on success: the release of the view that held it before happens before.
    pub(crate) fn take(&self, case: u32) -> Result<usize, BridgeError> {
        let index = case as usize;
        let slot = self
            .taken
            .get(index)
            .ok_or(BridgeError::InvalidDescription)?;
        slot.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map(|_| index)
            .map_err(|_| BridgeError::CaseTaken)
    }

    /// Gives the case back, once its view is released. `Release`: pairs with [`BindTable::take`].
    pub(crate) fn give_back(&self, case: u32) {
        if let Some(slot) = self.taken.get(case as usize) {
            slot.store(false, Ordering::Release);
        }
    }

    /// Puts the case `case`, taken by the view `view`, on the stack of the cases that wait for the
    /// residency of their resource (P180): it keeps the neutral resource of the kind of the view,
    /// written by its creation before (`write_null`), until the service point
    /// that commits the residency set holding the resource writes `value` in it. The stack is
    /// chained in the cases: nothing is allocated. `Release` on the swap: the link, the value and
    /// the view are seen by the service point that takes the stack.
    ///
    /// **A case is on the stack at most once**, else its chain would loop and the service point
    /// would never end: it is pushed by the creation of its view, once, or put back by the
    /// service point that took the whole stack off; and its case cannot be taken again while it
    /// is on the stack, because a view retired leaves the stack at the first service point after
    /// its retirement (`ViewWait::Gone`), and its release, which gives its case back, waits for
    /// `K` to reach the epoch read after its empty descriptor, so for a service point after that
    /// one (§3.12, `K < E`).
    ///
    /// The case is one [`BindTable::take`] gave, so inside the three arrays of the stack, which
    /// have the length of the cases, and below `u32::MAX`: a case outside them is never given,
    /// said by an assertion of development, and pushes nothing.
    pub(crate) fn wait_for_residency(&self, case: usize, view: NativeSlot, value: u64) {
        let (Some(next), Some(written), Some(viewer), Ok(index)) = (
            self.waiting_next.get(case),
            self.waiting_value.get(case),
            self.waiting_view.get(case),
            u32::try_from(case),
        ) else {
            debug_assert!(false, "the case {case} was not given by the table");
            return;
        };
        written.store(value, Ordering::Relaxed);
        viewer.store(view.packed(), Ordering::Relaxed);
        let mut top = self.waiting.load(Ordering::Relaxed);
        loop {
            next.store(top, Ordering::Relaxed);
            match self.waiting.compare_exchange_weak(
                top,
                index,
                Ordering::Release,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(now) => top = now,
            }
        }
    }

    /// At the service point, once the residency set is committed: takes the whole stack of the
    /// waiting cases in one swap (no case can come back under an old top: no ABA), then writes the
    /// value of each case whose view is live and whose resource is resident now; a view not yet
    /// published, or whose resource is not resident yet, waits for the next service point; a view
    /// retired or given back is dropped from the stack, its case left neutral (its release writes
    /// the empty descriptor anyway). The service point is the one caller, and the one that releases
    /// views: no write here can follow the release of its view. `Acquire` on the swap: it pairs
    /// with the `Release` of each push. One swap, then per waiting case two atomic reads of the
    /// table and one write.
    pub(crate) fn serve_waiting<T>(&self, table: &NativeTable<T>) {
        let mut case = self.waiting.swap(NO_CASE, Ordering::Acquire);
        if case == NO_CASE {
            return;
        }
        // The cases to write, as the stack gives them; a case that still waits goes back on it.
        let ready = core::iter::from_fn(|| {
            while let Some(next) = self.waiting_next.get(case as usize) {
                let index = case as usize;
                case = next.load(Ordering::Relaxed);
                let view = self.waiting_view[index].load(Ordering::Relaxed);
                match table.view_wait(view) {
                    ViewWait::Ready => {
                        return Some((index, self.waiting_value[index].load(Ordering::Relaxed)));
                    }
                    ViewWait::NotYet => {
                        if let Some(slot) = table.slot_of_packed(view) {
                            let value = self.waiting_value[index].load(Ordering::Relaxed);
                            self.wait_for_residency(index, slot, value);
                        }
                    }
                    ViewWait::Gone => {}
                }
            }
            None
        });
        // Inside the table: each index came from a case taken by its view, so no write is
        // refused; said by an assertion of development.
        let written = self.write_each(ready);
        debug_assert!(written.is_ok(), "a waiting case is inside the table");
    }

    /// Writes the empty descriptor in the case of `view`: the address of the neutral buffer for a
    /// view of a buffer, the identifier of the neutral texture for a view of a texture. Nothing
    /// for an object without a case.
    pub(crate) fn write_null(&self, view: &NativeObject) -> Result<(), BridgeError> {
        let neutral = match view {
            NativeObject::BufferView { .. } => self.neutral_buffer,
            _ => self.neutral_texture,
        };
        view.case()
            .map_or(Ok(()), |case| self.write(case as usize, neutral))
    }

    /// Writes `value` in the case of index `case` (P15): the case is inside the table, and held
    /// by the caller, which alone writes it. A case past the table, or not aligned, is refused
    /// (`gpu.out_of_bounds`), nothing written.
    pub(crate) fn write(&self, case: usize, value: u64) -> Result<(), BridgeError> {
        self.write_each(core::iter::once((case, value)))
    }

    /// Writes each value of `writes` in its case, as [`BindTable::write`] does, the contents of
    /// the buffer read once (one message) for them all; the first case refused stops the writes.
    fn write_each(
        &self,
        writes: impl IntoIterator<Item = (usize, u64)>,
    ) -> Result<(), BridgeError> {
        let cases = self.buffer.0.contents().cast::<u64>().as_ptr();
        for (case, value) in writes {
            let target = cases.wrapping_add(case);
            if case >= self.taken.len() || !target.is_aligned() {
                return Err(BridgeError::OutOfBounds);
            }
            // SAFETY: P15 — `case` is inside the table and the case aligned (both compared
            // above), the buffer holding `taken.len()` cases of `CASE_BYTES` bytes; the buffer is
            // in shared memory, its contents pointer valid while the table holds the buffer; the
            // case is written by its holder alone, or at the opening before any view exists. The
            // GPU may read it meanwhile: a stale index reads the old or the new identifier, never
            // memory of the processor (P16, not held for a shader that reads a stale index).
            unsafe { target.write_volatile(value) };
        }
        Ok(())
    }

    /// The value in the case of index `case`, for the tests.
    #[cfg(test)]
    pub(crate) fn read(&self, case: usize) -> Option<u64> {
        let cases = self.buffer.0.contents().cast::<u64>().as_ptr();
        let target = cases.wrapping_add(case);
        if case >= self.taken.len() || !target.is_aligned() {
            return None;
        }
        // SAFETY: P15 — as `write`: inside the table, aligned, the buffer alive.
        Some(unsafe { target.read_volatile() })
    }

    /// The identifier of the neutral texture, for the tests.
    #[cfg(test)]
    pub(crate) fn neutral(&self) -> u64 {
        self.neutral_texture
    }

    /// The address of the neutral buffer, for the tests.
    #[cfg(test)]
    pub(crate) fn neutral_buffer(&self) -> u64 {
        self.neutral_buffer
    }
}

/// Makes the view of `desc` on `object` (F7): refused if a shader would write memory the
/// processor sees (P17, `gpu.view_not_allowed`), which every buffer marked as an upload ring is
/// (its kind is checked at its creation), or if the resource lacks the use (P13). Takes its case
/// (P15) before the native view is made, so that a case held by another view costs no native
/// call, and gives it back if Metal makes no view. Gives the view, the index of its case and the
/// value to write in it: the caller writes it at once, or has it wait for the residency of the
/// resource (P180).
pub(crate) fn new_view(
    object: &NativeObject,
    desc: &ViewDesc,
    table: &BindTable,
) -> Result<(NativeObject, usize, u64), BridgeError> {
    let (case, value, view) = match object {
        NativeObject::Buffer(buffer) => {
            if desc.writable && buffer.kind.visible_to_processor() {
                return Err(BridgeError::ViewNotAllowed);
            }
            let use_needed = if desc.writable {
                BufferUsage::SHADER_WRITE
            } else {
                BufferUsage::SHADER_READ
            };
            if !buffer.usage.contains(use_needed) {
                return Err(BridgeError::UsageMismatch);
            }
            let case = table.take(desc.case)?;
            (
                case,
                buffer.gpu_address,
                NativeObject::BufferView { case: desc.case },
            )
        }
        NativeObject::Texture(texture) => {
            if desc.writable && texture.kind.visible_to_processor() {
                return Err(BridgeError::ViewNotAllowed);
            }
            let use_needed = if desc.writable {
                TextureUsage::SHADER_WRITE
            } else {
                TextureUsage::SHADER_READ
            };
            if !texture.usage.contains(use_needed) {
                return Err(BridgeError::UsageMismatch);
            }
            // The case first: a case held by another view costs no native view.
            let case = table.take(desc.case)?;
            let Some(native) = texture
                .native
                .0
                .newTextureViewWithPixelFormat(texture.format.native())
            else {
                table.give_back(desc.case);
                return Err(BridgeError::NativeRefused);
            };
            let value = native.gpuResourceID().to_raw();
            (
                case,
                value,
                NativeObject::TextureView {
                    _view: SharedTexture(native),
                    case: desc.case,
                },
            )
        }
        _ => return Err(BridgeError::UsageMismatch),
    };
    Ok((view, case, value))
}

/// Gives a released object back: its last count falls here, at the service point. A view gives
/// its case back.
pub(crate) fn give_back(object: Option<Arc<NativeObject>>, table: &BindTable) {
    if let Some(case) = object.as_deref().and_then(NativeObject::case) {
        table.give_back(case);
    }
    drop(object);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{options, paths};
    use crate::device::open;
    use crate::test_support::Must;

    /// The bytes of the buffer of the test: not a multiple of any alignment of the device.
    const PLACED_BUFFER_BYTES: u64 = 1000;

    /// The side of the texture of the test, in texels.
    const PLACED_TEXTURE_SIDE: u32 = 64;

    /// `footprint_matches_the_heap_placement` (F6, P10): for a buffer and a texture, the room the
    /// device gives is the one a placement keeps to: in a heap of exactly its bytes, the resource
    /// is placed at the start, and refused one alignment further; in a heap of its bytes and one
    /// alignment, it is placed at that alignment, and refused at half of it (an alignment above
    /// one). A description a placement refuses is refused alike, its room as its placement: an
    /// empty buffer, a texture of no width, and a texture one texel wider than the largest side
    /// of the family, read on the device. On each path.
    #[test]
    fn footprint_matches_the_heap_placement() {
        for (adapter, api) in paths() {
            let mut opened = open(adapter, &options(api)).must();
            let buffer = ResourceDesc::Buffer(BufferDesc {
                bytes: PLACED_BUFFER_BYTES,
                kind: MemoryKind::Device,
                usage: BufferUsage::COPY_SOURCE,
                upload_ring: false,
            });
            let placed = TextureDesc {
                width: PLACED_TEXTURE_SIDE,
                height: PLACED_TEXTURE_SIDE,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsage::SHADER_READ,
                kind: MemoryKind::Device,
            };
            let texture = ResourceDesc::Texture(placed);
            for desc in [buffer, texture] {
                let Footprint { bytes, align } = opened.device.resource_footprint(&desc).must();
                assert!(bytes > 0 && align.is_power_of_two(), "{api:?}: {desc:?}");
                let half = (align > 1).then_some(align / 2);
                for (heap_bytes, fits, refused) in
                    [(bytes, 0, Some(align)), (bytes + align, align, half)]
                {
                    let heap = opened
                        .device
                        .create_heap(&HeapDesc {
                            bytes: heap_bytes,
                            kind: MemoryKind::Device,
                        })
                        .must();
                    let mut creator = opened.service.make_resident(&opened.device, heap).must();
                    let device = &opened.device;
                    let mut place = |offset| match &desc {
                        ResourceDesc::Buffer(buffer) => {
                            device.place_buffer(&mut creator, buffer, offset)
                        }
                        ResourceDesc::Texture(texture) => {
                            device.place_texture(&mut creator, texture, offset)
                        }
                    };
                    if let Some(refused) = refused {
                        assert_eq!(
                            place(refused).err(),
                            Some(BridgeError::OutOfBounds),
                            "{api:?}: {desc:?} at {refused} of a heap of {heap_bytes} bytes"
                        );
                    }
                    assert!(
                        place(fits).is_ok(),
                        "{api:?}: {desc:?} at {fits} of a heap of {heap_bytes} bytes"
                    );
                }
            }
            let empty = ResourceDesc::Buffer(BufferDesc {
                bytes: 0,
                kind: MemoryKind::Device,
                usage: BufferUsage::COPY_SOURCE,
                upload_ring: false,
            });
            let wide = |width| ResourceDesc::Texture(TextureDesc { width, ..placed });
            let past = opened.device.largest_texture_side().checked_add(1).must();
            let heap = opened
                .device
                .create_heap(&HeapDesc {
                    bytes: opened.device.resource_footprint(&texture).must().bytes,
                    kind: MemoryKind::Device,
                })
                .must();
            let mut creator = opened.service.make_resident(&opened.device, heap).must();
            let device = &opened.device;
            for desc in [empty, wide(0), wide(past)] {
                assert_eq!(
                    device.resource_footprint(&desc).err(),
                    Some(BridgeError::InvalidDescription),
                    "{api:?}: {desc:?}, its room"
                );
                let placing = match &desc {
                    ResourceDesc::Buffer(buffer) => {
                        device.place_buffer(&mut creator, buffer, 0).map(|_| ())
                    }
                    ResourceDesc::Texture(texture) => {
                        device.place_texture(&mut creator, texture, 0).map(|_| ())
                    }
                };
                assert_eq!(
                    placing.err(),
                    Some(BridgeError::InvalidDescription),
                    "{api:?}: {desc:?}, its placement"
                );
            }
        }
    }

    /// `pass_binds_blocks_of_zeros_of_their_own` (amendment 65 line 4 (d) and (e); 15 of the third
    /// round): with a neutral buffer smaller than both, a pass binds at the samplers a block of
    /// zeros of [`SAMPLER_CASES_LEAST`] cases, and at the push data one of
    /// [`PUSH_DATA_MOST_BYTES`] bytes, neither the neutral buffer. Fault seen failing: the neutral
    /// buffer bound at the samplers, eight bytes long. On each path.
    #[test]
    fn pass_binds_blocks_of_zeros_of_their_own() {
        /// A neutral buffer smaller than both blocks.
        const SMALL_NEUTRAL: u64 = 8;
        for (adapter, api) in paths() {
            let opened = open(
                adapter,
                &crate::device::OpenOptions {
                    neutral_buffer_bytes: SMALL_NEUTRAL,
                    ..options(api)
                },
            )
            .must();
            let [_, samplers, push] = opened.device.bind_table().pass_bindings();
            for ((binding, buffer, address), bytes) in [
                (samplers, u64::from(SAMPLER_CASES_LEAST) * CASE_BYTES as u64),
                (push, u64::from(PUSH_DATA_MOST_BYTES)),
            ] {
                assert_eq!(buffer.length() as u64, bytes, "{api:?}: {binding:?}");
                assert_eq!(buffer.gpuAddress(), address, "{api:?}: {binding:?}");
            }
        }
    }
}
