//! The format of a command tape, written whole here: every code of operation, those the
//! realizations encode only later included (a code not encoded yet is skipped by the encoder
//! with `gpu.path_blocked` and its reason).
//!
//! A tape is a list of **words** of 32 bits in chunks of the reservoir of its device. A
//! command is one header word (its code of operation in the low half, the count of the words
//! that follow in the high half), then its words: handles (kind and index, then generation),
//! offsets and sizes (two words each, low first), counts, cuts, pushed data. No pointer, no
//! native object, no destructor: a tape is thrown away by giving its chunks back. A command
//! never straddles two chunks: the last word of a chunk links the next one, and a command that
//! does not fit the rest of a chunk is written at the start of the next, the rest closed by
//! one `ChunkEnd` word. A tape counts its words as it is written: once finished, the cost of
//! its encoding is known without an estimate.

use core::sync::atomic::{AtomicU32, Ordering};

use t3dd_base::RawHandle;
use t3dd_collections::NameId;

use crate::model::handles::{AccelId, BufferId, PipelineId, TextureId};

/// Fixed (format): where the count of the words of a command starts in its header word.
pub(crate) const LENGTH_SHIFT: u32 = 16;
/// Fixed (format): the code of operation in a header word.
pub(crate) const OPCODE_MASK: u32 = (1 << LENGTH_SHIFT) - 1;
/// Fixed (format): the most words a command carries after its header.
pub(crate) const MAX_COMMAND_WORDS: u32 = u32::MAX >> LENGTH_SHIFT;
/// Fixed (format): where the kind of a handle starts in its first word.
const KIND_SHIFT: u32 = 28;
/// Fixed (format): the index of a handle in its first word: 2^28 slots, past the highest bound
/// of every table of handles (`gpu.objects.*`, `gpu.table.resource_slots`).
const INDEX_MASK: u32 = (1 << KIND_SHIFT) - 1;
/// Fixed (format): the words of a handle, and of a value of 64 bits: two.
pub(crate) const PAIR: usize = 2;
/// The axes of an extent copied, its width and its height: the two parts of a size of the plane,
/// the foundation's (`t3dd_math::PAIR_PARTS`).
pub const EXTENT_AXES: usize = t3dd_math::PAIR_PARTS;
/// Fixed (format): the channels of a colour of a clear.
pub const CHANNELS: usize = 4;
/// Fixed (format): the fields of a place in a texture after its handle: level, layer, x, y.
pub const PLACE_FIELDS: usize = 4;
/// The axes of a count of groups, written once with the boundaries (`t3dd_gpu_words`).
pub use t3dd_gpu_words::GROUP_AXES;
/// Fixed (format): a fill starts and ends on a word of four bytes, the word it repeats, on every
/// realization (Metal asks it under macOS: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 206).
pub const FILL_ALIGN: u64 = 4;

/// Whether `bytes` bytes from the offset `from` and from the offset `to` of one buffer share a
/// byte.
#[inline]
pub fn ranges_overlap(from: u64, to: u64, bytes: u64) -> bool {
    from < to.saturating_add(bytes) && to < from.saturating_add(bytes)
}

/// Whether `extent` texels from the place `from` and from the place `to` of one texture share a
/// texel: the same level and layer, and rectangles that cross on both axes.
pub fn places_overlap(
    from: [u32; PLACE_FIELDS],
    to: [u32; PLACE_FIELDS],
    extent: [u32; EXTENT_AXES],
) -> bool {
    let [from_level, from_layer, from_x, from_y] = from.map(u64::from);
    let [to_level, to_layer, to_x, to_y] = to.map(u64::from);
    let [width, height] = extent.map(u64::from);
    from_level == to_level
        && from_layer == to_layer
        && from_x < to_x + width
        && to_x < from_x + width
        && from_y < to_y + height
        && to_y < from_y + height
}

