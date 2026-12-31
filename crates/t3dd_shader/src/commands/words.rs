//! The fixed words `shader.pipeline.get` says the state of a pipeline with: its fixed state, its
//! targets and where each field it reads lies, each a word of its own, never the form a debugger
//! prints.

use t3dd_gpu::{
    CompareOp, CullMode, FieldSource, FillMode, FixedState, FrontFace, StencilFace, StencilState,
    TargetBlend, TargetShape,
};
use t3dd_gpu_words::{BlendFactor, BlendOp, BlendTerm, PrimitiveKind, StencilOp};

/// The word of `cull`.
const fn cull_word(cull: CullMode) -> &'static str {
    match cull {
        CullMode::None => "none",
        CullMode::Front => "front",
        CullMode::Back => "back",
    }
}

/// The word of `front`.
const fn front_word(front: FrontFace) -> &'static str {
    match front {
        FrontFace::CounterClockwise => "counter_clockwise",
        FrontFace::Clockwise => "clockwise",
    }
}

/// The word of `fill`.
const fn fill_word(fill: FillMode) -> &'static str {
    match fill {
        FillMode::Solid => "solid",
        FillMode::Lines => "lines",
    }
}

/// The word of `compare`.
const fn compare_word(compare: CompareOp) -> &'static str {
    match compare {
        CompareOp::Never => "never",
        CompareOp::Less => "less",
        CompareOp::Equal => "equal",
        CompareOp::LessEqual => "less_equal",
        CompareOp::Greater => "greater",
        CompareOp::NotEqual => "not_equal",
        CompareOp::GreaterEqual => "greater_equal",
        CompareOp::Always => "always",
    }
}

/// The word of `op`, of a stencil.
const fn stencil_op_word(op: StencilOp) -> &'static str {
    match op {
        StencilOp::Keep => "keep",
        StencilOp::Zero => "zero",
        StencilOp::Replace => "replace",
        StencilOp::IncrementClamp => "increment_clamp",
        StencilOp::DecrementClamp => "decrement_clamp",
        StencilOp::Invert => "invert",
        StencilOp::IncrementWrap => "increment_wrap",
        StencilOp::DecrementWrap => "decrement_wrap",
    }
}

/// The word of `factor`, of a blending.
const fn factor_word(factor: BlendFactor) -> &'static str {
    match factor {
        BlendFactor::Zero => "zero",
        BlendFactor::One => "one",
        BlendFactor::SourceColor => "source_color",
        BlendFactor::OneMinusSourceColor => "one_minus_source_color",
        BlendFactor::SourceAlpha => "source_alpha",
        BlendFactor::OneMinusSourceAlpha => "one_minus_source_alpha",
        BlendFactor::DestinationColor => "destination_color",
        BlendFactor::OneMinusDestinationColor => "one_minus_destination_color",
        BlendFactor::DestinationAlpha => "destination_alpha",
        BlendFactor::OneMinusDestinationAlpha => "one_minus_destination_alpha",
    }
}

/// The word of `op`, of a blending.
const fn blend_op_word(op: BlendOp) -> &'static str {
    match op {
        BlendOp::Add => "add",
        BlendOp::Subtract => "subtract",
        BlendOp::ReverseSubtract => "reverse_subtract",
        BlendOp::Min => "min",
        BlendOp::Max => "max",
    }
}

/// The word of `topology`.
const fn topology_word(topology: PrimitiveKind) -> &'static str {
    match topology {
        PrimitiveKind::Points => "points",
        PrimitiveKind::Lines => "lines",
        PrimitiveKind::LineStrip => "line_strip",
        PrimitiveKind::Triangles => "triangles",
        PrimitiveKind::TriangleStrip => "triangle_strip",
    }
}

