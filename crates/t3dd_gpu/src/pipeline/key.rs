//! The key of a pipeline (`docs/design/gpu.md` amendment 67 line 2 (c)): a BLAKE3 hash of the
//! fields of its description that make its native object, **folded by the states the device sets
//! at each draw**: two descriptions that differ only by such a state give the same key, so that
//! `shader` makes one pipeline for both. Fewer pipelines by dynamic state is what Vulkan's
//! `VK_EXT_extended_dynamic_state3` exists for, "to reduce the number of pipelines they need to
//! create and bind" (Khronos proposal); under Metal the encoder sets the faces, the fill, the bias
//! and the depth and stencil state. A state folds only where the device says so
//! (`GpuLimits::dynamic_states`), which a realization writes only for the states it sets from the
//! tapes it encodes.
//!
//! What the key reads: the sort, each stage (the hash of the table of its package, its index, the
//! text of its entry), the size of a group, the constants, the fixed state not folded, the shape
//! of the targets, the bytes of pushed data, whole or in pieces. Not its name, its reads (made by
//! its artifacts), its fallbacks nor its account, which change no native object. A pure function,
//! hashed by pieces on the stack: no allocation, off the image.

use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_gpu_words::{BlendState, BlendTerm, PrimitiveKind, TextureFormat};

use crate::device::GpuDevice;
use crate::pipeline::desc::{
    CompareOp, ConstantValue, DepthState, FixedState, PipelineDesc, PipelineKind, PipelineSort,
    StageEntry, StencilFace, StencilState, TargetBlend, TargetShape,
};

t3dd_base::define_flags! {
    /// The states of a pipeline a device sets at each draw rather than in the pipeline.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct DynamicStates(pub u32) {
        /// The faces not drawn.
        CULL => "cull",
        /// The turn of a face turned to the eye.
        FRONT_FACE => "front_face",
        /// How a triangle is filled.
        FILL => "fill",
        /// The bias of the depth.
        DEPTH_BIAS => "depth_bias",
        /// Whether the depth is clamped rather than cut.
        DEPTH_CLAMP => "depth_clamp",
        /// The test of the depth: its comparison and its write.
        DEPTH => "depth",
        /// The test of the stencil.
        STENCIL => "stencil",
        /// The primitives, within their class (points, lines, triangles).
        TOPOLOGY => "topology",
        /// The blending and the channels written of each target.
        BLEND => "blend",
        /// The samples of a pixel.
        SAMPLES => "samples",
        /// The coverage by the alpha.
        ALPHA_TO_COVERAGE => "alpha_to_coverage",
    }
}

/// The key of a pipeline: equal for two descriptions that make the same native object on a
/// device.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PipelineKey(pub ContentHash);

/// Fixed (format): the version of the form of the key, its first word: a change of what the key
/// reads changes it, so that no key of an older form is taken for one of this form.
const KEY_FORM: u32 = 1;

/// Fixed (format): the word written for a field the key folds, and for a stage absent.
const FOLDED: u32 = u32::MAX;

/// The pieces of a key, hashed as they come.
struct KeyWriter(ContentHasher);