/// The codes of operation of a tape, every one the model has, each written by its rank.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Opcode {
    /// The rest of a chunk is empty: the reader follows its link word.
    ChunkEnd,
    /// Opens a render pass: its attachments and what is done at their load and store.
    BeginRender,
    /// A group of synchronization cuts, at a boundary of passes or inside one.
    Cuts,
    /// Binds a pipeline.
    SetPipeline,
    /// Data pushed to the shaders.
    PushData,
    /// A draw.
    Draw,
    /// Draws whose arguments and count the GPU reads.
    DrawIndirect,
    /// One draw whose four arguments the GPU reads, without a count
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (b)).
    DrawOneIndirect,
    /// A draw of mesh groups.
    DrawMesh,
    /// Mesh draws whose arguments and count the GPU reads.
    DrawMeshIndirect,
    /// A dispatch of compute groups.
    Dispatch,
    /// A dispatch whose groups the GPU reads.
    DispatchIndirect,
    /// The next tile phase of a render pass.
    NextPhase,
    /// A copy between two buffers.
    CopyBuffer,
    /// A copy between a buffer and a texture, or two textures.
    CopyTexture,
    /// Fills a range of a buffer with one 32-bit value.
    FillBuffer,
    /// Builds or updates an acceleration structure.
    BuildAccel,
    /// Opens a range of timing.
    BeginTiming,
    /// Closes the last range of timing opened.
    EndTiming,
    /// Copies a source into a slot of a readback ring.
    ReadBack,
    /// The resources the pass declares and their accesses: at the head of its tape only,
    /// never read as a command (`CommandTape::accesses`).
    Accesses,
}

t3dd_base::define_choice_table!(pub(crate) Opcode {
    ChunkEnd,
    BeginRender,
    Cuts,
    SetPipeline,
    PushData,
    Draw,
    DrawIndirect,
    DrawOneIndirect,
    DrawMesh,
    DrawMeshIndirect,
    Dispatch,
    DispatchIndirect,
    NextPhase,
    CopyBuffer,
    CopyTexture,
    FillBuffer,
    BuildAccel,
    BeginTiming,
    EndTiming,
    ReadBack,
    Accesses
} read word);

impl Opcode {
    /// The name of the code, as a report says which command was skipped.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ChunkEnd => "chunk_end",
            Self::BeginRender => "begin_render",
            Self::Cuts => "cuts",
            Self::SetPipeline => "set_pipeline",
            Self::PushData => "push_data",
            Self::Draw => "draw",
            Self::DrawIndirect => "draw_indirect",
            Self::DrawOneIndirect => "draw_one_indirect",
            Self::DrawMesh => "draw_mesh",
            Self::DrawMeshIndirect => "draw_mesh_indirect",
            Self::Dispatch => "dispatch",
            Self::DispatchIndirect => "dispatch_indirect",
            Self::NextPhase => "next_phase",
            Self::CopyBuffer => "copy_buffer",
            Self::CopyTexture => "copy_texture",
            Self::FillBuffer => "fill_buffer",
            Self::BuildAccel => "build_accel",
            Self::BeginTiming => "begin_timing",
            Self::EndTiming => "end_timing",
            Self::ReadBack => "read_back",
            Self::Accesses => "accesses",
        }
    }

    /// Whether the command copies: a copy, a fill or a read back, which a render pass never
    /// holds (`COPY_INSIDE_RENDER_PASS`), on every realization.
    pub const fn copies(self) -> bool {
        matches!(
            self,
            Self::CopyBuffer | Self::CopyTexture | Self::FillBuffer | Self::ReadBack
        )
    }

    /// Whether the command draws, with direct or indirect arguments.
    pub(crate) const fn draws(self) -> bool {
        matches!(
            self,
            Self::Draw
                | Self::DrawIndirect
                | Self::DrawOneIndirect
                | Self::DrawMesh
                | Self::DrawMeshIndirect
        )
    }
}

/// The header word of a command of `opcode` followed by `words` words.
pub(crate) const fn header(opcode: Opcode, words: u32) -> u32 {
    opcode.word() | words << LENGTH_SHIFT
}

/// The code and the count of the words that follow, read from a header word; `None` for a
/// code the format does not have.
pub(crate) fn read_header(word: u32) -> Option<(Opcode, u32)> {
    Some((Opcode::from_word(word & OPCODE_MASK)?, word >> LENGTH_SHIFT))
}

/// The kinds of object a handle word names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum HandleKind {
    /// A buffer of the device.
    Buffer,
    /// A texture of the device.
    Texture,
    /// A pipeline.
    Pipeline,
    /// An acceleration structure.
    Accel,
    /// The buffer of the upload ring of the device: index and generation 0.
    Upload,
}

t3dd_base::define_choice_table!(pub(crate) HandleKind {
    Buffer,
    Texture,
    Pipeline,
    Accel,
    Upload
} read word);

