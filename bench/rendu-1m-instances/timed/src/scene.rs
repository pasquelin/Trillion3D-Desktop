//! The frozen scene: a square of instances on the ground, seen from the middle of one edge. Data
//! alone: no engine, no graphics card.

use core::f64::consts::TAU;

use t3dd_ecs::spatial::Placement;
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_renderer::commands::{MeshGenerator, MeshRecipe};

/// Fixed (structure): the metres between two neighbours of the square: an instance is a metre high,
/// no two touch.
const STEP_M: f64 = 3.0;
/// Fixed (structure): half the height of a mesh, in metres.
const HALF_HEIGHT_M: f32 = 0.5;
/// Fixed (math): a half.
const HALF: f64 = 0.5;
/// Fixed (structure): the height of the cameras, in metres: the far rows are seen over the near ones.
const CAMERA_HEIGHT_M: f64 = 30.0;
/// Fixed (structure): how far the cameras look down, in radians, about ten degrees: the ground fills
/// two thirds of the image.
const CAMERA_DOWN: f32 = 0.17;

/// The instances along a side of the square of `objects`.
pub fn side(objects: u32) -> u32 {
    objects.isqrt() + u32::from(!is_square(objects))
}

fn is_square(objects: u32) -> bool {
    let root = objects.isqrt();
    root * root == objects
}

/// Where the instance `rank` of `objects` stands.
pub fn placement(rank: u32, objects: u32) -> Placement {
    let side = side(objects).max(1);
    let half = f64::from(side) * HALF;
    let along = |cell: u32| (f64::from(cell) - half) * STEP_M;
    Placement {
        position: WorldPosition::from_array([
            along(rank % side),
            f64::from(HALF_HEIGHT_M),
            along(rank / side),
        ]),
        ..Placement::default()
    }
}

/// The mesh of the seed `seed`.
pub fn mesh(seed: u32) -> MeshGenerator {
    MeshGenerator {
        recipe: MeshRecipe::Varied,
        seed,
        size: HALF_HEIGHT_M,
    }
}

/// The camera of the view `rank` of `views`: all at the middle of one edge; the first looks across
/// the square, the others turn around, each as far from the next.
pub fn camera(rank: u32, views: u32, objects: u32) -> Placement {
    let edge = f64::from(side(objects)) * HALF * STEP_M;
    let turn = f64::from(rank) / f64::from(views.max(1)) * TAU;
    let yaw = Quat::from_axis_angle(Vec3::Y, turn as f32);
    let pitch = Quat::from_axis_angle(Vec3::X, -CAMERA_DOWN);
    Placement {
        position: WorldPosition::from_array([0.0, CAMERA_HEIGHT_M, edge]),
        rotation: yaw.mul_quat(pitch),
        ..Placement::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The square holds every instance, no two at the same place, and is the same at each launch.
    /// Faults: a side rounded down, whose last instances fall on others; a place drawn at random.
    #[test]
    fn every_instance_has_its_own_place() {
        for objects in [1, 1_000, 1_024] {
            let mut places: Vec<[u64; 3]> = (0..objects)
                .map(|rank| {
                    placement(rank, objects)
                        .position
                        .to_array()
                        .map(f64::to_bits)
                })
                .collect();
            places.sort_unstable();
            places.dedup();
            assert_eq!(places.len(), objects as usize);
        }
        assert_eq!(side(1_000_000), 1_000);
        assert_eq!(side(1_000), 32);
    }

    /// The first camera looks across the square, whose far edge is in front of it. Fault: a camera
    /// turned away, that draws nothing and is fast.
    #[test]
    fn the_first_camera_looks_across_the_square() {
        let camera = camera(0, 8, 10_000);
        let ahead = camera.rotation.rotate(Vec3::new(0.0, 0.0, -1.0)).to_array();
        assert!(ahead[2] < -0.9 && ahead[1] < 0.0, "{ahead:?}");
        let [_, _, z] = camera.position.to_array();
        assert_eq!(z, 150.0);
    }
}
