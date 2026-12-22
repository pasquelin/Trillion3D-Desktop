//! The words of the memory of a device: its kinds, the uses of a buffer and of a texture, the
//! formats of a texture, the room a resource takes in a heap, and what opening a region of the
//! upload ring gave. The layer and its boundaries say them alike; each boundary turns them into
//! its native values where it calls its API, never into a copy of its own.

use t3dd_math::integer::least_common_multiple;

/// The kind of memory of a resource.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MemoryKind {
    /// Read by the GPU, the fastest: private to the GPU.
    Device,
    /// Written by the processor, read by the GPU.
    Upload,
    /// Written by the GPU, read by the processor, cached.
    Readback,
    /// Memory of the GPU the processor writes directly: a unified memory, or the window a
    /// discrete card shows.
    DeviceVisible,
}

t3dd_base::define_choice_table!(MemoryKind {
    Device,
    Upload,
    Readback,
    DeviceVisible
} read wide);

impl MemoryKind {
    /// The text form, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Device => "device",
            Self::Upload => "upload",
            Self::Readback => "readback",
            Self::DeviceVisible => "device_visible",
        }
    }

    /// Whether the processor sees this memory: no shader may write it.
    #[inline]
    pub const fn visible_to_processor(self) -> bool {
        !matches!(self, Self::Device)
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
        /// start, thrown away at its end; with `RENDER_TARGET` alone, in `Device` memory.
        TRANSIENT => "transient",
    }
}

impl TextureUsage {
    /// Why a texture of these uses in `kind` memory cannot be made, when it is transient: a
    /// transient target is a render target alone, in `Device` memory. `None` otherwise.
    pub fn transient_refusal(self, kind: MemoryKind) -> Option<&'static str> {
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
    /// One channel of a 32-bit unsigned integer: every bit kept, never blended, cleared to zero
    /// alone. Last, so that no rank already written moves.
    R32Uint,
}

/// Fixed (format): the bytes of one texel of each format, at the rank of the format (each
/// format's definition): a format added or removed without its line stops the compilation.
const TEXEL_BYTES: [u64; TextureFormat::ALL.len()] = [4, 4, 8, 16, 4, 4, 4];

t3dd_base::define_choice_table!(TextureFormat {
    Rgba8Unorm,
    Bgra8Unorm,
    Rgba16Float,
    Rgba32Float,
    R32Float,
    Depth32Float,
    R32Uint
} read byte word);

impl TextureFormat {
    /// The bytes of the largest texel of the formats.
    pub const LARGEST_TEXEL: u64 = {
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

    /// The least common multiple of `bytes` and of the bytes of a texel of every format, as the
    /// count of 32 bits an alignment is told in: an offset that is a multiple of it suits a copy of
    /// `bytes`' alignment and a copy from a buffer to a texture of any format. No power of two is
    /// assumed; `bytes` is not zero. It is `bytes` itself when the texel of every format divides
    /// `bytes`. For a constant: a multiple past 64 bits, or past 32, stops the compilation, never
    /// a product wrapped in silence.
    pub const fn texel_alignment(bytes: u64) -> u32 {
        let mut multiple = bytes;
        let mut index = 0;
        while index < Self::ALL.len() {
            multiple = match least_common_multiple(multiple, Self::ALL[index].texel_bytes()) {
                Some(next) => next,
                None => panic!("a texel alignment fits 64 bits"),
            };
            index += 1;
        }
        t3dd_base::exact_u32_of_u64(multiple)
    }

    /// The bytes of one texel as a step of 32 bits, the count a copy's steps are reckoned in:
    /// the one narrowing, which never cuts a bit, every texel fitting 32 bits (checked when it
    /// compiles, on [`TextureFormat::LARGEST_TEXEL`]).
    #[inline]
    pub const fn texel_step(self) -> u32 {
        const { assert!(TextureFormat::LARGEST_TEXEL <= u32::MAX as u64) };
        self.texel_bytes() as u32
    }

    /// The bytes of one texel.
    pub const fn texel_bytes(self) -> u64 {
        TEXEL_BYTES[self.rank()]
    }

    /// Whether the format is a format of depth.
    pub const fn is_depth(self) -> bool {
        matches!(self, Self::Depth32Float)
    }

    /// Whether the format holds integers: no blending, and a clear to zero alone, its colour being
    /// told in floats, which do not hold every integer of 32 bits.
    pub const fn is_integer(self) -> bool {
        matches!(self, Self::R32Uint)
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
            Self::R32Uint => "r32_uint",
        }
    }
}

