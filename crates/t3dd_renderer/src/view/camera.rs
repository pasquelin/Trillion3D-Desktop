//! The camera of a view as the card reads it: `view_setup` alone does, where it was written for the
//! image.

use t3dd_frame::publish::split_position;
use t3dd_math::{Quat, WorldPosition};
use t3dd_reflect::Reflect;

use crate::shaders::generated::CameraBlock;

/// Fixed (math): half of a whole.
const HALF: f32 = 0.5;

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

/// Where a view is seen from. The camera looks along `-z`, `y` upwards, `x` to the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Its position.
    pub position: WorldPosition,
    /// Its rotation, from its axes to those of the world.
    pub rotation: Quat,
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
                t3dd_math::transcendental::tan_f32(vertical_fov_rad * HALF),
                near_m,
                0.0,
            ),
            Projection::Orthographic {
                half_height_m,
                depth_m,
            } => (half_height_m, 0.0, depth_m),
        };
        let (position_high, position_low) = split_position(self.position);
        CameraBlock {
            position_high,
            position_low,
            rotation: self.rotation.to_array(),
            half_width: half_height * aspect,
            half_height,
            near_m,
            depth_m,
            layers: self.layers,
            reserved: 0,
        }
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
            position: far,
            rotation: Quat::IDENTITY,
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
            position: WorldPosition::default(),
            rotation: Quat::IDENTITY,
            projection: Projection::Orthographic {
                half_height_m: 2.0,
                depth_m: 50.0,
            },
            layers: 1,
        };
        let block = camera.block([400, 100]);
        assert_eq!((block.half_width, block.half_height), (8.0, 2.0));
        assert_eq!(block.depth_m, 50.0);
        camera.projection = Projection::Perspective {
            vertical_fov_rad: core::f32::consts::FRAC_PI_2,
            near_m: 0.05,
        };
        let block = camera.block([100, 100]);
        assert!((block.half_height - 1.0).abs() < 1.0e-6);
        assert_eq!(block.depth_m, 0.0);
    }
}
