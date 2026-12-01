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
//! and a camera inside a cube sees none of its faces. Nothing is allocated per image: the buffer of
//! depth is reserved once for the largest screen.

use std::f32::consts::TAU;

use t3dd_math::projection::perspective_infinite_reverse;
use t3dd_math::transcendental::{pow_f32, sin_f32, tan_f32};
use t3dd_math::{Aabb, Affine, Mat4, Plane, Quat, Ray, Vec3, Vec4};

use crate::canvas::{Canvas, Pixel};
use crate::swarm::Swarm;
use crate::text::{Style, Text};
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

/// The lines of the floor, every [`GRID_STEP`] metres, from minus this many steps to this many.
const GRID_LINES: i32 = 12;

/// The space between two lines of the floor, in metres.
const GRID_STEP: f32 = 1.0;

/// Every so many lines of the floor, one brighter.
const GRID_MAJOR: i32 = 5;

/// A line of the floor, and a brighter one.
const GRID_INK: Pixel = theme::VIEWPORT_LINE;
const GRID_MAJOR_INK: Pixel = theme::VIEWPORT_LINE_MAJOR;

/// The thickness of a line of the floor, and of an axis, in points.
const GRID_POINTS: f64 = 1.0;
const AXIS_POINTS: f64 = 2.0;

/// The length of an axis drawn at the origin, in metres.
const AXIS_LENGTH: f32 = 3.0;

/// The height of the axes above the floor, in metres: above its lines, never mixed with them.
const AXIS_LIFT: f32 = 0.01;

/// The axes x, y and z, and their colours.
const AXES: [(Vec3, Pixel); 3] = [
    (Vec3::X, theme::AXIS_X),
    (Vec3::Y, theme::AXIS_Y),
    (Vec3::Z, theme::AXIS_Z),
];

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

/// The outline of the entity chosen, and its thickness in points; the length of its axes, in
/// metres, and their thickness in points.
const CHOSEN_INK: Pixel = theme::ACCENT;
const CHOSEN_POINTS: f64 = 2.0;
const CHOSEN_AXIS_LENGTH: f32 = 1.2;
const CHOSEN_AXIS_POINTS: f64 = 3.0;

/// The axes in the bottom left corner of the view, which turn with the camera: their length and
/// their distance to the corner, in points; their thickness, in points.
const CORNER_MARGIN_POINTS: f64 = 20.0;
const CORNER_LINE_POINTS: f64 = 2.0;

