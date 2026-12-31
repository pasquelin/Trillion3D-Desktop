//! The pass of drawing and its commands
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
//! §14, lot `metal-pont-dessin`; F16a widened, F16b, F16c, F16d, F16v of the audit: P19, P40 to
//! P46, P68, P138, P139, P214, P215).
//!
//! A pass of drawing is a render pass with up to [`APPLE_COLOR_TARGETS_PER_PASS`] targets of color
//! and one target of depth, their actions of load and of store and their values of clearing, under
//! Metal 4 suspended and resumed. At its start the boundary poses the addresses it owns, the table
//! of resources and the buffer of the samplers (P138), then the commands of the pass: the pose of a
//! pipeline and of its state of depth (F16b, P44), the state of the rasterizer, the block of push
//! data (F16c, P19, P45), the direct draw (F16d, P46: no buffer of vertices, the shader reads its
//! vertices), and the indirect draw of one draw, whose four words the GPU reads at an address
//! (F16v, P214, P215). Every command checks what it names before its native call, and refuses
//! outside a pass of drawing (`gpu.invalid_description`, P42).
//!
//! The pass descriptor of the parts serves every pass: its attachments are set for the making of
//! the encoder, then put back as the clearing pass of the parts wants them (the first attachment
//! cleared and stored, no texture held), so that a descriptor never keeps a texture past its pass.

use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTL4CommandBuffer, MTL4RenderCommandEncoder, MTL4RenderEncoderOptions, MTLBuffer,
    MTLCommandBuffer, MTLCullMode, MTLLoadAction, MTLPrimitiveType, MTLRenderCommandEncoder,
    MTLRenderPassColorAttachmentDescriptor, MTLRenderPassColorAttachmentDescriptorArray,
    MTLRenderPassDepthAttachmentDescriptor, MTLRenderStages, MTLScissorRect, MTLSize,
    MTLStoreAction, MTLTexture, MTLViewport, MTLWinding,
};

use t3dd_alloc::zeroed_u64;

use crate::BridgeError;
use crate::access::AccessEntry;
use crate::argument_table::{Binding, pose};
use crate::cut::PassKinds;
use crate::device::BridgeDevice;
use crate::encode::{
    APPLE_COLOR_TARGETS_PER_PASS, BatchNative, ClearColor, NativeBatch, Parts, RenderEncoder,
    as_buffer, as_texture, native_clear, range_inside, to_native,
};
use crate::epoch::EpochGuard;
use crate::memory::{BufferUsage, NativeObject, TextureFormat, TextureUsage};
use crate::queue::ApiPath;
use crate::table::{NativeRead, NativeSlot};
use crate::upload::upload_slice_alignment;

/// What a pass does with a target at its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOp {
    /// Keeps what the target holds.
    Load,
    /// Clears it to the value of clearing.
    Clear,
    /// Leaves it undefined: every pixel is written.
    DontCare,
}

impl LoadOp {
    fn native(self) -> MTLLoadAction {
        match self {
            Self::Load => MTLLoadAction::Load,
            Self::Clear => MTLLoadAction::Clear,
            Self::DontCare => MTLLoadAction::DontCare,
        }
    }
}

/// What a pass does with a target at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreOp {
    /// Keeps what was drawn.
    Store,
    /// Lets it go: nothing reads it after.
    DontCare,
}

impl StoreOp {
    fn native(self) -> MTLStoreAction {
        match self {
            Self::Store => MTLStoreAction::Store,
            Self::DontCare => MTLStoreAction::DontCare,
        }
    }
}

/// A target of color of a pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorAttachmentDesc {
    /// The texture: a target of color of this device.
    pub texture: NativeSlot,
    /// Its action at the start.
    pub load: LoadOp,
    /// Its action at the end.
    pub store: StoreOp,
    /// Its value of clearing.
    pub clear: ClearColor,
}

/// The target of depth of a pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthAttachmentDesc {
    /// The texture: a target of depth of this device.
    pub texture: NativeSlot,
    /// Its action at the start.
    pub load: LoadOp,
    /// Its action at the end.
    pub store: StoreOp,
    /// Its value of clearing of the depth.
    pub clear_depth: f32,
    /// Its value of clearing of the stencil: zero while no format the boundary takes has stencil,
    /// any other refused (`gpu.stencil_or_samples_unsupported`,
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
    /// §14, lot `metal-gabarit-echantillons`).
    pub clear_stencil: u32,
}

/// Fixed (structure): the value of clearing of the stencil a pass takes while no format of depth
/// and stencil exists: zero, the value Metal clears to by default.
const NO_STENCIL_CLEAR: u32 = 0;

/// The targets of a pass of drawing.
#[derive(Debug, Clone, Copy)]
pub struct RenderTargets<'a> {
    /// The targets of color, at most [`APPLE_COLOR_TARGETS_PER_PASS`], all of one size.
    pub colors: &'a [ColorAttachmentDesc],
    /// The target of depth, of the size of the others.
    pub depth: Option<DepthAttachmentDesc>,
    /// The pass goes on a pass suspended before it (Metal 4; `gpu.path_blocked` under Metal 3).
    pub resumes: bool,
    /// The pass is suspended at its end, a later one going on (Metal 4; `gpu.path_blocked` under
    /// Metal 3).
    pub suspends: bool,
}

/// Which faces are not drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CullFaces {
    /// None: both are drawn.
    None,
    /// The front faces.
    Front,
    /// The back faces.
    Back,
}

/// The order of the corners of a face seen from its front.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrontWinding {
    /// Clockwise.
    Clockwise,
    /// Counterclockwise.
    CounterClockwise,
}

/// Fixed (format): the values of a viewport: its origin, its size, its nearest and farthest depths.
pub const VIEWPORT_VALUES: usize = 6;

/// Fixed (format): the values of a rectangle drawn in: its origin and its size.
pub const SCISSOR_VALUES: usize = 4;

/// Fixed (format): the values of a bias of depth: the constant, the slope, the clamp.
pub const DEPTH_BIAS_VALUES: usize = 3;

/// The state of the rasterizer of a pass of drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RasterState {
    /// The faces not drawn.
    pub cull: CullFaces,
    /// The winding of the front faces.
    pub front: FrontWinding,
    /// The viewport: its origin, its size, its nearest and farthest depths (between 0 and 1), all
    /// finite.
    pub viewport: [f32; VIEWPORT_VALUES],
    /// The rectangle drawn in: its origin and its size, inside the targets.
    pub scissor: [u32; SCISSOR_VALUES],
    /// The bias of depth: the constant, the slope and the clamp, all finite.
    pub depth_bias: [f32; DEPTH_BIAS_VALUES],
}

/// One direct draw (F16d).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawCall {
    /// Its vertices.
    pub vertex_count: u32,
    /// Its instances.
    pub instance_count: u32,
    /// The index of its first vertex.
    pub first_vertex: u32,
    /// The index of its first instance.
    pub first_instance: u32,
}

