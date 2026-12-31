//! The filling of the types of the layer (§3.4): the records of a package turned, once, at the
//! declaration of a recipe, into the fixed state, the shape of the targets and the reads the layer
//! describes a pipeline with. A name of a format the engine does not know is refused, never
//! guessed.

use std::sync::Arc;

use t3dd_gpu::{
    CompareOp, CullMode, DepthBias, DepthState, FieldSource, FillMode, FixedState, FrontFace,
    PipelineReads, RasterState, ReadField, ShaderStages, StencilFace, StencilOp, StencilState,
    TARGET_SHAPE_COLORS, TargetBlend, TargetShape, TextureFormat,
};
use t3dd_gpu_words::{BlendFactor, BlendOp, BlendState, BlendTerm, PrimitiveKind};
use t3dd_shader_package::format::{
    ArchivedBlendFactorRecord, ArchivedBlendOpRecord, ArchivedBlendTermRecord,
    ArchivedCompareRecord, ArchivedCullRecord, ArchivedFillRecord, ArchivedFixedStateRecord,
    ArchivedInterface, ArchivedStencilFaceRecord, ArchivedStencilOpRecord,
    ArchivedTargetShapeRecord, ArchivedTopologyRecord,
};

use crate::error::ShaderError;

fn compare(record: &ArchivedCompareRecord) -> CompareOp {
    match record {
        ArchivedCompareRecord::Never => CompareOp::Never,
        ArchivedCompareRecord::Less => CompareOp::Less,
        ArchivedCompareRecord::Equal => CompareOp::Equal,
        ArchivedCompareRecord::LessEqual => CompareOp::LessEqual,
        ArchivedCompareRecord::Greater => CompareOp::Greater,
        ArchivedCompareRecord::NotEqual => CompareOp::NotEqual,
        ArchivedCompareRecord::GreaterEqual => CompareOp::GreaterEqual,
        ArchivedCompareRecord::Always => CompareOp::Always,
    }
}

fn stencil_op(record: &ArchivedStencilOpRecord) -> StencilOp {
    match record {
        ArchivedStencilOpRecord::Keep => StencilOp::Keep,
        ArchivedStencilOpRecord::Zero => StencilOp::Zero,
        ArchivedStencilOpRecord::Replace => StencilOp::Replace,
        ArchivedStencilOpRecord::IncrementClamp => StencilOp::IncrementClamp,
        ArchivedStencilOpRecord::DecrementClamp => StencilOp::DecrementClamp,
        ArchivedStencilOpRecord::Invert => StencilOp::Invert,
        ArchivedStencilOpRecord::IncrementWrap => StencilOp::IncrementWrap,
        ArchivedStencilOpRecord::DecrementWrap => StencilOp::DecrementWrap,
    }
}

fn stencil_face(record: &ArchivedStencilFaceRecord) -> StencilFace {
    StencilFace {
        compare: compare(&record.compare),
        fail: stencil_op(&record.fail),
        depth_fail: stencil_op(&record.depth_fail),
        pass: stencil_op(&record.pass),
    }
}

fn factor(record: &ArchivedBlendFactorRecord) -> BlendFactor {
    match record {
        ArchivedBlendFactorRecord::Zero => BlendFactor::Zero,
        ArchivedBlendFactorRecord::One => BlendFactor::One,
        ArchivedBlendFactorRecord::SourceColor => BlendFactor::SourceColor,
        ArchivedBlendFactorRecord::OneMinusSourceColor => BlendFactor::OneMinusSourceColor,
        ArchivedBlendFactorRecord::SourceAlpha => BlendFactor::SourceAlpha,
        ArchivedBlendFactorRecord::OneMinusSourceAlpha => BlendFactor::OneMinusSourceAlpha,
        ArchivedBlendFactorRecord::DestinationColor => BlendFactor::DestinationColor,
        ArchivedBlendFactorRecord::OneMinusDestinationColor => {
            BlendFactor::OneMinusDestinationColor
        }
        ArchivedBlendFactorRecord::DestinationAlpha => BlendFactor::DestinationAlpha,
        ArchivedBlendFactorRecord::OneMinusDestinationAlpha => {
            BlendFactor::OneMinusDestinationAlpha
        }
    }
}

fn term(record: &ArchivedBlendTermRecord) -> BlendTerm {
    BlendTerm {
        source: factor(&record.source),
        destination: factor(&record.destination),
        op: match record.op {
            ArchivedBlendOpRecord::Add => BlendOp::Add,
            ArchivedBlendOpRecord::Subtract => BlendOp::Subtract,
            ArchivedBlendOpRecord::ReverseSubtract => BlendOp::ReverseSubtract,
            ArchivedBlendOpRecord::Min => BlendOp::Min,
            ArchivedBlendOpRecord::Max => BlendOp::Max,
        },
    }
}

