//! The view in space: the scene seen in perspective, from a camera that turns around it. **Drawn
//! on the processor** into the image the bridge presents, not by a renderer of the engine, which
//! is not written yet: a sky in a gradient, a grid of lines, the three axes at the origin, and
//! each entity that has a shape as a box of its size and colour, its faces lit by the light of
//! the sun of the scene (the direction its entity gives) and by the light of everywhere, hidden
//! behind one another by a buffer of depth.
//!
//! The maths are the engine's (`t3dd_math`): the rotation of the camera is a quaternion, the view a
//! rigid transform and its inverse, the projection the engine's perspective without a far plane,
//! its depth reversed (1 at the near plane, towards 0 far away), the cut at the near plane a
//! `Plane`. The projection, the cuts and the filling are functions of their values alone, which the
//! tests call without a window.
//!
//! What is behind the camera is cut at the near plane before anything is projected; what falls out
//! of the view is cut at its edges: no line crosses the image, nothing is drawn outside the view,
//! and a camera inside a cube sees none of its faces. Nothing is allocated per image: the marks of
//! an image and the bands it is drawn in keep their storage from one image to the next.
//!
//! An image is drawn in two steps: what the view shows is kept first as marks, in their order
//! (projected, cut, ready to fill); then the rows of the view are drawn band by band on several
//! cores, each band the same pixels as the view drawn whole ([`crate::bands`]).

use std::f32::consts::TAU;

use t3dd_math::projection::perspective_infinite_reverse;
use t3dd_math::transcendental::{pow_f32, sin_f32, tan_f32};
use t3dd_math::{Aabb, Affine, Mat4, Plane, Quat, Ray, Vec3, Vec4};

use crate::bands::Bands;
use crate::canvas::{Canvas, Pixel};
use crate::swarm::Swarm;
use crate::theme;

/// The vertical field of view of the camera, in radians (50 degrees).
pub(crate) const FIELD_OF_VIEW: f32 = 0.872_664_6;

/// The distance of the near plane, in metres: what is nearer is cut.
const NEAR: f32 = 0.1;

/// The point the camera turns around and looks at, in metres: the middle of the box of the
/// world, a little above the floor.
const TARGET: Vec3 = Vec3::new(0.0, 0.5, 0.0);

/// The camera at the start: its turn around the vertical axis, its height as an angle above the
/// floor (both in radians), and its distance to the target, in metres.
const START_YAW: f32 = 0.65;
const START_PITCH: f32 = 0.38;
const START_DISTANCE: f32 = 12.0;

/// The highest and lowest the camera goes, in radians: never straight above nor below, where its
/// turn around the vertical axis would have no meaning.
const MAX_PITCH: f32 = 1.45;
const MIN_PITCH: f32 = -1.45;

/// The nearest and farthest the camera goes from its target, in metres.
const MIN_DISTANCE: f32 = 0.5;
const MAX_DISTANCE: f32 = 150.0;

/// The turn of a drag of the mouse, in radians per point moved.
const DRAG_TURN_PER_POINT: f32 = 0.006;

/// The factor of the distance at one step closer (a key, or a line of the wheel).
const ZOOM_FACTOR: f32 = 1.12;

/// The space between two lines of the floor of the smallest size, in metres; each size of cells so
/// many times the one before; how many sizes.
const GRID_FINEST: f32 = theme::FLOOR_FINEST as f32;
const GRID_MAJOR: i64 = theme::FLOOR_MAJOR as i64;
const GRID_SIZES: u32 = theme::FLOOR_SIZES;

/// How the floor fades towards the horizon, in heights of the camera, and the least height counted.
const FLOOR_FAR: (f64, f64) = theme::FLOOR_FAR;
const FLOOR_FAR_LEAST: f64 = theme::FLOOR_FAR_LEAST;

/// The share of their ink the lines of the floor lay, at most; the axes lay theirs whole.
const GRID_INK_SHARE: f32 = theme::FLOOR_INK_SHARE as f32;
const AXIS_INK_SHARE: f32 = 1.0;

/// A line of the floor, and a brighter one.
const GRID_INK: Pixel = theme::VIEWPORT_LINE;
const GRID_MAJOR_INK: Pixel = theme::VIEWPORT_LINE_MAJOR;

/// The thickness of a line of the floor, and of an axis of the floor, in points.
const GRID_POINTS: f64 = theme::FLOOR_LINE_POINTS;
const AXIS_POINTS: f64 = theme::FLOOR_AXIS_POINTS;

/// The space on the screen between a line of the floor and the next of its kind, in points, from
/// which it is drawn whole, and at which it has faded into the ground.
const FLOOR_FADE: (f64, f64) = theme::FLOOR_FADE;

/// Fixed (math): the factors of a smooth step, `t * t * (3 - 2 t)`.
const SMOOTH_STEP: (f32, f32) = (3.0, 2.0);

/// Fixed (format): the columns (or rows) of a line of the floor painted alike, its fades read once
/// for them.
const PAINT_GROUP: i64 = 8;

/// A line of the floor fainter than this is not drawn: it would change no pixel to the eye.
const GRID_FAINTEST: f32 = theme::FLOOR_FAINTEST as f32;

/// Fixed (format): an opacity laid in whole numbers, in 256ths (a shift of 8 bits).
const LAY_SHIFT: u32 = 8;
const LAY_ONE: i32 = 1 << LAY_SHIFT;

/// Fixed (format): the bytes of a pixel taken two at a time, a byte at the bottom of each half of
/// a word (the first and third, then shifted a byte, the second and fourth).
const PAIRS: u32 = 0x00ff_00ff;
const PAIR_SHIFT: u32 = 8;

/// The height of the lines of the floor above the ground, in metres.
const AXIS_LIFT: f32 = 0.01;

/// The axes of the floor, x and z, and their colours, as the web editor draws them: two lines
/// across the whole floor through the origin, none standing up; each the line of the family of
/// the lines of the floor across the other axis (the direction across them first, then the one
/// along them), whose two families these are.
const FLOOR_AXES: [(Vec3, Vec3, Pixel); 2] = [
    (Vec3::Z, Vec3::X, theme::AXIS_X),
    (Vec3::X, Vec3::Z, theme::AXIS_Z),
];

/// How a line of the floor looks: its ink and the brighter one it turns to as smaller lines show
/// between it and the next, its thickness in pixels, the share of its ink it lays at most,
/// whether smaller lines lie between it and the next, and whether it fades as the lines of its
/// size come closer (a line of the grid; an axis, alone of its kind, fades only towards the
/// horizon).
#[derive(Debug, Clone, Copy)]
struct Look {
    inks: (Pixel, Pixel),
    size: i64,
    share: f32,
    finer: bool,
    spaced: bool,
}

/// The floor seen on the screen: the map of its plane onto the screen (a homography), which
/// places a point of the floor and the line of the floor at a distance across, with no
/// transform of the world each time.
struct FloorMap {
    /// The image on the screen of a metre along x, of a metre along z and of the origin of the
    /// floor, in homogeneous coordinates: the place across and down times the weight, the depth
    /// times the weight, the weight (positive before the eye).
    columns: [[f32; 4]; 3],
    /// The rows of the matrix that takes a line of the floor (`a x + b z + c = 0`, as `a, b, c`)
    /// to its line on the screen (`l0 x + l1 y + l2 = 0`, in pixels): the cofactors of the map.
    lines: [Vec3; 3],
}

impl FloorMap {
    /// The floor of `scene`, its lines [`AXIS_LIFT`] above the ground.
    fn of(scene: &Scene) -> Self {
        let viewport = scene.viewport;
        let (half_width, half_height) =
            (viewport.width as f32 * HALF, viewport.height as f32 * HALF);
        let image = |point: Vec4| {
            let clip = clip_of(&scene.projection, point);
            [
                (viewport.left as f32 + half_width) * clip.w + half_width * clip.x,
                (viewport.top as f32 + half_height) * clip.w - half_height * clip.y,
                clip.z,
                clip.w,
            ]
        };
        let direction = |axis: Vec3| Vec4::new(axis.x, axis.y, axis.z, 0.0);
        let origin = scene.in_view(Vec3::new(0.0, AXIS_LIFT, 0.0));
        let columns = [
            image(direction(scene.basis[0])),
            image(direction(scene.basis[2])),
            image(Vec4::new(origin.x, origin.y, origin.z, 1.0)),
        ];
        let row = |k: usize| Vec3::new(columns[0][k], columns[1][k], columns[2][k]);
        let (across, down, weight) = (row(0), row(1), row(3));
        Self {
            columns,
            lines: [down.cross(weight), weight.cross(across), across.cross(down)],
        }
    }

    /// The homogeneous image of the point `at` of the floor (its height left aside).
    fn image(&self, at: Vec3) -> [f32; 4] {
        let [x, z, o] = self.columns;
        [0, 1, 2, 3].map(|k| x[k] * at.x + z[k] * at.z + o[k])
    }

    /// The point `at` of the floor on the screen; none when it is not before the eye.
    fn point(&self, at: Vec3) -> Option<ScreenPoint> {
        let [x, y, depth, weight] = self.image(at);
        (weight > 0.0 && weight.is_finite()).then(|| ScreenPoint {
            x: x / weight,
            y: y / weight,
            depth: depth / weight,
        })
    }

    /// The space on the screen, in pixels, at each end of a line of the floor across `across` at
    /// `at` metres (its ends `ends` on the floor and `seen` on the screen) to its nearer neighbour
    /// on the screen of the two `step` metres away across, of those before the eye there; none
    /// when neither is. The nearer one on the screen says how close the lines stand: far away, the
    /// neighbour nearer the eye may stand far from it on the screen when the farther one touches it.
    fn spaces(
        &self,
        across: Vec3,
        (at, step): (f32, f32),
        ends: (Vec3, Vec3),
        seen: (ScreenPoint, ScreenPoint),
    ) -> Option<(f32, f32)> {
        let [one, other] = [step, -step].map(|next| self.space_to(across, (at, next), ends, seen));
        match (one, other) {
            (Some(one), Some(other)) => Some(if one.0 + one.1 <= other.0 + other.1 {
                one
            } else {
                other
            }),
            (one, other) => one.or(other),
        }
    }

    /// The space on the screen at each end of a line of the floor across `across` and along
    /// `along` (as [`Self::spaces`]) to the nearer line of its cell, of either way: the smaller of
    /// the space to its neighbours across and of the space to the lines that cross it `step`
    /// metres along. A cell reads as one only as wide as its narrower side: a size whose lines
    /// stand apart one way while they crowd the other shows neither way, never as a hatching.
    fn cell_spaces(
        &self,
        (across, along): (Vec3, Vec3),
        (at, step): (f32, f32),
        ends: (Vec3, Vec3),
        seen: (ScreenPoint, ScreenPoint),
    ) -> Option<(f32, f32)> {
        let own = self.spaces(across, (at, step), ends, seen)?;
        let crossing = |end: Vec3, point: ScreenPoint, own: f32| {
            self.spaces(along, (along.dot(end), step), (end, end), (point, point))
                .map_or(own, |spaces| spaces.0.min(own))
        };
        Some((
            crossing(ends.0, seen.0, own.0),
            crossing(ends.1, seen.1, own.1),
        ))
    }

    /// The space on the screen at each end of the line of [`Self::spaces`] to the line `next`
    /// metres across from it; none when that one is not before the eye there.
    fn space_to(
        &self,
        across: Vec3,
        (at, next): (f32, f32),
        ends: (Vec3, Vec3),
        seen: (ScreenPoint, ScreenPoint),
    ) -> Option<(f32, f32)> {
        let shift = across * next;
        let before = |end: Vec3| self.image(end + shift)[3] > 0.0;
        if !before(ends.0) || !before(ends.1) {
            return None;
        }
        let floor_line = Vec3::new(across.x, across.z, -(at + next));
        let [l0, l1, l2] = self.lines.map(|row| row.dot(floor_line));
        let norm = l0.hypot(l1);
        if norm <= f32::EPSILON {
            return None;
        }
        let distance = |point: ScreenPoint| (l0 * point.x + l1 * point.y + l2).abs() / norm;
        Some((distance(seen.0), distance(seen.1)))
    }
}

/// The handles that move the entity chosen, as the web editor's (its unit handle, an arrow, is a
/// shaft to its tip and a cone): the share of the height of the view a handle stands, far from
/// a small entity, seen straight ahead (a gizmo of the size the handles prefer, a quarter of it
/// times 1.9 times 0.6 over the height of the view, halved); at most this many times the half
/// diagonal of the entity, so that the handles of a small entity reach no farther than it (the tip
/// at 0.6 where the farthest handle stands at 0.5); the length of a tip, the radius of its cone at
/// its base, and the radius of a shaft, in lengths of a handle.
const HANDLE_SHARE: f32 = 1.9 * 0.6 / 8.0 * theme::HANDLE_SIZE as f32;
const HANDLE_REACH: f32 = 1.2;
const HANDLE_TIP: f32 = 0.2 * 5.0 / 6.0;
const HANDLE_TIP_RADIUS: f32 = HANDLE_TIP / 2.0 * 0.8;
const HANDLE_SHAFT_RADIUS: f32 = 0.04 * 0.55;

/// The colour of the handle of each axis, x, y and z, and of the one under the pointer or dragged.
const HANDLE_INKS: [Pixel; 3] = [theme::HANDLE_X, theme::HANDLE_Y, theme::HANDLE_Z];
const HANDLE_LIT: Pixel = theme::HANDLE_LIT;

/// Where the fixed light comes from (towards it), in the world; made of unit length at its use.
const LIGHT_TOWARDS: Vec3 = Vec3::new(0.35, 1.0, 0.55);

/// Half the side of a box with no size of its own, for the tests.
#[cfg(test)]
const CUBE_HALF: f32 = crate::swarm::CUBE_HALF;

/// The light every face receives, and the share the fixed light adds to a face that faces it.
const AMBIENT: f32 = theme::AMBIENT;
const DIFFUSE: f32 = theme::DIFFUSE;

/// Past this many entities, each is drawn as a dot rather than a cube: the cubes of millions of
/// entities, filled by the processor, would take seconds an image.
const CUBES_AT_MOST: u64 = 40_000;

/// The side of the dot of an entity, in points.
const DOT_ENTITY_POINTS: f64 = 1.0;

/// The outline of the entity chosen, and its thickness in points.
const CHOSEN_INK: Pixel = theme::ACCENT;
const CHOSEN_POINTS: f64 = 2.0;

/// The depth of what is drawn over everything: the outline of the entity chosen, the axes of the
/// corner. The largest, so that it passes every test; never infinite, whose sums are not numbers.
const ON_TOP: f32 = f32::MAX;

/// The fingerprint of the view reads one pixel in so many, across and down.
const FINGERPRINT_STRIDE: usize = 5;

/// Fixed (format): the start and the factor of the hash of a fingerprint (64-bit FNV-1a).
const FINGERPRINT_START: u64 = 0xcbf2_9ce4_8422_2325;
const FINGERPRINT_FACTOR: u64 = 0x0100_0000_01b3;

/// The depth of the background: as far as can be (the depth is reversed, nearer is larger).
const FAR: f32 = 0.0;

/// A triangle whose area on the screen is less than this, in square pixels, covers nothing.
const MIN_AREA: f32 = 1.0e-6;

/// Fixed (math): a half, and the square root of three (the half diagonal of a cube of half side 1).
const HALF: f32 = 0.5;
#[cfg(test)]
const SQRT_3: f32 = 1.732_050_8;

/// Fixed (format): the vertices of a polygon of four once cut by one plane, at most.
const CUT_MAX: usize = 5;

/// Fixed (format): the planes that bound what the view sees (near, right, left, top, bottom); the
/// corners of the floor; the corners of the part of it seen, at most (each plane adds one).
const FIELD_PLANES: usize = 5;
const FLOOR_CORNERS: usize = 4;
const FLOOR_SEEN_MAX: usize = FLOOR_CORNERS + FIELD_PLANES;

/// Fixed (format): the corners and the faces of a cube.
const CORNERS: usize = 8;
const FACES: usize = 6;

/// A face of a cube: its normal, outwards, and its four corners in turn (a corner `k` is on the
/// side of plus on the axis x when its bit 0 is set, on y for bit 1, on z for bit 2).
#[derive(Debug, Clone, Copy)]
struct Face {
    normal: Vec3,
    corners: [usize; 4],
}

/// The six faces of a cube.
const CUBE_FACES: [Face; FACES] = [
    Face {
        normal: Vec3::X,
        corners: [1, 3, 7, 5],
    },
    Face {
        normal: Vec3::new(-1.0, 0.0, 0.0),
        corners: [0, 2, 6, 4],
    },
    Face {
        normal: Vec3::Y,
        corners: [2, 3, 7, 6],
    },
    Face {
        normal: Vec3::new(0.0, -1.0, 0.0),
        corners: [0, 1, 5, 4],
    },
    Face {
        normal: Vec3::Z,
        corners: [4, 5, 7, 6],
    },
    Face {
        normal: Vec3::new(0.0, 0.0, -1.0),
        corners: [0, 1, 3, 2],
    },
];