/// The word of `source`, and the rank of its structure (0 in the block of pushed data).
pub(super) fn source_word(source: FieldSource) -> (&'static str, u32) {
    match source {
        FieldSource::PushData => ("push_data", 0),
        FieldSource::Structure(rank) => ("structure", u32::from(rank)),
    }
}

/// The test of the stencil of one sort of faces, in words.
#[t3dd_command::command_result]
#[reflect(name = "shader.stencil_face_text", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StencilFaceText {
    /// How the reference is compared with the value held.
    pub compare: String,
    /// What a fragment that fails the stencil does.
    pub fail: String,
    /// What a fragment that passes the stencil and fails the depth does.
    pub depth_fail: String,
    /// What a fragment that passes both does.
    pub pass: String,
}

/// The words of `face`.
fn stencil_face_text(face: StencilFace) -> StencilFaceText {
    StencilFaceText {
        compare: compare_word(face.compare).to_owned(),
        fail: stencil_op_word(face.fail).to_owned(),
        depth_fail: stencil_op_word(face.depth_fail).to_owned(),
        pass: stencil_op_word(face.pass).to_owned(),
    }
}

/// The test of the stencil, in words.
#[t3dd_command::command_result]
#[reflect(name = "shader.stencil_text", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StencilText {
    /// Of the faces turned to the eye.
    pub front: StencilFaceText,
    /// Of the faces turned away.
    pub back: StencilFaceText,
    /// The bits read.
    pub read_mask: u32,
    /// The bits written.
    pub write_mask: u32,
}

/// The words of `stencil`.
fn stencil_text(stencil: StencilState) -> StencilText {
    StencilText {
        front: stencil_face_text(stencil.front),
        back: stencil_face_text(stencil.back),
        read_mask: u32::from(stencil.read_mask),
        write_mask: u32::from(stencil.write_mask),
    }
}

/// One term of a blending, in words.
#[t3dd_command::command_result]
#[reflect(name = "shader.blend_term_text", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BlendTermText {
    /// What the color the shader gives is multiplied by.
    pub source: String,
    /// What the color held is multiplied by.
    pub destination: String,
    /// How the two are put together.
    pub op: String,
}

/// The words of `term`.
fn blend_term_text(term: BlendTerm) -> BlendTermText {
    BlendTermText {
        source: factor_word(term.source).to_owned(),
        destination: factor_word(term.destination).to_owned(),
        op: blend_op_word(term.op).to_owned(),
    }
}

/// The blending of one target written, in words.
#[t3dd_command::command_result]
#[reflect(name = "shader.target_blend_text", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TargetBlendText {
    /// Whether it blends; without, the fragment replaces the value held, and the terms are empty.
    pub blends: bool,
    /// The term of the color.
    pub color: BlendTermText,
    /// The term of the alpha.
    pub alpha: BlendTermText,
    /// The channels written.
    pub write_mask: u32,
}

/// The words of `target`.
fn target_blend_text(target: &TargetBlend) -> TargetBlendText {
    match target.blend {
        Some(blend) => TargetBlendText {
            blends: true,
            color: blend_term_text(blend.color),
            alpha: blend_term_text(blend.alpha),
            write_mask: u32::from(target.write_mask),
        },
        None => TargetBlendText {
            write_mask: u32::from(target.write_mask),
            ..TargetBlendText::default()
        },
    }
}