/// The block of push data of the next draws or dispatches: a range of an upload ring, written
/// before the submission (F16c, F12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushData {
    /// The buffer of the upload ring (`UploadRing::slot`), with the use of a shader read.
    pub ring: NativeSlot,
    /// Where the block starts in it ([`crate::UploadSlice::offset`]), a multiple of
    /// [`crate::upload_slice_alignment`].
    pub offset: u64,
    /// Its bytes; not zero.
    pub bytes: u32,
}

/// What a pass binds besides the addresses the boundary poses itself (§3.7;
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
/// §14, lot `metal-pont-dessin`): the block of push data, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindAddresses {
    /// The block of push data of the next draws or dispatches.
    pub push: Option<PushData>,
}

/// Fixed (format): the bytes of the arguments of one indirect draw, four words of 32 bits (the
/// vertices, the instances, the first vertex, the first instance;
/// `MTLDrawPrimitivesIndirectArguments`).
pub const DRAW_ARGUMENTS_BYTES: u64 = 4 * 4;

/// Fixed (standard): the multiple of bytes the address of indirect arguments keeps (page
/// `drawPrimitives(primitiveType:indirectBuffer:)`: "4-byte alignment", read on 2026-12-14).
pub const INDIRECT_ARGUMENTS_ALIGNMENT: u64 = 4;

/// Fixed (format): the stages of a render pass that read the argument table.
const DRAWING_STAGES: MTLRenderStages = MTLRenderStages::Vertex.union(MTLRenderStages::Fragment);

/// The pipeline posed in a pass of drawing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PosedRender {
    primitive: MTLPrimitiveType,
    push_bytes: u32,
}

/// The targets of the open pass of drawing, checked again against the declaration of a pass that
/// goes on in it: the colors, then the depth with whether it is loaded and stored.
#[derive(Debug, Default)]
pub(crate) struct OpenTargets {
    colors: [Option<NativeSlot>; APPLE_COLOR_TARGETS_PER_PASS],
    depth: Option<(NativeSlot, bool)>,
}

/// What the commands of an open pass of drawing are checked against.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RenderWork {
    colors: [Option<TextureFormat>; APPLE_COLOR_TARGETS_PER_PASS],
    depth: Option<TextureFormat>,
    width: u32,
    height: u32,
    pipeline: Option<PosedRender>,
    /// The bytes of the block of push data bound.
    pub(crate) push: u32,
    /// The target of depth when the declaration held lets the pass read it alone (§3.9, "accès
    /// compatible"): a state of depth that writes is then refused.
    depth_read_only: Option<NativeSlot>,
}

/// The pipeline posed in a pass of compute.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PosedCompute {
    pub(crate) group: MTLSize,
    pub(crate) push_bytes: u32,
}

/// What the commands of an open pass of compute are checked against.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ComputeWork {
    pub(crate) pipeline: Option<PosedCompute>,
    /// The bytes of the block of push data bound.
    pub(crate) push: u32,
}

/// The pass of drawing or of compute open in a batch, if any.
#[derive(Debug, Clone, Copy)]
pub(crate) enum OpenWork {
    /// None: a draw, a dispatch, a pose or a binding is refused.
    None,
    /// A pass of drawing.
    Render(RenderWork),
    /// A pass of compute.
    Compute(ComputeWork),
}

/// Runs `$body` with `$bound` the encoder of either path that `$encoder` holds (an
/// `Option<RenderEncoder>` or an `Option<ComputeEncoder>`, named by `$kind`), for the messages
/// both paths take alike; `gpu.invalid_description` without an encoder.
macro_rules! on_either_encoder {
    ($encoder:expr, $kind:ident, $bound:ident => $body:block) => {
        match $encoder {
            Some($kind::Metal4($bound)) => $body,
            Some($kind::Metal3($bound)) => $body,
            None => return Err(BridgeError::InvalidDescription),
        }
    };
}
pub(crate) use on_either_encoder;

/// Fixed (structure): the bits of a rank in a set of declared resources: read, then written.
const BITS_PER_RANK: usize = 2;

/// Fixed (structure): the ranks one word of a set of declared resources holds.
pub(crate) const RANKS_PER_WORD: usize = u64::BITS as usize / BITS_PER_RANK;

/// The access a pass may make of a target or of a buffer of indirect arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// Written: a target of color, a target of depth cleared or written.
    Write,
    /// Read: the arguments of an indirect draw or dispatch, a target of depth read alone.
    Read,
}

impl Wanted {
    /// Its bit among the two of a rank.
    fn bit(self) -> usize {
        match self {
            Self::Read => 0,
            Self::Write => 1,
        }
    }
}

/// One declaration kept for the test of a bit (§3.9, "Ce que l'encodage vérifie en plus"): two
/// bits per rank of the table of the native objects, read and written, in words of
/// [`RANKS_PER_WORD`] ranks; and the words it set, in the order set, so that it is cleared by
/// what it set, never at the size of the table.
///
/// Nothing of it that follows the size of the table is written by the bridge at its making: its
/// words are asked of the allocator at zero (`t3dd_alloc::zeroed_u64`), and the room of its indexes
/// is reserved, never written. What the making then costs is the allocator's, and still follows
/// the size of the table where the allocator writes the block itself: the allocator of the system
/// of macOS does for a set at the defaults (520 KiB), about 35 µs a set on fresh pages and 4.5 µs
/// on a warm block taken back.
#[derive(Debug, Default)]
struct DeclaredSet {
    words: Box<[u64]>,
    /// The index of each word not zero, each once; never past the words.
    posed: Vec<u32>,
}

impl DeclaredSet {
    /// A set for a table of `ranks` ranks, empty (`gpu.processor_memory_refused` when the
    /// allocator refuses): `⌈ranks / RANKS_PER_WORD⌉` words of 8 bytes, at zero, and room for as
    /// many indexes of 4.
    fn reserved(ranks: usize) -> Result<Self, BridgeError> {
        let count = ranks.div_ceil(RANKS_PER_WORD);
        let refused = || BridgeError::ProcessorMemoryRefused {
            bytes: (count * (size_of::<u64>() + size_of::<u32>())) as u64,
        };
        let words = zeroed_u64(count).map_err(|_| refused())?;
        let mut posed = Vec::new();
        posed.try_reserve_exact(count).map_err(|_| refused())?;
        Ok(Self { words, posed })
    }

    /// The word of `rank` and the bit of `wanted` in it; none past the table.
    fn place(&self, rank: usize, wanted: Wanted) -> Option<(usize, u64)> {
        let word = rank / RANKS_PER_WORD;
        let shift = (rank % RANKS_PER_WORD) * BITS_PER_RANK + wanted.bit();
        (word < self.words.len()).then_some((word, 1 << shift))
    }

    /// Sets the bit of `wanted` of `rank`; a word set first is noted, within the room reserved.
    fn pose(&mut self, rank: usize, wanted: Wanted) {
        if let Some((word, bit)) = self.place(rank, wanted) {
            if self.words[word] == 0 {
                // Each word once, and there are `words.len()` of them: never grows.
                self.posed.push(word as u32);
            }
            self.words[word] |= bit;
        }
    }

    /// Whether the bit of `wanted` of `rank` is set.
    fn holds(&self, rank: usize, wanted: Wanted) -> bool {
        self.place(rank, wanted)
            .is_some_and(|(word, bit)| self.words[word] & bit != 0)
    }

