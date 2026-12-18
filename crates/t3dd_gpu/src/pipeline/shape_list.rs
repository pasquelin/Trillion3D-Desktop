//! What the render graph hands the module `shader` through the depot of the window of loading
//! (`docs/design/core.md` amendment 90 point 3 (d), `gpu.md` amendment 67 line 11): the list of
//! the pipelines of each compiled shape, and the shape let go. Neither module depends on the other;
//! both require `gpu`, which writes the two values once.

use crate::image_gate::DeviceId;
use crate::model::handles::PipelineId;

/// Fixed (format): the name of the depot of the lists of pipelines of the compiled shapes: the
/// render graph posts in it, `shader` takes from it (`docs/design/core.md` amendment 90 point 3
/// (d)).
pub const SHAPE_PIPELINES_DEPOT: &str = "render.shape_pipelines";

/// A compiled shape that came into place: the pipelines its passes declare, on its device, under
/// the key of its owner, unique for the life of the module that posts it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ShapePipelines {
    /// The device of the shape.
    pub device: DeviceId,
    /// The owner of the shape: the eight bits of its head name the module that posts it.
    pub owner: u64,
    /// The pipelines the shape declares, in the order of its passes.
    pub pipelines: Box<[PipelineId]>,
}

/// A compiled shape let go: its pipelines are no longer asked under its owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShapeReleased {
    /// The device of the shape.
    pub device: DeviceId,
    /// The owner of the shape, as its `ShapePipelines` said it.
    pub owner: u64,
}