/// The letters of the axes x, y and z.
const AXIS_LETTERS: [&str; 3] = ["X", "Y", "Z"];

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

    /// The transform from the world to its view: it looks along minus z, y up.
    pub(crate) fn view(&self) -> Affine {
        Affine::from_scale_rotation_translation(Vec3::ONE, self.rotation(), self.eye()).inverse()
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

    fn bottom(&self) -> i64 {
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

/// The point `point` of the view through `projection`, onto `viewport`: `None` when it is not in
/// front of the eye. `t3dd_math` gives the product of two matrices: the point is the first column
/// of the second.
pub(crate) fn project(projection: &Mat4, viewport: Viewport, point: Vec3) -> Option<ScreenPoint> {
    let column = Mat4::from_cols(
        Vec4::new(point.x, point.y, point.z, 1.0),
        Vec4::ZERO,
        Vec4::ZERO,
        Vec4::ZERO,
    );
    let clip = projection.mul_mat4(column).x_axis;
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

/// The part of the convex `polygon` on the inner side of `plane`, into `out`: its count of
/// vertices, 0 when nothing is left. A polygon of four at most.
pub(crate) fn cut(plane: &Plane, polygon: &[Vec3], out: &mut [Vec3; CUT_MAX]) -> usize {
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

/// `color`, its light scaled by `factor`.
fn shaded(color: Pixel, factor: f32) -> Pixel {
    let [blue, green, red, alpha] = color;
    let scale = |channel: u8| (f32::from(channel) * factor).min(f32::from(u8::MAX)) as u8;
    [scale(blue), scale(green), scale(red), alpha]
}

/// What the view draws into: the image, and the depth of each pixel of the view.
pub(crate) struct Target<'a> {
    canvas: &'a mut Canvas,
    /// The depth of each pixel of the viewport, rows packed top to bottom.
    depth: &'a mut [f32],
    viewport: Viewport,
}

impl<'a> Target<'a> {
    /// A target of the `viewport` of `canvas`; `depth` holds a value per pixel of the viewport,
    /// set to [`FAR`] here. `None` when the viewport is empty or not wholly in the image.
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
        let depth = &mut depth[..pixels];
        depth.fill(FAR);
        Some(Self {
            canvas,
            depth,
            viewport,
        })
    }

    /// A square of `size` pixels around the pixel `x`, `y`, at `depth`, where nothing nearer is
    /// drawn already.
    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64) {
        let viewport = self.viewport;
        let (left, top) = (x - size / 2, y - size / 2);
        let first = left.max(viewport.left);
        let width = (left + size).min(viewport.right()) - first;
        for row in top.max(viewport.top)..(top + size).min(viewport.bottom()) {
            let Some((start, pixels)) = self.canvas.span_mut(row, first, width) else {
                continue;
            };
            let depth_row = ((row - viewport.top) * viewport.width) as usize;
            for (column, pixel) in (start..).zip(pixels.iter_mut()) {
                let at = depth_row + (column - viewport.left) as usize;
                if depth >= self.depth[at] {
                    self.depth[at] = depth;
                    *pixel = color;
                }
            }
        }
    }

    /// The segment from `from` to `to`, `size` pixels thick, cut at the edges of the view.
    fn line(&mut self, from: ScreenPoint, to: ScreenPoint, color: Pixel, size: i64) {
        let Some((from, to)) = cut_to_viewport(self.viewport, from, to) else {
            return;
        };
        let steps = (to.x - from.x)
            .abs()
            .max((to.y - from.y).abs())
            .ceil()
            .max(1.0);
        let count = steps as i64;
        for step in 0..=count {
            let point = from.towards(to, step as f32 / steps);
            self.plot(
                point.x.floor() as i64,
                point.y.floor() as i64,
                point.depth,
                color,
                size,
            );
        }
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
        let viewport = self.viewport;
        let lowest = a.y.min(b.y).min(c.y);
        let highest = a.y.max(b.y).max(c.y);
        let first_row = ((lowest - HALF).ceil() as i64).max(viewport.top);
        let last_row = ((highest - HALF).floor() as i64).min(viewport.bottom() - 1);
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
            let first = ((from - HALF).ceil() as i64).max(viewport.left);
            let last = ((to - HALF).floor() as i64).min(viewport.right() - 1);
            if first > last {
                continue;
            }
            let Some(pixels) = self.canvas.row_mut(row) else {
                continue;
            };
            let depth_row = ((row - viewport.top) * viewport.width) as usize;
            let mut depth = a.depth
                + depth_across * (first as f32 + HALF - a.x)
                + depth_down * (centre_y - a.y);
            for column in first..=last {
                let at = depth_row + (column - viewport.left) as usize;
                if depth > self.depth[at] {
                    self.depth[at] = depth;
                    pixels[column as usize] = color;
                }
                depth += depth_across;
            }
        }
    }
}