    /// Clears what was set, word by word as noted.
    fn clear(&mut self) {
        for word in self.posed.drain(..) {
            self.words[word as usize] = 0;
        }
    }
}

/// The resources a pass declares (§3.9, "Ce que l'encodage vérifie en plus"): of a declaration,
/// only what the encoding tests is kept, the targets and the buffers of indirect arguments, as bits
/// of their ranks. Two sets, each made with the parts of a batch, off the image, at the size of the
/// table of the native objects, never grown: the declaration **armed** for the next pass of drawing
/// or of compute, and the one **held** by the open pass; they are exchanged at each opening, the
/// pass of compute that goes on included. A declaration made during a pass arms the next one alone.
/// A pass opened without a declaration armed is not tested, as a submission that declares nothing
/// is not judged. A bit says a rank, not its generation: a command reads what it names in the guard
/// of the batch first (`gpu.stale_handle` for an older slot), and a rank declared in the batch is
/// never given again while the guard of the batch is open.
#[derive(Debug, Default)]
pub(crate) struct Declared {
    armed: DeclaredSet,
    is_armed: bool,
    held: DeclaredSet,
    holds: bool,
}

/// Whether `set` holds `resource` for `wanted`: `gpu.access_undeclared` otherwise.
fn grants(set: &DeclaredSet, resource: NativeSlot, wanted: Wanted) -> Result<(), BridgeError> {
    if set.holds(resource.rank(), wanted) {
        Ok(())
    } else {
        Err(BridgeError::AccessUndeclared { resource })
    }
}

impl Declared {
    /// The two sets for a table of `ranks` ranks, nothing armed nor held: made with the parts of a
    /// batch, off the image (`gpu.processor_memory_refused` when the allocator refuses). Their
    /// memory: `2 × ⌈ranks / 32⌉ × 12` bytes.
    pub(crate) fn reserved(ranks: usize) -> Result<Self, BridgeError> {
        Ok(Self {
            armed: DeclaredSet::reserved(ranks)?,
            is_armed: false,
            held: DeclaredSet::reserved(ranks)?,
            holds: false,
        })
    }

    /// Whether the open pass may make `wanted` of `resource`: always for a pass that declared
    /// nothing.
    pub(crate) fn allows(&self, resource: NativeSlot, wanted: Wanted) -> Result<(), BridgeError> {
        if self.holds {
            grants(&self.held, resource, wanted)
        } else {
            Ok(())
        }
    }

    /// Whether the pass about to open may make `wanted` of `resource`: always with no declaration
    /// armed.
    fn armed_allows(&self, resource: NativeSlot, wanted: Wanted) -> Result<(), BridgeError> {
        if self.is_armed {
            grants(&self.armed, resource, wanted)
        } else {
            Ok(())
        }
    }

    /// Whether the pass about to open may write the target of depth `resource`, loaded and
    /// stored: `true` with no declaration armed or one that holds it written, `false` for one that
    /// holds it read alone; `gpu.access_undeclared` for one that holds it neither way. Two bits.
    fn armed_depth_writable(&self, resource: NativeSlot) -> Result<bool, BridgeError> {
        if !self.is_armed || self.armed.holds(resource.rank(), Wanted::Write) {
            Ok(true)
        } else if self.armed.holds(resource.rank(), Wanted::Read) {
            Ok(false)
        } else {
            Err(BridgeError::AccessUndeclared { resource })
        }
    }

    /// Nothing armed: a batch begins, a declaration is refused, or the pass a declaration was armed
    /// for is refused. The declaration the open pass holds, if any, stays.
    pub(crate) fn disarm(&mut self) {
        self.is_armed = false;
        self.armed.clear();
    }

    /// Arms `accesses` for the next pass of drawing or of compute opened: each resource read in the
    /// open guard `guard` (`gpu.wrong_device`, `gpu.stale_handle`, `gpu.not_resident_yet`), and
    /// only the targets and the buffers of indirect arguments kept, as the bits of their ranks.
    /// Refused, nothing is armed.
    fn declare(
        &mut self,
        device: &BridgeDevice,
        guard: &EpochGuard,
        accesses: &[AccessEntry],
    ) -> Result<(), BridgeError> {
        self.disarm();
        for access in accesses {
            let read = match device.table().read(guard, access.resource) {
                Ok(read) => read,
                Err(refused) => {
                    self.disarm();
                    return Err(refused);
                }
            };
            let tested = match &*read {
                NativeObject::Texture(texture) | NativeObject::LayerTexture(texture) => {
                    texture.usage.contains(TextureUsage::RENDER_TARGET)
                }
                NativeObject::Buffer(buffer) => buffer.usage.contains(BufferUsage::INDIRECT),
                _ => false,
            };
            if tested {
                let wanted = if access.write {
                    Wanted::Write
                } else {
                    Wanted::Read
                };
                self.armed.pose(access.resource.rank(), wanted);
            }
        }
        self.is_armed = true;
        Ok(())
    }

    /// The open pass ends: the next one is held to a declaration only if it is given one.
    pub(crate) fn pass_ended(&mut self) {
        self.holds = false;
    }

    /// A pass is opened, or the open pass of compute goes on as a new one: the declaration armed,
    /// if any, becomes the one held, the sets exchanged; without one, the pass is not tested.
    pub(crate) fn pass_opened(&mut self) {
        core::mem::swap(&mut self.armed, &mut self.held);
        self.holds = core::mem::take(&mut self.is_armed);
        self.armed.clear();
    }

    /// The bits the armed declaration sets, and the words of each set, for the tests.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> (u32, [usize; 2]) {
        let bits = self
            .armed
            .posed
            .iter()
            .map(|word| self.armed.words[*word as usize].count_ones())
            .sum();
        (bits, [self.armed.words.len(), self.held.words.len()])
    }
}

/// Whether the block bound holds the block of the pipeline (P19, P45): the shader reads the bytes
/// of its block from the binding, so a block bound shorter is refused (`gpu.out_of_bounds`); a
/// longer one is read in part.
pub(crate) fn push_fits(bound: u32, block: u32) -> Result<(), BridgeError> {
    if bound >= block {
        Ok(())
    } else {
        Err(BridgeError::OutOfBounds)
    }
}

/// The indirect arguments of `bytes` bytes at `offset` of the buffer of `slot` (P214): a live
/// buffer of this device read in the open guard `guard`, ready, with the use `INDIRECT`
/// (`gpu.usage_mismatch`); the offset a multiple of [`INDIRECT_ARGUMENTS_ALIGNMENT`] and the
/// arguments inside the buffer (`gpu.out_of_bounds`); then, its use known, declared read by the
/// pass `declared` holds (`gpu.access_undeclared`). Gives the read of the buffer, held for the
/// native call, the address of the arguments on the GPU, and their offset for Metal 3.
pub(crate) fn indirect_arguments<'g>(
    guard: &'g EpochGuard,
    device: &BridgeDevice,
    declared: &Declared,
    slot: NativeSlot,
    offset: u64,
    bytes: u64,
) -> Result<(NativeRead<'g, NativeObject>, u64, usize), BridgeError> {
    let read = device.table().read(guard, slot)?;
    let buffer = as_buffer(&read)?;
    if !buffer.usage.contains(BufferUsage::INDIRECT) {
        return Err(BridgeError::UsageMismatch);
    }
    range_inside(offset, bytes, buffer.bytes)?;
    if !offset.is_multiple_of(INDIRECT_ARGUMENTS_ALIGNMENT) {
        return Err(BridgeError::OutOfBounds);
    }
    declared.allows(slot, Wanted::Read)?;
    let at = to_native(offset)?;
    let address = buffer.gpu_address + offset;
    Ok((read, address, at))
}