/// A handle as a tape holds it: its kind, its index and its generation, in two words.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HandleWord {
    /// What it names.
    pub kind: HandleKind,
    /// The index of its slot.
    pub index: u32,
    /// The generation of its occupant.
    pub generation: u32,
}

impl HandleWord {
    /// Fixed (format): the words of a handle.
    pub(crate) const WORDS: u32 = t3dd_base::exact_u32_of_usize(PAIR);

    /// The handle of the buffer of the upload ring.
    pub(crate) const UPLOAD: Self = Self {
        kind: HandleKind::Upload,
        index: 0,
        generation: 0,
    };

    /// `raw`, of `kind`.
    pub(crate) const fn of(kind: HandleKind, raw: RawHandle) -> Self {
        Self {
            kind,
            index: raw.index(),
            generation: raw.generation().get(),
        }
    }

    /// The two words.
    pub(crate) const fn words(self) -> [u32; PAIR] {
        [
            self.kind.word() << KIND_SHIFT | (self.index & INDEX_MASK),
            self.generation,
        ]
    }

    /// The handle the two words `first` and `second` hold; `None` for a kind the format does
    /// not have.
    pub(crate) fn read(first: u32, second: u32) -> Option<Self> {
        let kind = HandleKind::from_word(first >> KIND_SHIFT)?;
        Some(Self {
            kind,
            index: first & INDEX_MASK,
            generation: second,
        })
    }
}

/// The buffer a range lies in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BufferRef {
    /// A buffer of the device.
    Buffer(BufferId),
    /// The buffer of the upload ring: what `PassRecorder::upload` gives.
    Upload,
}

impl BufferRef {
    /// Its handle word.
    pub(crate) const fn handle(self) -> HandleWord {
        match self {
            Self::Buffer(id) => HandleWord::of(HandleKind::Buffer, id.raw()),
            Self::Upload => HandleWord::UPLOAD,
        }
    }
}

/// A range of bytes of a buffer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BufferRange {
    /// The buffer.
    pub buffer: BufferRef,
    /// The first byte.
    pub offset: u64,
    /// The bytes.
    pub bytes: u64,
}

/// The arguments of a draw.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct DrawArgs {
    /// The vertices of an instance.
    pub vertex_count: u32,
    /// The instances.
    pub instance_count: u32,
    /// The first vertex.
    pub first_vertex: u32,
    /// The first instance.
    pub first_instance: u32,
}

/// Fixed (format): the bytes of the arguments of one draw the GPU reads, the four words of
/// [`DrawArgs`] (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (b)); the same on every API.
pub const DRAW_ARGS_BYTES: u64 = size_of::<DrawArgs>() as u64;

/// Draws whose arguments and count the GPU reads (level 1 everywhere, §3.15).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct IndirectBatch {
    /// The arguments, one record of `stride` bytes per draw.
    pub args: BufferRange,
    /// The count, one 32-bit value the GPU wrote.
    pub count: BufferRange,
    /// The most draws read, whatever the count says.
    pub max_count: u32,
    /// The bytes of one record of arguments.
    pub stride: u32,
}

/// A copy between two buffers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BufferCopy {
    /// Where the bytes are read.
    pub from: BufferRange,
    /// The buffer written, and the first byte written; as many bytes as `from` holds.
    pub to: BufferId,
    /// The first byte written.
    pub to_offset: u64,
}

/// A place in a texture: its level, its layer and the texel of a corner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TextureRegion {
    /// The texture.
    pub texture: TextureId,
    /// The level of detail.
    pub mip: u32,
    /// The layer.
    pub layer: u32,
    /// The column of the corner, in texels.
    pub x: u32,
    /// The row of the corner, in texels.
    pub y: u32,
}

impl TextureRegion {
    /// The corner of the first level of the first layer of `texture`.
    pub const fn corner(texture: TextureId) -> Self {
        Self {
            texture,
            mip: 0,
            layer: 0,
            x: 0,
            y: 0,
        }
    }

    /// Its handle word and its place, `[mip, layer, x, y]`.
    const fn place(&self) -> (HandleWord, [u32; PLACE_FIELDS]) {
        (
            HandleWord::of(HandleKind::Texture, self.texture.raw()),
            [self.mip, self.layer, self.x, self.y],
        )
    }
}

/// The texels of a buffer laid out in rows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BufferTexels {
    /// The bytes, from the first texel.
    pub range: BufferRange,
    /// The bytes from the start of a row to the start of the next.
    pub row_bytes: u32,
}