/// The half side of the box an entity that has no shape is framed in, in metres: framed on where it
/// stands.
const SHAPELESS_FRAME: f32 = 0.25;

/// The camera: it turns around its target and looks at it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Camera {
    /// Its turn around the vertical axis, in radians.
    yaw: f32,
    /// Its height, as an angle above the floor seen from the target, in radians.
    pitch: f32,
    /// Its distance to the target, in metres.
    distance: f32,
    /// The point it turns around and looks at, in metres: [`TARGET`] at the start.
    target: Vec3,
}

impl Camera {
    /// The camera at the start.
    pub(crate) const START: Self = Self {
        yaw: START_YAW,
        pitch: START_PITCH,
        distance: START_DISTANCE,
        target: TARGET,
    };

    /// Frames the box of middle `middle` and half sides `half` (an entity's; none for one with no
    /// shape, framed on where it stands): looking at its middle from the side it looked from, as
    /// near as the whole box stays in its field of view, within its bounds.
    pub(crate) fn frame(&mut self, middle: Vec3, half: Vec3) {
        let half = if half.length_squared() > 0.0 {
            half
        } else {
            Vec3::splat(SHAPELESS_FRAME)
        };
        let radius = half.length();
        self.target = middle;
        self.distance = (radius / sin_f32(FIELD_OF_VIEW * HALF)).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// The point it looks at (read by the tests).
    #[cfg(test)]
    pub(crate) fn target(&self) -> Vec3 {
        self.target
    }

    /// Turns it by `across` radians around the vertical axis and raises it by `up` radians, within
    /// its bounds.
    pub(crate) fn turn(&mut self, across: f32, up: f32) {
        self.yaw = (self.yaw + across).rem_euclid(TAU);
        self.pitch = (self.pitch + up).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Brings it `steps` steps closer to its target (farther for a negative count), within its
    /// bounds.
    pub(crate) fn approach(&mut self, steps: f32) {
        self.distance =
            (self.distance * pow_f32(ZOOM_FACTOR, -steps)).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Its turn around the vertical axis and its height, in radians.
    pub(crate) fn yaw_pitch(&self) -> (f32, f32) {
        (self.yaw, self.pitch)
    }

    /// Its rotation: raised, then turned around the vertical axis.
    pub(crate) fn rotation(&self) -> Quat {
        Quat::from_axis_angle(Vec3::Y, self.yaw)
            .mul_quat(Quat::from_axis_angle(Vec3::X, -self.pitch))
    }

    /// Where it is, in the world.
    pub(crate) fn eye(&self) -> Vec3 {
        self.target + self.rotation().rotate(Vec3::Z * self.distance)
    }

    /// The transform from its view to the world: where it stands, turned as it is.
    fn placed(&self) -> Affine {
        Affine::from_scale_rotation_translation(Vec3::ONE, self.rotation(), self.eye())
    }

    /// The transform from the world to its view: it looks along minus z, y up.
    pub(crate) fn view(&self) -> Affine {
        self.placed().inverse()
    }
}

/// The turn a drag of the mouse from `from` to `to` (in pixels, `scale` pixels to the point) gives
/// the camera, `(across, up)` in radians: dragged to the right, the world turns to the right;
/// dragged down, the camera rises.
pub(crate) fn drag_turn(from: (f64, f64), to: (f64, f64), scale: f64) -> (f32, f32) {
    let per_pixel = f64::from(DRAG_TURN_PER_POINT) / scale.max(f64::MIN_POSITIVE);
    (
        (-(to.0 - from.0) * per_pixel) as f32,
        ((to.1 - from.1) * per_pixel) as f32,
    )
}

/// The rectangle of the image the view fills, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Viewport {
    pub(crate) left: i64,
    pub(crate) top: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
}

impl Viewport {
    /// Whether it holds no pixel.
    fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// Its right edge and its bottom edge, outside it.
    fn right(&self) -> i64 {
        self.left + self.width
    }

    pub(crate) fn bottom(&self) -> i64 {
        self.top + self.height
    }

    /// Whether the point `x`, `y` of the image, in pixels, is in it.
    pub(crate) fn contains(&self, (x, y): (f64, f64)) -> bool {
        let (x, y) = (x.floor(), y.floor());
        x >= self.left as f64
            && x < self.right() as f64
            && y >= self.top as f64
            && y < self.bottom() as f64
    }

    /// Its middle, in pixels.
    pub(crate) fn middle(&self) -> (f64, f64) {
        (
            self.left as f64 + self.width as f64 / 2.0,
            self.top as f64 + self.height as f64 / 2.0,
        )
    }
}

/// A point on the screen: its place in pixels, and its depth (reversed: 1 at the near plane,
/// towards 0 far away).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScreenPoint {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) depth: f32,
}

impl ScreenPoint {
    /// The point a share `t` of the way to `other`, its depth with it (the depth is affine on the
    /// screen).
    fn towards(self, other: Self, t: f32) -> Self {
        Self {
            x: self.x + (other.x - self.x) * t,
            y: self.y + (other.y - self.y) * t,
            depth: self.depth + (other.depth - self.depth) * t,
        }
    }
}

/// The near plane of the view: a point of the view is in front of it when its signed distance is
/// not negative.
fn near_plane() -> Plane {
    Plane::new(Vec3::new(0.0, 0.0, -1.0), -NEAR)
}

/// The planes that bound what the view sees, in the view: the near plane, then its sides, right,
/// left, top and bottom, for a view `aspect` times as wide as it is tall. A point of the view is
/// seen when it is on the inner side of all five.
fn field_planes(aspect: f32) -> [Plane; FIELD_PLANES] {
    let up = tan_f32(FIELD_OF_VIEW * HALF);
    let across = up * aspect;
    let side = |normal: Vec3| Plane::new(normal.normalize(), 0.0);
    [
        near_plane(),
        side(Vec3::new(-1.0, 0.0, -across)),
        side(Vec3::new(1.0, 0.0, -across)),
        side(Vec3::new(0.0, -1.0, -up)),
        side(Vec3::new(0.0, 1.0, -up)),
    ]
}

/// The point `point` of the view through `projection`, onto `viewport`: `None` when it is not in
/// front of the eye. `t3dd_math` gives the product of two matrices: the point is the first column
/// of the second.
pub(crate) fn project(projection: &Mat4, viewport: Viewport, point: Vec3) -> Option<ScreenPoint> {
    let clip = clip_of(projection, Vec4::new(point.x, point.y, point.z, 1.0));
    if clip.w <= 0.0 || !clip.w.is_finite() {
        return None;
    }
    let (across, up) = (clip.x / clip.w, clip.y / clip.w);
    Some(ScreenPoint {
        x: viewport.left as f32 + (across + 1.0) * HALF * viewport.width as f32,
        y: viewport.top as f32 + (1.0 - up) * HALF * viewport.height as f32,
        depth: clip.z / clip.w,
    })
}

/// The homogeneous point `point` of the view through `projection`, in clip space.
fn clip_of(projection: &Mat4, point: Vec4) -> Vec4 {
    let column = Mat4::from_cols(point, Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);
    projection.mul_mat4(column).x_axis
}

/// The part of the convex `polygon` on the inner side of `plane`, into `out`: its count of
/// vertices, 0 when nothing is left. One cut adds one vertex at most: `out` holds one more than
/// `polygon`.
pub(crate) fn cut(plane: &Plane, polygon: &[Vec3], out: &mut [Vec3]) -> usize {
    let mut count = 0;
    let mut push = |point: Vec3| {
        if let Some(slot) = out.get_mut(count) {
            *slot = point;
            count += 1;
        }
    };
    for (index, &from) in polygon.iter().enumerate() {
        let to = polygon[(index + 1) % polygon.len()];
        let (from_distance, to_distance) = (plane.signed_distance(from), plane.signed_distance(to));
        if from_distance >= 0.0 {
            push(from);
        }
        if (from_distance >= 0.0) != (to_distance >= 0.0) {
            push(from.lerp(to, from_distance / (from_distance - to_distance)));
        }
    }
    count
}

/// The part of the segment from `from` to `to` on the inner side of `plane`, if any.
pub(crate) fn cut_segment(plane: &Plane, from: Vec3, to: Vec3) -> Option<(Vec3, Vec3)> {
    let (from_distance, to_distance) = (plane.signed_distance(from), plane.signed_distance(to));
    match (from_distance >= 0.0, to_distance >= 0.0) {
        (true, true) => Some((from, to)),
        (false, false) => None,
        _ => {
            let crossing = from.lerp(to, from_distance / (from_distance - to_distance));
            Some(if from_distance >= 0.0 {
                (from, crossing)
            } else {
                (crossing, to)
            })
        }
    }
}

/// The part of the segment from `from` to `to` inside `viewport`, if any: cut at its four edges.
pub(crate) fn cut_to_viewport(
    viewport: Viewport,
    from: ScreenPoint,
    to: ScreenPoint,
) -> Option<(ScreenPoint, ScreenPoint)> {
    let (across, down) = (to.x - from.x, to.y - from.y);
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (towards, room) in [
        (-across, from.x - viewport.left as f32),
        (across, viewport.right() as f32 - from.x),
        (-down, from.y - viewport.top as f32),
        (down, viewport.bottom() as f32 - from.y),
    ] {
        if towards == 0.0 {
            if room < 0.0 {
                return None;
            }
            continue;
        }
        let at = room / towards;
        if towards < 0.0 {
            enter = enter.max(at);
        } else {
            leave = leave.min(at);
        }
        if enter > leave || !at.is_finite() {
            return None;
        }
    }
    Some((from.towards(to, enter), from.towards(to, leave)))
}

/// A run of pixels of a line: `count` pixels from the pixel `x`, `y`, across a row or down a
/// column, at `depth`; and the share of its first pixel and of its last the line covers (whole
/// inside it, and whole at both ends for a line not smoothed).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    x: i64,
    y: i64,
    count: i64,
    across: bool,
    depth: f32,
    edges: (f32, f32),
}

/// The shares of the way, from 0 to 1, over which a value that goes evenly from `base` to
/// `base + rise` is within `low` and `high`; none when it never is.
fn shares_within(base: f32, rise: f32, (low, high): (f32, f32)) -> Option<(f32, f32)> {
    let (from, to) = if rise > 0.0 {
        ((low - base) / rise, (high - base) / rise)
    } else if rise < 0.0 {
        ((high - base) / rise, (low - base) / rise)
    } else if (low..=high).contains(&base) {
        (0.0, 1.0)
    } else {
        return None;
    };
    let (from, to) = (from.max(0.0), to.min(1.0));
    (from <= to).then_some((from, to))
}

/// How a line of the floor fades on the screen, by the space between it and the next line of its
/// kind: the share of the way that space has gone from where the line is gone (0) to where it is
/// whole (1), at the pixel `(0, 0)`, and how much it changes a pixel across and a pixel down. Along
/// a line the space is affine on the screen (two lines of the floor meet at their vanishing point,
/// and the space between them grows evenly from it), and so is the share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fade {
    share: f32,
    change: (f32, f32),
}

impl Fade {
    /// Whole all along, and gone all along.
    const WHOLE: Self = Self {
        share: 1.0,
        change: (0.0, 0.0),
    };
    const GONE: Self = Self {
        share: 0.0,
        change: (0.0, 0.0),
    };

    /// The fade of the line from `from` to `to` on the screen, the space at each end `spaces`,
    /// drawn whole from the first of `limits` and gone at the second.
    fn along(
        (from, to): (ScreenPoint, ScreenPoint),
        spaces: (f32, f32),
        (whole, gone): (f32, f32),
    ) -> Self {
        let room = whole - gone;
        // Limits the wrong way round: whole wherever it is not gone.
        let (start, end) = if room > 0.0 {
            ((spaces.0 - gone) / room, (spaces.1 - gone) / room)
        } else {
            let whole_at = |space: f32| if space > gone { 1.0 } else { 0.0 };
            (whole_at(spaces.0), whole_at(spaces.1))
        };
        let (across, down) = (to.x - from.x, to.y - from.y);
        let length = across * across + down * down;
        let change = if length > f32::EPSILON {
            let rate = (end - start) / length;
            (across * rate, down * rate)
        } else {
            (0.0, 0.0)
        };
        Self {
            share: start - change.0 * from.x - change.1 * from.y,
            change,
        }
    }

    /// The share of the way, at the point `(x, y)` of the line, from gone to whole.
    fn share_at(&self, (x, y): (f32, f32)) -> f32 {
        self.share + self.change.0 * x + self.change.1 * y
    }
}

/// The opacity, from 0 to 1, of a line of the floor whose space to the next of its kind has gone
/// `share` of the way from where it is gone to where it is whole: none at 0 and under, whole at 1
/// and over, eased between by a smooth step, so that it neither starts nor ends with a jump.
fn fade_opacity(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (SMOOTH_STEP.0 - SMOOTH_STEP.1 * share)
}

/// How the floor fades towards the horizon, by the depth of a pixel (reversed: larger nearer):
/// the depth at which it is gone, and the share of the way to whole per unit of depth. The depth
/// is affine on the screen along a line, so each run reads its own.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Haze {
    gone: f32,
    per_depth: f32,
}

impl Haze {
    /// Nowhere: the floor whole at every depth.
    const NONE: Self = Self {
        gone: f32::NEG_INFINITY,
        per_depth: 0.0,
    };

    /// The opacity of the floor at `depth`, from 0 to 1.
    fn at(&self, depth: f32) -> f32 {
        if self.per_depth == 0.0 {
            return 1.0;
        }
        fade_opacity((depth - self.gone) * self.per_depth)
    }
}

/// The sky of a view, a gradient from its top to its horizon: its colour at the middle of its
/// first row and how much it changes a row down, channel by channel (blue, green, red), and the
/// middle of its first row.
struct Sky {
    top: [f32; 3],
    step: [f32; 3],
    first: f32,
}

impl Sky {
    /// The sky of `viewport`.
    fn of(viewport: Viewport) -> Self {
        let channels = |color: Pixel| [color[0], color[1], color[2]].map(f32::from);
        let (top, horizon) = (channels(theme::SKY_TOP), channels(theme::SKY_HORIZON));
        let rows = viewport.height.max(1) as f32;
        Self {
            top,
            step: [0, 1, 2].map(|k| (horizon[k] - top[k]) / rows),
            first: viewport.top as f32 + HALF,
        }
    }

    /// Its colour at the height `y` of the image, in pixels, channel by channel.
    fn at(&self, y: f32) -> [f32; 3] {
        let down = y - self.first;
        [
            self.top[0] + self.step[0] * down,
            self.top[1] + self.step[1] * down,
            self.top[2] + self.step[2] * down,
        ]
    }
}

/// The pixel of the channels `channels` (blue, green, red), opaque.
fn to_pixel(channels: [f32; 3]) -> Pixel {
    let channel = |value: f32| (value + HALF) as u8;
    [
        channel(channels[0]),
        channel(channels[1]),
        channel(channels[2]),
        u8::MAX,
    ]
}

/// A line of the floor to draw, smoothed and laid over what is under it: its two ends on the
/// screen, its thickness in pixels; its ink, and the brighter one it turns to as the smaller lines
/// around it show (by `brighter`); the share of its ink it lays at most; how it fades by the space
/// to the next line of its size or larger, and towards the horizon.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FloorStroke {
    ends: (ScreenPoint, ScreenPoint),
    size: i64,
    inks: (Pixel, Pixel),
    brighter: Fade,
    share: f32,
    fade: Fade,
    haze: Haze,
}

impl FloorStroke {
    /// Its ink and its opacity where the run `run` lies: the same over each group of
    /// [`PAINT_GROUP`] columns (or rows) it runs along, read at the middle of the group (they
    /// change slowly along a line, and a band of rows paints a group as the whole view does);
    /// `kept` holds the group last read. None where it is gone.
    fn paint_kept(&self, run: &Run, kept: &mut (i64, Option<Paint>)) -> Option<Paint> {
        // A run across a row belongs to a line that runs down: its place along is its row; a run
        // down a column, to one that runs across, along its columns.
        let along = if run.across { run.y } else { run.x };
        let group = along.div_euclid(PAINT_GROUP);
        if group != kept.0 {
            let (from, to) = self.ends;
            let (start, span) = if run.across {
                (from.y, to.y - from.y)
            } else {
                (from.x, to.x - from.x)
            };
            let middle = (group * PAINT_GROUP) as f32 + PAINT_GROUP as f32 * HALF;
            let share = if span == 0.0 {
                0.0
            } else {
                ((middle - start) / span).clamp(0.0, 1.0)
            };
            let point = from.towards(to, share);
            *kept = (group, self.paint((point.x, point.y), point.depth));
        }
        kept.1
    }