/// What every drawing of one image shares: the camera's view and projection, where the eye is, the
/// corners of a cube seen from it, and the light of each face.
pub(crate) struct Scene {
    projection: Mat4,
    view: Affine,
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
        let view = camera.view();
        let light = towards_light.unwrap_or(LIGHT_TOWARDS.normalize());
        Self {
            projection: perspective_infinite_reverse(FIELD_OF_VIEW, aspect, NEAR),
            view,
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

    /// The segment of the world from `from` to `to`, `size` pixels thick: cut at the near plane,
    /// projected, cut at the edges of the view; over everything when `on_top`.
    fn segment(
        &self,
        target: &mut Target<'_>,
        (from, to): (Vec3, Vec3),
        color: Pixel,
        size: i64,
        on_top: bool,
    ) {
        let Some((from, to)) = cut_segment(&near_plane(), self.in_view(from), self.in_view(to))
        else {
            return;
        };
        if let (Some(mut from), Some(mut to)) = (
            project(&self.projection, self.viewport, from),
            project(&self.projection, self.viewport, to),
        ) {
            if on_top {
                from.depth = ON_TOP;
                to.depth = ON_TOP;
            }
            target.line(from, to, color, size);
        }
    }

    /// The outline of the cube of the entity chosen, at `at`, and its three axes, over
    /// everything.
    fn chosen(&self, target: &mut Target<'_>, (at, half): (Vec3, Vec3), scale: f64) {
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
        let size = to_pixels(CHOSEN_AXIS_POINTS, scale);
        for (axis, ink) in AXES {
            self.segment(
                target,
                (at, at + axis * CHOSEN_AXIS_LENGTH),
                ink,
                size,
                true,
            );
        }
    }

    /// The tripod of the axes in the bottom right corner of the view (§5.7), turned as the camera
    /// sees them: an arm and a ball per axis, its letter on the ball; `readout` on its left.
    fn tripod(&self, target: &mut Target<'_>, text: &Text, scale: f64, readout: &str) {
        let half = to_pixels(theme::TRIPOD_HALF, scale) as f32;
        let arm = to_pixels(theme::TRIPOD_ARM, scale) as f32;
        let ball = to_pixels(theme::TRIPOD_BALL, scale);
        let margin = to_pixels(CORNER_MARGIN_POINTS, scale) as f32;
        let origin = ScreenPoint {
            x: self.viewport.right() as f32 - margin - half,
            y: self.viewport.bottom() as f32 - margin - half,
            depth: ON_TOP,
        };
        let line = to_pixels(CORNER_LINE_POINTS, scale);
        for ((axis, ink), letter) in AXES.into_iter().zip(AXIS_LETTERS) {
            let seen = self.view.transform_vector(axis.to_aligned()).store();
            let end = ScreenPoint {
                x: origin.x + seen.x * arm,
                y: origin.y - seen.y * arm,
                depth: ON_TOP,
            };
            target.line(origin, end, ink, line);
            target.plot(end.x as i64, end.y as i64, ON_TOP, ink, ball * 2);
            let width = text.width(Style::Mini, letter);
            let at = (
                end.x as i64 - width / 2 + ball,
                end.y as i64 - text.line_height(Style::Mini) / 2 + ball,
            );
            if self.viewport.contains((at.0 as f64, at.1 as f64)) {
                text.draw(
                    target.canvas,
                    at,
                    Style::Mini,
                    theme::ACCENT_CONTENT,
                    letter,
                );
            }
        }
        let bottom = self.viewport.bottom() - to_pixels(CORNER_MARGIN_POINTS, scale) / 2;
        let right = (origin.x - half) as i64;
        let top = bottom - text.line_height(Style::Readout);
        if top > self.viewport.top {
            text.draw_right(
                target.canvas,
                (right, top),
                Style::Readout,
                theme::TEXT,
                readout,
            );
        }
    }

    /// Where the entity chosen at `at` is in the view, and the ends of its three axes, as
    /// [`axis_under`] takes them; `None` when it is behind the eye.
    pub(crate) fn axis_handles(&self, at: Vec3) -> Option<AxisHandles> {
        let centre = self.screen_of(at)?;
        let ends = AXIS_DIRECTIONS.map(|axis| self.screen_of(at + axis * CHOSEN_AXIS_LENGTH));
        Some((centre, ends))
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
    pub(crate) fn cube(&self, target: &mut Target<'_>, (at, half): (Vec3, Vec3), tint: Pixel) {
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
    fn dot(&self, target: &mut Target<'_>, at: Vec3, tint: Pixel, size: i64) {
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

/// Where an entity is in the view, in pixels, and the ends of its three axes (`None` behind the
/// eye).
pub(crate) type AxisHandles = ((f64, f64), [Option<(f64, f64)>; 3]);

/// The three axes of the world, x, y and z: those an entity is moved along.
pub(crate) const AXIS_DIRECTIONS: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

/// How near an axis of the entity chosen the mouse must be pressed to take it, in points.
const GRAB_POINTS: f64 = 6.0;

/// Below this, a ray runs along an axis: no point of the axis is nearer it than another.
const PARALLEL: f32 = 1.0e-6;

/// The axis of the entity chosen under `point`, in pixels, if any: `centre` is where the entity is
/// in the view, `ends` where the ends of its three axes are (`None` behind the eye); the nearest
/// axis within [`GRAB_POINTS`] at `scale`.
pub(crate) fn axis_under(
    centre: (f64, f64),
    ends: [Option<(f64, f64)>; 3],
    point: (f64, f64),
    scale: f64,
) -> Option<usize> {
    let grab = GRAB_POINTS * scale;
    let mut nearest: Option<(f64, usize)> = None;
    for (axis, end) in ends.into_iter().enumerate() {
        let Some(end) = end else {
            continue;
        };
        let distance = distance_to_segment(point, centre, end);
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
/// size), the direction towards the sun, the text and the readout of the camera.
pub(crate) struct Shot<'a> {
    pub(crate) camera: &'a Camera,
    pub(crate) chosen: Option<(Vec3, Vec3)>,
    pub(crate) towards_light: Option<Vec3>,
    pub(crate) text: &'a Text,
    pub(crate) readout: &'a str,
}

/// The view in space: the buffer of depth, reserved once for the largest screen.
pub(crate) struct Space {
    depth: Vec<f32>,
}

impl Space {
    /// A view whose buffer of depth holds `largest_pixels` pixels. Off the image.
    pub(crate) fn new(largest_pixels: usize) -> Self {
        Self {
            depth: Vec::with_capacity(largest_pixels),
        }
    }

    /// Draws the world of `swarm` into the `viewport` of `canvas`, `scale` pixels to the point:
    /// the sky, the grid, the axes, every entity shown that has a shape as a box (a dot past
    /// [`CUBES_AT_MOST`]), the entity chosen outlined with its axes, the tripod of the axes and
    /// the readout of the camera. No allocation: the buffer of depth is within its storage.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        viewport: Viewport,
        scale: f64,
        swarm: &mut Swarm,
        shot: &Shot<'_>,
    ) -> Result<(), String> {
        let pixels = usize::try_from(viewport.width.max(0) * viewport.height.max(0)).unwrap_or(0);
        // Within the storage reserved for the largest screen: no allocation.
        if self.depth.len() < pixels {
            self.depth.resize(pixels, FAR);
        }
        sky(canvas, viewport);
        let scene = Scene::new(shot.camera, viewport, shot.towards_light);
        let Some(mut target) = Target::new(canvas, &mut self.depth, viewport) else {
            return Ok(());
        };
        let extent = GRID_LINES as f32 * GRID_STEP;
        let size = to_pixels(GRID_POINTS, scale);
        for line in -GRID_LINES..=GRID_LINES {
            let along = line as f32 * GRID_STEP;
            let ink = if line % GRID_MAJOR == 0 {
                GRID_MAJOR_INK
            } else {
                GRID_INK
            };
            for edge in [
                (
                    Vec3::new(along, AXIS_LIFT, -extent),
                    Vec3::new(along, AXIS_LIFT, extent),
                ),
                (
                    Vec3::new(-extent, AXIS_LIFT, along),
                    Vec3::new(extent, AXIS_LIFT, along),
                ),
            ] {
                scene.segment(&mut target, edge, ink, size, false);
            }
        }
        let origin = Vec3::new(0.0, AXIS_LIFT * 2.0, 0.0);
        let size = to_pixels(AXIS_POINTS, scale);
        for (axis, ink) in AXES {
            scene.segment(
                &mut target,
                (origin, origin + axis * AXIS_LENGTH),
                ink,
                size,
                false,
            );
        }
        let as_dots = swarm.entities() > CUBES_AT_MOST;
        let dot = to_pixels(DOT_ENTITY_POINTS, scale);
        swarm.visit(|_, seen| {
            if !seen.shown || !seen.kind.has_shape() {
                return;
            }
            if as_dots {
                scene.dot(&mut target, seen.at, seen.tint.pixel(), dot);
            } else {
                scene.cube(&mut target, (seen.at, seen.half), seen.tint.pixel());
            }
        })?;
        if let Some(chosen) = shot.chosen {
            scene.chosen(&mut target, chosen, scale);
        }
        scene.tripod(&mut target, shot.text, scale, shot.readout);
        Ok(())
    }
}

/// Paints the sky of the view: a gradient from its top to its horizon, row by row.
fn sky(canvas: &mut Canvas, viewport: Viewport) {
    let height = viewport.height.max(1);
    for row in 0..viewport.height {
        let share = (row * i64::from(u8::MAX) / height).clamp(0, i64::from(u8::MAX));
        let color = crate::canvas::mix(theme::SKY_TOP, theme::SKY_HORIZON, share as u8);
        canvas.fill(viewport.left, viewport.top + row, viewport.width, 1, color);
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
        let ends = [Some((100.0, 50.0)), Some((50.0, 0.0)), None];
        assert_eq!(axis_under((50.0, 50.0), ends, (90.0, 53.0), 1.0), Some(0));
        assert_eq!(axis_under((50.0, 50.0), ends, (52.0, 10.0), 1.0), Some(1));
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