/// The state a pipeline fixes, in words.
#[t3dd_command::command_result]
#[reflect(name = "shader.fixed_text", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FixedText {
    /// The faces not drawn: `none`, `front` or `back`.
    pub cull: String,
    /// The turn of a face turned to the eye: `counter_clockwise` or `clockwise`.
    pub front: String,
    /// `solid` or `lines`.
    pub fill: String,
    /// The constant bias of the depth, in steps of its format.
    pub bias_constant: i32,
    /// The bias that grows with the slope.
    pub bias_slope: f32,
    /// The largest bias; 0 for none.
    pub bias_clamp: f32,
    /// Whether a fragment past the planes is clamped.
    pub depth_clamp: bool,
    /// The test of the depth (`less`, `greater_equal`…); empty for none.
    pub depth_compare: String,
    /// Whether a fragment that passes writes its depth.
    pub depth_write: bool,
    /// The test of the stencil; none without one.
    pub stencil: Option<StencilText>,
    /// The targets of color written that blend.
    pub blended_targets: u32,
    /// The channels written of each target of color written, in the order of the shape.
    pub write_masks: Vec<u32>,
    /// The blending of each target of color written, in the order of the shape.
    pub blends: Vec<TargetBlendText>,
    /// `points`, `lines`, `line_strip`, `triangles` or `triangle_strip`.
    pub topology: String,
    /// The samples of a pixel.
    pub samples: u32,
    /// Whether the alpha of the first target decides the samples covered.
    pub alpha_to_coverage: bool,
}

/// The words of `fixed`, for the targets of color of `targets` it writes: those of a fixed
/// shape, every place of a flexible one (the pass says which it writes).
pub(super) fn fixed_text(fixed: &FixedState, targets: &TargetShape) -> FixedText {
    // The places up to the last written, gaps included: the rule of `targets_text`.
    let written = match targets {
        TargetShape::Flexible => fixed.blend.len(),
        TargetShape::Fixed { colors, .. } => colors
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |at| at + 1),
    };
    let blend = fixed.blend.get(..written).unwrap_or(&fixed.blend);
    FixedText {
        cull: cull_word(fixed.raster.cull).to_owned(),
        front: front_word(fixed.raster.front).to_owned(),
        fill: fill_word(fixed.raster.fill).to_owned(),
        bias_constant: fixed.raster.bias.constant,
        bias_slope: fixed.raster.bias.slope,
        bias_clamp: fixed.raster.bias.clamp,
        depth_clamp: fixed.raster.depth_clamp,
        depth_compare: fixed
            .depth
            .map_or("", |depth| compare_word(depth.compare))
            .to_owned(),
        depth_write: fixed.depth.is_some_and(|depth| depth.write),
        stencil: fixed.stencil.map(stencil_text),
        blended_targets: t3dd_base::saturated_u32(
            blend.iter().filter(|target| target.blend.is_some()).count(),
        ),
        write_masks: blend
            .iter()
            .map(|target| u32::from(target.write_mask))
            .collect(),
        blends: blend.iter().map(target_blend_text).collect(),
        topology: topology_word(fixed.topology).to_owned(),
        samples: u32::from(fixed.samples),
        alpha_to_coverage: fixed.alpha_to_coverage,
    }
}

/// The targets a pipeline writes, in words.
#[t3dd_command::command_result]
#[reflect(name = "shader.targets_text", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TargetsText {
    /// Whatever the pass writes (a flexible shape): no format below.
    pub flexible: bool,
    /// The formats of color, at their ranks in the pass: null for a place not written, up to the
    /// last written.
    pub colors: Vec<Option<String>>,
    /// The format of depth; empty for none.
    pub depth: String,
}