/// The color attachments and the depth attachment of the pass descriptor of `parts`.
fn descriptors(
    parts: &Parts,
) -> (
    objc2::rc::Retained<MTLRenderPassColorAttachmentDescriptorArray>,
    objc2::rc::Retained<MTLRenderPassDepthAttachmentDescriptor>,
) {
    match parts {
        Parts::Metal4 { pass, .. } => (pass.colorAttachments(), pass.depthAttachment()),
        Parts::Metal3 { pass, .. } => (pass.colorAttachments(), pass.depthAttachment()),
    }
}

/// The color attachment of index `index` of `colors`.
fn color_attachment(
    colors: &MTLRenderPassColorAttachmentDescriptorArray,
    index: usize,
) -> objc2::rc::Retained<MTLRenderPassColorAttachmentDescriptor> {
    debug_assert!(index < APPLE_COLOR_TARGETS_PER_PASS);
    // SAFETY: P40 — every caller gives an index below the targets of a pass it checked, at most
    // `APPLE_COLOR_TARGETS_PER_PASS`, the color targets every pass descriptor of the floor has:
    // inside the array.
    unsafe { colors.objectAtIndexedSubscript(index) }
}

/// Puts the pass descriptor of `parts` back as its clearing pass wants it, once `used` color
/// attachments and the depth one were set for a pass of drawing: no texture held, the first
/// attachment cleared and stored.
fn reset_descriptor(
    parts: &Parts,
    colors: &MTLRenderPassColorAttachmentDescriptorArray,
    depth: Option<&MTLRenderPassDepthAttachmentDescriptor>,
    used: usize,
) {
    for index in 0..used {
        color_attachment(colors, index).setTexture(None);
    }
    if let Some(depth) = depth {
        depth.setTexture(None);
    }
    if used > 0 {
        let first = parts.clearing_attachment();
        first.setLoadAction(MTLLoadAction::Clear);
        first.setStoreAction(MTLStoreAction::Store);
    }
}

/// Keeps the size of the first target, and refuses a target of another size.
fn same_size(size: &mut Option<(u32, u32)>, width: u32, height: u32) -> Result<(), BridgeError> {
    match *size {
        Some(held) if held != (width, height) => Err(BridgeError::InvalidDescription),
        _ => {
            *size = Some((width, height));
            Ok(())
        }
    }
}

impl BatchNative {
    /// Opens the encoder of a pass of drawing on the descriptor set by its caller, writes the cut
    /// that holds back the render passes (P139), and poses the addresses of the boundary (P138).
    fn open_render(
        &mut self,
        device: &BridgeDevice,
        options: MTL4RenderEncoderOptions,
    ) -> Result<(), BridgeError> {
        let bindings = device.bind_table().pass_bindings();
        let made = self.open_encoder(PassKinds::RENDER, |parts, cut| match parts {
            Parts::Metal4 {
                buffer,
                pass,
                tables,
                ..
            } => buffer
                .renderCommandEncoderWithDescriptor_options(pass, options)
                .map(|encoder| {
                    let written =
                        crate::cut::Written::metal4(ProtocolObject::from_ref(&*encoder), cut);
                    for (binding, _, address) in bindings {
                        pose(&tables.render, binding, address);
                    }
                    encoder.setArgumentTable_atStages(&tables.render, DRAWING_STAGES);
                    (RenderEncoder::Metal4(encoder), written)
                }),
            Parts::Metal3 {
                buffer: Some(buffer),
                pass,
                fence,
                ..
            } => buffer
                .renderCommandEncoderWithDescriptor(pass)
                .map(|encoder| {
                    let written = crate::cut::metal3_render_opens(&encoder, fence, cut.is_some());
                    for (binding, bound, _) in bindings {
                        metal3_bind_render(&encoder, binding, bound, 0);
                    }
                    (RenderEncoder::Metal3(encoder), written)
                }),
            // Never: a command is encoded only in an open batch.
            Parts::Metal3 { buffer: None, .. } => None,
        })?;
        self.render = Some(made);
        Ok(())
    }
}

impl BatchNative {
    /// Poses the addresses of the boundary in the open pass of drawing, as at its opening: what the
    /// commands before pushed is no longer bound.
    fn pose_addresses_again(&self, device: &BridgeDevice) {
        for (binding, bound, address) in device.bind_table().pass_bindings() {
            match (&self.render, &self.parts) {
                (Some(RenderEncoder::Metal4(_)), Parts::Metal4 { tables, .. }) => {
                    pose(&tables.render, binding, address);
                }
                (Some(RenderEncoder::Metal3(encoder)), _) => {
                    metal3_bind_render(encoder, binding, bound, 0);
                }
                // Never: a pass of Metal 4 is of a batch of Metal 4, and the pass is open.
                (Some(RenderEncoder::Metal4(_)) | None, _) => {}
            }
        }
    }
}

/// Binds `buffer` at `offset` at `binding` of both stages of the render pass `encoder` of Metal 3.
fn metal3_bind_render(
    encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>,
    binding: Binding,
    buffer: &ProtocolObject<dyn MTLBuffer>,
    offset: usize,
) {
    // SAFETY: P138, P19 — the binding is one of the three of the form, below the 31 buffers of an
    // encoder; the buffer is the table of resources or one of the two blocks of zeros of the
    // device, resident from the opening and alive with it, or, for a block of push data, any live
    // buffer of the device with the use of a shader read, ready (so resident, P180), read in the
    // guard of the batch, the offset and the block inside it (checked by `bind`); the offset a
    // multiple of `upload_slice_alignment` (16 bytes), which every device of the floor meets:
    // Apple7 (DEC-241, question 4) asks 4, and leaves out the family Mac2, which asks 32 of a
    // constant buffer (P19); P68 — alive until the GPU is done (invariant 1); the shader reads
    // it as the form says, its contents the caller's (P47).
    unsafe { encoder.setVertexBuffer_offset_atIndex(Some(buffer), offset, binding.index()) };
    // SAFETY: P138, P19, P68 — the same buffer, binding and offset, for the stage of fragments.
    unsafe { encoder.setFragmentBuffer_offset_atIndex(Some(buffer), offset, binding.index()) };
}