/// The fixed state a record says.
///
/// # Errors
///
/// `shader.package_refused` for more targets than the shape of a pipeline holds, or no sample.
pub fn fixed_state(record: &ArchivedFixedStateRecord) -> Result<FixedState, ShaderError> {
    if record.blend.len() > TARGET_SHAPE_COLORS || record.samples == 0 {
        return Err(ShaderError::PackageRefused {
            part: "fixed state",
        });
    }
    let mut blend = [TargetBlend::default(); TARGET_SHAPE_COLORS];
    for (place, target) in blend.iter_mut().zip(record.blend.iter()) {
        *place = TargetBlend {
            blend: target.blend.as_ref().map(|terms| BlendState {
                color: term(&terms.0),
                alpha: term(&terms.1),
            }),
            write_mask: target.write_mask,
        };
    }
    Ok(FixedState {
        raster: RasterState {
            cull: match record.cull {
                ArchivedCullRecord::None => CullMode::None,
                ArchivedCullRecord::Front => CullMode::Front,
                ArchivedCullRecord::Back => CullMode::Back,
            },
            front: if record.front_clockwise {
                FrontFace::Clockwise
            } else {
                FrontFace::CounterClockwise
            },
            fill: match record.fill {
                ArchivedFillRecord::Solid => FillMode::Solid,
                ArchivedFillRecord::Lines => FillMode::Lines,
            },
            bias: DepthBias {
                constant: record.bias_constant.to_native(),
                slope: record.bias_slope.to_native(),
                clamp: record.bias_clamp.to_native(),
            },
            depth_clamp: record.depth_clamp,
        },
        depth: record.depth.as_ref().map(|depth| DepthState {
            compare: compare(&depth.0),
            write: depth.1,
        }),
        stencil: record.stencil.as_ref().map(|stencil| StencilState {
            front: stencil_face(&stencil.front),
            back: stencil_face(&stencil.back),
            read_mask: stencil.read_mask,
            write_mask: stencil.write_mask,
        }),
        blend,
        topology: match record.topology {
            ArchivedTopologyRecord::Points => PrimitiveKind::Points,
            ArchivedTopologyRecord::Lines => PrimitiveKind::Lines,
            ArchivedTopologyRecord::LineStrip => PrimitiveKind::LineStrip,
            ArchivedTopologyRecord::Triangles => PrimitiveKind::Triangles,
            ArchivedTopologyRecord::TriangleStrip => PrimitiveKind::TriangleStrip,
        },
        samples: record.samples,
        alpha_to_coverage: record.alpha_to_coverage,
    })
}

/// The format of the name `text`.
fn format(text: &str) -> Result<TextureFormat, ShaderError> {
    TextureFormat::ALL
        .iter()
        .copied()
        .find(|format| format.as_str() == text)
        .ok_or(ShaderError::PackageRefused {
            part: "format of a target",
        })
}

/// The shape of the targets a record says.
///
/// # Errors
///
/// `shader.package_refused` for a format the engine does not know, or more targets than a shape
/// holds.
pub fn target_shape(record: &ArchivedTargetShapeRecord) -> Result<TargetShape, ShaderError> {
    if record.flexible {
        return Ok(TargetShape::Flexible);
    }
    if record.colors.len() > TARGET_SHAPE_COLORS {
        return Err(ShaderError::PackageRefused {
            part: "targets of a recipe",
        });
    }
    let mut colors = [None; TARGET_SHAPE_COLORS];
    for (place, name) in colors.iter_mut().zip(record.colors.iter()) {
        *place = Some(format(name.as_str())?);
    }
    let depth = match record.depth.as_ref() {
        Some(name) => Some(format(name.as_str())?),
        None => None,
    };
    Ok(TargetShape::Fixed { colors, depth })
}

/// What the shaders of an interface read: each field that is an index, and the hash of the layout
/// of each structure read by index.
pub fn reads(interface: &ArchivedInterface) -> PipelineReads {
    PipelineReads {
        fields: interface
            .fields
            .iter()
            .map(|field| ReadField {
                source: if field.in_push_block {
                    FieldSource::PushData
                } else {
                    FieldSource::Structure(field.structure.to_native())
                },
                field: field.field.to_native(),
                read: field.read,
                stages: ShaderStages(field.stages),
            })
            .collect::<Arc<[_]>>(),
        layouts: interface
            .structures
            .iter()
            .map(|structure| structure.layout_hash())
            .collect::<Arc<[_]>>(),
    }
}