/// What a resource takes in a heap, as the API gives it; for a heap, what the API makes for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Footprint {
    /// Its size, in bytes.
    pub bytes: u64,
    /// The alignment of its offset, in bytes: a power of two; for a heap, which has no offset,
    /// the step its size is rounded to.
    pub align: u64,
}

/// What opening a region of the upload ring gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RegionOutcome {
    /// Open: its slices may be taken; empty, for a new turn, or, given no value, open already,
    /// as it was.
    Opened,
    /// The GPU has not reached the value its last image was submitted at, or a slice of its
    /// turn before is alive: nothing changed, nothing waited.
    NotYet,
}

#[cfg(test)]
mod tests {
    use super::{BufferUsage, MemoryKind, TextureFormat, TextureUsage};

    #[test]
    fn the_texel_alignment_suits_every_format() {
        assert_eq!(TextureFormat::texel_alignment(12), 48);
        assert_eq!(TextureFormat::texel_alignment(3), 48);
        assert_eq!(TextureFormat::texel_alignment(16), 16);
        assert_eq!(TextureFormat::LARGEST_TEXEL, 16);
        assert_eq!(TextureFormat::Rgba32Float.texel_step(), 16);
    }

    /// The integer format is told apart from the float of its size, and comes last: the ranks of the
    /// formats before it are those written. Fault seen failing: `R32Float` said an integer.
    #[test]
    fn the_integer_format_is_last_and_told_apart() {
        let integers: Vec<TextureFormat> = TextureFormat::ALL
            .into_iter()
            .filter(|format| format.is_integer())
            .collect();
        assert_eq!(integers, [TextureFormat::R32Uint]);
        assert_eq!(TextureFormat::ALL.last(), Some(&TextureFormat::R32Uint));
        assert_eq!(TextureFormat::R32Uint.texel_bytes(), 4);
        assert!(!TextureFormat::R32Uint.is_depth());
    }

    #[test]
    #[should_panic(expected = "a texel alignment fits 64 bits")]
    fn a_texel_alignment_past_64_bits_stops() {
        let _ = TextureFormat::texel_alignment(u64::MAX);
    }

    #[test]
    // The refusal of the one exact narrowing of the foundation (`t3dd_base::exact_u32_of_u64`).
    #[should_panic(expected = "a value narrowed exactly fits the narrower width")]
    fn a_texel_alignment_past_32_bits_stops() {
        let _ = TextureFormat::texel_alignment(u64::from(u32::MAX) + 1);
    }

    #[test]
    fn only_device_memory_is_hidden_from_the_processor() {
        let hidden: Vec<MemoryKind> = MemoryKind::ALL
            .into_iter()
            .filter(|kind| !kind.visible_to_processor())
            .collect();
        assert_eq!(hidden, [MemoryKind::Device]);
    }

    #[test]
    fn the_gpu_writes_by_a_destination_or_a_shader_write() {
        assert!(BufferUsage::COPY_DESTINATION.gpu_writes());
        assert!(BufferUsage::SHADER_WRITE.gpu_writes());
        assert!(
            !BufferUsage::COPY_SOURCE
                .with(BufferUsage::INDIRECT)
                .gpu_writes()
        );
    }

    #[test]
    fn a_transient_texture_is_a_render_target_alone_in_device_memory() {
        let transient = TextureUsage::TRANSIENT.with(TextureUsage::RENDER_TARGET);
        assert_eq!(transient.transient_refusal(MemoryKind::Device), None);
        assert!(transient.transient_refusal(MemoryKind::Upload).is_some());
        assert!(
            transient
                .with(TextureUsage::SHADER_READ)
                .transient_refusal(MemoryKind::Device)
                .is_some()
        );
        assert_eq!(
            TextureUsage::SHADER_READ.transient_refusal(MemoryKind::Upload),
            None
        );
    }
}
