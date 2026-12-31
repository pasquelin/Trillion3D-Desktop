//! The image of a scene calculated by the processor, a ray per pixel: what the card must show. It
//! shares nothing with the render: neither its meshes, nor its matrices, nor its elimination.

use std::collections::BTreeMap;

use t3dd_gpu::EXTENT_AXES;
use t3dd_math::{AXES, HALF, Quat, Vec3};

use crate::component::{MeshShape, MeshSource};
use crate::module::rig::Object;
use crate::shaders::generated::PlainLight;

/// What a pixel shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pixel {
    /// The entity seen; `None` for the sky.
    pub(super) entity: Option<u32>,
    /// The normal of what is seen, unit, or the direction of the ray for the sky.
    pub(super) normal: Vec3,
    pub(super) color: [f32; AXES],
}

/// An image: its pixels by rows.
pub(super) struct Picture {
    extent: [u32; EXTENT_AXES],
    pixels: Vec<Pixel>,
}

/// Where a ray meets an object: how far, and the normal there.
type Hit = (f32, Vec3);

/// Where the ray from `origin` along `ray` enters the box of half extents `half`, in its axes.
fn meet_box(origin: Vec3, ray: Vec3, half: [f32; AXES]) -> Option<Hit> {
    let (origin, ray) = (origin.to_array(), ray.to_array());
    let mut enters = (f32::NEG_INFINITY, Vec3::ZERO);
    let mut leaves = f32::INFINITY;
    for axis in 0..AXES {
        let towards = -ray[axis].signum();
        let near = (towards * half[axis] - origin[axis]) / ray[axis];
        let far = (-towards * half[axis] - origin[axis]) / ray[axis];
        if near > enters.0 {
            let mut normal = [0.0; AXES];
            normal[axis] = towards;
            enters = (near, Vec3::from_array(normal));
        }
        leaves = leaves.min(far);
    }
    (enters.0 > 0.0 && enters.0 < leaves).then_some(enters)
}

/// Where the ray enters the sphere of `radius`, in its axes.
fn meet_sphere(origin: Vec3, ray: Vec3, radius: f32) -> Option<Hit> {
    let (a, b) = (ray.dot(ray), origin.dot(ray));
    let inside = b * b - a * (origin.dot(origin) - radius * radius);
    if inside < 0.0 {
        return None;
    }
    let distance = (-b - inside.sqrt()) / a;
    (distance > 0.0).then(|| (distance, origin + ray * distance))
}

/// Where the ray from the origin along `ray` meets `object`, in the axes of the world.
fn meet(object: &Object, ray: Vec3) -> Option<Hit> {
    let MeshSource::Shape(shape) = object.mesh.mesh else {
        panic!("a shape of the tests");
    };
    // The axes of the object: the parameter along the ray is the same in both.
    let inverse = object.scale.to_array().map(f32::recip);
    let inverse = Vec3::from_array(inverse);
    let local = |v: Vec3| object.rotation.conjugate().rotate(v) * inverse;
    let position = Vec3::from_array(object.position.to_array().map(|part| part as f32));
    let (origin, along) = (local(-position), local(ray));
    let (distance, normal) = match shape {
        MeshShape::Box { half } => meet_box(origin, along, half),
        MeshShape::Sphere { radius, .. } => meet_sphere(origin, along, radius),
        _ => panic!("a box or a sphere"),
    }?;
    // A normal goes to the world by the inverse of the scale.
    let normal = object.rotation.rotate(normal * inverse).normalize();
    Some((distance, normal))
}

/// The light of the hemisphere on what faces `up` upwards.
fn hemisphere(light: &PlainLight, up: f32) -> Vec3 {
    let ground = Vec3::from_array(light.ground_color);
    ground.lerp(Vec3::from_array(light.sky_color), up * HALF + HALF)
}

/// The picture of `objects` by the light `light`, seen from the origin turned by `rotation`, of a
/// vertical field of view of `fov` radians.
pub(super) fn cast(
    objects: &BTreeMap<u32, Object>,
    light: &PlainLight,
    (rotation, fov): (Quat, f32),
    extent: [u32; EXTENT_AXES],
) -> Picture {
    let [width, height] = extent.map(|side| side as f32);
    let half_height = t3dd_math::transcendental::tan_f32(fov * HALF);
    let half_width = half_height * width / height;
    let shown = core::f32::consts::FRAC_1_PI * light.exposure;
    let sun = Vec3::from_array(light.sun_direction);
    let pixel = |[x, y]: [u32; EXTENT_AXES]| {
        let across = (x as f32 + HALF) / width * 2.0 - 1.0;
        let up = 1.0 - (y as f32 + HALF) / height * 2.0;
        let ray = rotation.rotate(Vec3::new(across * half_width, up * half_height, -1.0));
        let mut nearest: Option<(u32, Hit)> = None;
        for (entity, object) in objects {
            if let Some(hit) = meet(object, ray)
                && nearest.is_none_or(|(_, held)| hit.0 < held.0)
            {
                nearest = Some((*entity, hit));
            }
        }
        let (entity, normal, received) = match nearest {
            None => {
                let sky = ray.normalize();
                (None, sky, hemisphere(light, sky.to_array()[1]))
            }
            Some((entity, (_, normal))) => {
                let facing = normal.dot(sun).max(0.0);
                let received = Vec3::from_array(light.sun_color) * facing
                    + hemisphere(light, normal.to_array()[1]);
                let tint = objects
                    .get(&entity)
                    .map_or([0.0; AXES], |held| held.mesh.tint);
                (Some(entity), normal, received * Vec3::from_array(tint))
            }
        };
        Pixel {
            entity,
            normal,
            color: (received * shown).to_array(),
        }
    };
    let [columns, rows] = extent;
    Picture {
        extent,
        pixels: (0..rows)
            .flat_map(|y| (0..columns).map(move |x| [x, y]))
            .map(pixel)
            .collect(),
    }
}

impl Picture {
    /// The pixel at `at`.
    pub(super) fn pixel(&self, [x, y]: [u32; EXTENT_AXES]) -> &Pixel {
        &self.pixels[crate::scene::at(y * self.extent[0] + x)]
    }

    /// The pixels around `at`, itself among them.
    fn around(&self, [x, y]: [u32; EXTENT_AXES]) -> impl Iterator<Item = &Pixel> {
        let near = |at: u32, side: u32| at.saturating_sub(1)..=(at + 1).min(side - 1);
        let columns = near(x, self.extent[0]);
        near(y, self.extent[1]).flat_map(move |y| columns.clone().map(move |x| self.pixel([x, y])))
    }

    /// Whether one object, or the sky, fills the pixel `at` and those around it.
    pub(super) fn is_inside(&self, at: [u32; EXTENT_AXES]) -> bool {
        let entity = self.pixel(at).entity;
        self.around(at).all(|near| near.entity == entity)
    }

    /// Whether one flat face fills the pixel `at` and those around it.
    pub(super) fn is_in_a_face(&self, at: [u32; EXTENT_AXES]) -> bool {
        let normal = self.pixel(at).normal;
        self.is_inside(at) && self.around(at).all(|near| near.normal == normal)
    }
}
