//! The kinds of memory and the descriptions of what a device makes in it: buffers, textures,
//! heaps, and where a resource is placed. A realization says which native type serves each
//! kind; on a unified memory, `Device` and `DeviceVisible` are one. The kinds, the uses and the
//! formats are the words the layer shares with its boundaries (`t3dd_gpu_words`).

use t3dd_alloc::MemoryAccount;
use t3dd_base::RawHandle;
use t3dd_collections::NameId;

use crate::binding::{SamplerId, ViewId};
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::tape::format::EXTENT_AXES;

pub use t3dd_gpu_words::{BufferUsage, MemoryKind, TextureFormat, TextureUsage};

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

/// The kind of a `DeviceObject`, without its handle: what a cut of the tape packs, as its rank.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum DeviceObjectKind {
    Buffer,
    Texture,
    Heap,
    View,
    Sampler,
}

t3dd_base::define_choice_table!(pub(crate) DeviceObjectKind {
    Buffer,
    Texture,
    Heap,
    View,
    Sampler
} read word);

impl DeviceObject {
    /// Its kind and its raw handle.
    pub(crate) const fn kind_and_raw(self) -> (DeviceObjectKind, RawHandle) {
        match self {
            Self::Buffer(id) => (DeviceObjectKind::Buffer, id.raw()),
            Self::Texture(id) => (DeviceObjectKind::Texture, id.raw()),
            Self::Heap(id) => (DeviceObjectKind::Heap, id.raw()),
            Self::View(id) => (DeviceObjectKind::View, id.raw()),
            Self::Sampler(id) => (DeviceObjectKind::Sampler, id.raw()),
        }
    }
}