/// The words of `targets`.
pub(super) fn targets_text(targets: &TargetShape) -> TargetsText {
    match targets {
        TargetShape::Flexible => TargetsText {
            flexible: true,
            ..TargetsText::default()
        },
        TargetShape::Fixed { colors, depth } => TargetsText {
            flexible: false,
            colors: {
                let last = colors
                    .iter()
                    .rposition(Option::is_some)
                    .map_or(0, |at| at + 1);
                colors
                    .iter()
                    .take(last)
                    .map(|format| format.map(|format| format.as_str().to_owned()))
                    .collect()
            },
            depth: depth.map_or("", |format| format.as_str()).to_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words are fixed: the state of a pipeline says words of its own, not the form of a
    /// debugger. Fault seen failing: `FixedState { raster: RasterState { … } }` given as text.
    #[test]
    fn the_state_says_fixed_words() {
        let face = StencilFace {
            compare: CompareOp::Equal,
            fail: StencilOp::Keep,
            depth_fail: StencilOp::Zero,
            pass: StencilOp::IncrementWrap,
        };
        let mut blend = [TargetBlend::default(); t3dd_gpu::TARGET_SHAPE_COLORS];
        blend[0] = TargetBlend {
            blend: Some(t3dd_gpu_words::BlendState {
                color: BlendTerm {
                    source: BlendFactor::SourceAlpha,
                    destination: BlendFactor::OneMinusSourceAlpha,
                    op: BlendOp::Add,
                },
                alpha: BlendTerm {
                    source: BlendFactor::One,
                    destination: BlendFactor::Zero,
                    op: BlendOp::Max,
                },
            }),
            write_mask: 0xF,
        };
        // A target past those written that blends: not said. Fault seen failing: every place of
        // the shape counted, the ones the pipeline never writes included.
        blend[2].blend = blend[0].blend;
        let fixed = FixedState {
            raster: t3dd_gpu::RasterState {
                cull: CullMode::Back,
                ..t3dd_gpu::RasterState::default()
            },
            depth: Some(t3dd_gpu::DepthState {
                compare: CompareOp::GreaterEqual,
                write: true,
            }),
            stencil: Some(StencilState {
                front: face,
                back: face,
                read_mask: 0xFF,
                write_mask: 0x0F,
            }),
            blend,
            topology: PrimitiveKind::Triangles,
            samples: 1,
            alpha_to_coverage: false,
        };
        let format = t3dd_gpu::TextureFormat::ALL[0];
        let mut colors = [None; t3dd_gpu::TARGET_SHAPE_COLORS];
        colors[0] = Some(format);
        let one = TargetShape::Fixed {
            colors,
            depth: None,
        };
        let text = fixed_text(&fixed, &one);
        assert_eq!(text.cull, "back");
        assert_eq!(text.front, "counter_clockwise");
        assert_eq!(text.depth_compare, "greater_equal");
        assert!(text.depth_write);
        assert_eq!(text.topology, "triangles");
        // Fault seen failing: the stencil said by a flag alone, its faces and masks lost.
        let Some(stencil) = &text.stencil else {
            panic!("the stencil is said");
        };
        assert_eq!(
            (stencil.front.compare.as_str(), stencil.front.pass.as_str()),
            ("equal", "increment_wrap")
        );
        assert_eq!((stencil.read_mask, stencil.write_mask), (0xFF, 0x0F));
        assert_eq!(text.write_masks, vec![0xF]);
        assert_eq!(text.blended_targets, 1);
        assert_eq!(text.blends.len(), 1);
        assert_eq!(text.blends[0].color.source, "source_alpha");
        assert_eq!(text.blends[0].alpha.op, "max");
        // A gap keeps its rank. Fault seen failing: the formats packed, the second place said
        // first.
        let mut gapped = [None; t3dd_gpu::TARGET_SHAPE_COLORS];
        gapped[1] = Some(format);
        let targets = targets_text(&TargetShape::Fixed {
            colors: gapped,
            depth: None,
        });
        assert_eq!(targets.colors, vec![None, Some(format.as_str().to_owned())]);
        // The blending of a shape with a gap stops at its last written place, as its formats do.
        // Fault seen failing: no place counted for a shape with a gap.
        let gapped_text = fixed_text(
            &fixed,
            &TargetShape::Fixed {
                colors: gapped,
                depth: None,
            },
        );
        assert_eq!(gapped_text.write_masks.len(), 2);
        assert_eq!(gapped_text.blends.len(), 2);
        assert!(targets_text(&TargetShape::Flexible).flexible);
        assert_eq!(source_word(FieldSource::Structure(3)), ("structure", 3));
        assert_eq!(source_word(FieldSource::PushData).0, "push_data");
    }
}