    /// Its ink and its opacity at the point `middle` of the screen at `depth`, the share of each
    /// pixel it covers aside; none where it is fainter than the faintest drawn.
    fn paint(&self, middle: (f32, f32), depth: f32) -> Option<Paint> {
        let opacity = self.share * fade_opacity(self.fade.share_at(middle)) * self.haze.at(depth);
        if opacity < GRID_FAINTEST {
            return None;
        }
        let bright = fade_opacity(self.brighter.share_at(middle));
        let (dim, lit) = (self.inks.0, self.inks.1);
        let ink = [0, 1, 2].map(|k| {
            (f32::from(dim[k]) + (f32::from(lit[k]) - f32::from(dim[k])) * bright + HALF) as i32
        });
        Some(Paint {
            ink,
            opacity,
            inside: Paint::laid(opacity),
        })
    }
}

/// What a line of the floor lays over a run: its ink (blue, green, red), its opacity, and that
/// opacity in [`LAY_ONE`]ths, as a pixel it covers whole takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Paint {
    ink: [i32; 3],
    opacity: f32,
    inside: i32,
}

impl Paint {
    /// The opacity `opacity` in [`LAY_ONE`]ths.
    fn laid(opacity: f32) -> i32 {
        (opacity * LAY_ONE as f32 + HALF) as i32
    }
}

/// The runs of pixels the segment from `from` to `to`, `size` pixels thick, covers inside
/// `viewport`, each pixel in one run only: a segment that goes more across than down is a run down
/// each column it crosses, as long as makes it `size` pixels thick across its own length; one that
/// goes more down, a run across each row. It reaches half its thickness past each end, as a square
/// of its thickness laid at each would; a segment of no length is that square. Only the pixels of
/// the rows from `rows.0` to `rows.1` (past the end) are given: the runs are those of the whole
/// segment, cut to those rows, so that a segment drawn band by band is the same as drawn whole.
/// `smooth`, each run spans exactly the thickness of the line around its middle, its first and its
/// last pixel given the share of them it covers: no steps along it.
fn line_runs(
    viewport: Viewport,
    rows: (i64, i64),
    (from, to): (ScreenPoint, ScreenPoint),
    (size, smooth): (i64, bool),
    mut each: impl FnMut(Run),
) {
    let Some((from, to)) = cut_to_viewport(viewport, from, to) else {
        return;
    };
    let across = (to.x - from.x).abs() >= (to.y - from.y).abs();
    // The axis the runs follow one after the other, and the one they lie on.
    let along = |point: ScreenPoint| if across { point.x } else { point.y };
    let aside = |point: ScreenPoint| if across { point.y } else { point.x };
    let (start, end) = if along(from) <= along(to) {
        (from, to)
    } else {
        (to, from)
    };
    let span = along(end) - along(start);
    let length = (to.x - from.x).hypot(to.y - from.y);
    // Its thickness down a column (or across a row), exactly, and in whole pixels.
    let width = if span > 0.0 {
        size as f32 * length / span
    } else {
        size as f32
    };
    let thick = if smooth {
        width.ceil() as i64 + 1
    } else {
        (width.round() as i64).max(1)
    };
    let (top, bottom) = (viewport.top.max(rows.0), viewport.bottom().min(rows.1));
    if top >= bottom {
        return;
    }
    let (first_along, last_along, first_aside, last_aside) = if across {
        (viewport.left, viewport.right(), top, bottom)
    } else {
        (top, bottom, viewport.left, viewport.right())
    };
    let mut first = (along(start).floor() as i64 - size / 2).max(first_along);
    let mut last = (along(end).floor() as i64 + size - size / 2 - 1).min(last_along - 1);
    // The share of the way per pixel along, and where the runs start, a share of the way.
    let per_pixel = if span > 0.0 { 1.0 / span } else { 0.0 };
    let (offset, base, rise, deepen) = (
        HALF - along(start),
        aside(start),
        aside(end) - aside(start),
        end.depth - start.depth,
    );
    // A run down each column: only the columns whose run can reach the rows drawn are walked,
    // found a pixel wide of where it reaches them (each run is cut to them exactly below).
    if across && per_pixel > 0.0 {
        let reach = (thick + 1) as f32;
        let Some((low, high)) = shares_within(
            base,
            rise,
            (first_aside as f32 - reach, last_aside as f32 + reach),
        ) else {
            return;
        };
        if low > 0.0 {
            first = first.max((low / per_pixel - offset).floor() as i64 - 1);
        }
        if high < 1.0 {
            last = last.min((high / per_pixel - offset).ceil() as i64 + 1);
        }
    }
    for at in first..=last {
        let share = ((at as f32 + offset) * per_pixel).clamp(0.0, 1.0);
        let centre = base + rise * share;
        let (low, high, edges) = if smooth {
            let (near, far) = (centre - width * HALF, centre + width * HALF);
            let (low, high) = (
                (near.floor() as i64).max(first_aside),
                (far.ceil() as i64).min(last_aside),
            );
            let cover = |pixel: i64| {
                (((pixel + 1) as f32).min(far) - (pixel as f32).max(near)).clamp(0.0, 1.0)
            };
            (low, high, (cover(low), cover(high - 1)))
        } else {
            let middle = centre.floor() as i64 - thick / 2;
            (
                middle.max(first_aside),
                (middle + thick).min(last_aside),
                (1.0, 1.0),
            )
        };
        if low >= high {
            continue;
        }
        let (x, y) = if across { (at, low) } else { (low, at) };
        each(Run {
            x,
            y,
            count: high - low,
            across: !across,
            depth: start.depth + deepen * share,
            edges,
        });
    }
}

/// One family of the lines of the floor: those across `across`, each running along `along`, over
/// the part of the floor seen (the corners of its polygon, in the world).
struct Family<'a> {
    seen: &'a [Vec3],
    across: Vec3,
    along: Vec3,
}

impl Family<'_> {
    /// The first and the last of its lines `step` metres apart that cross the part of the floor
    /// seen, by their number from the origin.
    fn lines(&self, step: f32) -> (i64, i64) {
        let (low, high) =
            self.seen
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), corner| {
                    let at = corner.dot(self.across);
                    (low.min(at), high.max(at))
                });
        ((low / step).ceil() as i64, (high / step).floor() as i64)
    }

    /// Where the line of the family at `at` metres enters and leaves the part of the floor seen,
    /// in metres along it; none when it misses it.
    fn reach(&self, at: f32) -> Option<(f32, f32)> {
        let mut reach: Option<(f32, f32)> = None;
        for (index, &from) in self.seen.iter().enumerate() {
            let to = self.seen[(index + 1) % self.seen.len()];
            let (from_side, to_side) = (from.dot(self.across) - at, to.dot(self.across) - at);
            if (from_side > 0.0) == (to_side > 0.0) && from_side != 0.0 {
                continue;
            }
            let share = if from_side == to_side {
                0.0
            } else {
                from_side / (from_side - to_side)
            };
            let along = from.lerp(to, share).dot(self.along);
            reach = Some(reach.map_or((along, along), |(low, high)| {
                (low.min(along), high.max(along))
            }));
        }
        reach
    }
}

/// The shares of the way from one end of a line to the other between which a distance, `from`
/// at one end and `to` at the other and going evenly between, is at least `apart`; none when it
/// is less all the way.
fn shares_apart(from: f32, to: f32, apart: f32) -> Option<(f32, f32)> {
    let crossing = || ((apart - from) / (to - from)).clamp(0.0, 1.0);
    match (from >= apart, to >= apart) {
        (true, true) => Some((0.0, 1.0)),
        (false, false) => None,
        (true, false) => Some((0.0, crossing())),
        (false, true) => Some((crossing(), 1.0)),
    }
}

/// `color`, its light scaled by `factor`.
fn shaded(color: Pixel, factor: f32) -> Pixel {
    let [blue, green, red, alpha] = color;
    let scale = |channel: u8| (f32::from(channel) * factor).min(f32::from(u8::MAX)) as u8;
    [scale(blue), scale(green), scale(red), alpha]
}

/// Where a pixel of the image is kept in a buffer: rows `stride` apart, the pixel `left`, `top` of
/// the image first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layout {
    stride: usize,
    left: i64,
    top: i64,
}

impl Layout {
    /// The place in the buffer of the pixel `x`, `y` of the image (one the buffer keeps).
    fn at(&self, x: i64, y: i64) -> usize {
        (y - self.top) as usize * self.stride + (x - self.left) as usize
    }
}

/// Writes the pixels of `run` into `pixels` in `color`, and their depth into `depths`, each kept
/// as its layout says: where nothing nearer is drawn already when `tested`, else whatever is there.
fn write_run(
    (pixels, depths): (&mut [Pixel], &mut [f32]),
    (pixel_at, depth_at): (Layout, Layout),
    run: Run,
    tested: bool,
    color: Pixel,
) {
    // From one pixel of the run to the next: a pixel across, or a row down.
    let (step, depth_step) = if run.across {
        (1, 1)
    } else {
        (pixel_at.stride, depth_at.stride)
    };
    let mut at = pixel_at.at(run.x, run.y);
    let mut depth_index = depth_at.at(run.x, run.y);
    for _ in 0..run.count {
        if let (Some(pixel), Some(depth)) = (pixels.get_mut(at), depths.get_mut(depth_index))
            && (!tested || run.depth >= *depth)
        {
            *depth = run.depth;
            *pixel = color;
        }
        at += step;
        depth_index += depth_step;
    }
}

/// Lays the pixels of `run` over those of `pixels`, in the ink of `paint` at its opacity times the
/// share of each it covers, and writes its depth into `depths` (a shape lying on the ground, drawn
/// after, stays under the lines), each kept as its layout says. The mix is in whole numbers.
fn lay_run(
    (pixels, depths): (&mut [Pixel], &mut [f32]),
    (pixel_at, depth_at): (Layout, Layout),
    run: Run,
    paint: &Paint,
) {
    let (step, depth_step) = if run.across {
        (1, 1)
    } else {
        (pixel_at.stride, depth_at.stride)
    };
    // The ink as two pairs of channels, each a byte in a half of a word: blue and red, green and
    // the opacity of the pixel (whole); both mixed at once, a pair to a multiplication.
    let ink = u32::from_le_bytes([
        paint.ink[0] as u8,
        paint.ink[1] as u8,
        paint.ink[2] as u8,
        u8::MAX,
    ]);
    let (ink_low, ink_high) = (ink & PAIRS, (ink >> PAIR_SHIFT) & PAIRS);
    let (first, last) = (
        Paint::laid(paint.opacity * run.edges.0),
        Paint::laid(paint.opacity * run.edges.1),
    );
    let mut at = pixel_at.at(run.x, run.y);
    let mut depth_index = depth_at.at(run.x, run.y);
    for k in 0..run.count {
        if let (Some(pixel), Some(depth)) = (pixels.get_mut(at), depths.get_mut(depth_index)) {
            *depth = run.depth;
            let laid = if k == 0 {
                first
            } else if k + 1 == run.count {
                last
            } else {
                paint.inside
            } as u32;
            let (laid, kept) = (laid, LAY_ONE as u32 - laid);
            let under = u32::from_le_bytes(*pixel);
            let (low, high) = (under & PAIRS, (under >> PAIR_SHIFT) & PAIRS);
            let low = ((ink_low * laid + low * kept) >> LAY_SHIFT) & PAIRS;
            let high = (ink_high * laid + high * kept) & (PAIRS << PAIR_SHIFT);
            *pixel = (low | high).to_le_bytes();
        }
        at += step;
        depth_index += depth_step;
    }
}

/// What the view draws into: the pixels of the image and the depth of each pixel of the view, or
/// those of a band of its rows alone.
pub(crate) struct Target<'a> {
    pixels: &'a mut [Pixel],
    depth: &'a mut [f32],
    /// The whole view, in the image.
    viewport: Viewport,
    /// The part of the view an image can be drawn on (the view within the clip of the image): a
    /// line is cut to it whatever band is drawn.
    within: Viewport,
    /// The rows drawn, from the first to the one past the end: all those of `within`, or a band.
    rows: (i64, i64),
    pixel_at: Layout,
    depth_at: Layout,
}

impl<'a> Target<'a> {
    /// A target of the `viewport` of `canvas`; `depth` holds a value per pixel of the viewport,
    /// set to [`FAR`] here. `None` when the viewport is empty, not wholly in the image or wholly
    /// out of its clip. For the tests, which draw without the bands.
    #[cfg(test)]
    pub(crate) fn new(
        canvas: &'a mut Canvas,
        depth: &'a mut [f32],
        viewport: Viewport,
    ) -> Option<Self> {
        let inside = viewport.left >= 0
            && viewport.top >= 0
            && viewport.right() <= i64::from(canvas.width())
            && viewport.bottom() <= i64::from(canvas.height());
        let pixels = usize::try_from(viewport.width * viewport.height).ok()?;
        if viewport.is_empty() || !inside || depth.len() < pixels {
            return None;
        }
        let area = (viewport.left, viewport.top, viewport.width, viewport.height);
        let (left, top, width, height) = canvas.clip_of(area)?;
        let depth = &mut depth[..pixels];
        depth.fill(FAR);
        let (pixels, stride) = canvas.pixels_mut();
        Some(Self {
            pixels,
            depth,
            viewport,
            within: Viewport {
                left,
                top,
                width,
                height,
            },
            rows: (top, top + height),
            pixel_at: Layout {
                stride,
                left: 0,
                top: 0,
            },
            depth_at: Layout {
                stride: viewport.width as usize,
                left: viewport.left,
                top: viewport.top,
            },
        })
    }

    /// A target of the rows `band` of `viewport` alone, from the first to the one past the end,
    /// whose pixels and depths are kept in `pixels` and `depth`, rows as wide as the view, the
    /// first of the band at the row `first` there.
    pub(crate) fn band(
        (pixels, depth): (&'a mut [Pixel], &'a mut [f32]),
        viewport: Viewport,
        band: (i64, i64),
        first: usize,
    ) -> Self {
        let layout = Layout {
            stride: viewport.width as usize,
            left: viewport.left,
            top: band.0 - first as i64,
        };
        Self {
            pixels,
            depth,
            viewport,
            within: viewport,
            rows: band,
            pixel_at: layout,
            depth_at: layout,
        }
    }

    /// Paints the ground of the rows drawn, the sky of the view, with nothing in front of it.
    pub(crate) fn ground(&mut self) {
        let sky = Sky::of(self.viewport);
        let (within, width) = (self.within, self.within.width as usize);
        for row in self.rows.0..self.rows.1 {
            let ground = to_pixel(sky.at(row as f32 + HALF));
            let at = self.pixel_at.at(within.left, row);
            if let Some(pixels) = self.pixels.get_mut(at..at + width) {
                pixels.fill(ground);
            }
            let at = self.depth_at.at(within.left, row);
            if let Some(depths) = self.depth.get_mut(at..at + width) {
                depths.fill(FAR);
            }
        }
    }

