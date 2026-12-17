//! The fixed words `shader.pipeline.get` says the state of a pipeline with: its fixed state, its
//! targets and where each field it reads lies, each a word of its own, never the form a debugger
//! prints.

use t3dd_gpu::{CompareOp, CullMode, FieldSource, FillMode, FixedState, FrontFace, TargetShape};
use t3dd_gpu_words::PrimitiveKind;

/// The word of `cull`.
pub(super) const fn cull_word(cull: CullMode) -> &'static str {
    match cull {
        CullMode::None => "none",
        CullMode::Front => "front",
        CullMode::Back => "back",
    }
}

/// The word of `front`.
pub(super) const fn front_word(front: FrontFace) -> &'static str {
    match front {
        FrontFace::CounterClockwise => "counter_clockwise",
        FrontFace::Clockwise => "clockwise",
    }
}

/// The word of `fill`.
pub(super) const fn fill_word(fill: FillMode) -> &'static str {
    match fill {
        FillMode::Solid => "solid",
        FillMode::Lines => "lines",
    }
}

/// The word of `compare`.
pub(super) const fn compare_word(compare: CompareOp) -> &'static str {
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

/// The word of `topology`.
pub(super) const fn topology_word(topology: PrimitiveKind) -> &'static str {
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
    /// Whether it tests the stencil.
    pub stencil: bool,
    /// The targets of color that blend.
    pub blended_targets: u32,
    /// The channels written of each target of color, in the order of the shape.
    pub write_masks: Vec<u32>,
    /// `points`, `lines`, `line_strip`, `triangles` or `triangle_strip`.
    pub topology: String,
    /// The samples of a pixel.
    pub samples: u32,
    /// Whether the alpha of the first target decides the samples covered.
    pub alpha_to_coverage: bool,
}

/// The words of `fixed`.
pub(super) fn fixed_text(fixed: &FixedState) -> FixedText {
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
            .map(|depth| compare_word(depth.compare))
            .unwrap_or_default()
            .to_owned(),
        depth_write: fixed.depth.is_some_and(|depth| depth.write),
        stencil: fixed.stencil.is_some(),
        blended_targets: t3dd_base::saturated_u32(
            fixed
                .blend
                .iter()
                .filter(|target| target.blend.is_some())
                .count(),
        ),
        write_masks: fixed
            .blend
            .iter()
            .map(|target| u32::from(target.write_mask))
            .collect(),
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
    /// The formats of color, in the order of the pass.
    pub colors: Vec<String>,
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
            colors: colors
                .iter()
                .flatten()
                .map(|format| format.as_str().to_owned())
                .collect(),
            depth: depth
                .map(|format| format.as_str())
                .unwrap_or_default()
                .to_owned(),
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
        let fixed = FixedState {
            raster: t3dd_gpu::RasterState {
                cull: CullMode::Back,
                ..t3dd_gpu::RasterState::default()
            },
            depth: Some(t3dd_gpu::DepthState {
                compare: CompareOp::GreaterEqual,
                write: true,
            }),
            stencil: None,
            blend: [t3dd_gpu::TargetBlend::default(); t3dd_gpu::TARGET_SHAPE_COLORS],
            topology: PrimitiveKind::Triangles,
            samples: 1,
            alpha_to_coverage: false,
        };
        let text = fixed_text(&fixed);
        assert_eq!(text.cull, "back");
        assert_eq!(text.front, "counter_clockwise");
        assert_eq!(text.depth_compare, "greater_equal");
        assert!(text.depth_write);
        assert_eq!(text.topology, "triangles");
        assert_eq!(text.write_masks.len(), t3dd_gpu::TARGET_SHAPE_COLORS);
        assert!(targets_text(&TargetShape::Flexible).flexible);
        assert_eq!(source_word(FieldSource::Structure(3)), ("structure", 3));
        assert_eq!(source_word(FieldSource::PushData).0, "push_data");
    }
}
