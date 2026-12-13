//! The kinds of memory and the descriptions of what a device makes in it: buffers, textures,
//! heaps, and where a resource is placed. A realization says which native type serves each
//! kind; on a unified memory, `Device` and `DeviceVisible` are one.

use t3dd_alloc::MemoryAccount;
use t3dd_collections::NameId;

use crate::binding::{SamplerId, ViewId};
use crate::model::capability::least_common_multiple;
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::tape::format::EXTENT_AXES;

/// The kind of memory of a resource.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MemoryKind {
    /// Read by the GPU, the fastest.
    Device,
    /// Written by the processor, read by the GPU.
    Upload,
    /// Written by the GPU, read by the processor, cached.
    Readback,
    /// Memory of the GPU the processor writes directly: a unified memory, or the window a
    /// discrete card shows.
    DeviceVisible,
}

impl MemoryKind {
    /// Fixed (structure): every kind, in the order of its rank.
    pub const ALL: [MemoryKind; 4] = [
        MemoryKind::Device,
        MemoryKind::Upload,
        MemoryKind::Readback,
        MemoryKind::DeviceVisible,
    ];

    /// Its rank in `ALL`.
    pub const fn rank(self) -> usize {
        self as usize
    }

    /// The text form, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Device => "device",
            Self::Upload => "upload",
            Self::Readback => "readback",
            Self::DeviceVisible => "device_visible",
        }
    }
}

t3dd_base::define_flags! {
    /// What a buffer is used for, compared with each use; each use has its word, as the
    /// commands say it.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct BufferUsage(u32) {
        /// The source of a copy.
        COPY_SOURCE => "copy_source",
        /// The destination of a copy.
        COPY_DESTINATION => "copy_destination",
        /// Read by a shader, through its case in the table.
        SHADER_READ => "shader_read",
        /// Written by a shader, through its case in the table.
        SHADER_WRITE => "shader_write",
        /// Read by the GPU as the arguments or the count of an indirect batch.
        INDIRECT => "indirect",
    }
}

impl BufferUsage {
    /// Whether the GPU writes the buffer by one of these uses.
    pub const fn gpu_writes(self) -> bool {
        self.intersects(Self::COPY_DESTINATION.with(Self::SHADER_WRITE))
    }
}

t3dd_base::define_flags! {
    /// What a texture is used for, compared with each use; each use has its word, as the
    /// commands say it.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct TextureUsage(u32) {
        /// The source of a copy.
        COPY_SOURCE => "copy_source",
        /// The destination of a copy.
        COPY_DESTINATION => "copy_destination",
        /// Read by a shader.
        SHADER_READ => "shader_read",
        /// Written by a shader.
        SHADER_WRITE => "shader_write",
        /// A target of a render pass.
        RENDER_TARGET => "render_target",
        /// A target that lives only through its render pass: cleared or not loaded at its
        /// start, thrown away at its end; with `RENDER_TARGET` alone, in `Device` memory
        /// (§3.16).
        TRANSIENT => "transient",
    }
}

impl TextureUsage {
    /// Why a texture of these uses in `kind` memory cannot be made, when it is transient: a
    /// transient target is a render target alone, in `Device` memory. `None` otherwise.
    pub(crate) fn transient_refusal(self, kind: MemoryKind) -> Option<&'static str> {
        if !self.contains(Self::TRANSIENT) {
            return None;
        }
        if self != Self::TRANSIENT.with(Self::RENDER_TARGET) {
            return Some("a transient texture is a render target alone");
        }
        (kind != MemoryKind::Device).then_some("a transient texture lives in device memory")
    }
}

/// The formats of textures.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TextureFormat {
    /// Four channels of 8 bits, normalized.
    Rgba8Unorm,
    /// Four channels of 8 bits, normalized, in the order of a presentation layer.
    Bgra8Unorm,
    /// Four channels of 16-bit floats.
    Rgba16Float,
    /// Four channels of 32-bit floats.
    Rgba32Float,
    /// One channel of a 32-bit float.
    R32Float,
    /// A depth of a 32-bit float.
    Depth32Float,
}

/// Fixed (format): the bytes of one texel of each format, in the order of the variants of
/// `TextureFormat` (each format's definition).
const TEXEL_BYTES: [u64; 6] = [4, 4, 8, 16, 4, 4];

impl TextureFormat {
    /// Every format, in the order of the variants.
    pub const ALL: [TextureFormat; TEXEL_BYTES.len()] = [
        Self::Rgba8Unorm,
        Self::Bgra8Unorm,
        Self::Rgba16Float,
        Self::Rgba32Float,
        Self::R32Float,
        Self::Depth32Float,
    ];