    /// A square of `size` pixels around the pixel `x`, `y`, at `depth`, where nothing nearer is
    /// drawn already.
    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64) {
        let within = self.within;
        let (left, top) = (x - size / 2, y - size / 2);
        let (first, end) = (left.max(within.left), (left + size).min(within.right()));
        if first >= end {
            return;
        }
        for row in top.max(self.rows.0)..(top + size).min(self.rows.1) {
            let (at, depth_at) = (self.pixel_at.at(first, row), self.depth_at.at(first, row));
            for k in 0..(end - first) as usize {
                if let (Some(pixel), Some(stored)) = (
                    self.pixels.get_mut(at + k),
                    self.depth.get_mut(depth_at + k),
                ) && depth >= *stored
                {
                    *stored = depth;
                    *pixel = color;
                }
            }
        }
    }

    /// The segment from `from` to `to`, `size` pixels thick, cut at the edges of the view: each of
    /// its pixels written once, where nothing nearer is drawn already.
    fn line(&mut self, from: ScreenPoint, to: ScreenPoint, color: Pixel, size: i64) {
        let layouts = (self.pixel_at, self.depth_at);
        let (pixels, depths) = (&mut *self.pixels, &mut *self.depth);
        line_runs(self.within, self.rows, (from, to), (size, false), |run| {
            write_run((pixels, depths), layouts, run, true, color);
        });
    }

    /// A line of the floor, smoothed, cut at the edges of the view and to the clip, laid over
    /// whatever is drawn at the opacity its stroke gives each run and the share of each pixel it
    /// covers, its depth written: the floor is drawn first, and its lines lie in one plane.
    fn floor_line(&mut self, stroke: &FloorStroke) {
        let layouts = (self.pixel_at, self.depth_at);
        let (pixels, depths) = (&mut *self.pixels, &mut *self.depth);
        let mut kept = (i64::MIN, None);
        line_runs(
            self.within,
            self.rows,
            stroke.ends,
            (stroke.size, true),
            |run| {
                if let Some(paint) = stroke.paint_kept(&run, &mut kept) {
                    lay_run((pixels, depths), layouts, run, &paint);
                }
            },
        );
    }

    /// Fills the triangle `a`, `b`, `c`, where nothing nearer is drawn already: the pixels whose
    /// centre is inside it, within the view, their depth interpolated.
    pub(crate) fn fill_triangle(
        &mut self,
        a: ScreenPoint,
        b: ScreenPoint,
        c: ScreenPoint,
        color: Pixel,
    ) {
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        // Also refuses a triangle whose area is not a number.
        if area.abs().partial_cmp(&MIN_AREA) != Some(std::cmp::Ordering::Greater) {
            return;
        }
        let (b, c, area) = if area < 0.0 {
            (c, b, -area)
        } else {
            (b, c, area)
        };
        let depth_across =
            ((b.depth - a.depth) * (c.y - a.y) - (c.depth - a.depth) * (b.y - a.y)) / area;
        let depth_down =
            ((c.depth - a.depth) * (b.x - a.x) - (b.depth - a.depth) * (c.x - a.x)) / area;
        let within = self.within;
        let lowest = a.y.min(b.y).min(c.y);
        let highest = a.y.max(b.y).max(c.y);
        let first_row = ((lowest - HALF).ceil() as i64).max(self.rows.0);
        let last_row = ((highest - HALF).floor() as i64).min(self.rows.1 - 1);
        let edges = [(a, b), (b, c), (c, a)];
        for row in first_row..=last_row {
            let centre_y = row as f32 + HALF;
            // Inside every edge: an interval of the centres of the row.
            let (mut from, mut to) = (f32::NEG_INFINITY, f32::INFINITY);
            let mut empty = false;
            for (start, end) in edges {
                let slope = start.y - end.y;
                let offset = (end.x - start.x) * (centre_y - start.y) + (end.y - start.y) * start.x;
                if slope > 0.0 {
                    from = from.max(-offset / slope);
                } else if slope < 0.0 {
                    to = to.min(-offset / slope);
                } else if offset < 0.0 {
                    empty = true;
                }
            }
            if empty {
                continue;
            }
            let first = ((from - HALF).ceil() as i64).max(within.left);
            let last = ((to - HALF).floor() as i64).min(within.right() - 1);
            if first > last {
                continue;
            }
            let count = (last - first + 1) as usize;
            let (at, depth_at) = (self.pixel_at.at(first, row), self.depth_at.at(first, row));
            let (Some(pixels), Some(depths)) = (
                self.pixels.get_mut(at..at + count),
                self.depth.get_mut(depth_at..depth_at + count),
            ) else {
                continue;
            };
            let mut depth = a.depth
                + depth_across * (first as f32 + HALF - a.x)
                + depth_down * (centre_y - a.y);
            for (pixel, stored) in pixels.iter_mut().zip(depths.iter_mut()) {
                if depth > *stored {
                    *stored = depth;
                    *pixel = color;
                }
                depth += depth_across;
            }
        }
    }
}

/// What the scene draws into: a target, which draws at once, or the marks of an image, which keep
/// each drawing in its order, to be drawn band by band.
pub(crate) trait Draw {
    /// The segment from `from` to `to`, `size` pixels thick, where nothing nearer is drawn.
    fn line(&mut self, from: ScreenPoint, to: ScreenPoint, color: Pixel, size: i64);
    /// A line of the floor, laid over whatever is drawn.
    fn floor_line(&mut self, stroke: &FloorStroke);
    /// The triangle `a`, `b`, `c`, where nothing nearer is drawn.
    fn fill_triangle(&mut self, a: ScreenPoint, b: ScreenPoint, c: ScreenPoint, color: Pixel);
    /// A square of `size` pixels around the pixel `x`, `y`, where nothing nearer is drawn.
    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64);
}

impl Draw for Target<'_> {
    fn line(&mut self, from: ScreenPoint, to: ScreenPoint, color: Pixel, size: i64) {
        Target::line(self, from, to, color, size);
    }

    fn floor_line(&mut self, stroke: &FloorStroke) {
        Target::floor_line(self, stroke);
    }

    fn fill_triangle(&mut self, a: ScreenPoint, b: ScreenPoint, c: ScreenPoint, color: Pixel) {
        Target::fill_triangle(self, a, b, c, color);
    }

    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64) {
        Target::plot(self, x, y, depth, color, size);
    }
}

/// One drawing of an image of the view, kept to be drawn band by band.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mark {
    Line {
        ends: (ScreenPoint, ScreenPoint),
        color: Pixel,
        size: i64,
    },
    Floor(FloorStroke),
    Triangle([ScreenPoint; 3], Pixel),
    Dot {
        at: (i64, i64),
        depth: f32,
        color: Pixel,
        size: i64,
    },
}

impl Mark {
    /// The rows it can reach, the first and the last, in pixels: wide of them, never short.
    pub(crate) fn rows(&self) -> (f32, f32) {
        let line = |(from, to): (ScreenPoint, ScreenPoint), size: i64| {
            // A line is at most its thickness times the square root of two thick down a column,
            // and reaches half its thickness past its ends.
            let reach = (2 * size + 1) as f32;
            (from.y.min(to.y) - reach, from.y.max(to.y) + reach)
        };
        match self {
            Self::Line { ends, size, .. } => line(*ends, *size),
            Self::Floor(stroke) => line(stroke.ends, stroke.size),
            Self::Triangle([a, b, c], _) => (a.y.min(b.y).min(c.y) - 1.0, a.y.max(b.y).max(c.y)),
            Self::Dot { at, size, .. } => ((at.1 - size) as f32, (at.1 + size) as f32),
        }
    }

    /// Draws it into `target`.
    pub(crate) fn draw(&self, target: &mut Target<'_>) {
        match *self {
            Self::Line { ends, color, size } => target.line(ends.0, ends.1, color, size),
            Self::Floor(stroke) => target.floor_line(&stroke),
            Self::Triangle([a, b, c], color) => target.fill_triangle(a, b, c, color),
            Self::Dot {
                at,
                depth,
                color,
                size,
            } => target.plot(at.0, at.1, depth, color, size),
        }
    }
}

impl Draw for Vec<Mark> {
    fn line(&mut self, from: ScreenPoint, to: ScreenPoint, color: Pixel, size: i64) {
        self.push(Mark::Line {
            ends: (from, to),
            color,
            size,
        });
    }

    fn floor_line(&mut self, stroke: &FloorStroke) {
        self.push(Mark::Floor(*stroke));
    }

    fn fill_triangle(&mut self, a: ScreenPoint, b: ScreenPoint, c: ScreenPoint, color: Pixel) {
        self.push(Mark::Triangle([a, b, c], color));
    }

    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64) {
        self.push(Mark::Dot {
            at: (x, y),
            depth,
            color,
            size,
        });
    }
}

/// What every drawing of one image shares: the camera's view and projection, where the eye is, the
/// corners of a cube seen from it, and the light of each face.
pub(crate) struct Scene {
    projection: Mat4,
    view: Affine,
    /// The transform from the view back to the world.
    placed: Affine,
    /// The planes that bound what the view sees, in the view.
    field: [Plane; FIELD_PLANES],
    eye: Vec3,
    viewport: Viewport,
    /// The axes of the world, in the view: a corner of a box is its centre plus each, times
    /// its half size on that axis and its side.
    basis: [Vec3; 3],
    /// The light of each face of [`CUBE_FACES`].
    shades: [f32; FACES],
}

impl Scene {
    /// The scene of `camera` on `viewport`.
    pub(crate) fn new(camera: &Camera, viewport: Viewport, towards_light: Option<Vec3>) -> Self {
        let aspect = viewport.width.max(1) as f32 / viewport.height.max(1) as f32;
        let placed = camera.placed();
        let view = placed.inverse();
        let light = towards_light.unwrap_or(LIGHT_TOWARDS.normalize());
        Self {
            projection: perspective_infinite_reverse(FIELD_OF_VIEW, aspect, NEAR),
            view,
            placed,
            field: field_planes(aspect),
            eye: camera.eye(),
            viewport,
            basis: [Vec3::X, Vec3::Y, Vec3::Z]
                .map(|axis| view.transform_vector(axis.to_aligned()).store()),
            shades: CUBE_FACES.map(|face| AMBIENT + DIFFUSE * face.normal.dot(light).max(0.0)),
        }
    }

    /// A point of the world in the view.
    fn in_view(&self, point: Vec3) -> Vec3 {
        self.view.transform_point(point.to_aligned()).store()
    }

    /// The segment of the world from `from` to `to` on the screen: cut at the near plane,
    /// projected; none when nothing of it is in front of the eye.
    fn on_screen(&self, (from, to): (Vec3, Vec3)) -> Option<(ScreenPoint, ScreenPoint)> {
        let (from, to) = cut_segment(&near_plane(), self.in_view(from), self.in_view(to))?;
        Some((
            project(&self.projection, self.viewport, from)?,
            project(&self.projection, self.viewport, to)?,
        ))
    }

    /// The segment of the world from `from` to `to`, `size` pixels thick: cut at the near plane,
    /// projected, cut at the edges of the view; over everything when `on_top`.
    fn segment(
        &self,
        target: &mut impl Draw,
        ends: (Vec3, Vec3),
        color: Pixel,
        size: i64,
        on_top: bool,
    ) {
        if let Some((mut from, mut to)) = self.on_screen(ends) {
            if on_top {
                from.depth = ON_TOP;
                to.depth = ON_TOP;
            }
            target.line(from, to, color, size);
        }
    }

    /// The part of the floor the view sees, its lines [`AXIS_LIFT`] above the ground, `extent`
    /// metres each way from `centre`: the corners of the polygon the field of view cuts out of it,
    /// in the world, into `out`; their count, 0 when the view sees none of it.
    fn floor_seen(&self, centre: Vec3, extent: f32, out: &mut [Vec3; FLOOR_SEEN_MAX]) -> usize {
        let mut polygon = [Vec3::ZERO; FLOOR_SEEN_MAX];
        let mut kept = [Vec3::ZERO; FLOOR_SEEN_MAX];
        for (slot, (x, z)) in polygon.iter_mut().zip([
            (-extent, -extent),
            (extent, -extent),
            (extent, extent),
            (-extent, extent),
        ]) {
            *slot = self.in_view(Vec3::new(centre.x + x, AXIS_LIFT, centre.z + z));
        }
        let mut count = FLOOR_CORNERS;
        for plane in &self.field {
            count = cut(plane, &polygon[..count], &mut kept);
            if count == 0 {
                return 0;
            }
            std::mem::swap(&mut polygon, &mut kept);
        }
        for (slot, corner) in out.iter_mut().zip(&polygon[..count]) {
            *slot = self.placed.transform_point(corner.to_aligned()).store();
        }
        count
    }

    /// The lines of the floor the view sees, each given to `stroke` with its two ends on the
    /// screen, its inks, its thickness in pixels at `scale` and its fades; then the axes x and z,
    /// over them. The floor has no edge: its lines come in [`GRID_SIZES`] sizes of cells at once,
    /// each [`GRID_MAJOR`] times the one before, and each line fades smoothly into the ground by
    /// the space on the screen between it and the next of its size or larger ([`FLOOR_FADE`]):
    /// near, the small cells show inside the large ones; farther, the small lines are gone and the
    /// larger ones turn from bright to plain as they take over, with no jump. Towards the horizon
    /// the whole floor fades by the distance ahead, in heights of the camera ([`FLOOR_FAR`]). A
    /// size is walked only over the part of the floor where its lines can show (no farther than
    /// the largest space a metre spans there allows); a line seen is cut to the part of it where it
    /// shows. Lines of a size never cover each other, nor those of another.
    fn floor(&self, scale: f64, mut stroke: impl FnMut(&FloorStroke)) {
        let limits = ((FLOOR_FADE.0 * scale) as f32, (FLOOR_FADE.1 * scale) as f32);
        let map = FloorMap::of(self);
        let height = (self.eye.y - AXIS_LIFT).abs();
        // The distance of the screen from the eye, in pixels, and of its corner.
        let focal = self.viewport.height as f32 * HALF / tan_f32(FIELD_OF_VIEW * HALF);
        let corner = Vec3::new(
            focal,
            self.viewport.width as f32 * HALF,
            self.viewport.height as f32 * HALF,
        )
        .length();
        // The most pixels a metre spans at a metre from the eye, at the corner of the view.
        let spread = corner * corner / focal;
        let least = f64::from(height).max(FLOOR_FAR_LEAST);
        let ahead = ((FLOOR_FAR.0 * least) as f32, (FLOOR_FAR.1 * least) as f32);
        let depth_at = |distance: f32| {
            project(
                &self.projection,
                self.viewport,
                Vec3::new(0.0, 0.0, -distance),
            )
            .map_or(FAR, |point| point.depth)
        };
        let gone = depth_at(ahead.1);
        let haze = Haze {
            gone,
            per_depth: 1.0 / (depth_at(ahead.0) - gone),
        };
        // Nothing farther from the eye shows: it is farther ahead than where the floor is gone.
        let hazed = ahead.1 * corner / focal;
        let foot = Vec3::new(self.eye.x, AXIS_LIFT, self.eye.z);
        let grid = Look {
            inks: (GRID_INK, GRID_MAJOR_INK),
            size: to_pixels(GRID_POINTS, scale),
            share: GRID_INK_SHARE,
            finer: false,
            spaced: true,
        };
        let mut corners = [Vec3::ZERO; FLOOR_SEEN_MAX];
        let (mut count, mut step) = (0, GRID_FINEST);
        for size in 0..GRID_SIZES {
            if size > 0 {
                step *= GRID_MAJOR as f32;
            }
            let largest = size + 1 == GRID_SIZES;
            let reach = (step * spread / limits.1).min(hazed);
            count = if reach > height {
                self.floor_seen(foot, reach, &mut corners)
            } else {
                0
            };
            let look = Look {
                finer: size > 0,
                ..grid
            };
            for (across, along, _) in FLOOR_AXES {
                let family = Family {
                    seen: &corners[..count],
                    across,
                    along,
                };
                let (first, last) = family.lines(step);
                for line in first..=last {
                    // A line of a larger size is drawn with those, and the line through the
                    // origin is an axis.
                    if line % GRID_MAJOR == 0 && (!largest || line == 0) {
                        continue;
                    }
                    let at = line as f32 * step;
                    if let Some(drawn) = self.floor_stroke(&map, &family, (at, step), look, limits)
                    {
                        stroke(&FloorStroke { haze, ..drawn });
                    }
                }
            }
        }
        // The axes, lines of the largest size through the origin.
        for (across, along, ink) in FLOOR_AXES {
            let family = Family {
                seen: &corners[..count],
                across,
                along,
            };
            let look = Look {
                inks: (ink, ink),
                size: to_pixels(AXIS_POINTS, scale),
                share: AXIS_INK_SHARE,
                finer: false,
                spaced: false,
            };
            if let Some(drawn) = self.floor_stroke(&map, &family, (0.0, step), look, limits) {
                stroke(&FloorStroke { haze, ..drawn });
            }
        }
    }

    /// The line of `family` at `at` metres from the origin, its neighbours `step` metres apart,
    /// as it looks by `look`, faded by `limits`: cut to the part of it that shows, none when no
    /// part does. Not hazed.
    fn floor_stroke(
        &self,
        map: &FloorMap,
        family: &Family<'_>,
        (at, step): (f32, f32),
        look: Look,
        limits: (f32, f32),
    ) -> Option<FloorStroke> {
        let (from, to) = family.reach(at)?;
        let base = family.across * at;
        let ends = (base + family.along * from, base + family.along * to);
        let seen = (map.point(ends.0)?, map.point(ends.1)?);
        // Where it has faded to the faintest drawn: near the start of its smooth step, whose
        // opacity there is three times the square of the share.
        let faint = limits.1 + (GRID_FAINTEST / SMOOTH_STEP.0).sqrt() * (limits.0 - limits.1);
        let ways = (family.across, family.along);
        let spaced = look
            .spaced
            .then(|| map.cell_spaces(ways, (at, step), ends, seen))
            .flatten();
        let (shares, spaces) = match spaced {
            Some(spaces) => (shares_apart(spaces.0, spaces.1, faint)?, spaces),
            // Neither neighbour is before the eye (so near that nothing fades), or an axis.
            None => ((0.0, 1.0), (limits.0, limits.0)),
        };
        if shares.0 >= shares.1 {
            return None;
        }
        let drawn = (
            seen.0.towards(seen.1, shares.0),
            seen.0.towards(seen.1, shares.1),
        );
        let fade_of = |spaces: (f32, f32)| {
            let space_at = |share: f32| spaces.0 + (spaces.1 - spaces.0) * share;
            let spaces = (space_at(shares.0), space_at(shares.1));
            if spaces.0.min(spaces.1) >= limits.0 {
                Fade::WHOLE
            } else {
                Fade::along(drawn, spaces, limits)
            }
        };
        let brighter = if look.finer {
            let finer = (at, step / GRID_MAJOR as f32);
            map.cell_spaces(ways, finer, ends, seen)
                .map_or(Fade::WHOLE, fade_of)
        } else {
            Fade::GONE
        };
        Some(FloorStroke {
            ends: drawn,
            size: look.size,
            inks: look.inks,
            brighter,
            share: look.share,
            fade: fade_of(spaces),
            haze: Haze::NONE,
        })
    }

