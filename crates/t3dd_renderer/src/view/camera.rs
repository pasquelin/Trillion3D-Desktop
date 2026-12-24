//! The camera of a view as the card reads it: `view_setup` alone does, where it was written for the
//! image.

use t3dd_frame::publish::{TransformRecord, split_position};
use t3dd_math::{Quat, WorldPosition};
use t3dd_reflect::Reflect;

use crate::shaders::generated::CameraBlock;

/// How a view turns the space into an image.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(name = "render.projection")]
pub enum Projection {
    /// What an eye sees, without a far bound.
    Perspective {
        /// The vertical field of view.
        #[reflect(unit = "rad")]
        vertical_fov_rad: f32,
        /// The near plane.
        #[reflect(unit = "m")]
        near_m: f32,
    },
    /// Without perspective: a plan, a side.
    Orthographic {
        /// Half the height of what is seen.
        #[reflect(unit = "m")]
        half_height_m: f32,
        /// The depth seen from the camera.
        #[reflect(unit = "m")]
        depth_m: f32,
    },
}

impl Default for Projection {
    /// An ordinary field of view, the near plane of a view that says none being the setting
    /// `render.view.near_m`: zero asks it.
    fn default() -> Self {
        Self::Perspective {
            vertical_fov_rad: core::f32::consts::FRAC_PI_3,
            near_m: 0.0,
        }
    }
}

impl Projection {
    /// This projection, its near plane `near_m` when it says none.
    #[must_use]
    pub fn with_near(self, near_m: f32) -> Self {
        match self {
            Self::Perspective {
                vertical_fov_rad,
                near_m: 0.0,
            } => Self::Perspective {
                vertical_fov_rad,
                near_m,
            },
            said => said,
        }
    }

    /// Whether an image may be made with it: a field of view under a half turn, no size of zero.
    pub fn is_valid(&self) -> bool {
        let size = |value: f32| value.is_finite() && value > 0.0;
        match *self {
            Self::Perspective {
                vertical_fov_rad,
                near_m,
            } => {
                size(vertical_fov_rad)
                    && vertical_fov_rad < core::f32::consts::PI
                    && near_m.is_finite()
                    && near_m >= 0.0
            }
            Self::Orthographic {
                half_height_m,
                depth_m,
            } => size(half_height_m) && size(depth_m),
        }
    }
}

/// Where a view is seen from, as the frame loop publishes a placement. The camera looks along `-z`,
/// `y` upwards, `x` to the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPlace {
    /// Its position in `f32`.
    pub position_high: [f32; t3dd_math::AXES],
    /// What the `f32` of the position leaves.
    pub position_low: [f32; t3dd_math::AXES],
    /// Its rotation, from its axes to those of the world, a unit quaternion `x, y, z, w`.
    pub rotation: [f32; t3dd_math::QUAT_PARTS],
}

impl CameraPlace {
    /// The place at `position`, turned by `rotation`.
    pub fn new(position: WorldPosition, rotation: Quat) -> Self {
        let (position_high, position_low) = split_position(position);
        Self {
            position_high,
            position_low,
            rotation: rotation.to_array(),
        }
    }
}

impl Default for CameraPlace {
    /// At the origin, along `-z`.
    fn default() -> Self {
        Self::new(WorldPosition::default(), Quat::IDENTITY)
    }
}

impl From<&TransformRecord> for CameraPlace {
    fn from(record: &TransformRecord) -> Self {
        Self {
            position_high: record.position_high,
            position_low: record.position_low,
            rotation: record.rotation,
        }
    }
}

/// A camera: its place, its projection, the layers it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Where it is.
    pub place: CameraPlace,
    /// Its projection.
    pub projection: Projection,
    /// The layers it shows.
    pub layers: u32,
}