/// A copy of texels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TextureCopy {
    /// From the rows of a buffer into a texture.
    BufferToTexture {
        /// The rows read.
        from: BufferTexels,
        /// Where they are written.
        to: TextureRegion,
        /// The width and the height copied, in texels.
        extent: [u32; EXTENT_AXES],
    },
    /// From a texture into the rows of a buffer.
    TextureToBuffer {
        /// Where the texels are read.
        from: TextureRegion,
        /// The rows written.
        to: BufferTexels,
        /// The width and the height copied, in texels.
        extent: [u32; EXTENT_AXES],
    },
    /// From a texture into another, of the same format.
    TextureToTexture {
        /// Where the texels are read.
        from: TextureRegion,
        /// Where they are written.
        to: TextureRegion,
        /// The width and the height copied, in texels.
        extent: [u32; EXTENT_AXES],
    },
}

impl TextureCopy {
    /// Its kind.
    pub(crate) const fn kind(&self) -> CopyKind {
        match self {
            Self::BufferToTexture { .. } => CopyKind::BufferToTexture,
            Self::TextureToBuffer { .. } => CopyKind::TextureToBuffer,
            Self::TextureToTexture { .. } => CopyKind::TextureToTexture,
        }
    }
}

/// The kinds of a copy of texels, as their word, their rank, says them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyKind {
    /// From the rows of a buffer into a texture.
    BufferToTexture,
    /// From a texture into the rows of a buffer.
    TextureToBuffer,
    /// From a texture into another.
    TextureToTexture,
}

t3dd_base::define_choice_table!(pub(crate) CopyKind {
    BufferToTexture,
    TextureToBuffer,
    TextureToTexture
} read word pub);

/// The kinds of the source of a read back, as their word, their rank, says them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReadKind {
    /// A range of a buffer, copied whole into the case.
    Buffer,
    /// A place of a texture, its rows copied into the case at their pitch.
    Texture,
}

t3dd_base::define_choice_table!(pub(crate) ReadKind { Buffer, Texture } read word pub);

/// What a render pass does with an attachment at its start.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LoadAction {
    /// Its content is kept.
    Load,
    /// It is cleared to one colour, linear, each channel in the unit of its format.
    Clear([f32; CHANNELS]),
    /// Its content does not matter.
    DontCare,
}

/// The kinds of a load action, as their word says them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
enum LoadKind {
    Load,
    Clear,
    DontCare,
}

t3dd_base::define_choice_table!(pub(crate) LoadKind {
    Load,
    Clear,
    DontCare
} read word);

/// What a render pass does with an attachment at its end.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StoreAction {
    /// Its content is written to memory.
    Store,
    /// Its content does not matter after the pass.
    DontCare,
}

/// A colour attachment of a render pass.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ColorAttachment {
    /// The texture, its level and its layer (`x` and `y` are not read).
    pub target: TextureRegion,
    /// At the start of the pass.
    pub load: LoadAction,
    /// At its end.
    pub store: StoreAction,
}

/// The depth attachment of a render pass.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DepthAttachment {
    /// The texture, its level and its layer (`x` and `y` are not read).
    pub target: TextureRegion,
    /// At the start of the pass; a clear writes its first channel as the depth.
    pub load: LoadAction,
    /// At its end.
    pub store: StoreAction,
}

/// A render pass, or the part of one a tape holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RenderPassDesc<'a> {
    /// Its colour attachments.
    pub colors: &'a [ColorAttachment],
    /// Its depth attachment.
    pub depth: Option<DepthAttachment>,
    /// The pass goes on from the tape before: the load actions are not done again.
    pub resumes: bool,
    /// The pass goes on in the next tape: the store actions wait for its last tape.
    pub suspends: bool,
}

/// The label of a range of timing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimingLabel(pub NameId);

impl TimingLabel {
    /// The label of the word a `BeginTiming` carries, or `None` for a number no name has.
    pub fn from_word(word: u32) -> Option<Self> {
        NameId::from_raw(word).map(Self)
    }
}

/// An acceleration structure built or updated.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AccelBuild {
    /// The structure.
    pub accel: AccelId,
    /// What it is built from.
    pub source: BufferRange,
    /// The memory the build works in.
    pub scratch: BufferRange,
    /// An update of a structure built already, rather than a build.
    pub update: bool,
}

