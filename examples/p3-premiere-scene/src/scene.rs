//! The first scene the engine draws: a ground and a ring of basic shapes, each of its own colour,
//! under the sun and the sky of the plain light, and the camera that turns around them
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/011-decoupage-en-lots.md`,
//! lot `rendu-L1`). Data alone: no window, no graphics card.

use core::f64::consts::TAU;

use t3dd_math::transcendental::{atan2, sin_cos};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_renderer::component::{MeshShape, MeshSource, RenderedMesh};
use t3dd_renderer::view::camera::{Camera, Projection};

/// An object of the scene: what an entity is created with.
#[derive(Clone, Copy, Debug)]
pub struct SceneObject {
    /// Where it is, in metres.
    pub position: WorldPosition,
    /// How it is turned.
    pub rotation: Quat,
    /// How it is drawn.
    pub mesh: RenderedMesh,
}

/// The shapes on the ground.
pub const SHAPES: u32 = 21;
/// Half a side of the ground, in metres.
const GROUND_HALF_M: f32 = 12.0;
/// The cells along a side of the ground.
const GROUND_CELLS: u16 = 8;
/// The linear colour of the ground.
const GROUND_TINT: [f32; 3] = [0.35, 0.35, 0.33];
/// The rings of shapes: the radius of each, in metres, and its shapes.
const RINGS: [(f64, u32); 3] = [(0.0, 1), (4.0, 8), (8.0, 12)];
/// Half the height of every shape, in metres: each stands on the ground.
const HALF_HEIGHT_M: f32 = 0.9;
/// The segments around a round shape.
const SEGMENTS: u16 = 48;
/// The least of a channel of a colour: no shape is black.
const TINT_FLOOR: f32 = 0.08;

/// The shape `rank`, one kind after the other.
fn shape(rank: u32) -> MeshShape {
    match rank % 6 {
        0 => MeshShape::Sphere {
            radius: HALF_HEIGHT_M,
            segments: SEGMENTS,
        },
        1 => MeshShape::Box {
            half: [0.7, HALF_HEIGHT_M, 0.7],
        },
        2 => MeshShape::Cylinder {
            radius: 0.6,
            half_height: HALF_HEIGHT_M,
            segments: SEGMENTS,
        },
        3 => MeshShape::Cone {
            radius: 0.8,
            height: 2.0 * HALF_HEIGHT_M,
            segments: SEGMENTS,
        },
        4 => MeshShape::Capsule {
            radius: 0.4,
            half_height: HALF_HEIGHT_M - 0.4,
            segments: SEGMENTS,
        },
        _ => MeshShape::Torus {
            major: 0.65,
            minor: 0.25,
            segments: SEGMENTS,
        },
    }
}

/// How far the origin of the mesh of `shape` is above its lowest point.
fn above_ground(shape: MeshShape) -> f32 {
    match shape {
        MeshShape::Box { half } => half[1],
        MeshShape::Sphere { radius, .. } => radius,
        MeshShape::Plane { .. } => 0.0,
        MeshShape::Cylinder { half_height, .. } => half_height,
        // Centred on half its height.
        MeshShape::Cone { height, .. } => height * 0.5,
        MeshShape::Capsule {
            radius,
            half_height,
            ..
        } => radius + half_height,
        MeshShape::Torus { minor, .. } => minor,
    }
}

/// The linear colour `rank` of `count`: the hues of a wheel, at even steps.
fn tint(rank: u32, count: u32) -> [f32; 3] {
    let hue = f64::from(rank) / f64::from(count.max(1));
    [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|channel: f64| {
        let (_, wave) = sin_cos((hue - channel) * TAU);
        (wave as f32 * 0.5 + 0.5).max(TINT_FLOOR)
    })
}

/// The objects of the scene: the ground, then the shapes from the centre outwards.
pub fn objects() -> Vec<SceneObject> {
    let mut objects = vec![SceneObject {
        position: WorldPosition::default(),
        rotation: Quat::IDENTITY,
        mesh: RenderedMesh {
            mesh: MeshSource::Shape(MeshShape::Plane {
                half: [GROUND_HALF_M; 2],
                cells: GROUND_CELLS,
            }),
            tint: GROUND_TINT,
            ..RenderedMesh::default()
        },
    }];
    let mut rank = 0;
    for (radius, count) in RINGS {
        for place in 0..count {
            let angle = f64::from(place) / f64::from(count) * TAU;
            let (sine, cosine) = sin_cos(angle);
            let shape = shape(rank);
            objects.push(SceneObject {
                position: WorldPosition::from_array([
                    radius * cosine,
                    f64::from(above_ground(shape)),
                    radius * sine,
                ]),
                rotation: Quat::from_axis_angle(Vec3::Y, -angle as f32),
                mesh: RenderedMesh {
                    mesh: MeshSource::Shape(shape),
                    tint: tint(rank, SHAPES),
                    ..RenderedMesh::default()
                },
            });
            rank += 1;
        }
    }
    objects
}

/// How the camera turns around the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    /// How far it is from the axis, in metres.
    pub radius_m: f64,
    /// How high it is, in metres.
    pub height_m: f64,
    /// Its vertical field of view.
    pub vertical_fov_rad: f32,
    /// The near plane, in metres (`render.view.near_m`).
    pub near_m: f32,
}

impl Orbit {
    /// The camera at `turn`, a part of a whole turn, which looks at the centre of the scene.
    pub fn camera(&self, turn: f64) -> Camera {
        let angle = turn * TAU;
        let (sine, cosine) = sin_cos(angle);
        // Down by the angle whose tangent is the height over the radius, then around the axis.
        let down = atan2(self.height_m, self.radius_m);
        let pitch = Quat::from_axis_angle(Vec3::X, -down as f32);
        let yaw = Quat::from_axis_angle(Vec3::Y, angle as f32);
        Camera {
            position: WorldPosition::from_array([
                self.radius_m * sine,
                self.height_m,
                self.radius_m * cosine,
            ]),
            rotation: yaw.mul_quat(pitch),
            projection: Projection::Perspective {
                vertical_fov_rad: self.vertical_fov_rad,
                near_m: self.near_m,
            },
            layers: u32::MAX,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORBIT: Orbit = Orbit {
        radius_m: 14.0,
        height_m: 7.0,
        vertical_fov_rad: 0.9,
        near_m: 0.05,
    };

    /// A ground, then the shapes promised, no two of the same colour. Fault to see failing: a ring
    /// changed without `SHAPES`, whose last colours come back to the first.
    #[test]
    fn the_shapes_have_colours_of_their_own() {
        let objects = objects();
        assert_eq!(objects.len(), SHAPES as usize + 1);
        for (rank, object) in objects.iter().enumerate() {
            for other in &objects[rank + 1..] {
                let apart = object
                    .mesh
                    .tint
                    .iter()
                    .zip(other.mesh.tint)
                    .map(|(one, two)| (one - two).abs())
                    .fold(0.0, f32::max);
                assert!(apart > 0.01, "{:?} {:?}", object.mesh.tint, other.mesh.tint);
            }
        }
    }

    /// No two shapes meet: their centres are further apart than two of the widest. Fault to see
    /// failing: a ring too close to its neighbour.
    #[test]
    fn the_shapes_do_not_meet() {
        // Half the diagonal of the box, the widest shape seen from above.
        let widest = 2.0_f64.sqrt() * 0.7;
        let objects = objects();
        let shapes = &objects[1..];
        for (rank, object) in shapes.iter().enumerate() {
            for other in &shapes[rank + 1..] {
                let [x, _, z] = object.position.to_array();
                let [other_x, _, other_z] = other.position.to_array();
                let apart = (x - other_x).hypot(z - other_z);
                assert!(apart > 2.0 * widest, "{apart}");
            }
        }
    }

    /// The camera looks at the centre of the scene all along its turn. Fault to see failing: the
    /// pitch turned upwards.
    #[test]
    fn the_camera_looks_at_the_centre() {
        for step in 0..8 {
            let camera = ORBIT.camera(f64::from(step) / 8.0);
            let forward = camera.rotation.rotate(Vec3::from_array([0.0, 0.0, -1.0]));
            let [x, y, z] = camera.position.to_array();
            let length = (x * x + y * y + z * z).sqrt();
            for (seen, place) in forward.to_array().into_iter().zip([x, y, z]) {
                assert!((f64::from(seen) + place / length).abs() < 1.0e-5);
            }
        }
    }
}