impl Camera {
    /// The block of this camera for an image of `extent` pixels.
    pub fn block(&self, extent: [u32; t3dd_math::PAIR_PARTS]) -> CameraBlock {
        let [width, height] = extent;
        // An image has at most 2^16 pixels a side: exact.
        let aspect = width.max(1) as f32 / height.max(1) as f32;
        let (half_height, near_m, depth_m) = match self.projection {
            Projection::Perspective {
                vertical_fov_rad,
                near_m,
            } => (
                t3dd_math::transcendental::tan_f32(vertical_fov_rad * t3dd_math::HALF),
                near_m,
                0.0,
            ),
            Projection::Orthographic {
                half_height_m,
                depth_m,
            } => (half_height_m, 0.0, depth_m),
        };
        CameraBlock {
            position_high: self.place.position_high,
            position_low: self.place.position_low,
            rotation: self.place.rotation,
            half_width: half_height * aspect,
            half_height,
            near_m,
            depth_m,
            layers: self.layers,
            extent: packed_extent(extent),
        }
    }
}

/// The two sides of an image in one word, the width in the low bits; zero when one does not fit: the
/// card then says nothing by the size of a pixel.
fn packed_extent(extent: [u32; t3dd_math::PAIR_PARTS]) -> u32 {
    match extent.map(u16::try_from) {
        [Ok(width), Ok(height)] => (u32::from(height) << u16::BITS) | u32::from(width),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera ten thousand kilometres away keeps its millimetres in its block, and an instance
    /// near it is placed to the millimetre by the order of the shaders: the high parts first.
    /// Fault to see failing: the position narrowed to one `f32`.
    #[test]
    fn relative_position_is_millimetric_at_1e7_m() {
        let far = WorldPosition::from_array([1.0e7 + 0.123, 2.0, -1.0e7 - 0.456]);
        let near = WorldPosition::from_array([1.0e7 + 3.125, 2.5, -1.0e7 - 9.789]);
        let camera = Camera {
            place: CameraPlace::new(far, Quat::IDENTITY),
            projection: Projection::Perspective {
                vertical_fov_rad: 1.0,
                near_m: 0.05,
            },
            layers: 1,
        };
        let block = camera.block([1920, 1080]);
        let (high, low) = split_position(near);
        let truth = near.to_array();
        let from = far.to_array();
        for axis in 0..t3dd_math::AXES {
            let relative =
                (high[axis] - block.position_high[axis]) + (low[axis] - block.position_low[axis]);
            let error = f64::from(relative) - (truth[axis] - from[axis]);
            assert!(error.abs() < 0.001, "axis {axis}: {error}");
        }
    }

    /// The width of the image follows its shape; an orthographic view says its depth. Fault to see
    /// failing: the shape of the image turned over.
    #[test]
    fn a_wide_image_sees_wider() {
        let mut camera = Camera {
            place: CameraPlace::new(WorldPosition::default(), Quat::IDENTITY),
            projection: Projection::Orthographic {
                half_height_m: 2.0,
                depth_m: 50.0,
            },
            layers: 1,
        };
        let block = camera.block([400, 100]);
        assert_eq!((block.half_width, block.half_height), (8.0, 2.0));
        assert_eq!(block.depth_m, 50.0);
        assert_eq!(block.extent, 400 | (100 << 16));
        assert_eq!(camera.block([1 << 16, 100]).extent, 0);
        camera.projection = Projection::Perspective {
            vertical_fov_rad: core::f32::consts::FRAC_PI_2,
            near_m: 0.05,
        };
        let block = camera.block([100, 100]);
        assert!((block.half_height - 1.0).abs() < 1.0e-6);
        assert_eq!(block.depth_m, 0.0);
    }

    /// A view that says no near plane takes that of the settings; a projection no image can be made
    /// with is known. Fault to see failing: the near plane said by a view replaced.
    #[test]
    fn a_projection_is_completed_and_checked() {
        let near = |projection: Projection| match projection.with_near(0.05) {
            Projection::Perspective { near_m, .. } => near_m,
            Projection::Orthographic { .. } => 0.0,
        };
        assert_eq!(near(Projection::default()), 0.05);
        let said = Projection::Perspective {
            vertical_fov_rad: 1.0,
            near_m: 0.2,
        };
        assert_eq!(near(said), 0.2);
        assert!(said.is_valid() && Projection::default().is_valid());
        for vertical_fov_rad in [0.0, core::f32::consts::PI, f32::NAN] {
            let wrong = Projection::Perspective {
                vertical_fov_rad,
                near_m: 0.1,
            };
            assert!(!wrong.is_valid());
        }
        let flat = Projection::Orthographic {
            half_height_m: 0.0,
            depth_m: 1.0,
        };
        assert!(!flat.is_valid());
    }
}