/// Fixed (format): the words of an offset or a size of 64 bits.
pub(crate) const WIDE_WORDS: u32 = t3dd_base::exact_u32_of_usize(PAIR);
/// Fixed (format): the words of a range of a buffer: its handle, its offset, its bytes.
pub(crate) const RANGE_WORDS: u32 = HandleWord::WORDS + 2 * WIDE_WORDS;
/// Fixed (format): the words of a place in a texture: its handle, level, layer, x, y.
pub(crate) const REGION_WORDS: u32 =
    HandleWord::WORDS + t3dd_base::exact_u32_of_usize(PLACE_FIELDS);
/// Fixed (format): the words of the rows of a buffer: its range and the bytes of a row.
pub(crate) const TEXELS_WORDS: u32 = RANGE_WORDS + 1;
/// Fixed (format): the words of an attachment: its place, its load (its kind and four
/// channels), its store.
pub(crate) const ATTACHMENT_WORDS: u32 =
    REGION_WORDS + 1 + t3dd_base::exact_u32_of_usize(CHANNELS) + 1;
/// Fixed (format): the words of a batch of indirect draws: two ranges, the most draws and the
/// bytes of a record.
pub(crate) const INDIRECT_WORDS: u32 = 2 * RANGE_WORDS + 2;
/// Fixed (format): the words of a read back before its source: the rank and the generation of
/// its ring, its case, the kind of its source.
pub(crate) const READ_BACK_HEAD_WORDS: u32 = 4;
/// Fixed (format): the words of the source of a read back from a texture: its place, its
/// extent, the format its caller declares, the bytes of a row in the case.
pub(crate) const READ_TEXTURE_WORDS: u32 =
    REGION_WORDS + t3dd_base::exact_u32_of_usize(EXTENT_AXES) + 1 + WIDE_WORDS;

/// Fixed (format): the words of a typical command of the worst image the reservoir holds: an
/// indirect draw, the end of the chain of fallbacks of the driving by the GPU (§3.10), its
/// header included. The rule of `gpu.tape.chunks` counts the worst image with it.
pub(crate) const TYPICAL_COMMAND_WORDS: u32 = 1 + INDIRECT_WORDS;

/// Fixed (format): where the count of the depth attachments starts in the first word of a render
/// pass, the colors below it.
const DEPTH_COUNT_SHIFT: u32 = u16::BITS;

/// The first word of a render pass: the count of its color attachments in its low half, that of
/// its depth attachments in its high half (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2). Written by
/// the recorder, read by the cut, the reference and the realizations: one writing of the word.
/// A pass names at most as many attachments as the words of one command hold, far below a half.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RenderCounts(u32);

impl RenderCounts {
    /// The word of `colors` color attachments and `depth` depth attachments.
    pub(crate) const fn of(colors: u32, depth: u32) -> Self {
        Self(colors | depth << DEPTH_COUNT_SHIFT)
    }

    /// The counts a tape holds in `word`.
    pub const fn from_word(word: u32) -> Self {
        Self(word)
    }

    /// The word a tape holds.
    pub(crate) const fn word(self) -> u32 {
        self.0
    }

    /// The count of the color attachments.
    pub const fn colors(self) -> u32 {
        self.0 & ((1 << DEPTH_COUNT_SHIFT) - 1)
    }

    /// The count of the depth attachments.
    pub const fn depth(self) -> u32 {
        self.0 >> DEPTH_COUNT_SHIFT
    }

    /// The count of every attachment the pass names, in the order they follow: the colors, then
    /// the depth.
    pub(crate) const fn attachments(self) -> u32 {
        self.colors() + self.depth()
    }
}

/// The kind of a load action, as a word.
const fn load_kind(load: LoadAction) -> u32 {
    (match load {
        LoadAction::Load => LoadKind::Load,
        LoadAction::Clear(_) => LoadKind::Clear,
        LoadAction::DontCare => LoadKind::DontCare,
    })
    .word()
}

/// The kinds of a store action, as their word, their rank, says them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum StoreKind {
    Store,
    DontCare,
}

t3dd_base::define_choice_table!(pub(crate) StoreKind { Store, DontCare } word);

/// Where the words of a command are written: the recorder, which writes them into its
/// chunks, or a test.
pub(crate) trait WordSink {
    /// Writes one word.
    fn word(&mut self, word: u32);

    /// Writes the words of `value`.
    fn wide(&mut self, value: u64) {
        self.word(t3dd_base::low_half(value));
        self.word(t3dd_base::high_half(value));
    }