impl NativeBatch {
    /// Declares the resources of the next pass of drawing or of compute this batch opens (§3.9, "Ce
    /// que l'encodage vérifie en plus"): that pass then refuses a target not declared written, and
    /// a buffer of indirect arguments not declared read (`gpu.access_undeclared`), before any
    /// native call, once the use of what it names is checked. The same list as the submission
    /// declares for that pass. Called during a pass, it arms the next one alone. A pass opened
    /// without a declaration is not tested. A target of depth loaded and stored may be declared
    /// read alone: a state of depth that writes is then refused in the pass. Refused, nothing is
    /// armed: a resource of another device (`gpu.wrong_device`), not of the live generation of its
    /// rank (`gpu.stale_handle`), not resident yet (`gpu.not_resident_yet`). Cost: per access, one
    /// read of the table in the open guard and one bit set; the clearing of the declaration before
    /// it, one word per word it set. Nothing allocated: the two sets of bits are made with the
    /// parts of the batch.
    pub fn declare_pass(
        &mut self,
        device: &BridgeDevice,
        accesses: &[AccessEntry],
    ) -> Result<(), BridgeError> {
        let NativeBatch { parts, guard } = self;
        let declared = &mut parts.native.declared;
        if device.id() != guard.device() {
            declared.disarm();
            return Err(BridgeError::WrongDevice);
        }
        declared.declare(device, guard, accesses)
    }

    /// The bits the declaration armed sets, and the words of its two sets, for the tests.
    #[cfg(test)]
    pub(crate) fn declared_kept(&self) -> (u32, [usize; 2]) {
        self.parts.native.declared.kept()
    }

    /// Opens a pass of drawing on `targets` (F16a widened; P40, P41): every target a live texture
    /// of this device read in the open guard, with the use of a render target, the colors of a
    /// format of color, the depth of a format of depth, all of one size, at most
    /// [`APPLE_COLOR_TARGETS_PER_PASS`] colors and one target at least (`gpu.usage_mismatch`,
    /// `gpu.invalid_description`); a pass suspended or resumed refused under Metal 3
    /// (`gpu.path_blocked`). Each target's use is checked before its declaration, and every target
    /// before any attachment is set. Refused, the declaration armed for it is let go with it. The
    /// open pass ends first; the cut that holds back the render passes is written at its start
    /// (P139); the boundary poses its addresses (P138). One read of the table per target, held
    /// until its attachment is set.
    pub fn begin_render(
        &mut self,
        device: &BridgeDevice,
        targets: &RenderTargets<'_>,
    ) -> Result<(), BridgeError> {
        let opened = self.open_render_pass(device, targets);
        if opened.is_err() {
            self.parts.native.declared.disarm();
        }
        opened
    }