    /// The least common multiple of `bytes` and of the bytes of a texel of every format: an
    /// offset that is a multiple of it suits a copy of `bytes`' alignment and a copy from a
    /// buffer to a texture of any format. No power of two is assumed; `bytes` is not zero.
    pub const fn texel_multiple(bytes: u64) -> u64 {
        let mut multiple = bytes;
        let mut index = 0;
        while index < Self::ALL.len() {
            multiple = least_common_multiple(multiple, Self::ALL[index].texel_bytes());
            index += 1;
        }
        multiple
    }

    /// The bytes of one texel.
    pub const fn texel_bytes(self) -> u64 {
        TEXEL_BYTES[self as usize]
    }

    /// The text form, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rgba8Unorm => "rgba8_unorm",
            Self::Bgra8Unorm => "bgra8_unorm",
            Self::Rgba16Float => "rgba16_float",
            Self::Rgba32Float => "rgba32_float",
            Self::R32Float => "r32_float",
            Self::Depth32Float => "depth32_float",
        }
    }
}

/// The description of a buffer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BufferDesc {
    /// Its length, in bytes; not zero.
    pub bytes: u64,
    /// Its kind of memory.
    pub kind: MemoryKind,
    /// Its uses.
    pub usage: BufferUsage,
    /// The account of the module that asks it: the memory of the GPU reads by module.
    pub account: MemoryAccount,
    /// Its name, for the commands and the tools.
    pub name: NameId,
}

/// The description of a texture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextureDesc {
    /// Its width in texels; not zero.
    pub width: u32,
    /// Its height in texels; not zero.
    pub height: u32,
    /// Its levels of detail; at least one.
    pub mips: u32,
    /// Its layers; at least one.
    pub layers: u32,
    /// Its samples per texel; at least one.
    pub samples: u32,
    /// Its format.
    pub format: TextureFormat,
    /// Its uses.
    pub usage: TextureUsage,
    /// Its kind of memory.
    pub kind: MemoryKind,
    /// The account of the module that asks it.
    pub account: MemoryAccount,
    /// Its name.
    pub name: NameId,
}

impl TextureDesc {
    /// The texture of `width` × `height` texels of `format` and `usage`, one level, one layer
    /// and one sample, in the memory of the device, under `account` and `name`.
    pub const fn one_level(
        [width, height]: [u32; EXTENT_AXES],
        format: TextureFormat,
        usage: TextureUsage,
        account: MemoryAccount,
        name: NameId,
    ) -> Self {
        Self {
            width,
            height,
            mips: 1,
            layers: 1,
            samples: 1,
            format,
            usage,
            kind: MemoryKind::Device,
            account,
            name,
        }
    }

    /// The bytes of its texels packed without padding, every level, layer and sample: what it
    /// holds, not what an API lays it out in.
    pub fn packed_bytes(&self) -> u64 {
        // Past the bits of an extent, every level is one texel: those levels are counted at
        // once, so that a count of levels never walks more than the bits of an extent.
        let walked = self.mips.min(u32::BITS);
        let mut texels = u64::from(self.mips - walked);
        for level in 0..walked {
            let side = |extent: u32| u64::from(extent.checked_shr(level).unwrap_or(0).max(1));
            texels = texels.saturating_add(side(self.width).saturating_mul(side(self.height)));
        }
        texels
            .saturating_mul(u64::from(self.layers))
            .saturating_mul(u64::from(self.samples))
            .saturating_mul(self.format.texel_bytes())
    }
}

/// The description of a heap, where resources are placed at the offsets their owner chooses
/// (the render graph's aliasing).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HeapDesc {
    /// Its size, in bytes; not zero.
    pub bytes: u64,
    /// The kind of memory of every resource placed in it.
    pub kind: MemoryKind,
    /// The account of the module that asks it.
    pub account: MemoryAccount,
    /// Its name.
    pub name: NameId,
}

/// Where a resource is placed: an offset of a heap its owner made.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Placement {
    /// The heap.
    pub heap: HeapId,
    /// The offset in it, in bytes.
    pub offset: u64,
}

/// Whether a resource may be named now.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResourceState {
    /// Named by a batch, its views written.
    Ready,
    /// Not resident yet: an allocation of its own under Metal before the service point that
    /// commits it, or a resource of an evicted heap under Direct3D 12 before the service point
    /// that makes it resident again. A command that names it is skipped and counted, a view
    /// of a buffer on it is refused; ask again after the next image.
    AwaitingResidency,
}

/// An object of a device, as `destroy` takes it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DeviceObject {
    /// A buffer.
    Buffer(BufferId),
    /// A texture.
    Texture(TextureId),
    /// A heap.
    Heap(HeapId),
    /// A view, by its handle.
    View(ViewId),
    /// A sampler, by its handle.
    Sampler(SamplerId),
}