    /// Writes a handle.
    fn handle(&mut self, handle: HandleWord) {
        let [first, second] = handle.words();
        self.word(first);
        self.word(second);
    }

    /// Writes a range of a buffer.
    fn range(&mut self, range: &BufferRange) {
        self.span(range.buffer.handle(), range.offset, range.bytes);
    }

    /// Writes a range of the buffer `buffer` names: its handle, its offset and its bytes.
    fn span(&mut self, buffer: HandleWord, offset: u64, bytes: u64) {
        self.handle(buffer);
        self.wide(offset);
        self.wide(bytes);
    }

    /// Writes a place in a texture.
    fn region(&mut self, region: &TextureRegion) {
        let (texture, place) = region.place();
        self.place(texture, place);
    }

    /// Writes the place `[mip, layer, x, y]` of the texture `texture` names.
    fn place(&mut self, texture: HandleWord, place: [u32; PLACE_FIELDS]) {
        self.handle(texture);
        for word in place {
            self.word(word);
        }
    }

    /// Writes the rows of a buffer.
    fn texels(&mut self, texels: &BufferTexels) {
        self.range(&texels.range);
        self.word(texels.row_bytes);
    }

    /// Writes an attachment.
    fn attachment(&mut self, target: &TextureRegion, load: LoadAction, store: StoreAction) {
        let (texture, place) = target.place();
        self.attachment_at(texture, place, load, store == StoreAction::Store);
    }

    /// Writes an attachment at the place `place` of the texture `texture` names, stored or
    /// not.
    fn attachment_at(
        &mut self,
        texture: HandleWord,
        place: [u32; PLACE_FIELDS],
        load: LoadAction,
        stored: bool,
    ) {
        self.place(texture, place);
        self.word(load_kind(load));
        let clear = match load {
            LoadAction::Clear(colour) => colour,
            LoadAction::Load | LoadAction::DontCare => [0.0; CHANNELS],
        };
        for channel in clear {
            self.word(channel.to_bits());
        }
        let kind = if stored {
            StoreKind::Store
        } else {
            StoreKind::DontCare
        };
        self.word(kind.word());
    }

    /// Writes a batch of indirect draws.
    fn indirect(&mut self, batch: &IndirectBatch) {
        self.range(&batch.args);
        self.range(&batch.count);
        self.word(batch.max_count);
        self.word(batch.stride);
    }
}

/// A handle word of a pipeline.
pub(crate) const fn pipeline_word(pipeline: PipelineId) -> HandleWord {
    HandleWord::of(HandleKind::Pipeline, pipeline.raw())
}

/// A handle word of an acceleration structure.
pub(crate) const fn accel_word(accel: AccelId) -> HandleWord {
    HandleWord::of(HandleKind::Accel, accel.raw())
}

/// The words of a command, read in order: what the encoder of a realization walks. The words
/// live in the chunks of the reservoir, each an atomic word written by one recorder and read
/// once its tape is finished: every load is relaxed, a plain load on every machine, the
/// handing of the finished tape to the encoder ordering it after the writes.
#[derive(Clone, Copy, Debug)]
pub struct CommandWords<'w> {
    words: &'w [AtomicU32],
    at: usize,
}

impl<'w> CommandWords<'w> {
    /// The words `words` of one command, its header excluded.
    pub(crate) fn new(words: &'w [AtomicU32]) -> Self {
        Self { words, at: 0 }
    }

    /// The count of its words.
    pub fn len(&self) -> usize {
        self.words.len()
    }

    /// Whether it has no word.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The count of the words not read yet.
    pub fn left(&self) -> usize {
        self.words.len().saturating_sub(self.at)
    }

    /// The next word; 0 past the end (a command shorter than its format never comes from a
    /// recorder).
    pub fn word(&mut self) -> u32 {
        // Relaxed: see the type.
        let word = self
            .words
            .get(self.at)
            .map_or(0, |word| word.load(Ordering::Relaxed));
        self.at += 1;
        word
    }

    /// Writes the next words into `slice`, the `bytes` bytes of pushed data they carry: one word
    /// of the tape per word of the slice, its last one cut to the bytes asked. The one writing of
    /// pushed data, on every realization.
    pub fn write_pushed(&mut self, bytes: u32, slice: &mut crate::UploadBytes<'_>) {
        let bytes = crate::retire::widen(bytes);
        for at in (0..bytes).step_by(size_of::<u32>()) {
            let word = self.word().to_le_bytes();
            let left = bytes - at;
            // A slice holds the bytes asked: the write is never refused.
            let _ = slice.write(at, word.get(..left).unwrap_or(&word));
        }
    }