impl KeyWriter {
    fn word(&mut self, word: u32) {
        self.0.update(&word.to_le_bytes());
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.word(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        self.0.update(bytes);
    }

    /// `value`, or the folded word when `folded`.
    fn field(&mut self, folded: bool, value: u32) {
        self.word(if folded { FOLDED } else { value });
    }

    fn stage(&mut self, stage: Option<&StageEntry<'_>>) {
        let Some(stage) = stage else {
            self.word(FOLDED);
            return;
        };
        self.0.update(&stage.artifact.package.table_hash().0);
        self.word(stage.artifact.index);
        self.bytes(stage.entry.text().as_bytes());
    }

    fn constant(&mut self, constant: &ConstantValue) {
        self.word(u32::from(constant.id));
        self.word(constant.value);
    }
}

/// The rank of `op`, as the key writes it.
fn compare_word(op: CompareOp) -> u32 {
    op as u32
}

/// The class of `kind`, by the first primitive of its class: the primitives a draw may change to
/// where the topology is set at each draw.
fn topology_class(kind: PrimitiveKind) -> PrimitiveKind {
    match kind {
        PrimitiveKind::Points => PrimitiveKind::Points,
        PrimitiveKind::Lines | PrimitiveKind::LineStrip => PrimitiveKind::Lines,
        PrimitiveKind::Triangles | PrimitiveKind::TriangleStrip => PrimitiveKind::Triangles,
    }
}

fn term_words(writer: &mut KeyWriter, term: BlendTerm) {
    writer.word(term.source as u32);
    writer.word(term.destination as u32);
    writer.word(term.op as u32);
}

fn blend_words(writer: &mut KeyWriter, target: &TargetBlend, folded: bool) {
    if folded {
        writer.word(FOLDED);
        return;
    }
    writer.word(u32::from(target.write_mask));
    match target.blend {
        Some(BlendState { color, alpha }) => {
            term_words(writer, color);
            term_words(writer, alpha);
        }
        None => writer.word(FOLDED),
    }
}

fn depth_words(writer: &mut KeyWriter, depth: Option<DepthState>, folded: bool) {
    match depth {
        _ if folded => writer.word(FOLDED),
        Some(depth) => {
            writer.word(compare_word(depth.compare));
            writer.word(u32::from(depth.write));
        }
        None => writer.word(FOLDED - 1),
    }
}

fn face_words(writer: &mut KeyWriter, face: StencilFace) {
    writer.word(compare_word(face.compare));
    writer.word(face.fail as u32);
    writer.word(face.depth_fail as u32);
    writer.word(face.pass as u32);
}

fn stencil_words(writer: &mut KeyWriter, stencil: Option<StencilState>, folded: bool) {
    match stencil {
        _ if folded => writer.word(FOLDED),
        Some(stencil) => {
            face_words(writer, stencil.front);
            face_words(writer, stencil.back);
            writer.word(u32::from(stencil.read_mask));
            writer.word(u32::from(stencil.write_mask));
        }
        None => writer.word(FOLDED - 1),
    }
}

fn fixed_words(writer: &mut KeyWriter, fixed: &FixedState, dynamic: DynamicStates) {
    let raster = fixed.raster;
    writer.field(dynamic.contains(DynamicStates::CULL), raster.cull as u32);
    writer.field(
        dynamic.contains(DynamicStates::FRONT_FACE),
        raster.front as u32,
    );
    writer.field(dynamic.contains(DynamicStates::FILL), raster.fill as u32);
    let bias = dynamic.contains(DynamicStates::DEPTH_BIAS);
    writer.field(bias, raster.bias.constant.cast_unsigned());
    writer.field(bias, raster.bias.slope.to_bits());
    writer.field(bias, raster.bias.clamp.to_bits());
    writer.field(
        dynamic.contains(DynamicStates::DEPTH_CLAMP),
        u32::from(raster.depth_clamp),
    );
    depth_words(writer, fixed.depth, dynamic.contains(DynamicStates::DEPTH));
    stencil_words(
        writer,
        fixed.stencil,
        dynamic.contains(DynamicStates::STENCIL),
    );
    let blend = dynamic.contains(DynamicStates::BLEND);
    for target in &fixed.blend {
        blend_words(writer, target, blend);
    }
    if dynamic.contains(DynamicStates::TOPOLOGY) {
        writer.word(topology_class(fixed.topology) as u32);
    } else {
        writer.word(fixed.topology as u32);
    }
    writer.field(
        dynamic.contains(DynamicStates::SAMPLES),
        u32::from(fixed.samples),
    );
    writer.field(
        dynamic.contains(DynamicStates::ALPHA_TO_COVERAGE),
        u32::from(fixed.alpha_to_coverage),
    );
}

fn format_word(format: Option<TextureFormat>) -> u32 {
    format.map_or(FOLDED, |format| u32::from(format.byte()))
}

/// The key of `desc` on a device that sets `dynamic` at each draw.
pub(crate) fn key_of(desc: &PipelineDesc<'_>, dynamic: DynamicStates) -> PipelineKey {
    let mut writer = KeyWriter(ContentHasher::new());
    writer.word(KEY_FORM);
    let sort = desc.kind.sort();
    writer.word(sort as u32);
    match &desc.kind {
        PipelineKind::Render { vertex, fragment } => {
            writer.stage(Some(vertex));
            writer.stage(fragment.as_ref());
        }
        PipelineKind::Mesh {
            task,
            mesh,
            fragment,
        } => {
            writer.stage(task.as_ref());
            writer.stage(Some(mesh));
            writer.stage(fragment.as_ref());
        }
        PipelineKind::Compute { kernel, group } => {
            writer.stage(Some(kernel));
            for side in group {
                writer.word(*side);
            }
        }
        PipelineKind::Tile { tile } => writer.stage(Some(tile)),
    }
    writer.word(u32::try_from(desc.constants.len()).unwrap_or(u32::MAX));
    for constant in desc.constants {
        writer.constant(constant);
    }
    // A computation draws nothing: its fixed state and its targets make nothing of it.
    if sort != PipelineSort::Compute {
        fixed_words(&mut writer, &desc.fixed, dynamic);
        match &desc.targets {
            TargetShape::Fixed { colors, depth } => {
                for color in colors {
                    writer.word(format_word(*color));
                }
                writer.word(format_word(*depth));
            }
            TargetShape::Flexible => writer.word(FOLDED),
        }
    }
    writer.word(desc.push_bytes);
    writer.word(desc.pieces as u32);
    PipelineKey(writer.0.finish())
}

impl GpuDevice {
    /// The key of `desc` on this device (`docs/design/gpu.md` amendment 67 line 2 (c)), folded by
    /// the states it sets at each draw: what `shader` deduplicates its pipelines by. Pure, without
    /// allocation, off the image.
    pub fn pipeline_key(&self, desc: &PipelineDesc<'_>) -> PipelineKey {
        key_of(desc, self.capabilities().profile().limits.dynamic_states)
    }
}