    /// The outline of the cube of the entity chosen, at `at`, over everything.
    fn chosen(&self, target: &mut impl Draw, (at, half): (Vec3, Vec3), scale: f64) {
        let size = to_pixels(CHOSEN_POINTS, scale);
        for corner in 0..CORNERS {
            for bit in [1, 2, 4] {
                if corner & bit == 0 {
                    let edge = (
                        at + corner_offset(corner) * half,
                        at + corner_offset(corner | bit) * half,
                    );
                    self.segment(target, edge, CHOSEN_INK, size, true);
                }
            }
        }
    }

    /// The height of the view in metres at the depth of `at`, and how many pixels a metre is
    /// there.
    fn height_at(&self, at: Vec3) -> (f32, f32) {
        let depth = (-self.in_view(at).z).max(NEAR);
        let height = 2.0 * depth * tan_f32(FIELD_OF_VIEW * HALF);
        (height, self.viewport.height.max(1) as f32 / height)
    }

    /// The length of a handle of the entity chosen at `at`, `half` its half size, in metres: the
    /// share of the height of the view the web editor gives it, by the distance of the entity
    /// from the eye rather than its depth (as the web's, a little longer off the middle), never
    /// past the reach it allows round the entity.
    fn handle_length(&self, (at, half): (Vec3, Vec3)) -> f32 {
        let (height, _) = self.height_at(at);
        let seen = self.in_view(at);
        let off_middle = seen.length().max(NEAR) / (-seen.z).max(NEAR);
        let length = HANDLE_SHARE * height * off_middle;
        let radius = half.length();
        if radius > 0.0 {
            length.min(HANDLE_REACH * radius)
        } else {
            length
        }
    }

    /// Where the entity chosen at `at` (of half size `half`) is in the view, and for each of its
    /// three axes the end of its arrow and the base and the end of its tip on the other side, as
    /// [`axis_under`] takes them; `None` when it is behind the eye.
    pub(crate) fn axis_handles(&self, (at, half): (Vec3, Vec3)) -> Option<AxisHandles> {
        let centre = self.screen_of(at)?;
        let length = self.handle_length((at, half));
        let back = length * (1.0 - HANDLE_TIP);
        let ends = AXIS_DIRECTIONS.map(|axis| {
            Some([
                self.screen_of(at + axis * length)?,
                self.screen_of(at - axis * back)?,
                self.screen_of(at - axis * length)?,
            ])
        });
        Some((centre, ends))
    }

    /// The handles that move the entity chosen at `at` (of half size `half`), over everything, as
    /// the web editor's: on each axis a thin shaft from its centre to the base of a tip, the
    /// tip, and a tip alone on the other side; the axis `lit` (under the pointer or dragged) in
    /// yellow.
    fn handles(&self, target: &mut impl Draw, (at, half): (Vec3, Vec3), lit: Option<usize>) {
        let length = self.handle_length((at, half));
        let (_, per_metre) = self.height_at(at);
        let shaft = ((2.0 * HANDLE_SHAFT_RADIUS * length * per_metre).round() as i64).max(1);
        let radius = HANDLE_TIP_RADIUS * length * per_metre;
        let base = length * (1.0 - HANDLE_TIP);
        for (index, (axis, ink)) in AXIS_DIRECTIONS.into_iter().zip(HANDLE_INKS).enumerate() {
            let ink = if lit == Some(index) { HANDLE_LIT } else { ink };
            self.segment(target, (at, at + axis * base), ink, shaft, true);
            for side in [1.0, -1.0] {
                self.tip(
                    target,
                    (at + axis * (side * base), at + axis * (side * length)),
                    radius,
                    ink,
                );
            }
        }
    }

    /// The tip of a handle from its base `from` to its point `to`, `radius` pixels wide at its
    /// base, over everything: the cone seen from the side, a triangle.
    fn tip(&self, target: &mut impl Draw, (from, to): (Vec3, Vec3), radius: f32, ink: Pixel) {
        let (Some(base), Some(point)) = (self.screen_of(from), self.screen_of(to)) else {
            return;
        };
        let (across, down) = ((point.0 - base.0) as f32, (point.1 - base.1) as f32);
        let long = across.hypot(down);
        // Seen along its axis, a cone is a disc: its base, at least a pixel.
        let (nx, ny) = if long > f32::EPSILON {
            (-down / long, across / long)
        } else {
            (1.0, 0.0)
        };
        let corner = |x: f64, y: f64, side: f32| ScreenPoint {
            x: x as f32 + nx * radius * side,
            y: y as f32 + ny * radius * side,
            depth: ON_TOP,
        };
        let peak = ScreenPoint {
            x: point.0 as f32,
            y: point.1 as f32,
            depth: ON_TOP,
        };
        target.fill_triangle(
            corner(base.0, base.1, 1.0),
            corner(base.0, base.1, -1.0),
            peak,
            ink,
        );
    }

    /// Where the point `at` of the world is in the view, in pixels, if in front of the eye.
    pub(crate) fn screen_of(&self, at: Vec3) -> Option<(f64, f64)> {
        let in_view = self.in_view(at);
        if near_plane().signed_distance(in_view) < 0.0 {
            return None;
        }
        project(&self.projection, self.viewport, in_view)
            .map(|point| (f64::from(point.x), f64::from(point.y)))
    }

    /// The cube of an entity at `at`, of colour `tint`: its faces turned to the eye, lit, cut at
    /// the near plane. Nothing when the eye is inside it.
    pub(crate) fn cube(&self, target: &mut impl Draw, (at, half): (Vec3, Vec3), tint: Pixel) {
        let centre = self.in_view(at);
        let near = near_plane();
        let reach = half.length();
        let distance = near.signed_distance(centre);
        if distance < -reach {
            return;
        }
        let corners: [Vec3; CORNERS] = std::array::from_fn(|corner| {
            let offset = corner_offset(corner) * half;
            centre + self.basis[0] * offset.x + self.basis[1] * offset.y + self.basis[2] * offset.z
        });
        let whole = distance >= reach;
        let projected: [Option<ScreenPoint>; CORNERS] = if whole {
            corners.map(|corner| project(&self.projection, self.viewport, corner))
        } else {
            [None; CORNERS]
        };
        let from_eye = self.eye - at;
        for (face, shade) in CUBE_FACES.iter().zip(self.shades) {
            // Turned to the eye: the eye is on the outer side of the plane of the face.
            if from_eye.dot(face.normal) <= half.dot(face.normal.abs()) {
                continue;
            }
            let color = shaded(tint, shade);
            if whole {
                if let [Some(a), Some(b), Some(c), Some(d)] =
                    face.corners.map(|corner| projected[corner])
                {
                    target.fill_triangle(a, b, c, color);
                    target.fill_triangle(a, c, d, color);
                }
                continue;
            }
            let mut kept = [Vec3::ZERO; CUT_MAX];
            let count = cut(
                &near,
                &face.corners.map(|corner| corners[corner]),
                &mut kept,
            );
            let mut points = [None; CUT_MAX];
            for (point, vertex) in points.iter_mut().zip(&kept[..count]) {
                *point = project(&self.projection, self.viewport, *vertex);
            }
            if let Some(first) = points[0] {
                for pair in points[1..count].windows(2) {
                    if let [Some(b), Some(c)] = pair {
                        target.fill_triangle(first, *b, *c, color);
                    }
                }
            }
        }
    }

    /// The dot of an entity at `at`, of colour `tint`, `size` pixels.
    fn dot(&self, target: &mut impl Draw, at: Vec3, tint: Pixel, size: i64) {
        let centre = self.in_view(at);
        if near_plane().signed_distance(centre) < 0.0 {
            return;
        }
        if let Some(point) = project(&self.projection, self.viewport, centre) {
            target.plot(
                point.x.floor() as i64,
                point.y.floor() as i64,
                point.depth,
                tint,
                size,
            );
        }
    }
}

/// The pixels of `points` points at `scale`, at least one.
fn to_pixels(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}

/// The ray from the eye of `camera` through the point `point` of `viewport`, in pixels, into the
/// world: what a click there points at.
pub(crate) fn ray_through(camera: &Camera, viewport: Viewport, (x, y): (f64, f64)) -> Ray {
    let (width, height) = (viewport.width.max(1) as f64, viewport.height.max(1) as f64);
    let across = ((x - viewport.left as f64) / width * 2.0 - 1.0) as f32;
    let up = (1.0 - (y - viewport.top as f64) / height * 2.0) as f32;
    let reach = tan_f32(FIELD_OF_VIEW * HALF);
    let aspect = (width / height) as f32;
    let direction = camera
        .rotation()
        .rotate(Vec3::new(across * reach * aspect, up * reach, -1.0));
    Ray::new(camera.eye(), direction, f32::INFINITY)
}

/// How far from the start of `ray` is the centre of the cube of an entity at `at`, if the ray meets
/// the cube: of two met, the nearer is the one seen.
pub(crate) fn hit(ray: &Ray, (at, half): (Vec3, Vec3)) -> Option<f32> {
    let cube = Aabb::from_center_half_extent(at, half);
    ray.hits_aabb(&cube).then(|| (at - ray.origin()).length())
}

/// Where an entity is in the view, in pixels, and for each of its three axes the end of its arrow,
/// the base and the end of its tip on the other side (`None` behind the eye).
pub(crate) type AxisHandles = ((f64, f64), [Option<[(f64, f64); 3]>; 3]);

/// The three axes of the world, x, y and z: those an entity is moved along.
pub(crate) const AXIS_DIRECTIONS: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

/// How near a handle of the entity chosen the mouse takes it, in points, as the web editor's.
const GRAB_POINTS: f64 = 5.0;

/// Below this, a ray runs along an axis: no point of the axis is nearer it than another.
const PARALLEL: f32 = 1.0e-6;

/// The axis of the entity chosen under `point`, in pixels, if any: `centre` is where the entity is
/// in the view, `ends` where the handles of its three axes end (`None` behind the eye); the
/// nearest handle within [`GRAB_POINTS`] at `scale`, its arrow or its tip on the other side.
pub(crate) fn axis_under(
    centre: (f64, f64),
    ends: [Option<[(f64, f64); 3]>; 3],
    point: (f64, f64),
    scale: f64,
) -> Option<usize> {
    let grab = GRAB_POINTS * scale;
    let mut nearest: Option<(f64, usize)> = None;
    for (axis, end) in ends.into_iter().enumerate() {
        let Some([end, back, back_end]) = end else {
            continue;
        };
        let distance =
            distance_to_segment(point, centre, end).min(distance_to_segment(point, back, back_end));
        if distance <= grab && nearest.is_none_or(|(best, _)| distance < best) {
            nearest = Some((distance, axis));
        }
    }
    nearest.map(|(_, axis)| axis)
}

/// The distance from `point` to the segment from `from` to `to`, in pixels.
fn distance_to_segment(point: (f64, f64), from: (f64, f64), to: (f64, f64)) -> f64 {
    let (along_x, along_y) = (to.0 - from.0, to.1 - from.1);
    let squared = along_x * along_x + along_y * along_y;
    let t = if squared > 0.0 {
        (((point.0 - from.0) * along_x + (point.1 - from.1) * along_y) / squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point.0 - (from.0 + t * along_x)).hypot(point.1 - (from.1 + t * along_y))
}

/// Where along the line through `origin` of direction `axis` (of length one) the point nearest
/// `ray` is, in metres from `origin`; `None` when the ray runs along the line.
pub(crate) fn along_axis(ray: &Ray, origin: Vec3, axis: Vec3) -> Option<f32> {
    let direction = ray.direction();
    let between = origin - ray.origin();
    let (across, facing) = (axis.dot(direction), direction.dot(direction));
    let denominator = facing - across * across;
    if denominator.abs() < PARALLEL * facing {
        return None;
    }
    Some((across * direction.dot(between) - facing * axis.dot(between)) / denominator)
}

/// The side of the corner `corner` of a box on each axis, minus or plus one: times the half
/// size of the box, its offset from its centre.
fn corner_offset(corner: usize) -> Vec3 {
    let side = |bit: usize| if corner & bit == 0 { -1.0 } else { 1.0 };
    Vec3::new(side(1), side(2), side(4))
}

/// What the view draws, besides the world: the camera, the entity chosen (its centre and half
/// size), the direction towards the sun; whether the handles that move the entity chosen show
/// (the tool that moves is armed: the tool that chooses arms none), and the axis of the one lit.
pub(crate) struct Shot<'a> {
    pub(crate) camera: &'a Camera,
    pub(crate) chosen: Option<(Vec3, Vec3)>,
    pub(crate) towards_light: Option<Vec3>,
    pub(crate) handles: bool,
    pub(crate) lit: Option<usize>,
}

/// The axes x, y and z of the world as `camera` sees them: right, up, towards the eye; for the
/// mark of the axes over the view.
pub(crate) fn axes_seen(camera: &Camera) -> [[f32; 3]; 3] {
    let view = camera.view();
    [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| {
        let seen = view.transform_vector(axis.to_aligned()).store();
        [seen.x, seen.y, seen.z]
    })
}

/// Draws what the view of `scene` shows into `target`, `scale` pixels to the point, after its
/// ground: the grid, the axes, every entity of `swarm` shown that has a shape as a box (a dot past
/// [`CUBES_AT_MOST`]), the entity chosen of `shot` outlined with its axes.
fn sketch(
    target: &mut impl Draw,
    scene: &Scene,
    (scale, swarm, shot): (f64, &mut Swarm, &Shot<'_>),
) -> Result<(), String> {
    scene.floor(scale, |stroke| target.floor_line(stroke));
    let as_dots = swarm.entities() > CUBES_AT_MOST;
    let dot = to_pixels(DOT_ENTITY_POINTS, scale);
    swarm.visit(|_, seen| {
        if !seen.shown || !seen.kind.has_shape() {
            return;
        }
        if as_dots {
            scene.dot(target, seen.at, seen.tint.pixel(), dot);
        } else {
            scene.cube(target, (seen.at, seen.half), seen.tint.pixel());
        }
    })?;
    if let Some(chosen) = shot.chosen {
        scene.chosen(target, chosen, scale);
        if shot.handles {
            scene.handles(target, chosen, shot.lit);
        }
    }
    Ok(())
}

/// The view in space: what it draws is kept as marks, then drawn on several cores, a band of its
/// rows to each ([`Bands`]); the last image drawn is kept there, to be laid again.
pub(crate) struct Space {
    bands: Bands,
}

impl Space {
    /// A view of at most `largest_pixels` pixels (the largest screen), drawn on as many threads
    /// as the machine has cores, within the bound of the theme. Off the images: it allocates and
    /// starts the threads.
    pub(crate) fn new(largest_pixels: usize) -> Self {
        Self::with_threads(largest_pixels, crate::bands::threads())
    }

    /// The same, drawn on `threads` threads (the one that draws among them).
    pub(crate) fn with_threads(largest_pixels: usize, threads: usize) -> Self {
        Self {
            bands: Bands::new(largest_pixels, threads),
        }
    }

    /// Draws the world of `swarm` into the `viewport` of `canvas`, `scale` pixels to the point:
    /// the sky, the grid, the axes, every entity shown that has a shape as a box (a dot past
    /// [`CUBES_AT_MOST`]), the entity chosen outlined with its axes. No allocation once the marks
    /// of a first image and the bands of the largest view are reserved.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        viewport: Viewport,
        scale: f64,
        swarm: &mut Swarm,
        shot: &Shot<'_>,
    ) -> Result<(), String> {
        let inside = viewport.left >= 0
            && viewport.top >= 0
            && viewport.right() <= i64::from(canvas.width())
            && viewport.bottom() <= i64::from(canvas.height());
        if viewport.is_empty() || !inside {
            return Ok(());
        }
        let scene = Scene::new(shot.camera, viewport, shot.towards_light);
        sketch(self.bands.marks(), &scene, (scale, swarm, shot))?;
        self.bands.draw(viewport, canvas)
    }

    /// Lays the last image of the view drawn into `canvas` again, where it was drawn: an image for
    /// the interface alone draws no view.
    pub(crate) fn lay_kept(&self, canvas: &mut Canvas) {
        self.bands.lay(canvas);
    }
}