    /// The next value of 64 bits.
    pub fn wide(&mut self) -> u64 {
        let low = self.word();
        t3dd_base::word_of_halves(low, self.word())
    }

    /// The next handle; `None` for a kind the format does not have.
    pub fn handle(&mut self) -> Option<HandleWord> {
        let first = self.word();
        HandleWord::read(first, self.word())
    }

    /// The next range: its handle, its offset and its bytes.
    pub fn range(&mut self) -> Option<(HandleWord, u64, u64)> {
        let handle = self.handle();
        let offset = self.wide();
        let bytes = self.wide();
        Some((handle?, offset, bytes))
    }

    /// The next place in a texture: its handle and `[mip, layer, x, y]`.
    pub fn region(&mut self) -> Option<(HandleWord, [u32; PLACE_FIELDS])> {
        let handle = self.handle();
        let place = core::array::from_fn(|_| self.word());
        Some((handle?, place))
    }

    /// The next rows of a buffer: their range and the bytes of a row.
    pub fn texels(&mut self) -> Option<((HandleWord, u64, u64), u32)> {
        let range = self.range();
        let row_bytes = self.word();
        Some((range?, row_bytes))
    }

    /// The next attachment: its place, its load action and whether it is stored.
    pub fn attachment(&mut self) -> Option<((HandleWord, [u32; PLACE_FIELDS]), LoadAction, bool)> {
        let region = self.region();
        let kind = LoadKind::from_word(self.word());
        let colour: [f32; CHANNELS] = core::array::from_fn(|_| f32::from_bits(self.word()));
        let load = match kind? {
            LoadKind::Load => LoadAction::Load,
            LoadKind::Clear => LoadAction::Clear(colour),
            LoadKind::DontCare => LoadAction::DontCare,
        };
        let stored = self.word() == StoreKind::Store.word();
        Some((region?, load, stored))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::test_support::handle_at_generation;

    /// The words written, for a test.
    struct Words(Vec<u32>);

    impl WordSink for Words {
        fn word(&mut self, word: u32) {
            self.0.push(word);
        }
    }

    #[test]
    fn every_code_reads_back_from_its_header() {
        for (value, opcode) in Opcode::ALL.iter().enumerate() {
            let words = u32::try_from(value).unwrap_or(0) * 3 + 1;
            assert_eq!(read_header(header(*opcode, words)), Some((*opcode, words)));
        }
        assert_eq!(read_header(Opcode::ALL.len() as u32), None);
    }

    #[test]
    fn handles_ranges_and_attachments_read_back_as_written() {
        let raw = handle_at_generation(12_345, 7);
        let range = BufferRange {
            buffer: BufferRef::Buffer(BufferId::from_raw(raw)),
            offset: u64::from(u32::MAX) + 9,
            bytes: 4_096,
        };
        let target = TextureRegion {
            texture: TextureId::from_raw(raw),
            mip: 1,
            layer: 2,
            x: 3,
            y: 4,
        };
        let mut sink = Words(Vec::new());
        sink.range(&range);
        sink.range(&BufferRange {
            buffer: BufferRef::Upload,
            ..range
        });
        sink.attachment(
            &target,
            LoadAction::Clear([0.25, 0.5, 0.75, 1.0]),
            StoreAction::Store,
        );
        assert_eq!(
            sink.0.len(),
            usize::try_from(2 * RANGE_WORDS + ATTACHMENT_WORDS).unwrap_or(0)
        );
        let words: Vec<AtomicU32> = sink.0.iter().copied().map(AtomicU32::new).collect();
        let mut read = CommandWords::new(&words);
        let buffer = HandleWord::of(HandleKind::Buffer, raw);
        assert_eq!(read.range(), Some((buffer, range.offset, range.bytes)));
        assert_eq!(
            read.range(),
            Some((HandleWord::UPLOAD, range.offset, range.bytes))
        );
        let texture = HandleWord::of(HandleKind::Texture, raw);
        assert_eq!(
            read.attachment(),
            Some((
                (texture, [1, 2, 3, 4]),
                LoadAction::Clear([0.25, 0.5, 0.75, 1.0]),
                true
            ))
        );
        assert_eq!(read.left(), 0);
    }
}