    /// [`Self::begin_render`], the declaration armed left to its caller on a refusal.
    fn open_render_pass(
        &mut self,
        device: &BridgeDevice,
        targets: &RenderTargets<'_>,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        if targets.colors.len() > APPLE_COLOR_TARGETS_PER_PASS
            || (targets.colors.is_empty() && targets.depth.is_none())
        {
            return Err(BridgeError::InvalidDescription);
        }
        let mut options = MTL4RenderEncoderOptions::None;
        if targets.resumes {
            options |= MTL4RenderEncoderOptions::Resuming;
        }
        if targets.suspends {
            options |= MTL4RenderEncoderOptions::Suspending;
        }
        if options != MTL4RenderEncoderOptions::None && device.api() == ApiPath::Metal3 {
            return Err(BridgeError::PathBlocked);
        }
        // No format the boundary takes has stencil: a value of clearing of it has no target.
        if targets
            .depth
            .is_some_and(|depth| depth.clear_stencil != NO_STENCIL_CLEAR)
        {
            return Err(BridgeError::StencilOrSamplesUnsupported);
        }
        let NativeBatch { parts, guard } = self;
        let native = &mut parts.native;
        native.end_pass();
        // Every target read once and checked, its use then its declaration: nothing is set for a
        // pass refused.
        let mut size = None;
        let mut color_reads: [Option<NativeRead<'_, NativeObject>>; APPLE_COLOR_TARGETS_PER_PASS] =
            core::array::from_fn(|_| None);
        for (color, held) in targets.colors.iter().zip(&mut color_reads) {
            let read = device.table().read(guard, color.texture)?;
            let texture = as_texture(&read)?;
            if !texture.usage.contains(TextureUsage::RENDER_TARGET) || texture.format.is_depth() {
                return Err(BridgeError::UsageMismatch);
            }
            same_size(&mut size, texture.width, texture.height)?;
            native.declared.armed_allows(color.texture, Wanted::Write)?;
            *held = Some(read);
        }
        let mut depth_read = None;
        let mut depth_read_only = None;
        if let Some(target) = &targets.depth {
            let read = device.table().read(guard, target.texture)?;
            let texture = as_texture(&read)?;
            if !texture.usage.contains(TextureUsage::RENDER_TARGET) || !texture.format.is_depth() {
                return Err(BridgeError::UsageMismatch);
            }
            same_size(&mut size, texture.width, texture.height)?;
            // Loaded and stored, the depth may be declared read alone, if no state posed writes
            // it; cleared, left undefined, or not stored, the pass writes it.
            if target.load == LoadOp::Load && target.store == StoreOp::Store {
                if !native.declared.armed_depth_writable(target.texture)? {
                    depth_read_only = Some(target.texture);
                }
            } else {
                native
                    .declared
                    .armed_allows(target.texture, Wanted::Write)?;
            }
            depth_read = Some(read);
        }
        let (colors, depth) = descriptors(&native.parts);
        let mut work = RenderWork {
            colors: [None; APPLE_COLOR_TARGETS_PER_PASS],
            depth: None,
            width: 0,
            height: 0,
            pipeline: None,
            push: t3dd_gpu_words::PUSH_DATA_HIGHEST_U32,
            depth_read_only,
        };
        let mut used = 0;
        for (index, (color, read)) in targets.colors.iter().zip(&color_reads).enumerate() {
            let Some(read) = read else { continue };
            let texture = as_texture(read)?;
            let attachment = color_attachment(&colors, index);
            used = index + 1;
            let target: &ProtocolObject<dyn MTLTexture> = &texture.native.0;
            attachment.setTexture(Some(target));
            attachment.setLoadAction(color.load.native());
            attachment.setStoreAction(color.store.native());
            attachment.setClearColor(native_clear(color.clear));
            work.colors[index] = Some(texture.format);
        }
        if let (Some(target), Some(read)) = (&targets.depth, &depth_read) {
            let texture = as_texture(read)?;
            let native: &ProtocolObject<dyn MTLTexture> = &texture.native.0;
            depth.setTexture(Some(native));
            depth.setLoadAction(target.load.native());
            depth.setStoreAction(target.store.native());
            depth.setClearDepth(f64::from(target.clear_depth));
            work.depth = Some(texture.format);
        }
        let made = native.open_render(device, options);
        reset_descriptor(
            &native.parts,
            &colors,
            targets.depth.is_some().then_some(&*depth),
            used,
        );
        made?;
        native.declared.pass_opened();
        native.targets = OpenTargets {
            colors: core::array::from_fn(|index| {
                targets.colors.get(index).map(|color| color.texture)
            }),
            depth: targets.depth.map(|depth| {
                let kept = depth.load == LoadOp::Load && depth.store == StoreOp::Store;
                (depth.texture, kept)
            }),
        };
        (work.width, work.height) = size.unwrap_or_default();
        native.work = OpenWork::Render(work);
        Ok(())
    }

    /// Goes on in the open pass of drawing as if a pass on the same targets had just opened
    /// (`gpu.invalid_description` without one): the declaration armed takes the place of the one
    /// the pass held, each target checked against it as at an opening, the addresses of the
    /// boundary are posed again and no pipeline is posed any more. The targets are neither stored
    /// nor loaded, and nothing orders the draws before and after but their order: a cut that holds
    /// back the render passes needs a pass of its own (`gpu.invalid_description`). Refused, the
    /// declaration armed is let go and the pass stays open as it was.
    pub fn continue_render(&mut self, device: &BridgeDevice) -> Result<(), BridgeError> {
        let continued = self.continue_render_pass(device);
        if continued.is_err() {
            self.parts.native.declared.disarm();
        }
        continued
    }

    /// [`Self::continue_render`], the declaration armed left to its caller on a refusal.
    fn continue_render_pass(&mut self, device: &BridgeDevice) -> Result<(), BridgeError> {
        self.check(device)?;
        let native = &mut self.parts.native;
        let OpenWork::Render(mut work) = native.work else {
            return Err(BridgeError::InvalidDescription);
        };
        if native.cut_holds_back(PassKinds::RENDER) {
            return Err(BridgeError::InvalidDescription);
        }
        for color in native.targets.colors.into_iter().flatten() {
            native.declared.armed_allows(color, Wanted::Write)?;
        }
        work.depth_read_only = match native.targets.depth {
            Some((depth, true)) => (!native.declared.armed_depth_writable(depth)?).then_some(depth),
            Some((depth, false)) => {
                native.declared.armed_allows(depth, Wanted::Write)?;
                None
            }
            None => None,
        };
        native.pose_addresses_again(device);
        native.declared.pass_opened();
        work.pipeline = None;
        work.push = t3dd_gpu_words::PUSH_DATA_HIGHEST_U32;
        native.work = OpenWork::Render(work);
        Ok(())
    }

    /// Poses the pipeline `pipeline` and the state of depth `depth` in the open pass of drawing
    /// (F16b; P44): a live render pipeline of this device whose formats are those of the targets of
    /// the pass (`gpu.usage_mismatch`); a state that reads or writes depth only in a pass with a
    /// target of depth (a state with a test of stencil is never made); without a state, the one of
    /// the device that tests and writes nothing is posed: the validation of Metal refuses an empty
    /// state under Metal 3, and a state posed before would stay. Two reads of the table at most,
    /// held for the native calls.
    pub fn set_render_pipeline(
        &mut self,
        device: &BridgeDevice,
        pipeline: NativeSlot,
        depth: Option<NativeSlot>,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let OpenWork::Render(mut work) = self.parts.native.work else {
            return Err(BridgeError::InvalidDescription);
        };
        let read = device.table().read(&self.guard, pipeline)?;
        let NativeObject::RenderPipeline(posed) = &*read else {
            return Err(BridgeError::UsageMismatch);
        };
        if posed.colors != work.colors || posed.depth != work.depth {
            return Err(BridgeError::UsageMismatch);
        }
        let state = depth
            .map(|slot| device.table().read(&self.guard, slot))
            .transpose()?;
        let state = match state.as_deref() {
            Some(NativeObject::DepthStencil(state)) => {
                if state.desc.uses_depth() && work.depth.is_none() {
                    return Err(BridgeError::UsageMismatch);
                }
                // A target of depth declared read alone is never written by a state posed.
                if let (true, Some(resource)) = (state.desc.write, work.depth_read_only) {
                    return Err(BridgeError::AccessUndeclared { resource });
                }
                &*state.native
            }
            Some(_) => return Err(BridgeError::UsageMismatch),
            None => device.pipeline_home().no_depth(),
        };
        on_either_encoder!(&self.parts.native.render, RenderEncoder, encoder => {
            encoder.setRenderPipelineState(&posed.native);
            encoder.setDepthStencilState(Some(state));
        });
        work.pipeline = Some(PosedRender {
            primitive: crate::pipeline::native_primitive(posed.primitive),
            push_bytes: posed.push_bytes,
        });
        self.parts.native.work = OpenWork::Render(work);
        Ok(())
    }

    /// Sets the state of the rasterizer of the open pass of drawing: the faces culled, the winding
    /// of the front, the viewport (finite, its depths between 0 and 1), the rectangle drawn in
    /// (inside the targets) and the bias of depth (finite); `gpu.invalid_description` otherwise,
    /// or outside a pass of drawing. Five messages, no allocation.
    pub fn set_raster(&mut self, raster: &RasterState) -> Result<(), BridgeError> {
        let OpenWork::Render(work) = self.parts.native.work else {
            return Err(BridgeError::InvalidDescription);
        };
        let [x, y, width, height, near, far] = raster.viewport;
        let finite = raster
            .viewport
            .iter()
            .chain(raster.depth_bias.iter())
            .all(|value| value.is_finite());
        let depths = (0.0..=1.0).contains(&near) && (0.0..=1.0).contains(&far);
        let [left, top, wide, high] = raster.scissor;
        let inside = left
            .checked_add(wide)
            .is_some_and(|right| right <= work.width)
            && top
                .checked_add(high)
                .is_some_and(|bottom| bottom <= work.height);
        if !finite || !depths || !inside {
            return Err(BridgeError::InvalidDescription);
        }
        let viewport = MTLViewport {
            originX: f64::from(x),
            originY: f64::from(y),
            width: f64::from(width),
            height: f64::from(height),
            znear: f64::from(near),
            zfar: f64::from(far),
        };
        let scissor = MTLScissorRect {
            x: left as usize,
            y: top as usize,
            width: wide as usize,
            height: high as usize,
        };
        let cull = match raster.cull {
            CullFaces::None => MTLCullMode::None,
            CullFaces::Front => MTLCullMode::Front,
            CullFaces::Back => MTLCullMode::Back,
        };
        let winding = match raster.front {
            FrontWinding::Clockwise => MTLWinding::Clockwise,
            FrontWinding::CounterClockwise => MTLWinding::CounterClockwise,
        };
        let [bias, slope, clamp] = raster.depth_bias;
        on_either_encoder!(&self.parts.native.render, RenderEncoder, encoder => {
            encoder.setCullMode(cull);
            encoder.setFrontFacingWinding(winding);
            encoder.setViewport(viewport);
            encoder.setScissorRect(scissor);
            encoder.setDepthBias_slopeScale_clamp(bias, slope, clamp);
        });
        Ok(())
    }

    /// Binds the block of push data of the next draws or dispatches of the open pass (F16c; P19,
    /// P45, P138): a range of a live buffer of this device read in the open guard, ready, with the
    /// use of a shader read, its offset a multiple of [`upload_slice_alignment`], its bytes not zero
    /// and inside the buffer (`gpu.usage_mismatch`, `gpu.out_of_bounds`); outside a pass of drawing
    /// or of compute, `gpu.invalid_description`. Under Metal 4 its address is posed in the table of
    /// the pass, which each draw takes a snapshot of; under Metal 3 the buffer is bound at that
    /// offset. Without a block, nothing changes. One read of the table, one or two messages.
    pub fn bind(
        &mut self,
        device: &BridgeDevice,
        addresses: &BindAddresses,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let Some(push) = addresses.push else {
            return Ok(());
        };
        if matches!(self.parts.native.work, OpenWork::None) {
            return Err(BridgeError::InvalidDescription);
        }
        let read = device.table().read(&self.guard, push.ring)?;
        let buffer = as_buffer(&read)?;
        if !buffer.usage.contains(BufferUsage::SHADER_READ) {
            return Err(BridgeError::UsageMismatch);
        }
        range_inside(push.offset, u64::from(push.bytes), buffer.bytes)?;
        if push.bytes == 0
            || !push
                .offset
                .is_multiple_of(u64::from(upload_slice_alignment()))
        {
            return Err(BridgeError::OutOfBounds);
        }
        let offset = to_native(push.offset)?;
        let address = buffer.gpu_address + push.offset;
        let native: &ProtocolObject<dyn MTLBuffer> = &buffer.native.0;
        let batch = &mut self.parts.native;
        let bound = match &mut batch.work {
            OpenWork::Render(work) => {
                match (&batch.parts, &batch.render) {
                    (Parts::Metal4 { tables, .. }, _) => {
                        pose(&tables.render, Binding::Push, address);
                    }
                    (_, Some(RenderEncoder::Metal3(encoder))) => {
                        metal3_bind_render(encoder, Binding::Push, native, offset);
                    }
                    _ => {}
                }
                &mut work.push
            }
            OpenWork::Compute(work) => {
                match (&batch.parts, &batch.compute) {
                    (Parts::Metal4 { tables, .. }, _) => {
                        pose(&tables.compute, Binding::Push, address);
                    }
                    (_, Some(crate::compute::ComputeEncoder::Metal3(encoder))) => {
                        crate::compute::metal3_bind(encoder, Binding::Push, native, offset);
                    }
                    _ => {}
                }
                &mut work.push
            }
            // Checked before the read above.
            OpenWork::None => return Err(BridgeError::InvalidDescription),
        };
        *bound = push.bytes;
        Ok(())
    }

    /// The pipeline posed in the open pass of drawing, its block of push data bound within its
    /// block (P45): refused outside a pass of drawing or without a pipeline
    /// (`gpu.invalid_description`), and past the block (`gpu.out_of_bounds`).
    fn posed_render(&self) -> Result<PosedRender, BridgeError> {
        let OpenWork::Render(RenderWork {
            pipeline: Some(posed),
            push,
            ..
        }) = self.parts.native.work
        else {
            return Err(BridgeError::InvalidDescription);
        };
        push_fits(push, posed.push_bytes)?;
        Ok(posed)
    }

    /// Draws `draw` in the open pass of drawing (F16d; P45, P46): its pipeline posed, its block of
    /// push data within the block of the pipeline; the first vertex and instance plus their counts
    /// within 32 bits (`gpu.out_of_bounds`). No buffer of vertices: the shader reads its vertices.
    /// A draw of no vertex or no instance draws nothing, without a native call. One message.
    pub fn draw(&mut self, draw: &DrawCall) -> Result<(), BridgeError> {
        let posed = self.posed_render()?;
        let within = draw.first_vertex.checked_add(draw.vertex_count).is_some()
            && draw
                .first_instance
                .checked_add(draw.instance_count)
                .is_some();
        if !within {
            return Err(BridgeError::OutOfBounds);
        }
        if draw.vertex_count == 0 || draw.instance_count == 0 {
            return Ok(());
        }
        let (first, count) = (draw.first_vertex as usize, draw.vertex_count as usize);
        let (instances, base) = (draw.instance_count as usize, draw.first_instance as usize);
        on_either_encoder!(&self.parts.native.render, RenderEncoder, encoder => {
            // SAFETY: P46 — no buffer of vertices nor of indices is bound: the shader reads its
            // vertices from the tables (P47 is the caller's charge, what the card does); the counts
            // and the first vertex and instance fit 32 bits (checked); P44 — a pipeline of this
            // device, compatible with the pass, is posed; P45 — the block of push data bound is
            // within the block of the pipeline (checked); P138 — the table of the pass is set under
            // Metal 4, the three buffers bound on the encoder under Metal 3; P68 — what the draw
            // names was read live in the open guard.
            unsafe {
                encoder.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(
                    posed.primitive,
                    first,
                    count,
                    instances,
                    base,
                );
            }
        });
        Ok(())
    }

    /// Draws one draw whose four words (vertices, instances, first vertex, first instance) the GPU
    /// reads at `offset` of the buffer `args` (F16v; P214, P215): in the open pass of drawing, its
    /// pipeline posed and its push data within its block, as [`Self::draw`]; the buffer a live
    /// buffer of this device, ready, with the use `INDIRECT`, the offset a multiple of
    /// [`INDIRECT_ARGUMENTS_ALIGNMENT`] and the sixteen bytes inside the buffer
    /// (`gpu.usage_mismatch`, `gpu.out_of_bounds`). What the four words say is the card's (P215).
    /// Under Metal 4 the address of the arguments, under Metal 3 the buffer and the offset. One
    /// read of the table, one message.
    pub fn draw_indirect_one(
        &mut self,
        device: &BridgeDevice,
        args: NativeSlot,
        offset: u64,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let posed = self.posed_render()?;
        let native = &self.parts.native;
        let (read, address, at) = indirect_arguments(
            &self.guard,
            device,
            &native.declared,
            args,
            offset,
            DRAW_ARGUMENTS_BYTES,
        )?;
        let buffer: &ProtocolObject<dyn MTLBuffer> = &as_buffer(&read)?.native.0;
        match native.render.as_ref() {
            // A safe message of the binding: its address checked aligned and inside a resident
            // buffer of this device (P214).
            Some(RenderEncoder::Metal4(encoder)) => {
                encoder.drawPrimitives_indirectBuffer(posed.primitive, address);
                Ok(())
            }
            Some(RenderEncoder::Metal3(encoder)) => {
                // SAFETY: P214 — the buffer is live, of this device, ready (resident), with the
                // use `INDIRECT`, the offset aligned on 4 and the sixteen bytes inside it
                // (checked by `indirect_arguments`); P215 — what the GPU wrote in it is the
                // card's, without a buffer of indices no index is read out of bounds; P44,
                // P45, P138 — as for `draw`; P68 — read live in the open guard.
                unsafe {
                    encoder.drawPrimitives_indirectBuffer_indirectBufferOffset(
                        posed.primitive,
                        buffer,
                        at,
                    );
                }
                Ok(())
            }
            None => Err(BridgeError::InvalidDescription),
        }
    }

    /// Ends the open pass of drawing: its encoder ended (under Metal 3, updating the fence of the
    /// queue, P139). Nothing outside a pass of drawing.
    pub fn end_render(&mut self) {
        let native = &mut self.parts.native;
        if matches!(native.work, OpenWork::Render(_)) {
            native.end_pass();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::flat::{Flat, Nested};
    use crate::access::{AccessEntry, AccessMask, CutEntry, QueueRole, StageMask};
    use crate::common::{allocations, paths};
    use crate::cut::Cut;
    use crate::sealed_tests::{DrawStage, ONE_TRIANGLE, SIDE};
    use crate::test_support::Must;

    /// One run of every command of the drawing over `stage`, a pass of compute then a pass of
    /// drawing, and its submission with what it declares; with `count`, each command counted alone,
    /// the sum of what they allocate given.
    fn draw_once(stage: &mut DrawStage, objects: &Objects, count: bool) -> u64 {
        let mut counted = 0;
        let mut measure = |act: &mut dyn FnMut()| {
            if count {
                counted += allocations(act).0;
            } else {
                act();
            }
        };
        let words = stage.words([3, 1, 0, 0], 0);
        let color = stage.color([1.0, 1.0, 1.0, 1.0]);
        let mut batch = stage.batch();
        let device = stage.device();
        measure(&mut || batch.begin_compute(device).must());
        measure(&mut || batch.set_compute_pipeline(device, objects.kernel).must());
        measure(&mut || {
            batch
                .bind(device, &BindAddresses { push: Some(words) })
                .must();
        });
        measure(&mut || batch.dispatch([1, 1, 1]).must());
        measure(&mut || batch.dispatch_indirect(device, objects.groups, 0).must());
        let to_render = Cut {
            before: PassKinds::COMPUTE,
            after: PassKinds::RENDER,
        };
        measure(&mut || batch.cut(device, &to_render).must());
        measure(&mut || batch.end_compute());
        let colors = [ColorAttachmentDesc {
            texture: objects.target,
            load: LoadOp::Clear,
            store: StoreOp::Store,
            clear: [0.0, 0.0, 0.0, 1.0],
        }];
        let targets = RenderTargets {
            colors: &colors,
            depth: Some(DepthAttachmentDesc {
                texture: objects.depth,
                load: LoadOp::Clear,
                store: StoreOp::DontCare,
                clear_depth: 1.0,
                clear_stencil: 0,
            }),
            resumes: false,
            suspends: false,
        };
        let declared_pass = [
            (objects.target, true),
            (objects.depth, true),
            (objects.args, false),
        ]
        .map(|(resource, write)| AccessEntry {
            resource,
            stages: StageMask(2),
            access: AccessMask(2),
            write,
        });
        measure(&mut || batch.declare_pass(device, &declared_pass).must());
        measure(&mut || batch.begin_render(device, &targets).must());
        measure(&mut || {
            batch
                .set_render_pipeline(device, objects.triangle, Some(objects.nearer))
                .must();
        });
        let raster = RasterState {
            cull: CullFaces::None,
            front: FrontWinding::CounterClockwise,
            viewport: [0.0, 0.0, SIDE as f32, SIDE as f32, 0.0, 1.0],
            scissor: [0, 0, SIDE, SIDE],
            depth_bias: [0.0; 3],
        };
        measure(&mut || batch.set_raster(&raster).must());
        measure(&mut || {
            batch
                .bind(device, &BindAddresses { push: Some(color) })
                .must();
        });
        measure(&mut || batch.draw(&ONE_TRIANGLE).must());
        measure(&mut || batch.draw_indirect_one(device, objects.args, 0).must());
        measure(&mut || batch.end_render());
        let accesses = [
            AccessEntry {
                resource: objects.args,
                stages: StageMask(1),
                access: AccessMask(1),
                write: true,
            },
            AccessEntry {
                resource: objects.args,
                stages: StageMask(2),
                access: AccessMask(2),
                write: false,
            },
        ];
        let cut = [CutEntry {
            before: StageMask(1),
            after: StageMask(2),
            before_access: AccessMask(1),
            after_access: AccessMask(2),
        }];
        // The read of the run before ordered before this write.
        let read_to_write = [CutEntry {
            before: StageMask(2),
            after: StageMask(1),
            before_access: AccessMask(0),
            after_access: AccessMask(0),
        }];
        let passes = [
            Nested {
                queue: QueueRole::Main,
                accesses: &accesses[..1],
                cuts: &read_to_write,
            },
            Nested {
                queue: QueueRole::Main,
                accesses: &accesses[1..],
                cuts: &cut,
            },
        ];
        let flat = Flat::of(&passes, &[]);
        let declared = flat.entry();
        let queue = batch.queue();
        let mut batches = Vec::with_capacity(1);
        batches.push(batch);
        let mut spent = Vec::with_capacity(1);
        let mut value = 0;
        measure(&mut || {
            value = device
                .submit_declared(&mut batches, &[], &declared, &mut spent)
                .must();
        });
        crate::device::tests::wait_done(&stage.opened, queue, value);
        stage.pool.recycle(spent.pop().must()).must();
        counted
    }

    /// What the run of the drawing names, made before the count.
    struct Objects {
        target: NativeSlot,
        depth: NativeSlot,
        args: NativeSlot,
        groups: NativeSlot,
        triangle: NativeSlot,
        nearer: NativeSlot,
        kernel: NativeSlot,
    }

    /// `drawing_allocates_nothing_once_warm`
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
    /// §14, lot `metal-pont-dessin`; C-2): once the pipelines, the state and the resources are made
    /// and the thread primed, the pass of compute (its opening, its pipeline, its block of push
    /// data, a direct and an indirect dispatch, a cut, its end), the pass of drawing (its
    /// declaration, its opening on a target of color and of depth, its pipeline and its state of
    /// depth, its rasterizer, its push data, a direct and an indirect draw, its end) and
    /// `submit_declared` with its declared accesses allocate nothing, each counted alone. Run by
    /// the step `bridge-alloc`, without the debug assertions, under which `objc2` allocates at each
    /// message it checks; under them, it says it is skipped. On each path, with the sealed package
    /// of test shaders (it says it is skipped without it).
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
    fn drawing_allocates_nothing_once_warm() {
        if cfg!(debug_assertions) {
            eprintln!(
                "skipped: objc2 checks every message under debug assertions, which allocates"
            );
            return;
        }
        for (adapter, api) in paths() {
            let Some(mut stage) = DrawStage::new(adapter, api) else {
                return;
            };
            let usage = BufferUsage::INDIRECT
                .with(BufferUsage::SHADER_WRITE)
                .with(BufferUsage::SHADER_READ);
            let objects = Objects {
                target: stage.target(),
                depth: stage.depth_target(),
                args: stage.buffer(DRAW_ARGUMENTS_BYTES, usage),
                groups: stage.buffer(DRAW_ARGUMENTS_BYTES, usage),
                triangle: stage.triangle(Some(TextureFormat::Depth32Float), 16),
                nearer: stage.nearer(),
                kernel: stage.kernel("write_args"),
            };
            stage.ready();
            stage.view(objects.args, 0);
            crate::prime_this_thread();
            draw_once(&mut stage, &objects, false);
            // A second turn of the region of the ring, as an image would open it.
            stage.ready();
            let counted = draw_once(&mut stage, &objects, true);
            assert_eq!(counted, 0, "{api:?}");
        }
    }
}