/// A fingerprint of the pixels of `viewport` in `canvas`: one in [`FINGERPRINT_STRIDE`] across and
/// down. Two images that differ in what the view shows differ in it, but for a change smaller than
/// its stride.
pub(crate) fn fingerprint(canvas: &Canvas, viewport: Viewport) -> u64 {
    let mut hash = FINGERPRINT_START;
    for y in (viewport.top..viewport.bottom()).step_by(FINGERPRINT_STRIDE) {
        for x in (viewport.left..viewport.right()).step_by(FINGERPRINT_STRIDE) {
            for byte in canvas.pixel(x, y).unwrap_or_default() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(FINGERPRINT_FACTOR);
            }
        }
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::rgb;

    const VIEW: Viewport = Viewport {
        left: 10,
        top: 20,
        width: 200,
        height: 100,
    };
    const RED: Pixel = rgb(255, 0, 0);
    const BLUE: Pixel = rgb(0, 0, 255);

    fn projection() -> Mat4 {
        perspective_infinite_reverse(FIELD_OF_VIEW, 2.0, NEAR)
    }

    fn canvas() -> Canvas {
        let mut canvas = Canvas::with_capacity(240 * 140);
        canvas.resize(240, 140);
        canvas
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1.0e-3
    }

    #[test]
    fn a_known_point_projects_where_it_should() {
        let projection = projection();
        let Some(middle) = project(&projection, VIEW, Vec3::new(0.0, 0.0, -5.0)) else {
            panic!("in front");
        };
        assert!(near(middle.x, 110.0) && near(middle.y, 70.0), "{middle:?}");
        assert!(near(middle.depth, NEAR / 5.0));
        // At the top edge of the field of view, the top of the view; at the side, its side.
        let half_height = 5.0 * t3dd_math::transcendental::tan_f32(FIELD_OF_VIEW * HALF);
        let Some(top) = project(&projection, VIEW, Vec3::new(0.0, half_height, -5.0)) else {
            panic!("in front");
        };
        assert!(near(top.y, 20.0), "{top:?}");
        let Some(right) = project(&projection, VIEW, Vec3::new(2.0 * half_height, 0.0, -5.0))
        else {
            panic!("in front");
        };
        assert!(near(right.x, 210.0), "{right:?}");
        assert_eq!(
            project(&projection, VIEW, Vec3::new(0.0, 0.0, 5.0)),
            None,
            "behind"
        );
    }

    #[test]
    fn a_triangle_across_the_near_plane_is_cut() {
        let plane = near_plane();
        let mut out = [Vec3::ZERO; CUT_MAX];
        // One corner in front, two behind: a smaller triangle, wholly in front.
        let one_in_front = [
            Vec3::new(0.0, 0.0, -2.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(-1.0, 0.0, 1.0),
        ];
        let count = cut(&plane, &one_in_front, &mut out);
        assert_eq!(count, 3);
        for point in &out[..count] {
            assert!(plane.signed_distance(*point) >= -1.0e-5, "{point:?}");
        }
        // Two in front: four corners.
        let two_in_front = [
            Vec3::new(0.0, 0.0, -2.0),
            Vec3::new(1.0, 0.0, -2.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        assert_eq!(cut(&plane, &two_in_front, &mut out), 4);
        // Wholly behind: nothing.
        let behind = [
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(0.0, 1.0, 1.0),
        ];
        assert_eq!(cut(&plane, &behind, &mut out), 0);
        // A segment through the camera keeps its part in front.
        let Some((from, to)) =
            cut_segment(&plane, Vec3::new(0.0, 0.0, -3.0), Vec3::new(0.0, 0.0, 3.0))
        else {
            panic!("a part in front");
        };
        assert_eq!(from, Vec3::new(0.0, 0.0, -3.0));
        assert!(near(to.z, -NEAR));
        assert_eq!(cut_segment(&plane, Vec3::Z, Vec3::Z * 2.0), None);
    }

    #[test]
    fn a_triangle_out_of_view_draws_nothing() {
        let mut image = canvas();
        let before = image.bytes().to_vec();
        let mut depth = vec![FAR; 200 * 100];
        let Some(mut target) = Target::new(&mut image, &mut depth, VIEW) else {
            panic!("a view");
        };
        let point = |x: f32, y: f32| ScreenPoint { x, y, depth: 0.5 };
        // Left of the view, below it, and far away on the right.
        target.fill_triangle(point(-50.0, 30.0), point(5.0, 30.0), point(5.0, 90.0), RED);
        target.fill_triangle(
            point(20.0, 125.0),
            point(100.0, 125.0),
            point(60.0, 139.0),
            RED,
        );
        target.fill_triangle(
            point(1.0e6, 0.0),
            point(2.0e6, 50.0),
            point(1.0e6, 90.0),
            RED,
        );
        target.line(point(-100.0, -100.0), point(5.0, 300.0), RED, 3);
        assert_eq!(image.bytes(), &before[..]);
        assert!(depth.iter().all(|value| *value == FAR));
    }

    #[test]
    fn the_nearer_triangle_hides_the_farther_one_and_nothing_spills() {
        let point = |x: f32, y: f32, depth: f32| ScreenPoint { x, y, depth };
        let mut image = canvas();
        let mut depth = vec![FAR; 200 * 100];
        let Some(mut target) = Target::new(&mut image, &mut depth, VIEW) else {
            panic!("a view");
        };
        // The nearer first, then a farther one over it, then one far larger than the view.
        target.fill_triangle(
            point(40.0, 30.0, 0.5),
            point(120.0, 30.0, 0.5),
            point(40.0, 100.0, 0.5),
            RED,
        );
        target.fill_triangle(
            point(30.0, 25.0, 0.1),
            point(130.0, 25.0, 0.1),
            point(30.0, 110.0, 0.1),
            BLUE,
        );
        target.fill_triangle(
            point(-1.0e5, -1.0e5, 0.01),
            point(1.0e5, -1.0e5, 0.01),
            point(0.0, 1.0e5, 0.01),
            BLUE,
        );
        assert_eq!(image.pixel(50, 40), Some(RED), "the nearer stays");
        assert_eq!(
            image.pixel(125, 27),
            Some(BLUE),
            "the farther shows where alone"
        );
        for y in 0..140 {
            for x in 0..240 {
                let inside = VIEW.contains((x as f64, y as f64));
                assert_eq!(
                    inside,
                    image.pixel(x, y) != Some(Pixel::default()),
                    "{x}, {y}"
                );
            }
        }
    }

    #[test]
    fn a_line_is_cut_at_the_edges_of_the_view() {
        let point = |x: f32, y: f32| ScreenPoint { x, y, depth: 0.5 };
        let Some((from, to)) = cut_to_viewport(VIEW, point(-90.0, 70.0), point(1.0e6, 70.0)) else {
            panic!("it crosses the view");
        };
        assert!(near(from.x, 10.0) && near(to.x, 210.0));
        assert_eq!(
            cut_to_viewport(VIEW, point(0.0, 0.0), point(300.0, 5.0)),
            None,
            "above"
        );
    }

    #[test]
    fn the_camera_turns_comes_closer_and_keeps_its_bounds() {
        let mut camera = Camera::START;
        assert!(near((camera.eye() - TARGET).length(), START_DISTANCE));
        camera.turn(0.1, 0.0);
        assert_ne!(camera.eye(), Camera::START.eye());
        camera.turn(0.0, 10.0);
        assert_eq!(camera.pitch, MAX_PITCH);
        camera.approach(1000.0);
        assert_eq!(camera.distance, MIN_DISTANCE);
        camera.approach(-1000.0);
        assert_eq!(camera.distance, MAX_DISTANCE);
        camera = Camera::START;
        assert_eq!(camera, Camera::START);
        // The target is straight ahead: in the middle of the view.
        let scene = Scene::new(&camera, VIEW, None);
        let Some(middle) = project(&scene.projection, VIEW, scene.in_view(TARGET)) else {
            panic!("in front");
        };
        assert!(near(middle.x, 110.0) && near(middle.y, 70.0), "{middle:?}");
        // Dragged to the right, the camera turns the other way round its target.
        assert!(drag_turn((0.0, 0.0), (10.0, 0.0), 2.0).0 < 0.0);
        assert!(drag_turn((0.0, 0.0), (0.0, 10.0), 2.0).1 > 0.0);
    }

    #[test]
    fn the_camera_frames_a_box_from_its_side_whole_in_view_and_a_point_on_where_it_stands() {
        let mut camera = Camera::START;
        camera.turn(0.4, 0.1);
        let (yaw, pitch) = camera.yaw_pitch();
        let middle = Vec3::new(5.0, 1.0, -3.0);
        let half = Vec3::new(1.0, 2.0, 0.5);
        camera.frame(middle, half);
        assert_eq!(camera.target(), middle);
        assert_eq!(
            camera.yaw_pitch(),
            (yaw, pitch),
            "from the side it looked from"
        );
        // The ball around the box touches the edges of the field of view: the box is whole in
        // it, and no farther than that.
        let distance = (camera.eye() - middle).length();
        let reach = half.length() / distance;
        assert!(near(reach, sin_f32(FIELD_OF_VIEW * HALF)), "{reach}");
        // In the middle of the view.
        let scene = Scene::new(&camera, VIEW, None);
        let Some(seen) = project(&scene.projection, VIEW, scene.in_view(middle)) else {
            panic!("in front");
        };
        assert!(near(seen.x, 110.0) && near(seen.y, 70.0), "{seen:?}");
        // A point, no shape: framed in its small box, within the bounds of the distance.
        camera.frame(Vec3::ZERO, Vec3::ZERO);
        let small = Vec3::splat(SHAPELESS_FRAME).length() / sin_f32(FIELD_OF_VIEW * HALF);
        assert!(near((camera.eye()).length(), small.max(MIN_DISTANCE)));
        // A box larger than the world: as far as the camera goes.
        camera.frame(Vec3::ZERO, Vec3::splat(1000.0));
        assert_eq!(camera.distance, MAX_DISTANCE);
    }

    #[test]
    fn a_cube_is_drawn_lit_and_a_camera_inside_it_sees_nothing() {
        // Some five metres away: the cube some twenty pixels wide.
        let mut camera = Camera::START;
        camera.approach(15.0);
        let scene = Scene::new(&camera, VIEW, None);
        let mut image = canvas();
        let mut depth = vec![FAR; 200 * 100];
        let Some(mut target) = Target::new(&mut image, &mut depth, VIEW) else {
            panic!("a view");
        };
        let white = rgb(200, 200, 200);
        scene.cube(&mut target, (TARGET, Vec3::splat(CUBE_HALF)), white);
        let drawn = image
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| **pixel != Pixel::default())
            .count();
        assert!(drawn > 100, "the cube shows ({drawn} pixels)");
        // Its faces turned to the light are lighter than the one turned away.
        let lit: Vec<Pixel> = image
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| **pixel != Pixel::default())
            .copied()
            .collect();
        assert!(
            lit.iter().any(|pixel| pixel != &lit[0]),
            "two shades at least"
        );
        // The camera in a cube: none of its faces. A cube the near plane goes through: cut, and
        // nothing outside the view.
        let mut close = Camera::START;
        close.approach(1000.0);
        let scene = Scene::new(&close, VIEW, None);
        let mut image = canvas();
        let mut depth = vec![FAR; 200 * 100];
        let Some(mut target) = Target::new(&mut image, &mut depth, VIEW) else {
            panic!("a view");
        };
        scene.cube(&mut target, (scene.eye, Vec3::splat(CUBE_HALF)), white);
        assert!(
            depth.iter().all(|value| *value == FAR),
            "inside a cube, nothing"
        );
        let Some(mut target) = Target::new(&mut image, &mut depth, VIEW) else {
            panic!("a view");
        };
        // Its centre just past the reach of its side, the near plane through its corners.
        let ahead =
            scene.eye + (TARGET - scene.eye).normalize() * (CUBE_HALF * SQRT_3 + NEAR * HALF);
        scene.cube(&mut target, (ahead, Vec3::splat(CUBE_HALF)), white);
        for y in 0..140 {
            for x in 0..240 {
                let drawn = image.pixel(x, y) != Some(Pixel::default());
                assert!(!drawn || VIEW.contains((x as f64, y as f64)), "{x}, {y}");
            }
        }
        assert!(
            depth.iter().any(|value| *value != FAR),
            "the faces in front are drawn"
        );
    }

    #[test]
    fn a_click_picks_the_nearer_entity_under_it_and_nothing_beside() {
        let camera = Camera::START;
        let middle = VIEW.middle();
        let ray = ray_through(&camera, VIEW, middle);
        // Through the middle of the view: the target, straight ahead.
        let Some(at_target) = hit(&ray, (TARGET, Vec3::splat(CUBE_HALF))) else {
            panic!("the target is met");
        };
        assert!(near(at_target, START_DISTANCE));
        let nearer = TARGET + (camera.eye() - TARGET).normalize() * 3.0;
        assert!(
            hit(&ray, (nearer, Vec3::splat(CUBE_HALF)))
                .is_some_and(|distance| distance < at_target)
        );
        // A point of the world, placed in the view, is met by the ray through its place.
        let scene = Scene::new(&camera, VIEW, None);
        let aside = Vec3::new(4.0, 1.0, -2.0);
        let Some(place) = scene.screen_of(aside) else {
            panic!("in front");
        };
        assert!(
            hit(
                &ray_through(&camera, VIEW, place),
                (aside, Vec3::splat(CUBE_HALF))
            )
            .is_some()
        );
        assert_eq!(
            hit(
                &ray_through(&camera, VIEW, (12.0, 22.0)),
                (TARGET, Vec3::splat(CUBE_HALF))
            ),
            None
        );
    }

    #[test]
    fn an_axis_is_taken_near_its_line_and_followed_by_the_mouse() {
        let ends = [
            Some([(100.0, 50.0), (8.0, 50.0), (0.0, 50.0)]),
            Some([(50.0, 0.0), (50.0, 92.0), (50.0, 100.0)]),
            None,
        ];
        assert_eq!(axis_under((50.0, 50.0), ends, (90.0, 53.0), 1.0), Some(0));
        assert_eq!(axis_under((50.0, 50.0), ends, (52.0, 10.0), 1.0), Some(1));
        assert_eq!(
            axis_under((50.0, 50.0), ends, (4.0, 52.0), 1.0),
            Some(0),
            "its tip on the other side"
        );
        assert_eq!(
            axis_under((50.0, 50.0), ends, (25.0, 50.0), 1.0),
            None,
            "no shaft on the other side"
        );
        assert_eq!(
            axis_under((50.0, 50.0), ends, (90.0, 60.0), 1.0),
            None,
            "too far"
        );
        assert_eq!(
            axis_under((50.0, 50.0), ends, (110.0, 50.0), 1.0),
            None,
            "past its end"
        );
        // The mouse at the place of a point of the axis gives that point back.
        let camera = Camera::START;
        let scene = Scene::new(&camera, VIEW, None);
        let origin = Vec3::new(1.0, 2.0, -1.0);
        for (axis, step) in AXIS_DIRECTIONS.into_iter().zip([2.0, -1.5, 3.0]) {
            let Some(place) = scene.screen_of(origin + axis * step) else {
                panic!("in front");
            };
            let Some(found) = along_axis(&ray_through(&camera, VIEW, place), origin, axis) else {
                panic!("not along the ray");
            };
            assert!((found - step).abs() < 0.01, "{axis:?}: {found} for {step}");
        }
        let straight = Ray::new(Vec3::ZERO, Vec3::X, f32::INFINITY);
        assert_eq!(
            along_axis(&straight, Vec3::Y, Vec3::X),
            None,
            "along the line"
        );
    }

    /// The pixels of `image` of colour `ink`.
    fn count(image: &Canvas, ink: Pixel) -> usize {
        image
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| **pixel == ink)
            .count()
    }

    /// Whether `image` has a pixel of `ink` within `reach` pixels of `point`.
    fn ink_near(image: &Canvas, ink: Pixel, point: (f64, f64), reach: i64) -> bool {
        let (x, y) = (point.0 as i64, point.1 as i64);
        (x - reach..=x + reach)
            .flat_map(|x| (y - reach..=y + reach).map(move |y| (x, y)))
            .any(|(x, y)| image.pixel(x, y) == Some(ink))
    }

    #[test]
    fn the_handles_wear_a_shaft_and_a_tip_per_axis_in_pure_colours_the_one_lit_in_yellow() {
        // A view as tall as a window's, where a tip is many pixels long.
        let view = Viewport {
            left: 0,
            top: 0,
            width: 1200,
            height: 800,
        };
        let camera = Camera::START;
        let scene = Scene::new(&camera, view, None);
        let chosen = (TARGET, Vec3::splat(CUBE_HALF));
        let draw = |lit| {
            let mut image = Canvas::with_capacity(1200 * 800);
            image.resize(1200, 800);
            let mut depth = vec![FAR; 1200 * 800];
            let Some(mut target) = Target::new(&mut image, &mut depth, view) else {
                panic!("a view");
            };
            scene.handles(&mut target, chosen, lit);
            image
        };
        let image = draw(None);
        for ink in HANDLE_INKS {
            assert!(count(&image, ink) > 0, "each axis in its pure colour");
        }
        assert_eq!(count(&image, HANDLE_LIT), 0);
        // The tip of the arrow x is wider than its shaft; the other side has a tip and no shaft.
        let length = scene.handle_length(chosen);
        let x = Vec3::X;
        let place = |along: f32| {
            let Some(point) = scene.screen_of(TARGET + x * along) else {
                panic!("in front");
            };
            point
        };
        let red = HANDLE_INKS[0];
        assert!(ink_near(
            &image,
            red,
            place(length * (1.0 - HANDLE_TIP / 2.0)),
            1
        ));
        assert!(
            ink_near(&image, red, place(-length * (1.0 - HANDLE_TIP / 2.0)), 1),
            "a tip on the other side"
        );
        assert!(
            !ink_near(&image, red, place(-length * 0.4), 0),
            "no shaft on the other side"
        );
        let lit = draw(Some(0));
        assert_eq!(count(&lit, red), 0, "the axis lit is yellow");
        assert!(count(&lit, HANDLE_LIT) >= count(&image, red));
    }

    #[test]
    fn the_handles_stand_a_share_of_the_view_and_no_farther_than_a_small_entity() {
        let camera = Camera::START;
        let scene = Scene::new(&camera, VIEW, None);
        // The web's: a gizmo of its preferred size, 0.75, scaled by a quarter of three's factor
        // (the distance times 1.9 times the tangent of half the field), its arrow to 0.6.
        let web = |at: Vec3| {
            let factor = scene.in_view(at).length() * 1.9 * tan_f32(FIELD_OF_VIEW * HALF);
            factor * 0.75 / 4.0 * 0.6
        };
        let large = scene.handle_length((TARGET, Vec3::splat(100.0)));
        assert!((large - web(TARGET)).abs() < 1e-4, "{large}");
        let aside = TARGET + Vec3::new(3.0, 0.0, -2.0);
        let off = scene.handle_length((aside, Vec3::splat(100.0)));
        assert!((off - web(aside)).abs() < 1e-4, "off the middle: {off}");
        let half = Vec3::splat(0.01);
        let small = scene.handle_length((TARGET, half));
        assert!(
            (small - HANDLE_REACH * half.length()).abs() < 1e-6,
            "{small}"
        );
    }

    #[test]
    fn the_floor_shows_its_axes_x_and_z_across_it_and_none_standing_up() {
        let mut swarm = match crate::swarm::Swarm::new(0, Some(120)) {
            Ok(swarm) => swarm,
            Err(message) => panic!("{message}"),
        };
        let mut space = Space::new(240 * 140);
        let mut image = canvas();
        let camera = Camera::START;
        let shot = Shot {
            camera: &camera,
            chosen: None,
            towards_light: None,
            handles: false,
            lit: None,
        };
        if let Err(message) = space.draw(&mut image, VIEW, 1.0, &mut swarm, &shot) {
            panic!("{message}");
        }
        let scene = Scene::new(&camera, VIEW, None);
        let lift = Vec3::new(0.0, AXIS_LIFT, 0.0);
        for (_, axis, ink) in FLOOR_AXES {
            // Past where the old axes ended, on both sides of the origin.
            for along in [-4.0, 4.0] {
                if let Some(point) = scene
                    .screen_of(lift + axis * along)
                    .filter(|point| VIEW.contains(*point))
                {
                    assert!(ink_near(&image, ink, point, 1), "{axis:?} at {along}");
                }
            }
        }
        assert_eq!(count(&image, theme::AXIS_Y), 0, "no axis standing up");
        // As thick as the web's: its lines one point, its axes one point and a half (three pixels
        // at two pixels a point).
        assert_eq!(
            (to_pixels(GRID_POINTS, 2.0), to_pixels(AXIS_POINTS, 2.0)),
            (2, 3)
        );
        // At least as far as the web's floor reaches: fifty metres each way.
        let far = [-40.0, 40.0]
            .into_iter()
            .flat_map(|along| FLOOR_AXES.map(|(_, axis, ink)| (lift + axis * along, ink)))
            .filter_map(|(at, ink)| Some((scene.screen_of(at)?, ink)))
            .filter(|(point, _)| VIEW.contains(*point))
            .collect::<Vec<_>>();
        assert!(!far.is_empty(), "a far end of an axis is in the view");
        for (point, ink) in far {
            assert!(ink_near(&image, ink, point, 1), "{point:?}");
        }
    }

    /// How many times each pixel of `view` the runs of `strokes` write, rows packed top to bottom.
    fn writes(
        view: Viewport,
        strokes: &[((ScreenPoint, ScreenPoint), i64)],
        smooth: bool,
    ) -> Vec<u32> {
        let mut writes = vec![0_u32; (view.width * view.height) as usize];
        for (ends, size) in strokes {
            line_runs(
                view,
                (view.top, view.bottom()),
                *ends,
                (*size, smooth),
                |run| {
                    for k in 0..run.count {
                        let (x, y) = if run.across {
                            (run.x + k, run.y)
                        } else {
                            (run.x, run.y + k)
                        };
                        assert!(view.contains((x as f64, y as f64)), "{x}, {y}");
                        writes[((y - view.top) * view.width + x - view.left) as usize] += 1;
                    }
                },
            );
        }
        writes
    }

    #[test]
    fn a_line_writes_each_of_its_pixels_once_as_thick_across_its_length_as_asked() {
        let point = |x: f32, y: f32| ScreenPoint { x, y, depth: 0.5 };
        for (ends, size, thick) in [
            ((point(20.0, 50.5), point(180.0, 50.5)), 2, 2),
            ((point(100.5, 25.0), point(100.5, 115.0)), 3, 3),
            ((point(20.0, 30.0), point(100.0, 110.0)), 2, 3),
            ((point(15.0, 60.0), point(205.0, 75.0)), 2, 2),
            ((point(60.0, 100.0), point(65.0, 30.0)), 1, 1),
            ((point(-500.0, 70.0), point(900.0, 90.0)), 2, 2),
        ] {
            let counted = writes(VIEW, &[(ends, size)], false);
            assert!(counted.iter().all(|count| *count <= 1), "{ends:?}: once");
            assert!(
                writes(VIEW, &[(ends, size)], true)
                    .iter()
                    .all(|count| *count <= 1),
                "{ends:?}: once, smoothed"
            );
            // Every column (or row) it crosses holds a run as thick as the line across its
            // length: the size times its length over its run along.
            let mut runs = 0;
            line_runs(
                VIEW,
                (VIEW.top, VIEW.bottom()),
                ends,
                (size, false),
                |run| {
                    runs += 1;
                    let edge = if run.across {
                        run.x == VIEW.left || run.x + run.count == VIEW.right()
                    } else {
                        run.y == VIEW.top || run.y + run.count == VIEW.bottom()
                    };
                    assert!(run.count == thick || edge, "{ends:?}: {run:?}");
                },
            );
            assert!(runs > 0, "{ends:?}");
        }
        // A point is a square of its size.
        let counted = writes(VIEW, &[((point(50.0, 50.0), point(50.0, 50.0)), 3)], false);
        assert_eq!(counted.iter().sum::<u32>(), 9);
    }

    /// The strokes of the floor seen by `camera` on `view` at `scale`, in the order drawn.
    fn floor_strokes(
        camera: &Camera,
        view: Viewport,
        scale: f64,
    ) -> Vec<((ScreenPoint, ScreenPoint), i64)> {
        let mut strokes = Vec::new();
        Scene::new(camera, view, None).floor(scale, |stroke| {
            strokes.push((stroke.ends, stroke.size));
        });
        strokes
    }

    #[test]
    fn the_floor_walks_only_the_part_the_view_sees_and_writes_a_pixel_about_once() {
        let view = Viewport {
            left: 0,
            top: 0,
            width: 1200,
            height: 800,
        };
        let mut low = Camera::START;
        low.turn(0.3, -0.33);
        let mut corner = Camera::START;
        corner.frame(Vec3::new(45.0, 0.0, 45.0), Vec3::splat(1.0));
        let mut grazing = Camera::START;
        grazing.turn(0.0, -0.36);
        grazing.approach(-6.0);
        for (camera, name) in [
            (Camera::START, "start"),
            (low, "low"),
            (corner, "corner"),
            (grazing, "grazing"),
        ] {
            let scene = Scene::new(&camera, view, None);
            // The part of the floor walked is the part seen: each of its corners in the view.
            let mut seen = [Vec3::ZERO; FLOOR_SEEN_MAX];
            let count = scene.floor_seen(Vec3::ZERO, 50.0, &mut seen);
            assert!(count >= 3, "{name}: some of the floor is seen");
            for corner in &seen[..count] {
                let Some(place) = scene.screen_of(*corner) else {
                    panic!("{name}: {corner:?} in front");
                };
                let inside = place.0 > -1.0
                    && place.1 > -1.0
                    && place.0 < view.width as f64 + 1.0
                    && place.1 < view.height as f64 + 1.0;
                assert!(inside, "{name}: {corner:?} at {place:?}");
            }
            let strokes = floor_strokes(&camera, view, 2.0);
            let counted = writes(view, &strokes, true);
            let total: u32 = counted.iter().sum();
            let distinct = counted.iter().filter(|count| **count > 0).count() as u32;
            let most = counted.iter().copied().max().unwrap_or(0);
            assert!(distinct > 0, "{name}: the floor shows");
            // A pixel is written again where two lines cross, and, far away, where lines of a
            // family stand closer than their thickness: never more than a few times. With every
            // line drawn whole, the far floor of these views is written some two and a half
            // times over, some of its pixels ten times and more.
            assert!(
                total * 10 <= distinct * 17,
                "{name}: {total} written for {distinct}"
            );
            assert!(most <= 6, "{name}: a pixel written {most} times");
        }
    }

    /// The lines of the floor alone, without its axes, seen by `camera` on `view` at `scale`, over
    /// its ground (the sky of the view), and the ground alone.
    fn floor_and_ground(camera: &Camera, view: Viewport, scale: f64) -> (Canvas, Canvas) {
        let pixels = (view.width * view.height) as usize;
        let blank = || {
            let mut image = Canvas::with_capacity(pixels);
            image.resize(view.width as u32, view.height as u32);
            let mut depth = vec![FAR; pixels];
            if let Some(mut target) = Target::new(&mut image, &mut depth, view) {
                target.ground();
            }
            image
        };
        let (mut floor, ground) = (blank(), blank());
        let mut depth = vec![FAR; pixels];
        let Some(mut target) = Target::new(&mut floor, &mut depth, view) else {
            panic!("the view is within the image");
        };
        Scene::new(camera, view, None).floor(scale, |stroke| {
            if stroke.inks.0 == GRID_INK {
                target.floor_line(stroke);
            }
        });
        (floor, ground)
    }

    #[test]
    fn far_away_the_lines_of_the_floor_fade_into_the_ground_with_no_jump_and_no_dash() {
        let view = Viewport {
            left: 0,
            top: 0,
            width: 1200,
            height: 800,
        };
        let mut grazing = Camera::START;
        grazing.turn(0.0, -0.36);
        grazing.approach(-6.0);
        for (camera, name) in [(Camera::START, "start"), (grazing, "grazing")] {
            let (floor, ground) = floor_and_ground(&camera, view, 2.0);
            // How far each row is from the ground under it: the mean over the row of the
            // difference of its pixels from the ground's, summed over the three channels.
            let ink = (view.top..view.bottom())
                .map(|y| {
                    let sum: u32 = (view.left..view.right())
                        .map(|x| {
                            let (drawn, under) = (floor.pixel(x, y), ground.pixel(x, y));
                            let (Some(drawn), Some(under)) = (drawn, under) else {
                                return 0;
                            };
                            (0..3).map(|k| u32::from(drawn[k].abs_diff(under[k]))).sum()
                        })
                        .sum();
                    f64::from(sum) / view.width as f64
                })
                .collect::<Vec<_>>();
            // Far away: from the horizon down to the origin.
            let scene = Scene::new(&camera, view, None);
            let ahead = camera.target() - camera.eye();
            let horizon = Vec3::new(ahead.x, 0.0, ahead.z).normalize() * 1.0e5;
            let Some((_, edge)) = scene.screen_of(camera.eye() + horizon) else {
                panic!("{name}: the horizon is seen");
            };
            let edge = edge.max(0.0) as usize;
            let Some((_, origin)) = scene.screen_of(Vec3::ZERO) else {
                panic!("{name}: the origin is seen");
            };
            let far = &ink[edge..(origin as usize).min(ink.len())];
            // From one band of a point to the next, the floor changes by little: lines drawn
            // whole to where they stop, or in dashes, change it by twice as much and more (and,
            // all drawn, by ten times as much); and where the floor ends far away, the lines have
            // faded into the ground.
            let bands = far
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[first, second]| (first + second) / 2.0)
                .collect::<Vec<_>>();
            let jump = bands
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .fold(0.0, f64::max);
            assert!(
                jump <= 5.0,
                "{name}: a jump of {jump} from a band to the next: {edge} {bands:?}"
            );
            assert!(
                bands.first().is_some_and(|band| *band < 1.0),
                "{name}: {bands:?}"
            );
        }
    }

    #[test]
    fn the_map_of_the_floor_places_its_points_and_its_lines_as_the_projection_does() {
        let view = Viewport {
            left: 30,
            top: 10,
            width: 1200,
            height: 800,
        };
        for (camera, name) in floor_cameras() {
            let scene = Scene::new(&camera, view, None);
            let map = FloorMap::of(&scene);
            for (x, z) in [(0.3, -2.0), (5.0, 7.5), (-40.0, 12.0), (1.0, 1.0)] {
                let at = Vec3::new(x, AXIS_LIFT, z);
                let (Some(seen), Some(mapped)) = (scene.screen_of(at), map.point(at)) else {
                    continue;
                };
                let off = (seen.0 - f64::from(mapped.x)).hypot(seen.1 - f64::from(mapped.y));
                assert!(off < 0.05, "{name}: {at:?} at {seen:?}, mapped {mapped:?}");
                // The space to the line one metre farther across x, measured on the screen
                // through two of its points.
                let Some(next) = map.space_to(Vec3::X, (x, 1.0), (at, at), (mapped, mapped)) else {
                    continue;
                };
                let ends = [-3.0, 3.0].map(|along| {
                    let point = Vec3::new(x + 1.0, AXIS_LIFT, z + along);
                    scene.screen_of(point)
                });
                let (Some(a), Some(b)) = (ends[0], ends[1]) else {
                    continue;
                };
                let (across, down) = (b.0 - a.0, b.1 - a.1);
                let point = (f64::from(mapped.x) - a.0, f64::from(mapped.y) - a.1);
                let distance = (across * point.1 - down * point.0).abs() / across.hypot(down);
                assert!(
                    (f64::from(next.0) - distance).abs() < 0.05 * distance.max(1.0),
                    "{name}: {at:?}: {next:?} for {distance}"
                );
            }
        }
    }

    /// The cameras the floor is tried from: from near the ground, the one at the start, one that
    /// fills the view with the floor, one from far above, and one grazing it.
    fn floor_cameras() -> [(Camera, &'static str); 5] {
        let at = |yaw, pitch, distance| Camera {
            yaw,
            pitch,
            distance,
            target: TARGET,
        };
        [
            (at(0.82, 0.2, 0.6), "near the ground"),
            (Camera::START, "start"),
            (at(0.82, 0.716, 12.0), "floor filling"),
            (at(0.82, 1.2, 150.0), "far above"),
            (at(0.82, 0.03, 30.0), "grazing"),
        ]
    }

    /// The floor is seen from above, for a test, as far ahead as so many heights of the camera
    /// (seen some seven degrees below the horizon and more).
    const SEEN_FROM_ABOVE: f32 = 8.0;

    /// Whether the pixel `drawn` of the floor shows a line over the ground `under`.
    fn inked(drawn: Option<Pixel>, under: Option<Pixel>) -> bool {
        let (Some(drawn), Some(under)) = (drawn, under) else {
            return false;
        };
        (0..3)
            .map(|k| u32::from(drawn[k].abs_diff(under[k])))
            .sum::<u32>()
            >= 6
    }

    #[test]
    fn the_floor_has_no_large_empty_cell_and_no_edge_whatever_the_height_of_the_camera() {
        let view = Viewport {
            left: 0,
            top: 0,
            width: 1200,
            height: 800,
        };
        let scale = 2.0;
        // No stretch of a row of the floor with no line is longer than a cell of the larger
        // size when the smaller lines in it have just faded, crossed aslant: the floor drawn
        // with cells of one size only leaves cells of hundreds of pixels near the ground, and
        // ends in an edge seen from far above.
        let widest = (FLOOR_FADE.0 * scale) as i64 * GRID_MAJOR;
        for (camera, name) in floor_cameras() {
            let (floor, ground) = floor_and_ground(&camera, view, scale);
            let height = (camera.eye().y - AXIS_LIFT).abs();
            let reach = tan_f32(FIELD_OF_VIEW * HALF);
            let mut rows = 0;
            for y in (view.top..view.bottom()).step_by(8) {
                // Only the rows where the floor is seen from above, not near the horizon, where
                // its cells shrink to slivers that no drawing can show without shimmering.
                let up = 1.0 - (y as f32 + HALF) / view.height as f32 * 2.0;
                let ray = camera.rotation().rotate(Vec3::new(0.0, up * reach, -1.0));
                let ahead = (AXIS_LIFT - camera.eye().y) / ray.y;
                if !(ahead > 0.0 && ahead < height * SEEN_FROM_ABOVE) {
                    continue;
                }
                rows += 1;
                // Every point of the floor has a line within half a cell across or down.
                let ink_at = |x: i64, y: i64| inked(floor.pixel(x, y), ground.pixel(x, y));
                for x in (view.left..view.right()).step_by(8) {
                    let near = (-widest / 2..=widest / 2)
                        .any(|step| ink_at(x + step, y) || ink_at(x, y + step));
                    assert!(near, "{name}: no line near {x}, {y}");
                }
            }
            assert!(rows > 0, "{name}: some rows of the floor are near");
        }
    }

    /// How much of a square of `side` pixels at `x`, `y` of the floor `floor` over `ground` is
    /// inked, and the share of the edges of its ink that run another way than most (more than
    /// [`OTHER_WAY`] from the main way, read from the tensor of their structure): near none for
    /// lines all parallel (a hatching), much for lines of two ways crossing.
    fn hatching(floor: &Canvas, ground: &Canvas, (x, y, side): (i64, i64, i64)) -> (f32, f32) {
        let ink = |x: i64, y: i64| -> f32 {
            match (floor.pixel(x, y), ground.pixel(x, y)) {
                (Some(drawn), Some(under)) => (0..3)
                    .map(|k| f32::from(drawn[k]) - f32::from(under[k]))
                    .sum::<f32>()
                    .abs(),
                _ => 0.0,
            }
        };
        let (mut inked, mut xx, mut yy, mut xy) = (0, 0.0_f32, 0.0_f32, 0.0_f32);
        let mut ways = Vec::new();
        for row in y..y + side {
            for column in x..x + side {
                inked += usize::from(inked_at(floor, ground, column, row));
                // Each edge of ink counted once whatever its contrast: a faint line weighs as
                // much as a bright one.
                let gx = ink(column + 1, row) - ink(column - 1, row);
                let gy = ink(column, row + 1) - ink(column, row - 1);
                let length = gx.hypot(gy);
                if length > 0.0 {
                    let (gx, gy) = (gx / length, gy / length);
                    (xx, yy, xy) = (xx + gx * gx, yy + gy * gy, xy + gx * gy);
                    ways.push(gy.atan2(gx));
                }
            }
        }
        let main = (2.0 * xy).atan2(xx - yy) * HALF;
        let apart = |way: f32| {
            let turn = (way - main).rem_euclid(std::f32::consts::PI);
            turn.min(std::f32::consts::PI - turn)
        };
        let other = ways.iter().filter(|way| apart(**way) > OTHER_WAY).count();
        (
            inked as f32 / (side * side) as f32,
            other as f32 / ways.len().max(1) as f32,
        )
    }

    /// An edge of ink turned more than this from the main way of a square runs another way.
    const OTHER_WAY: f32 = std::f32::consts::PI / 6.0;

    fn inked_at(floor: &Canvas, ground: &Canvas, x: i64, y: i64) -> bool {
        inked(floor.pixel(x, y), ground.pixel(x, y))
    }

    #[test]
    fn a_size_of_cells_shows_only_when_its_cells_read_as_cells_both_ways_never_as_a_hatching() {
        // The maintainer's view: the camera high over the floor, looking down aslant, the near
        // floor at the bottom of the view; there a smaller size of cells came in one way only,
        // its lines across crowded on the screen while those along stood apart: a hatching.
        let view = Viewport {
            left: 0,
            top: 0,
            width: 2160,
            height: 1720,
        };
        let scale = 2.0;
        let cameras = [
            (5.6, 0.84, 12.7),
            (0.82, 0.6, 6.0),
            (2.4, 0.45, 9.0),
            (4.0, 1.0, 3.0),
        ];
        let side = (FLOOR_FADE.0 * scale) as i64 * 2;
        for (yaw, pitch, distance) in cameras {
            let camera = Camera {
                yaw,
                pitch,
                distance,
                target: TARGET,
            };
            let (floor, ground) = floor_and_ground(&camera, view, scale);
            let height = (camera.eye().y - AXIS_LIFT).abs();
            let reach = tan_f32(FIELD_OF_VIEW * HALF);
            let mut dense = 0;
            for y in (view.top + 1..view.bottom() - side - 1).step_by(side as usize) {
                // Only where the floor is seen well from above (no farther ahead than half the
                // reach of the other tests), not towards the horizon, where its cells flatten
                // into slivers whose lines across stand closer than those along by nature.
                let up = 1.0 - (y as f32 + HALF) / view.height as f32 * 2.0;
                let ray = camera.rotation().rotate(Vec3::new(0.0, up * reach, -1.0));
                let ahead = (AXIS_LIFT - camera.eye().y) / ray.y;
                if !(ahead > 0.0 && ahead < height * SEEN_FROM_ABOVE * HALF) {
                    continue;
                }
                for x in (view.left + 1..view.right() - side - 1).step_by(side as usize) {
                    let (inked, other) = hatching(&floor, &ground, (x, y, side));
                    // A square of lines one cell of the smallest size shown apart at most is
                    // inked by a sixth at least; its lines must cross: a good share of its
                    // edges run the other way.
                    if inked >= 1.0 / 6.0 {
                        dense += 1;
                        assert!(
                            other >= 0.3,
                            "{yaw}, {pitch}, {distance}: a hatching at {x}, {y} ({inked}, \
                             {other})"
                        );
                    }
                }
            }
            assert!(
                dense > 0,
                "{yaw}, {pitch}, {distance}: some squares are dense"
            );
        }
    }

    #[test]
    fn a_line_of_the_floor_is_smoothed_with_no_steps() {
        let point = |x: f32, y: f32| ScreenPoint { x, y, depth: 0.5 };
        let black = rgb(0, 0, 0);
        let white = rgb(255, 255, 255);
        for (from, to) in [
            (point(20.0, 50.3), point(180.0, 61.7)),
            (point(30.2, 25.0), point(52.9, 115.0)),
        ] {
            let mut image = canvas();
            image.fill(VIEW.left, VIEW.top, VIEW.width, VIEW.height, black);
            let mut depth = vec![FAR; (VIEW.width * VIEW.height) as usize];
            let Some(mut target) = Target::new(&mut image, &mut depth, VIEW) else {
                panic!("the view is within the image");
            };
            target.floor_line(&FloorStroke {
                ends: (from, to),
                size: 2,
                inks: (white, white),
                brighter: Fade::GONE,
                share: 1.0,
                fade: Fade::WHOLE,
                haze: Haze::NONE,
            });
            let across = (to.x - from.x).abs() >= (to.y - from.y).abs();
            let length = (to.x - from.x).hypot(to.y - from.y);
            let span = if across { to.x - from.x } else { to.y - from.y }.abs();
            let thick = 2.0 * length / span;
            // Away from the ends, each column (or row) holds exactly the line's thickness of ink,
            // centred where the line passes: drawn in whole pixels, the middle of the ink jumps
            // by a pixel at each step, half a pixel from the line.
            let (first, last) = if across {
                (from.x as i64 + 3, to.x as i64 - 3)
            } else {
                (from.y as i64 + 3, to.y as i64 - 3)
            };
            for at in first..=last {
                let share = (at as f32 + HALF - if across { from.x } else { from.y }) / span;
                let centre = if across {
                    from.y + (to.y - from.y) * share
                } else {
                    from.x + (to.x - from.x) * share
                };
                let (mut sum, mut moment) = (0.0, 0.0);
                for aside in (centre as i64 - 4)..(centre as i64 + 5) {
                    let (x, y) = if across { (at, aside) } else { (aside, at) };
                    let ink = image
                        .pixel(x, y)
                        .map_or(0.0, |pixel| f32::from(pixel[0]) / 255.0);
                    sum += ink;
                    moment += ink * (aside as f32 + HALF);
                }
                assert!((sum - thick).abs() < 0.05, "{at}: {sum} for {thick}");
                let middle = moment / sum;
                assert!(
                    (middle - centre).abs() < 0.05,
                    "{at}: {middle} for {centre}"
                );
            }
        }
    }

    #[test]
    fn the_lines_of_the_floor_are_discreet_and_the_axes_whole() {
        let view = Viewport {
            left: 0,
            top: 0,
            width: 1200,
            height: 800,
        };
        let pixels = (view.width * view.height) as usize;
        for (camera, name) in floor_cameras() {
            let (_, ground) = floor_and_ground(&camera, view, 2.0);
            let mut floor = Canvas::with_capacity(pixels);
            floor.resize(view.width as u32, view.height as u32);
            let mut depth = vec![FAR; pixels];
            let Some(mut target) = Target::new(&mut floor, &mut depth, view) else {
                panic!("the view is within the image");
            };
            target.ground();
            let mut axes = 0;
            Scene::new(&camera, view, None).floor(2.0, |stroke| {
                if stroke.inks.0 == GRID_INK {
                    target.floor_line(stroke);
                } else {
                    assert_eq!(stroke.share, AXIS_INK_SHARE, "{name}");
                    axes += 1;
                }
            });
            assert!(axes <= FLOOR_AXES.len(), "{name}: {axes} axes");
            // No pixel of a line lays more than its share of the brightest ink over the ground,
            // and the near lines lay all of it.
            let mut most = 0.0_f32;
            for y in view.top..view.bottom() {
                for x in view.left..view.right() {
                    let (Some(drawn), Some(under)) = (floor.pixel(x, y), ground.pixel(x, y)) else {
                        continue;
                    };
                    for k in 0..3 {
                        let under_k = f32::from(under[k]);
                        let room = [GRID_INK[k], GRID_MAJOR_INK[k]]
                            .map(|ink| (f32::from(ink) - under_k).abs())
                            .into_iter()
                            .fold(0.0, f32::max);
                        if room >= 32.0 {
                            let laid = (f32::from(drawn[k]) - under_k).abs() / room;
                            most = most.max(laid);
                        }
                    }
                }
            }
            // Two lines that cross lay their share each, one over the other.
            let crossed = 1.0 - (1.0 - GRID_INK_SHARE) * (1.0 - GRID_INK_SHARE);
            assert!(
                most <= crossed + 0.05 && most >= GRID_INK_SHARE * 0.5,
                "{name}: a line lays {most} of its ink"
            );
        }
    }

    #[test]
    fn the_floor_changes_little_from_one_step_of_the_wheel_to_the_next_from_far_to_near() {
        let view = Viewport {
            left: 0,
            top: 0,
            width: 600,
            height: 400,
        };
        let mut camera = Camera {
            yaw: 0.82,
            pitch: 0.5,
            distance: MAX_DISTANCE,
            target: TARGET,
        };
        // All the ink the floor lays over its ground, summed over the view.
        let ink = |camera: &Camera| {
            let (floor, ground) = floor_and_ground(camera, view, 2.0);
            let mut sum = 0_u64;
            for y in view.top..view.bottom() {
                for x in view.left..view.right() {
                    let (Some(a), Some(b)) = (floor.pixel(x, y), ground.pixel(x, y)) else {
                        continue;
                    };
                    sum += (0..3).map(|k| u64::from(a[k].abs_diff(b[k]))).sum::<u64>();
                }
            }
            sum as f64
        };
        let mut before = ink(&camera);
        let mut changes = Vec::new();
        while camera.distance > MIN_DISTANCE * 1.5 {
            camera.distance /= 1.04;
            let after = ink(&camera);
            changes.push((camera.distance, after / before.max(1.0)));
            before = after;
        }
        // A size of cells that would come in or go out at once, or turn from plain to bright,
        // changes the ink of the floor by a good share from one step to the next.
        let most = changes
            .iter()
            .map(|(_, ratio)| (ratio - 1.0).abs())
            .fold(0.0, f64::max);
        assert!(most < 0.08, "{most}: {changes:?}");
    }

    #[test]
    fn the_view_is_drawn_again_with_no_allocation() {
        let mut swarm = match crate::swarm::Swarm::new(0, Some(120)) {
            Ok(swarm) => swarm,
            Err(message) => panic!("{message}"),
        };
        // Drawn on three threads: the workers count what they allocate themselves.
        let mut space = Space::with_threads(240 * 140, 3);
        let mut image = canvas();
        let mut camera = Camera::START;
        let mut draw = |space: &mut Space, camera: &Camera, image: &mut Canvas| {
            let shot = Shot {
                camera,
                chosen: Some((TARGET, Vec3::splat(CUBE_HALF))),
                towards_light: None,
                handles: true,
                lit: Some(1),
            };
            if let Err(message) = space.draw(image, VIEW, 2.0, &mut swarm, &shot) {
                panic!("{message}");
            }
        };
        draw(&mut space, &camera, &mut image);
        let before = space.bands.worker_allocations;
        let counted = allocation_counter::measure(|| {
            for _ in 0..8 {
                camera.turn(0.4, 0.05);
                draw(&mut space, &camera, &mut image);
            }
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert_eq!(
            space.bands.worker_allocations, before,
            "the threads of the bands allocated"
        );
    }

    #[test]
    fn the_view_drawn_in_bands_on_several_threads_is_the_view_drawn_whole_pixel_for_pixel() {
        // A view whose height is no multiple of its bands, off the corner of its image.
        let view = Viewport {
            left: 7,
            top: 5,
            width: 300,
            height: 211,
        };
        let (width, height) = (320_u32, 230_u32);
        let pixels = (width * height) as usize;
        let mut swarm = match crate::swarm::Swarm::new(0, Some(120)) {
            Ok(swarm) => swarm,
            Err(message) => panic!("{message}"),
        };
        let mut low = Camera::START;
        low.turn(0.3, -0.33);
        let mut above = Camera::START;
        above.turn(-0.8, 0.5);
        let mut spaces = [2, 3, 5].map(|threads| Space::with_threads(pixels, threads));
        for camera in [Camera::START, low, above] {
            let shot = Shot {
                camera: &camera,
                chosen: Some((TARGET, Vec3::splat(CUBE_HALF))),
                towards_light: None,
                handles: true,
                lit: Some(2),
            };
            let blank = || {
                let mut image = Canvas::with_capacity(pixels);
                image.resize(width, height);
                image
            };
            // Drawn whole, at once, on this thread.
            let mut whole = blank();
            let mut depth = vec![FAR; pixels];
            let Some(mut target) = Target::new(&mut whole, &mut depth, view) else {
                panic!("the view is within the image");
            };
            target.ground();
            let scene = Scene::new(&camera, view, None);
            if let Err(message) = sketch(&mut target, &scene, (2.0, &mut swarm, &shot)) {
                panic!("{message}");
            }
            for space in &mut spaces {
                let mut banded = blank();
                if let Err(message) = space.draw(&mut banded, view, 2.0, &mut swarm, &shot) {
                    panic!("{message}");
                }
                assert!(banded.bytes() == whole.bytes(), "{camera:?}");
                // Laid again, the same.
                let mut again = blank();
                space.lay_kept(&mut again);
                assert!(again.bytes() == whole.bytes(), "{camera:?}: laid again");
            }
        }
    }

    #[test]
    fn the_fingerprint_sees_a_change_in_the_view() {
        let mut image = canvas();
        let before = fingerprint(&image, VIEW);
        image.fill(10, 20, 10, 10, RED);
        assert_ne!(fingerprint(&image, VIEW), before);
        image.fill(10, 20, 10, 10, Pixel::default());
        assert_eq!(fingerprint(&image, VIEW), before);
    }
}
