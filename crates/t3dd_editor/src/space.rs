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
use t3dd_math::transcendental::{atan_f32, pow_f32, sin_cos_f32, sin_f32, tan_f32};
use t3dd_math::{Aabb, Affine, Mat4, Plane, Quat, Ray, Vec3, Vec4};
use t3dd_renderer::{GridLines, HelperBatch, HelperDepth, HelperItem, HelperKind};

use crate::bands::Bands;
use crate::numbers::{AXES, BACK, HALF, RGB_CHANNELS, SPAN_ENDS, TWICE_F32, TWICE_F64};
use crate::pose::{PoseWay, Solid};
use crate::swarm::Swarm;
use crate::theme;
use crate::ui::Rect;
use crate::view::in_world;
use t3dd_controls::canvas::{CHANNELS, Canvas, Pixel};
use t3dd_controls::numbers::centred_in;

/// The vertical field of view of the camera, in radians: the one the bar of the view starts on.
pub(crate) fn field_of_view() -> f32 {
    theme::chart().field_of_view_degrees.to_radians() as f32
}

/// The distance of the near plane, in metres: what is nearer is cut.
fn near() -> f32 {
    theme::chart().view_near as f32
}

/// The point the camera turns around and looks at, in metres: the middle of the box of the
/// world, a little above the floor.
fn start_target() -> Vec3 {
    Vec3::new(
        theme::chart().camera_target.0 as f32,
        theme::chart().camera_target.1 as f32,
        theme::chart().camera_target.2 as f32,
    )
}

/// The camera at the start: its turn around the vertical axis, its height as an angle above the
/// floor (both in radians), and its distance to the target, in metres.
fn start_yaw() -> f32 {
    theme::chart().camera_start.0 as f32
}
fn start_pitch() -> f32 {
    theme::chart().camera_start.1 as f32
}
fn start_distance() -> f32 {
    theme::chart().camera_start.2 as f32
}

/// The highest and lowest the camera goes, in radians: never straight above nor below, where its
/// turn around the vertical axis would have no meaning.
fn max_pitch() -> f32 {
    theme::chart().camera_pitch_most as f32
}
/// The lowest the camera goes ([`max_pitch`], under the floor).
fn min_pitch() -> f32 {
    -max_pitch()
}

/// The nearest and farthest the camera goes from its target, in metres.
fn min_distance() -> f32 {
    theme::chart().camera_distances.0 as f32
}
fn max_distance() -> f32 {
    theme::chart().camera_distances.1 as f32
}

/// The speed of the camera at the start, in metres a second: that of a flight and of a walk, the
/// default of `editor.navigation.fly_speed`; the editor gives the camera the setting's value at
/// the opening.
const START_SPEED: f32 = crate::settings::NavigationSettings::FLY_SPEED_DEFAULT as f32;

/// The factor of the distance at one step closer (a key, or a line of the wheel).
fn zoom_factor() -> f32 {
    theme::chart().camera_zoom_factor as f32
}

/// Each size of cells of the floor so many times the one before, the smallest the step of the grid
/// chosen in the bar of the view; how many sizes.
fn grid_major() -> i64 {
    theme::chart().floor_major as i64
}
/// The most sizes of cells of the floor its setting allows (`editor.chart.floor_sizes`): the room
/// of the steps of a floor.
const GRID_SIZES_MOST: usize = *crate::settings::ChartValues::FLOOR_SIZES_RANGE.end() as usize;

fn grid_sizes() -> u32 {
    theme::chart().floor_sizes
}

/// How the floor fades towards the horizon, in heights of the camera, and the least height counted.
fn floor_far() -> (f64, f64) {
    theme::chart().floor_far
}
fn floor_far_least() -> f64 {
    theme::chart().floor_far_least
}

/// The share of their ink the lines of the floor lay, at most.
fn grid_ink_share() -> f32 {
    theme::chart().floor_ink_share as f32
}
/// Fixed (math): the axes lay their ink whole.
const AXIS_INK_SHARE: f32 = 1.0;

/// A line of the floor, and a brighter one.
fn grid_ink() -> Pixel {
    theme::chart().viewport_line
}
fn grid_major_ink() -> Pixel {
    theme::chart().viewport_line_major
}

/// The thickness of a line of the floor, and of an axis of the floor, in points.
fn grid_points() -> f64 {
    theme::chart().floor_line_points
}
fn axis_points() -> f64 {
    theme::chart().floor_axis_points
}

/// The space on the screen between two lines of a size of cells, in points, from which it shows
/// whole, and at which it has faded into the ground.
fn floor_fade() -> (f64, f64) {
    theme::chart().floor_fade
}

/// Fixed (math): the factors of a smooth step, `t * t * (3 - 2 t)`.
const SMOOTH_STEP: (f32, f32) = (3.0, 2.0);

/// The opacity taken off every line of the floor: a line fainter than this lays nothing, and one
/// that fades goes to nothing without a step.
fn grid_faintest() -> f32 {
    theme::chart().floor_faintest as f32
}

/// The softness of the lines of the floor, in pixels: the width of the box each line is spread by
/// on the screen, over the pixel ([`Cover`]).
fn grid_softness() -> f32 {
    theme::chart().floor_line_softness as f32
}
/// Fixed (math): the least softness reckoned with, standing for none: the kernel of a line is
/// added up with a division by the softness; spread by a box of a 64th of a pixel, a line covers
/// a share of a pixel within a 500th of what a box of a pixel alone gives (only within a 128th
/// of a pixel of the corners of that box), less than the 256th an opacity is laid in.
const SOFTNESS_LEAST: f32 = 1.0 / 64.0;

/// Whether the lines of the floor that fade leave their average tint over it.
fn grid_average_tint() -> bool {
    theme::chart().floor_average_tint
}

/// The height of the lines of the floor above the ground, in metres.
fn axis_lift() -> f32 {
    theme::chart().floor_lift as f32
}

/// The axes of the floor and their colours, as the web editor draws them: two lines across the
/// whole floor through the origin, none standing up. Each is the line at zero of a way of the
/// lines of the floor (across x, then across z): the direction it runs along, and its colour.
fn floor_axes() -> [(Vec3, Pixel); SPAN_ENDS] {
    [
        (Vec3::Z, theme::chart().axis_z),
        (Vec3::X, theme::chart().axis_x),
    ]
}

/// Fixed (format): a row of the floor is laid in pieces of so many columns: what the floor shows at
/// the two edges of a piece (what a pixel spans there, how much each size of cells shows, how far
/// it has faded) says which sizes it can show, and goes evenly from one edge to the other.
const FLOOR_PIECE: i64 = 512;

/// Fixed (format): the edges a row of the floor reads past one a whole piece: the first, at the
/// left of what is drawn, and the last, of the piece the right of what is drawn cuts.
const FLOOR_EDGES_PAST_PIECES: usize = 2;

/// The most samples the floor reads at the edges of its pieces over `rows` rows `width` columns
/// wide: each row, an edge a whole piece and [`FLOOR_EDGES_PAST_PIECES`] more.
pub(crate) fn floor_samples_most(rows: usize, width: usize) -> usize {
    rows * (width / FLOOR_PIECE as usize + FLOOR_EDGES_PAST_PIECES)
}

/// Fixed (math): how much what a pixel spans on the floor may stray inside a piece from what it
/// spans at its edges: the bounds read there are widened by it.
const FOOT_MARGIN: f32 = 1.25;

/// Fixed (format): the columns of a line of the floor along a row laid alike, its fades read once
/// for them, counted from the first it reaches.
const FLOOR_GROUP: i64 = 16;

/// Fixed (format): an opacity laid in whole numbers, in 256ths (a shift of 8 bits).
const LAY_SHIFT: u32 = 8;
const LAY_ONE: f32 = (1 << LAY_SHIFT) as f32;

/// Fixed (format): the bytes of a pixel taken two at a time, a byte at the bottom of each half of
/// a word (the first and third, then shifted a byte, the second and fourth).
const PAIRS: u32 = 0x00ff_00ff;
/// Fixed (format): a byte, the shift from one of the pair to the other.
const PAIR_SHIFT: u32 = 8;

/// The floor drawn pixel by pixel, as a grid is drawn without fault today: for each pixel of the
/// view where the floor is seen, the point of the floor it shows and how much of the floor it spans
/// (its footprint: how that point changes from one pixel to the next, across and down). A line
/// covers the pixels within its width on the screen, fixed in pixels (a pixel at least: a thinner
/// one is widened and paled as much, its ink kept), each by the share of it it covers, spread by a
/// soft kernel ([`Cover`]): smooth at every distance, never in steps, steady as it moves. A
/// line fades to nothing without a step ([`grid_faintest()`]), and the lines of a size that fade
/// leave their average tint over the floor ([`FloorGrid::tint`]), so that the floor keeps its light
/// as they go. A size of cells shows where its cells span [`floor_fade()`] on the
/// screen by the larger side of the footprint, both ways at once: it never shows one way alone,
/// a hatching; it fades smoothly below, and the sizes, each ten times the one before, melt into
/// one another by the same footprint. A line of a larger size is brighter while the smaller show
/// between its lines. The whole floor fades towards the horizon, by the distance ahead of the eye
/// ([`floor_far()`]); the axes x and z are lines of their own colour, faded only towards the horizon.
/// Laid over what is drawn no nearer than the floor: over the ground and a plane lying on the
/// floor, under the entities.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FloorGrid {
    /// From a pixel to the floor, as factors of the pixel's column, of its row and a constant: its
    /// x times a weight, its z times the weight, the weight (the rows of the inverse of the map of
    /// the floor onto the screen). The distance ahead of the eye is `ahead` over the weight: the
    /// floor is before the eye where it is positive.
    x_of: Vec3,
    z_of: Vec3,
    weight_of: Vec3,
    ahead: f32,
    /// The depth of the floor one metre ahead of the eye: the depth is that over the distance.
    depth_at_one: f32,
    /// The distances ahead at which the floor starts to fade, and at which it is gone.
    haze: (f32, f32),
    /// The share of a pixel a line and an axis cover (their width on the screen in pixels, a pixel
    /// at least, spread by the softness of the lines), and the share of their ink they lay (a line
    /// thinner than a pixel paled as much as it was widened).
    covers: [Cover; SPAN_ENDS],
    shares: (f32, f32),
    /// The space on the screen between two lines of a size from which it shows whole, and at which
    /// it is gone, in pixels.
    fade: (f32, f32),
    /// The space between two lines of each size, in metres: the finest the step of the grid; the
    /// sizes laid, the first `sizes` of them (`editor.chart.floor_sizes`).
    steps: [f32; GRID_SIZES_MOST],
    sizes: usize,
    /// What the chart of the editor gives the floor, read once an image: the opacity taken off
    /// every line, and for a line and an axis what stretches what is left back to their whole
    /// opacity (their share over that share less the faint), whether the faded lines leave their
    /// tint, the lines of a size per line of the next, the inks of a line and of a major line, the
    /// axes of the floor and their inks.
    faintest: f32,
    per_faint: [f32; SPAN_ENDS],
    tinted: bool,
    major: i64,
    inks: (Pixel, Pixel),
    axes: [(Vec3, Pixel); SPAN_ENDS],
    /// The rows of the view, the first and the one past the end.
    rows: (i64, i64),
}

/// Where a pixel lies on the floor: its x and z in metres, and one over its weight (the distance
/// ahead of the eye is `ahead` times it).
#[derive(Debug, Clone, Copy)]
struct OnFloor {
    x: f32,
    z: f32,
    inverse: f32,
}

/// A row of the view on the floor: the x of the floor times the weight, its z times the weight and
/// the weight, each affine along the row (its change a column, and its value at column zero).
#[derive(Debug, Clone, Copy)]
struct FloorRow {
    x: (f32, f32),
    z: (f32, f32),
    weight: (f32, f32),
}

impl FloorRow {
    /// Where the column `column` (in pixels of the image) lies on the floor.
    fn on_floor(&self, column: f32) -> OnFloor {
        let inverse = 1.0 / (self.weight.0 * column + self.weight.1);
        OnFloor {
            x: (self.x.0 * column + self.x.1) * inverse,
            z: (self.z.0 * column + self.z.1) * inverse,
            inverse,
        }
    }
}

/// What a line of the floor lays over a group of the pixels of its run: its ink (blue, green, red,
/// the opacity of the pixel whole) as two pairs of channels, a byte in each half of a word, and its
/// opacity before the share of a pixel it covers.
#[derive(Debug, Clone, Copy)]
struct Paint {
    ink: (u32, u32),
    opacity: f32,
}

/// What the floor shows at a column of a row: its place on each way (x, z, in metres) and its
/// depth, what a pixel spans across each way (and the pixels a metre spans), how much each size of
/// cells shows by the larger of the two ways, and how far the floor has faded towards the horizon.
/// Read at the edges of a piece
/// of a row; between, each goes evenly from one to the other (the place exactly, for a camera that
/// does not lean: its rows are level on the floor, at one depth).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FloorSample {
    places: [f32; SPAN_ENDS],
    depth: f32,
    spreads: [f32; SPAN_ENDS],
    shows: [f32; GRID_SIZES_MOST],
    haze: f32,
}

/// A line of the floor laid along a row: its place across its way in metres, the share of a pixel
/// it covers, how it looks at the two edges of its piece, and what stretches its opacity once the
/// faint is taken off ([`FloorGrid::paint`]).
#[derive(Debug, Clone, Copy)]
struct FloorLine {
    at: f32,
    cover: Cover,
    looks: [Look; SPAN_ENDS],
    per_faint: f32,
}

/// A piece of a row of the floor being laid: its pixels and their depths, from its first column
/// (in the image) to the one past its end, its length in columns and one over it, and the depth of
/// the floor at its left edge and its change a column (it goes evenly along a row).
struct FloorPiece<'p> {
    pixels: &'p mut [Pixel],
    depths: &'p [f32],
    from: i64,
    length: f32,
    per_length: f32,
    depth: (f32, f32),
}

/// How a line of the floor looks somewhere: its ink (blue, green, red) and its opacity.
#[derive(Debug, Clone, Copy, Default)]
struct Look {
    ink: [f32; RGB_CHANNELS],
    opacity: f32,
}

/// Whether a line of the floor is a line of the grid, of the largest size it is a line of, or an
/// axis, of its ink.
#[derive(Debug, Clone, Copy)]
enum LineKind {
    Grid { size: usize },
    Axis(Pixel),
}

/// The average tint the faded lines of the floor leave somewhere: its ink times its opacity (blue,
/// green, red), and its opacity, laid over the ground as one.
#[derive(Debug, Clone, Copy, Default)]
struct Tint {
    laid: [f32; RGB_CHANNELS],
    opacity: f32,
}

/// The share of a pixel a line of the floor covers, by how far the middle of the pixel is from the
/// middle of the line, across it: the line, a band `width` pixels wide (a pixel at least), seen
/// through the pixel spread by a box `softness` pixels wide (a box of a pixel alone at none; at
/// one, a triangle two pixels wide). Whatever the softness, the shares of the pixels across a line
/// add up to its width (a box of a pixel spread by any other box sums to one over the pixels,
/// wherever it lies), centred where it passes for a whole width or a softness of one. Reckoned in
/// closed form, a few products and no table, so that the pixels of a line are laid in lanes.
#[derive(Debug, Clone, Copy)]
struct Cover {
    /// The width of the line, in pixels, and half of it.
    width: f32,
    half_width: f32,
    /// How far from its middle it reaches, in pixels: past that, it covers nothing.
    reach: f32,
    /// The kernel, a box of a pixel spread by the box of the softness: naught past `kernel` of its
    /// middle, flat within `flat`; one over twice the softness, by which what it adds up to is
    /// read from squares of ramps.
    kernel: f32,
    flat: f32,
    per: f32,
    /// Whether the line is narrower than its kernel: the kernel over a pixel reaches past its
    /// far edge too.
    thin: bool,
}

impl Cover {
    /// The cover of a line `width` pixels wide (a pixel at least), spread by `softness` pixels.
    fn of(width: f32, softness: f32) -> Self {
        let softness = softness.max(SOFTNESS_LEAST);
        let kernel = (1.0 + softness) * HALF;
        Self {
            width,
            half_width: width * HALF,
            reach: width * HALF + kernel,
            kernel,
            flat: (1.0 - softness).abs() * HALF,
            per: HALF / softness,
            thin: width * HALF < kernel,
        }
    }

    /// The share of a pixel whose middle is `off` pixels from the middle of the line, from 0 to 1:
    /// the whole, less what the kernel leaves past each edge of the line. Each edge is read from
    /// its own distance, within the kernel alone: the share of a wide line is whole at its core,
    /// no greater numbers rounded.
    fn share(&self, off: f32) -> f32 {
        let square = |x: f32| {
            let x = x.max(0.0);
            x * x
        };
        let (kernel, flat) = (self.kernel, self.flat);
        // What the kernel adds up to, from its start to `x` from its middle: naught before it,
        // whole past it (bounded by a least and a most, no check of the bounds in the lanes).
        // Within the kernel, its first ramp is never below naught and its last never above.
        let below = |x: f32| {
            let x = x.max(-kernel).min(kernel);
            let first = x + kernel;
            (first * first - square(x + flat) - square(x - flat)) * self.per
        };
        // The far edge reaches a pixel only of a line narrower than the kernel: read for it alone
        // (the same for every pixel of a line, the choice is made once for its pixels). Past
        // the reach a share may round a hair below naught, which lays nothing.
        let far = if self.thin {
            below(-off - self.half_width)
        } else {
            0.0
        };
        1.0 - far - below(off - self.half_width)
    }
}

impl FloorGrid {
    /// Whether the faded lines leave their tint on the ground: the samples of the floor are then
    /// kept from the ground to the lines.
    pub(crate) fn tinted(&self) -> bool {
        self.tinted
    }

    /// The rows it lies over, the first and the one past the end, in pixels.
    pub(crate) fn rows(&self) -> (f32, f32) {
        (self.rows.0 as f32, self.rows.1 as f32)
    }

    /// How much of the floor across x and across z the pixel at `at` spans, in metres: how far
    /// its point moves on the floor, each way, from one pixel to the next (the length of the
    /// change across and down).
    fn spans(&self, at: OnFloor) -> (f32, f32) {
        (
            self.spread(0, at.x, at.inverse),
            self.spread(1, at.z, at.inverse),
        )
    }

    /// How far the place on the way `way` (0 across x, 1 across z) of a pixel moves from one pixel
    /// to the next, in metres, where it is `value` and one over the weight is `inverse`: the length
    /// of its change across and down.
    fn spread(&self, way: usize, value: f32, inverse: f32) -> f32 {
        self.moved_squared(way, value).sqrt() * inverse.abs()
    }

    /// The square of the length of the change of the place on the way `way` of a pixel, across and
    /// down, where it is `value`, times the weight squared (the spread is its root over the weight).
    fn moved_squared(&self, way: usize, value: f32) -> f32 {
        let of = if way == 0 { self.x_of } else { self.z_of };
        let across = of.x - value * self.weight_of.x;
        let down = of.y - value * self.weight_of.y;
        across * across + down * down
    }

    /// How far the floor has faded towards the horizon at `at`, from 1 (whole) to 0 (gone).
    fn hazed(&self, at: OnFloor) -> f32 {
        let ahead = self.ahead * at.inverse;
        fade_opacity((self.haze.1 - ahead) / (self.haze.1 - self.haze.0))
    }

    /// How much the size `size` shows where a pixel spans `foot` metres (the larger of its two
    /// ways), from 0 to 1.
    fn shows(&self, size: usize, foot: f32) -> f32 {
        let (whole, gone) = self.fade;
        fade_opacity((self.steps[size] / foot - gone) / (whole - gone))
    }

    /// The row of pixels whose middles lie at the height `y` of the image.
    fn row(&self, y: f32) -> FloorRow {
        let affine = |of: Vec3| (of.x, of.y * y + of.z);
        FloorRow {
            x: affine(self.x_of),
            z: affine(self.z_of),
            weight: affine(self.weight_of),
        }
    }

    /// The columns of `row`, from `left` to the one before `right` (pixels of the image), where
    /// the floor is before the eye and has not faded away towards the horizon: where the weight
    /// over `ahead` passes one over the distance where it is gone. The weight is affine along the
    /// row: one stretch at most.
    fn seen(&self, row: &FloorRow, (left, right): (i64, i64)) -> Option<(i64, i64)> {
        let sign = self.ahead.signum();
        let (change, base) = (
            sign * row.weight.0,
            sign * row.weight.1 - self.ahead.abs() / self.haze.1,
        );
        let (mut first, mut end) = (left, right);
        if change == 0.0 {
            if base.is_nan() || base <= 0.0 {
                return None;
            }
        } else {
            // The middle of a pixel seen is past this column, on the side where it grows.
            let edge = -base / change - HALF;
            if change > 0.0 {
                first = first.max(edge.floor() as i64 + 1);
            } else {
                end = end.min(edge.ceil() as i64);
            }
        }
        (first < end).then_some((first, end))
    }

    /// What the floor shows at the column `column` of `row`: what a pixel spans there (the larger
    /// way), how much each size of cells shows by it, and how far the floor has faded towards the
    /// horizon.
    fn sample(&self, row: &FloorRow, column: f32) -> FloorSample {
        let at = row.on_floor(column);
        let (across_x, across_z) = self.spans(at);
        let foot = across_x.max(across_z);
        FloorSample {
            places: [at.x, at.z],
            depth: self.depth_at_one / (self.ahead * at.inverse),
            spreads: [across_x, across_z],
            shows: {
                // Only the sizes laid are read; the others stay naught.
                let mut shows = [0.0; GRID_SIZES_MOST];
                for (size, shown) in shows.iter_mut().enumerate().take(self.sizes) {
                    *shown = self.shows(size, foot);
                }
                shows
            },
            haze: self.hazed(at),
        }
    }

    /// How a line of `kind` looks at the sample `at`: its ink (blue, green, red) and its opacity
    /// (by how much its size shows there, the same for both ways of lines, and how far the floor
    /// has faded). A line of the grid is so many times a line of the larger sizes: it shows as
    /// much as the largest it is one of, brighter as the size under it shows.
    fn look(&self, kind: LineKind, at: &FloorSample) -> Look {
        let (ink, opacity) = match kind {
            LineKind::Axis(ink) => ([ink[0], ink[1], ink[2]].map(f32::from), self.shares.1),
            LineKind::Grid { size } => {
                let bright = size.checked_sub(1).map_or(0.0, |finer| at.shows[finer]);
                let (dim_ink, lit_ink) = self.inks;
                let ink = std::array::from_fn::<_, RGB_CHANNELS, _>(|k| {
                    let (dim, lit) = (f32::from(dim_ink[k]), f32::from(lit_ink[k]));
                    dim + (lit - dim) * bright
                });
                (ink, at.shows[size] * self.shares.0)
            }
        };
        Look {
            ink,
            opacity: opacity * at.haze,
        }
    }

    /// The average tint the faded lines leave at the sample `at`. Of each size, the ink its lines
    /// lay on average over the floor between them, as much as they have faded: what their fade
    /// takes from the lines, laid evenly, so that the floor keeps its light as they go. Their
    /// share of the floor each way is their width over their space on the screen, the space read
    /// no closer than where they are gone ([`floor_fade()`]): once gone, they leave a steady tint,
    /// as lines of a width fixed on the floor would. The lines of a larger size are left to it;
    /// the whole fades towards the horizon as the lines do.
    fn tint(&self, at: &FloorSample) -> Tint {
        let mut tint = Tint::default();
        let width = self.covers[0].width;
        let densest = width / self.fade.1;
        let own = 1.0 - 1.0 / self.major as f32;
        for size in 0..self.sizes {
            let faded = 1.0 - at.shows[size];
            if faded <= 0.0 {
                continue;
            }
            let share = |way: usize| {
                (width * at.spreads[way] / self.steps[size])
                    .min(densest)
                    .min(1.0)
            };
            let covered = 1.0 - (1.0 - share(0)) * (1.0 - share(1));
            let left = if size + 1 < self.sizes { own } else { 1.0 };
            let opacity = faded * covered * left * self.shares.0;
            let ink = self.look(LineKind::Grid { size }, at).ink;
            for (laid, ink) in tint.laid.iter_mut().zip(ink) {
                *laid = *laid * (1.0 - opacity) + ink * opacity;
            }
            tint.opacity = tint.opacity * (1.0 - opacity) + opacity;
        }
        Tint {
            laid: tint.laid.map(|laid| laid * at.haze),
            opacity: tint.opacity * at.haze,
        }
    }

    /// The row of pixels `row` and its columns within `columns` where the floor is seen; none past
    /// the rows of the floor.
    fn seen_row(&self, row: i64, columns: (i64, i64)) -> Option<(FloorRow, (i64, i64))> {
        if !(self.rows.0..self.rows.1).contains(&row) {
            return None;
        }
        let line = self.row(row as f32 + HALF);
        self.seen(&line, columns).map(|span| (line, span))
    }

    /// Walks the columns `first` to the one before `end` of `row` in pieces of [`FLOOR_PIECE`]
    /// columns counted from `origin` (a band walks the same pieces as the whole view), each edge
    /// sampled once: `each` is given the columns of each piece and what the floor shows at its
    /// two edges.
    ///
    /// `kept` says where the samples come from: `Keep` writes each one read, in order, into its
    /// list; `Read` takes them from its list from its place on, as a walk that kept them wrote
    /// them (the same rows, the same pieces, in the same order), and moves its place past them;
    /// `None` reads each one.
    fn pieces(
        &self,
        row: &FloorRow,
        (first, end): (i64, i64),
        origin: i64,
        mut kept: Kept<'_>,
        mut each: impl FnMut((i64, i64), [FloorSample; SPAN_ENDS]),
    ) {
        let mut edge = |column: i64| match &mut kept {
            Kept::Keep(samples) => {
                let sample = self.sample(row, column as f32);
                samples.push(sample);
                sample
            }
            Kept::Read(samples, place) => {
                let sample = samples
                    .get(**place)
                    .copied()
                    .unwrap_or_else(|| self.sample(row, column as f32));
                **place += 1;
                sample
            }
            Kept::None => self.sample(row, column as f32),
        };
        let mut from = first;
        let mut start = edge(from);
        while from < end {
            let past = origin + ((from - origin).div_euclid(FLOOR_PIECE) + 1) * FLOOR_PIECE;
            let to = past.min(end);
            let stop = edge(to);
            each((from, to), [start, stop]);
            (from, start) = (to, stop);
        }
    }

    /// Lays the ground of the columns `first` to the one before `end` of `row` into `pixels`
    /// (those columns): the sky `sky` under the average tint of the faded lines, read at the edges
    /// of the pieces the lines read ([`FloorGrid::pieces`]), and laid [`FLOOR_GROUP`] columns at a
    /// time, each at the tint between the edges at its middle: no pixel costs more than the sky
    /// alone.
    /// The samples read are kept in `kept`, for the lines of the floor to read them again.
    fn tint_row(
        &self,
        pixels: &mut [Pixel],
        (row, first, end): (&FloorRow, i64, i64),
        origin: i64,
        (sky, kept): ([f32; RGB_CHANNELS], &mut Vec<FloorSample>),
    ) {
        // The tint at the edge a piece shares with the one before, read once.
        let mut carried: Option<Tint> = None;
        let keep = Kept::Keep(kept);
        self.pieces(row, (first, end), origin, keep, |(from, to), ends| {
            let start = carried.unwrap_or_else(|| self.tint(&ends[0]));
            let stop = self.tint(&ends[1]);
            let per_length = 1.0 / (to - from) as f32;
            let mut column = from;
            while column < to {
                let next = (column + FLOOR_GROUP).min(to);
                let share = ((column + next) as f32 * HALF - from as f32) * per_length;
                let opacity = start.opacity + (stop.opacity - start.opacity) * share;
                let color = std::array::from_fn::<_, RGB_CHANNELS, _>(|k| {
                    sky[k] * (1.0 - opacity)
                        + start.laid[k]
                        + (stop.laid[k] - start.laid[k]) * share
                });
                let range = (column - first) as usize..(next - first) as usize;
                if let Some(part) = pixels.get_mut(range) {
                    part.fill(to_pixel(color));
                }
                column = next;
            }
            carried = Some(stop);
        });
    }

    /// What a pixel at the column `column` of `row` spans across the line at `at` metres of the
    /// way `way` (0 across x, 1 across z), in metres: how far its place on that way moves from one
    /// pixel to the next, on the line itself (where its place is `at`); and the pixels a metre
    /// across it spans, one over it. One root and one division for both.
    fn spread_on(&self, row: &FloorRow, way: usize, (at, column): (f32, f32)) -> (f32, f32) {
        let weight = (row.weight.0 * column + row.weight.1).abs();
        let squared = self.moved_squared(way, at);
        let per = 1.0 / (squared.sqrt() * weight);
        (squared * per, weight * weight * per)
    }

    /// What a line that looks `looks` at the two edges of its piece lays a share `share` of the
    /// way between them: its ink and its opacity, `faintest` taken off it and what is left
    /// stretched by `per_faint`, so that a line at its whole share stays whole and a fading one
    /// goes to nothing without a step; none where it lays nothing.
    fn paint(
        looks: &[Look; SPAN_ENDS],
        share: f32,
        (faintest, per_faint): (f32, f32),
    ) -> Option<Paint> {
        let between = |start: f32, end: f32| start + (end - start) * share;
        let opacity = (between(looks[0].opacity, looks[1].opacity) - faintest) * per_faint;
        if opacity <= 0.0 {
            return None;
        }
        let [blue, green, red] = std::array::from_fn::<_, RGB_CHANNELS, _>(|k| {
            (between(looks[0].ink[k], looks[1].ink[k]) + HALF) as u8
        });
        let word = u32::from_le_bytes([blue, green, red, u8::MAX]);
        Some(Paint {
            ink: (word & PAIRS, (word >> PAIR_SHIFT) & PAIRS),
            opacity,
        })
    }

    /// The size of the line `number` of the size `finest`: the largest whose lines it is one of.
    fn size_of(&self, finest: usize, number: i64) -> usize {
        let (mut size, mut number) = (finest, number);
        while size + 1 < self.sizes && number % self.major == 0 {
            number /= self.major;
            size += 1;
        }
        size
    }
}

/// Fixed (structure): data of drawing, the shape of the web editor's handle, as the shapes of the
/// icons (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9, the constants kept). The handles that move the entity
/// chosen, as the web editor's (its unit handle, an arrow, is a shaft to its tip and a cone): the
/// share of the height of the view a handle stands, far from
/// a small entity, seen straight ahead (a gizmo of the size the handles prefer, a quarter of it
/// times 1.9 times 0.6 over the height of the view, halved); at most this many times the half
/// diagonal of the entity, so that the handles of a small entity reach no farther than it (the tip
/// at 0.6 where the farthest handle stands at 0.5); the length of a tip, the radius of its cone at
/// its base, and the radius of a shaft, in lengths of a handle.
fn handle_share() -> f32 {
    HANDLE_UNIT_SHARE * theme::chart().handle_size as f32
}

/// Fixed (math): the web editor's handle: the share of the height of the view a handle of size 1
/// stands (a quarter of it times 1.9 times 0.6, halved); how long a person wants it is the setting
/// `editor.chart.handle_size`.
const HANDLE_UNIT_SHARE: f32 = 1.9 * 0.6 / 8.0;
/// Fixed (structure): data of drawing: the length of a tip, in lengths of a handle.
const HANDLE_TIP: f32 = 0.2 * 5.0 / 6.0;
/// Fixed (structure): data of drawing: the radius of the cone of a tip at its base.
const HANDLE_TIP_RADIUS: f32 = HANDLE_TIP / 2.0 * 0.8;

/// The colour of the handle of each axis, x, y and z, and of the one under the pointer or dragged.
fn handle_inks() -> [Pixel; AXES] {
    [
        theme::chart().handle_x,
        theme::chart().handle_y,
        theme::chart().handle_z,
    ]
}
fn handle_lit() -> Pixel {
    theme::chart().handle_lit
}

/// The colour each handle is drawn in, the axis `lit` in its own.
fn handle_inks_lit(lit: Option<usize>) -> [Pixel; AXES] {
    let mut inks = handle_inks();
    if let Some(ink) = lit.and_then(|axis| inks.get_mut(axis)) {
        *ink = handle_lit();
    }
    inks
}

/// Fixed (structure): data of drawing: the straight pieces of a ring of the tool that turns.
const RING_PIECES: usize = 48;

/// A part of the handle of an axis: from a point of the world to another, and its radius at each,
/// in metres. The end of a tip that is a point has none.
#[derive(Debug, Clone, Copy)]
struct Stroke {
    ends: (Vec3, Vec3),
    radii: (f32, f32),
}

/// A handle held by the pointer: it slides along `along`, of length one, through `origin`, from the
/// `grab` metres it was taken at; `reach` metres are the radius of its ring, or its length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Grip {
    pub(crate) origin: Vec3,
    pub(crate) along: Vec3,
    pub(crate) grab: f32,
    pub(crate) reach: f32,
}

impl Grip {
    /// How far the pointer slid it, `ray` the ray under it; `None` when the ray runs along it.
    pub(crate) fn slid(&self, ray: &Ray) -> Option<f32> {
        along_axis(ray, self.origin, self.along).map(|along| along - self.grab)
    }
}

/// Where the fixed light comes from (towards it), in the world; made of unit length at its use.
fn light_towards() -> Vec3 {
    Vec3::new(
        theme::chart().light_towards.0 as f32,
        theme::chart().light_towards.1 as f32,
        theme::chart().light_towards.2 as f32,
    )
}

/// Half the side of a box with no size of its own, for the tests.
#[cfg(all(test, debug_assertions))]
const CUBE_HALF: f32 = crate::swarm::CUBE_HALF;

/// The light every face receives, and the share the fixed light adds to a face that faces it.
fn ambient() -> f32 {
    theme::chart().ambient
}
fn diffuse() -> f32 {
    theme::chart().diffuse
}

/// Past this many entities, each is drawn as a dot rather than a cube: the cubes of millions of
/// entities, filled by the processor, would take seconds an image.
pub(crate) fn cubes_at_most() -> u64 {
    theme::chart().view_boxes_at_most
}

/// The side of the dot of an entity, in points.
fn dot_entity_points() -> f64 {
    theme::chart().view_dot_points
}

/// The outline of the entity chosen, and its thickness in points.
fn chosen_ink() -> Pixel {
    theme::chart().accent
}
fn chosen_points() -> f64 {
    theme::chart().view_chosen_points
}

/// The depth of what is drawn over everything: the outline of the entity chosen, the axes of the
/// corner. The largest, so that it passes every test; never infinite, whose sums are not numbers.
const ON_TOP: f32 = f32::MAX;

/// Fixed (structure): the fingerprint of the view (what tells a view drawn again from one kept)
/// reads one pixel in so many, across and down.
#[cfg(any(test, feature = "self-test"))]
const FINGERPRINT_STRIDE: usize = 5;

/// Fixed (math): the depth of the background: as far as can be (the depth is reversed, nearer is larger).
pub(crate) const FAR: f32 = 0.0;

/// Fixed (math): a triangle whose area on the screen is less than this, in square pixels, covers
/// nothing.
const MIN_AREA: f32 = 1.0e-6;

/// Fixed (math): the corners of a triangle, and of a face of a cube.
const TRIANGLE: usize = 3;
/// Fixed (math): the corners of a face of a cube, and the sides of a field of view (right, left,
/// top, bottom).
const QUAD: usize = 4;

/// Fixed (math): the bit of a corner of a cube on the side of plus of each axis, x, y and z.
const CORNER_BITS: [usize; AXES] = [1, 2, 4];

/// Fixed (math): the square root of three (the half diagonal of a cube of half side 1).
#[cfg(all(test, debug_assertions))]
const SQRT_3: f32 = 1.732_050_8;

/// Fixed (format): the vertices of a polygon of four once cut by one plane, at most.
const CUT_MAX: usize = 5;

/// Fixed (format): the corners and the faces of a cube.
const CORNERS: usize = 8;
/// Fixed (format): the faces of a cube.
const FACES: usize = 6;

/// A face of a cube: its normal, outwards, and its four corners in turn (a corner `k` is on the
/// side of plus on the axis x when its bit 0 is set, on y for bit 1, on z for bit 2).
#[derive(Debug, Clone, Copy)]
struct Face {
    normal: Vec3,
    corners: [usize; QUAD],
}

/// Fixed (math): the six faces of a cube.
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
fn shapeless_frame() -> f32 {
    theme::chart().frame_shapeless_half as f32
}

/// A side the camera looks at its target from: the side of the eye. The front is towards `z`, the
/// right towards `x`, the top towards `y`.
#[t3dd_command::command_args]
#[reflect(name = "editor.view_side", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewSide {
    /// From the front.
    #[default]
    Front,
    /// From the back.
    Back,
    /// From the right.
    Right,
    /// From the left.
    Left,
    /// From straight above, the back at the top of the view.
    Top,
    /// From straight below, the front at the top of the view.
    Bottom,
}

impl ViewSide {
    /// Fixed (math): the turn of the camera around the vertical axis and its height, in radians.
    fn angles(self) -> (f32, f32) {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self {
            Self::Front => (0.0, 0.0),
            Self::Back => (PI, 0.0),
            Self::Right => (FRAC_PI_2, 0.0),
            Self::Left => (TAU - FRAC_PI_2, 0.0),
            Self::Top => (0.0, FRAC_PI_2),
            Self::Bottom => (0.0, -FRAC_PI_2),
        }
    }
}

/// The camera: it turns around its target and looks at it; it turns its head where it stands,
/// walks, flies and slides, its target carried along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Camera {
    /// Its turn around the vertical axis, in radians.
    yaw: f32,
    /// Its height, as an angle above the floor seen from the target, in radians.
    pitch: f32,
    /// Its distance to the target, in metres.
    distance: f32,
    /// The point it turns around and looks at, in metres: [`start_target()`] at the start.
    target: Vec3,
    /// What it sees through: its field of view from the top of the view to its bottom, in
    /// radians (that chosen in the bar of the view), and the width of the view over its height.
    lens: (f32, f32),
    /// How fast it flies and walks, in metres a second (the speed chosen in the bar of the view).
    speed: f32,
}

impl Camera {
    /// The camera at the start, its field of view the default of the bar, on a square view.
    pub(crate) fn start() -> Self {
        Self {
            yaw: start_yaw(),
            pitch: start_pitch(),
            distance: start_distance(),
            target: start_target(),
            lens: (field_of_view(), 1.0),
            speed: START_SPEED,
        }
    }

    /// Goes back where it started, still seeing through the field of view and on the shape of the
    /// view it saw through, at the speed chosen: a frame asked right after reads them, never those
    /// of the start.
    pub(crate) fn restart(&mut self) {
        *self = Self {
            lens: self.lens,
            speed: self.speed,
            ..Self::start()
        };
    }

    /// How fast it flies and walks, in metres a second.
    pub(crate) fn speed(&self) -> f32 {
        self.speed
    }

    /// Flies and walks at `speed` metres a second.
    pub(crate) fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
    }

    /// The height of the world its view frames at its target, in metres: what a slide of the
    /// whole height of the view moves it by, a point taken keeping under the pointer.
    pub(crate) fn framed_height(&self) -> f32 {
        TWICE_F32 * self.distance * tan_f32(self.lens.0 * HALF)
    }

    /// Turns its head where it stands, by `across` radians around the vertical axis (to the left
    /// for more) and `up` radians up, within its bounds; then walks `forward` metres along the floor
    /// the way it looks (back for less), never up nor down. Its target goes along, ahead of it.
    pub(crate) fn look(&mut self, across: f32, up: f32, forward: f32) {
        let eye = self.eye();
        self.yaw = (self.yaw + across).rem_euclid(TAU);
        self.pitch = (self.pitch - up).clamp(min_pitch(), max_pitch());
        let rotation = self.rotation();
        // Its right stays along the floor whatever its pitch: ahead on the floor is square to it,
        // a unit way even looking down.
        let ahead = Vec3::Y.cross(rotation.rotate(Vec3::X));
        self.target = eye + ahead * forward + rotation.rotate(-Vec3::Z) * self.distance;
    }

    /// Flies `metres` metres along the ways it is given, weighed: `forward` where it looks (up
    /// and down with it), `right` to its right along the floor, `rise` straight up; the way their
    /// sum gives, whatever its length. Its target goes along.
    pub(crate) fn fly(&mut self, (forward, right, rise): (f32, f32, f32), metres: f32) {
        let rotation = self.rotation();
        // Its right is along the floor whatever its pitch.
        let way =
            rotation.rotate(-Vec3::Z) * forward + rotation.rotate(Vec3::X) * right + Vec3::Y * rise;
        self.target += way.try_normalize().unwrap_or(Vec3::ZERO) * metres;
    }

    /// Slides in the plane of its view, `right` metres to its right and `up` metres to its top,
    /// its target with it: nothing turns.
    pub(crate) fn slide(&mut self, right: f32, up: f32) {
        let rotation = self.rotation();
        self.target += rotation.rotate(Vec3::X) * right + rotation.rotate(Vec3::Y) * up;
    }

    /// Sees through a field of view of `field` radians from top to bottom, on a view `aspect`
    /// times as wide as high; whether that changed.
    pub(crate) fn set_lens(&mut self, field: f32, aspect: f32) -> bool {
        let lens = (field, aspect);
        let changed = lens != self.lens;
        self.lens = lens;
        changed
    }

    /// Its field of view from the top of the view to its bottom, in radians.
    pub(crate) fn field(&self) -> f32 {
        self.lens.0
    }

    /// Frames the box of middle `middle` and half sides `half` (an entity's; none for one with no
    /// shape, framed on where it stands): looking at its middle from the side it looked from, as
    /// near as the whole box stays in its field of view, the narrower of the field up and down and
    /// of the field across, within its bounds.
    pub(crate) fn frame(&mut self, middle: Vec3, half: Vec3) {
        let half = if half.length_squared() > 0.0 {
            half
        } else {
            Vec3::splat(shapeless_frame())
        };
        let radius = half.length();
        let (field, aspect) = self.lens;
        let down = field * HALF;
        let across = atan_f32(tan_f32(down) * aspect);
        self.target = middle;
        self.distance = (radius / sin_f32(down.min(across))).clamp(min_distance(), max_distance());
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
        self.pitch = (self.pitch + up).clamp(min_pitch(), max_pitch());
    }

    /// Turns it as [`Self::turn`] does, but around `pivot`, which stays where it is in the view.
    pub(crate) fn turn_around(&mut self, pivot: Vec3, across: f32, up: f32) {
        let seen = self.rotation().conjugate().rotate(self.target - pivot);
        self.turn(across, up);
        self.target = pivot + self.rotation().rotate(seen);
    }

    /// Looks at its target from `side`, as far from it as it was.
    pub(crate) fn face(&mut self, side: ViewSide) {
        (self.yaw, self.pitch) = side.angles();
    }

    /// Brings it `steps` steps closer to its target (farther for a negative count), within its
    /// bounds.
    pub(crate) fn approach(&mut self, steps: f32) {
        self.distance =
            (self.distance * pow_f32(zoom_factor(), -steps)).clamp(min_distance(), max_distance());
    }

    /// What the moves of the camera (a turn across and up in radians, steps closer) take the
    /// camera at the start to stand at `eye`, turned by `yaw` degrees around the vertical axis and
    /// tilted by `tilt` degrees, as the bar of the view writes them (looking down is below zero):
    /// it turns around the target of the start, at the distance of `eye` from it (where `eye` is
    /// on that sphere, as the camera stands when it was only turned and brought closer, it stands
    /// there).
    pub(crate) fn moves_to(eye: Vec3, (yaw, tilt): (f32, f32)) -> (f32, f32, f32) {
        let distance = (eye - start_target())
            .length()
            .clamp(min_distance(), max_distance());
        (
            yaw.to_radians() - start_yaw(),
            (-tilt).to_radians() - start_pitch(),
            (start_distance() / distance).ln() / zoom_factor().ln(),
        )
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
    Plane::new(Vec3::new(0.0, 0.0, BACK), -near())
}

/// The point `point` of the view through `projection`, onto `viewport`: `None` when it is not in
/// front of the eye. `t3dd_math` gives the product of two matrices: the point is the first column
/// of the second.
pub(crate) fn project(projection: &Mat4, viewport: Rect, point: Vec3) -> Option<ScreenPoint> {
    let clip = clip_of(projection, Vec4::new(point.x, point.y, point.z, 1.0));
    if clip.w <= 0.0 || !clip.w.is_finite() {
        return None;
    }
    let (across, up) = (clip.x / clip.w, clip.y / clip.w);
    Some(ScreenPoint {
        x: viewport.x as f32 + (across + 1.0) * HALF * viewport.w as f32,
        y: viewport.y as f32 + (1.0 - up) * HALF * viewport.h as f32,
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
    viewport: Rect,
    from: ScreenPoint,
    to: ScreenPoint,
) -> Option<(ScreenPoint, ScreenPoint)> {
    let (across, down) = (to.x - from.x, to.y - from.y);
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (towards, room) in [
        (-across, from.x - viewport.x as f32),
        (across, viewport.right() as f32 - from.x),
        (-down, from.y - viewport.y as f32),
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
/// column, at `depth`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    x: i64,
    y: i64,
    count: i64,
    across: bool,
    depth: f32,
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

/// The opacity, from 0 to 1, of what has gone `share` of the way from where it is gone to where it
/// is whole: none at 0 and under, whole at 1 and over, eased between by a smooth step, so that it
/// neither starts nor ends with a jump.
fn fade_opacity(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (SMOOTH_STEP.0 - SMOOTH_STEP.1 * share)
}

/// The sky of a view, a gradient from its top to its horizon: its colour at the middle of its
/// first row and how much it changes a row down, channel by channel (blue, green, red), and the
/// middle of its first row.
struct Sky {
    top: [f32; RGB_CHANNELS],
    step: [f32; RGB_CHANNELS],
    first: f32,
}

impl Sky {
    /// The sky of `viewport`.
    fn of(viewport: Rect) -> Self {
        let channels = |color: Pixel| [color[0], color[1], color[2]].map(f32::from);
        let (top, horizon) = (
            channels(theme::chart().sky_top),
            channels(theme::chart().sky_horizon),
        );
        let rows = viewport.h.max(1) as f32;
        Self {
            top,
            step: std::array::from_fn::<_, RGB_CHANNELS, _>(|k| (horizon[k] - top[k]) / rows),
            first: viewport.y as f32 + HALF,
        }
    }

    /// Its colour at the height `y` of the image, in pixels, channel by channel.
    fn at(&self, y: f32) -> [f32; RGB_CHANNELS] {
        let down = y - self.first;
        std::array::from_fn(|k| self.top[k] + self.step[k] * down)
    }
}

/// The pixel of the channels `channels` (blue, green, red), opaque.
fn to_pixel(channels: [f32; RGB_CHANNELS]) -> Pixel {
    let channel = |value: f32| (value + HALF) as u8;
    [
        channel(channels[0]),
        channel(channels[1]),
        channel(channels[2]),
        u8::MAX,
    ]
}

/// The runs of pixels the segment from `from` to `to`, `size` pixels thick, covers inside
/// `viewport`, each pixel in one run only: a segment that goes more across than down is a run down
/// each column it crosses, as long as makes it `size` pixels thick across its own length; one that
/// goes more down, a run across each row. It reaches half its thickness past each end, as a square
/// of its thickness laid at each would; a segment of no length is that square. Only the pixels of
/// the rows from `rows.0` to `rows.1` (past the end) are given: the runs are those of the whole
/// segment, cut to those rows, so that a segment drawn band by band is the same as drawn whole.
fn line_runs(
    viewport: Rect,
    rows: (i64, i64),
    (from, to): (ScreenPoint, ScreenPoint),
    size: i64,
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
    // Its thickness down a column (or across a row), in whole pixels.
    let width = if span > 0.0 {
        size as f32 * length / span
    } else {
        size as f32
    };
    let thick = (width.round() as i64).max(1);
    let (top, bottom) = (viewport.y.max(rows.0), viewport.bottom().min(rows.1));
    if top >= bottom {
        return;
    }
    let (first_along, last_along, first_aside, last_aside) = if across {
        (viewport.x, viewport.right(), top, bottom)
    } else {
        (top, bottom, viewport.x, viewport.right())
    };
    let mut first = centred_in(along(start).floor() as i64, 0, size).max(first_along);
    let mut last = (centred_in(along(end).floor() as i64, 0, size) + size - 1).min(last_along - 1);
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
        let middle = centred_in(centre.floor() as i64, 0, thick);
        let (low, high) = (middle.max(first_aside), (middle + thick).min(last_aside));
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
        });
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
/// as its layout says, where nothing nearer is drawn already.
fn write_run(
    (pixels, depths): (&mut [Pixel], &mut [f32]),
    (pixel_at, depth_at): (Layout, Layout),
    run: Run,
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
            && run.depth >= *depth
        {
            *depth = run.depth;
            *pixel = color;
        }
        at += step;
        depth_index += depth_step;
    }
}

/// Lays the ink of `paint` over `pixel` at `laid` [`LAY_ONE`]ths, in whole numbers: two channels
/// to a multiplication.
fn lay_ink(pixel: &mut Pixel, paint: &Paint, laid: u32) {
    let kept = LAY_ONE as u32 - laid;
    let under = u32::from_le_bytes(*pixel);
    let (low, high) = (under & PAIRS, (under >> PAIR_SHIFT) & PAIRS);
    let low = ((paint.ink.0 * laid + low * kept) >> LAY_SHIFT) & PAIRS;
    let high = (paint.ink.1 * laid + high * kept) & (PAIRS << PAIR_SHIFT);
    *pixel = (low | high).to_le_bytes();
}

impl FloorPiece<'_> {
    /// The line `laid` over the pixels of the piece of `row`, on the way `way` at `start` at the
    /// left edge and changing by `change` a column (a metre of it `per_column` columns): over the
    /// middles it covers (what a pixel spans across it read where it crosses the piece), each by
    /// the share of it the line covers, times the opacity of its paint (read once for each
    /// [`FLOOR_GROUP`] columns), where nothing nearer than the floor is drawn. Its setting up is
    /// a root and a division: a crossing of a line and a row is a few pixels.
    fn lay(
        &mut self,
        grid: &FloorGrid,
        (row, way, (start, change, per_column)): (&FloorRow, usize, (f32, f32, f32)),
        laid: &FloorLine,
    ) {
        let along = if change == 0.0 {
            self.length * HALF
        } else {
            ((laid.at - start) * per_column).clamp(0.0, self.length)
        };
        let (spread, per_metre) = grid.spread_on(row, way, (laid.at, self.from as f32 + along));
        // The middles within this of the line, in metres across it, are the ones it covers.
        let cover = &laid.cover;
        let reach = spread * cover.reach;
        let count = self.pixels.len() as i64;
        let (first, end) = if change == 0.0 {
            // The way changes not along the row: all of it within its reach, or none.
            if (start - laid.at).abs() > reach {
                return;
            }
            (0, count)
        } else {
            let edges =
                [laid.at - reach, laid.at + reach].map(|place| (place - start) * per_column);
            let (low, high) = (edges[0].min(edges[1]), edges[0].max(edges[1]));
            (
                ((low - HALF).ceil() as i64).max(0),
                ((high - HALF).floor() as i64 + 1).min(count),
            )
        };
        // Group by group of columns from the first it reaches (the whole row is in every band
        // that draws it: the same groups whatever the band): its paint read at its middle, then
        // each of its pixels.
        let mut column = first;
        while column < end {
            let stop = (column + FLOOR_GROUP).min(end);
            let share = (column + stop) as f32 * HALF * self.per_length;
            let range = column as usize..stop as usize;
            if let (Some(paint), Some(pixels), Some(depths)) = (
                FloorGrid::paint(&laid.looks, share, (grid.faintest, laid.per_faint)),
                self.pixels.get_mut(range.clone()),
                self.depths.get(range),
            ) {
                // How far the middle of each pixel is from the line, in pixels across it, and the
                // depth of the floor there: each goes evenly along the row.
                // Each reckoned from the first pixel of the group, none carried from one pixel to
                // the next, the place counted in 32 bits: the pixels are laid in lanes.
                let along = column as f32 + HALF;
                let off = (start + change * along - laid.at) * per_metre;
                let step = change * per_metre;
                let (floor, deepen) = (self.depth.0 + self.depth.1 * along, self.depth.1);
                let opacity = paint.opacity * LAY_ONE;
                // Every pixel laid, none passed over by a branch (whether the line covers a pixel
                // at its edge is not foreseeable): a pixel it misses, or behind something nearer
                // than the floor, is laid at no opacity.
                for ((pixel, depth), place) in pixels.iter_mut().zip(depths).zip(0_u32..) {
                    let place = place as f32;
                    let shown = if *depth <= floor + deepen * place {
                        opacity
                    } else {
                        0.0
                    };
                    let laid = (cover.share((off + step * place).abs()) * shown + HALF) as u32;
                    lay_ink(pixel, &paint, laid);
                }
            }
            column = stop;
        }
    }
}

/// A row of the floor a tinted ground read: the row, the row of pixels on the floor, and the
/// columns where the floor is seen.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeptRow {
    row: i64,
    line: FloorRow,
    span: (i64, i64),
}

/// What a tinted ground reads of the floor, row after row, for its lines to read it again: the
/// rows where the floor is seen, and the samples at the edges of their pieces, in order.
#[derive(Debug, Default)]
pub(crate) struct FloorKept {
    rows: Vec<KeptRow>,
    ends: Vec<FloorSample>,
}

impl FloorKept {
    /// Emptied, with room for the floor of `rows` rows `width` columns wide: it allocates only
    /// past the room it has (off the drawing of the floor, when the view grows).
    pub(crate) fn make_room(&mut self, (rows, width): (usize, usize)) {
        self.rows.clear();
        self.ends.clear();
        if self.rows.capacity() < rows {
            self.rows.reserve(rows);
        }
        let ends = floor_samples_most(rows, width);
        if self.ends.capacity() < ends {
            self.ends.reserve(ends);
        }
    }
}

/// Where the walk of the pieces of a row of the floor takes the samples at their edges
/// ([`FloorGrid::pieces`]).
enum Kept<'k> {
    /// Each sample read is written into the list, in order.
    Keep(&'k mut Vec<FloorSample>),
    /// Each sample is taken from the list at the place, which moves past it.
    Read(&'k [FloorSample], &'k mut usize),
    /// Each sample is read.
    None,
}

/// What the view draws into: the pixels of the image and the depth of each pixel of the view, or
/// those of a band of its rows alone.
pub(crate) struct Target<'a> {
    pixels: &'a mut [Pixel],
    depth: &'a mut [f32],
    /// The whole view, in the image.
    viewport: Rect,
    /// The part of the view an image can be drawn on (the view within the clip of the image): a
    /// line is cut to it whatever band is drawn.
    within: Rect,
    /// The rows drawn, from the first to the one past the end: all those of `within`, or a band.
    rows: (i64, i64),
    pixel_at: Layout,
    depth_at: Layout,
    /// How each size of lines of the floor looks at the two edges of the piece drawn: written for
    /// the sizes a piece lays alone, read for those alone, kept from one piece to the next so that
    /// no piece clears it.
    floor_looks: [[Look; SPAN_ENDS]; GRID_SIZES_MOST],
    /// The rows of the floor its tinted ground read and the samples at the edges of their pieces,
    /// for its lines to read them again: kept by the band from one image to the next (no
    /// allocation once warm).
    floor_kept: &'a mut FloorKept,
}

impl<'a> Target<'a> {
    /// A target of the `viewport` of `canvas`; `depth` holds a value per pixel of the viewport,
    /// set to [`FAR`] here, and `kept` what its floor keeps. `None` when the viewport is empty, not wholly in the image or wholly
    /// out of its clip. For the tests, which draw without the bands; it reads the canvas by the
    /// aids of the tests of the controls, held only with the debug assertions (`test-support`).
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn new(
        canvas: &'a mut Canvas,
        (depth, kept): (&'a mut [f32], &'a mut FloorKept),
        viewport: Rect,
    ) -> Option<Self> {
        let pixels = usize::try_from(viewport.w * viewport.h).ok()?;
        if !viewport.fits(canvas) || depth.len() < pixels {
            return None;
        }
        let area = (viewport.x, viewport.y, viewport.w, viewport.h);
        let (left, top, width, height) = canvas.clip_of(area)?;
        let depth = &mut depth[..pixels];
        depth.fill(FAR);
        let (pixels, stride) = canvas.pixels_mut();
        Some(Self {
            pixels,
            depth,
            viewport,
            within: Rect {
                x: left,
                y: top,
                w: width,
                h: height,
            },
            rows: (top, top + height),
            pixel_at: Layout {
                stride,
                left: 0,
                top: 0,
            },
            depth_at: Layout {
                stride: viewport.w as usize,
                left: viewport.x,
                top: viewport.y,
            },
            floor_looks: [[Look::default(); SPAN_ENDS]; GRID_SIZES_MOST],
            floor_kept: kept,
        })
    }

    /// A target of the rows `band` of `viewport` alone, from the first to the one past the end,
    /// whose pixels and depths are kept in `pixels` and `depth`, rows as wide as the view, the
    /// first of the band at the row `first` there; what its floor keeps in `kept`.
    pub(crate) fn band(
        (pixels, depth, kept): (&'a mut [Pixel], &'a mut [f32], &'a mut FloorKept),
        viewport: Rect,
        band: (i64, i64),
        first: usize,
    ) -> Self {
        let layout = Layout {
            stride: viewport.w as usize,
            left: viewport.x,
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
            floor_looks: [[Look::default(); SPAN_ENDS]; GRID_SIZES_MOST],
            floor_kept: kept,
        }
    }

    /// Paints the ground of the rows drawn, the sky of the view; where `floor` is seen, under the
    /// average tint of its faded lines when it leaves it. Their depths are left as they are: at
    /// [`FAR`], nothing in front, unless something was drawn there since they were cleared.
    pub(crate) fn ground(&mut self, floor: Option<&FloorGrid>) {
        let sky = Sky::of(self.viewport);
        let (within, width) = (self.within, self.within.w as usize);
        let columns = (within.x, within.right());
        let tinted = floor.filter(|grid| grid.tinted);
        // The rows and samples of this image alone: none kept when the ground is not tinted, and
        // the lines then read their own.
        let kept = &mut *self.floor_kept;
        kept.rows.clear();
        kept.ends.clear();
        for row in self.rows.0..self.rows.1 {
            let sky_at = sky.at(row as f32 + HALF);
            let ground = to_pixel(sky_at);
            let at = self.pixel_at.at(within.x, row);
            let Some(pixels) = self.pixels.get_mut(at..at + width) else {
                continue;
            };
            // The columns of the row where the floor is seen, if it is tinted.
            let Some((grid, (line, (first, end)))) =
                tinted.and_then(|grid| grid.seen_row(row, columns).map(|seen| (grid, seen)))
            else {
                pixels.fill(ground);
                continue;
            };
            kept.rows.push(KeptRow {
                row,
                line,
                span: (first, end),
            });
            let (from, to) = ((first - within.x) as usize, (end - within.x) as usize);
            if let Some(part) = pixels.get_mut(..from) {
                part.fill(ground);
            }
            if let Some(part) = pixels.get_mut(to..) {
                part.fill(ground);
            }
            if let Some(part) = pixels.get_mut(from..to) {
                grid.tint_row(
                    part,
                    (&line, first, end),
                    self.viewport.x,
                    (sky_at, &mut kept.ends),
                );
            }
        }
    }

    /// A square of `size` pixels around the pixel `x`, `y`, at `depth`, where nothing nearer is
    /// drawn already.
    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64) {
        let within = self.within;
        let (left, top) = (centred_in(x, 0, size), centred_in(y, 0, size));
        let (first, end) = (left.max(within.x), (left + size).min(within.right()));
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
        line_runs(self.within, self.rows, (from, to), size, |run| {
            write_run((pixels, depths), layouts, run, color);
        });
    }

    /// The lines of the floor of `grid` over the rows drawn, laid over what is drawn no nearer
    /// than the floor. Each row is walked where the floor is seen, in pieces of [`FLOOR_PIECE`]
    /// columns counted from the left of the view (a band lays the same pixels as the whole view),
    /// what the floor shows read at their edges, each edge once: in each piece, the lines of each
    /// way that cross it, found from where it starts and ends on the floor, each laid over the few
    /// pixels it covers; then the axes. A pixel far from every line costs nothing.
    fn floor(&mut self, grid: &FloorGrid) {
        let columns = (self.within.x, self.within.right());
        let origin = self.viewport.x;
        // The rows and samples the tinted ground of this image kept, read again in order: taken
        // out while the lines are laid (no allocation), and put back.
        let kept = std::mem::take(self.floor_kept);
        if grid.tinted && !kept.rows.is_empty() {
            let mut place = 0;
            for &KeptRow { row, line, span } in &kept.rows {
                let read = Kept::Read(&kept.ends, &mut place);
                grid.pieces(&line, span, origin, read, |piece, ends| {
                    self.floor_piece(grid, (&line, row), piece, ends);
                });
            }
        } else {
            for row in self.rows.0.max(grid.rows.0)..self.rows.1.min(grid.rows.1) {
                let Some((line, span)) = grid.seen_row(row, columns) else {
                    continue;
                };
                grid.pieces(&line, span, origin, Kept::None, |piece, ends| {
                    self.floor_piece(grid, (&line, row), piece, ends);
                });
            }
        }
        *self.floor_kept = kept;
    }

    /// The piece of the row `row` of the floor from the column `from` to the one before `to`,
    /// what the floor shows at its two edges `ends`: the lines of the finest size it can show (no
    /// finer than any of its pixels shows: theirs are among them), of each way, then the axes,
    /// each laid where it reaches.
    fn floor_piece(
        &mut self,
        grid: &FloorGrid,
        (line, row): (&FloorRow, i64),
        (from, to): (i64, i64),
        ends: [FloorSample; SPAN_ENDS],
    ) {
        let length = (to - from) as f32;
        let per_length = 1.0 / length;
        // Each way: its place at the left edge, its change a column, and the columns a metre of
        // it spans.
        let ways = [0, 1].map(|way| {
            let (start, end) = (ends[0].places[way], ends[1].places[way]);
            let change = (end - start) * per_length;
            (start, change, 1.0 / change)
        });
        // Where the middles of the piece start and end on each way, and how far a line may lie
        // past them and still reach a middle: the most a pixel spans across it, times its reach.
        let bounds = ways.map(|(start, change, _)| {
            let (first, last) = (start + change * HALF, start + change * (length - HALF));
            (first.min(last), first.max(last))
        });
        let spread = [0, 1].map(|way| ends[0].spreads[way].max(ends[1].spreads[way]) * FOOT_MARGIN);
        let reach = |cover: &Cover, way: usize| spread[way] * cover.reach;
        // The pixels of the piece and their depths, taken once for all its lines.
        let count = (to - from) as usize;
        let (pixel_at, depth_at) = (self.pixel_at.at(from, row), self.depth_at.at(from, row));
        let (Some(pixels), Some(depths)) = (
            self.pixels.get_mut(pixel_at..pixel_at + count),
            self.depth.get(depth_at..depth_at + count),
        ) else {
            return;
        };
        let mut piece = FloorPiece {
            pixels,
            depths,
            from,
            length,
            per_length,
            depth: (ends[0].depth, (ends[1].depth - ends[0].depth) * per_length),
        };
        // Whether the lines of a size show at an edge: faded away at both, they lay nothing that
        // shows anywhere between (what they lay goes evenly from one edge to the other).
        let shown = |size: usize| {
            ends.iter()
                .any(|end| end.shows[size] * end.haze * grid.shares.0 > grid.faintest)
        };
        // How each size of lines looks at the two edges, read once for the piece.
        let looks_of = |kind: LineKind| ends.each_ref().map(|end| grid.look(kind, end));
        if let Some(finest) = (0..grid.sizes).find(|size| shown(*size)) {
            // The sizes it lays: the finest it shows and the larger.
            let looks = &mut self.floor_looks;
            for (size, look) in looks.iter_mut().enumerate().take(grid.sizes).skip(finest) {
                *look = looks_of(LineKind::Grid { size });
            }
            let step = grid.steps[finest];
            let cover = grid.covers[0];
            for (way, (low, high)) in bounds.into_iter().enumerate() {
                let reach = reach(&cover, way);
                let (first, last) = (
                    ((low - reach) / step).ceil() as i64,
                    ((high + reach) / step).floor() as i64,
                );
                // The place of a line among those of the next size, counted along: its size is
                // read on one line in so many alone, the others of the finest size.
                let mut among = first.rem_euclid(grid.major);
                for number in first..=last {
                    let size = if among == 0 {
                        grid.size_of(finest, number)
                    } else {
                        finest
                    };
                    among += 1;
                    if among == grid.major {
                        among = 0;
                    }
                    // Faded at both edges, it lays nothing that shows between.
                    let looks = looks[size];
                    if looks[0].opacity.max(looks[1].opacity) <= grid.faintest {
                        continue;
                    }
                    let at = number as f32 * step;
                    let laid = FloorLine {
                        at,
                        cover,
                        looks,
                        per_faint: grid.per_faint[0],
                    };
                    piece.lay(grid, (line, way, ways[way]), &laid);
                }
            }
        }
        // The axes over the grid: the line across x through the origin, then the one across z;
        // each where it reaches the piece.
        for (way, (_, ink)) in grid.axes.into_iter().enumerate() {
            let cover = grid.covers[1];
            let (low, high) = bounds[way];
            let reach = reach(&cover, way);
            if low - reach > 0.0 || high + reach < 0.0 {
                continue;
            }
            let laid = FloorLine {
                at: 0.0,
                cover,
                looks: looks_of(LineKind::Axis(ink)),
                per_faint: grid.per_faint[1],
            };
            piece.lay(grid, (line, way, ways[way]), &laid);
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
            let first = ((from - HALF).ceil() as i64).max(within.x);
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
            // As near as what is there wins, as for a line and a dot: what is laid over everything
            // lies over what was laid so before it.
            for (pixel, stored) in pixels.iter_mut().zip(depths.iter_mut()) {
                if depth >= *stored {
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
    /// The lines of the floor, laid over what is drawn no nearer than the floor.
    fn floor(&mut self, grid: &FloorGrid);
    /// The triangle `a`, `b`, `c`, where nothing nearer is drawn.
    fn fill_triangle(&mut self, a: ScreenPoint, b: ScreenPoint, c: ScreenPoint, color: Pixel);
    /// A square of `size` pixels around the pixel `x`, `y`, where nothing nearer is drawn.
    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64);
}

impl Draw for Target<'_> {
    fn line(&mut self, from: ScreenPoint, to: ScreenPoint, color: Pixel, size: i64) {
        Target::line(self, from, to, color, size);
    }

    fn floor(&mut self, grid: &FloorGrid) {
        Target::floor(self, grid);
    }

    fn fill_triangle(&mut self, a: ScreenPoint, b: ScreenPoint, c: ScreenPoint, color: Pixel) {
        Target::fill_triangle(self, a, b, c, color);
    }

    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64) {
        Target::plot(self, x, y, depth, color, size);
    }
}

/// One drawing of an image of the view, kept to be drawn band by band. The floor, one an image and
/// a hundred bytes, is kept beside the marks ([`crate::bands::Sketch`]): its mark says only where
/// it lies in their order, so that every mark stays as small as a triangle.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mark {
    Line {
        ends: (ScreenPoint, ScreenPoint),
        color: Pixel,
        size: i64,
    },
    Floor,
    Triangle([ScreenPoint; TRIANGLE], Pixel),
    Dot {
        at: (i64, i64),
        depth: f32,
        color: Pixel,
        size: i64,
    },
}

impl Mark {
    /// Whether it writes depths: all but the floor, which only reads them.
    pub(crate) fn writes_depth(&self) -> bool {
        !matches!(self, Self::Floor)
    }

    /// The rows it can reach, the first and the last, in pixels: wide of them, never short; none
    /// for the floor, whose rows are its grid's ([`FloorGrid::rows`]).
    pub(crate) fn rows(&self) -> Option<(f32, f32)> {
        let line = |(from, to): (ScreenPoint, ScreenPoint), size: i64| {
            // A line is at most its thickness times the square root of two thick down a column,
            // and reaches half its thickness past its ends.
            let reach = (crate::numbers::TWICE * size + 1) as f32;
            (from.y.min(to.y) - reach, from.y.max(to.y) + reach)
        };
        match self {
            Self::Line { ends, size, .. } => Some(line(*ends, *size)),
            Self::Floor => None,
            Self::Triangle([a, b, c], _) => {
                Some((a.y.min(b.y).min(c.y) - 1.0, a.y.max(b.y).max(c.y)))
            }
            Self::Dot { at, size, .. } => Some(((at.1 - size) as f32, (at.1 + size) as f32)),
        }
    }

    /// Draws it into `target`, the floor of the image being `floor`.
    pub(crate) fn draw(&self, target: &mut Target<'_>, floor: Option<&FloorGrid>) {
        match *self {
            Self::Line { ends, color, size } => target.line(ends.0, ends.1, color, size),
            Self::Floor => {
                if let Some(floor) = floor {
                    target.floor(floor);
                }
            }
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

/// What every drawing of one image shares: the camera's view and projection, where the eye is, the
/// corners of a cube seen from it, and the light of each face.
pub(crate) struct Scene {
    projection: Mat4,
    view: Affine,
    eye: Vec3,
    viewport: Rect,
    /// The axes of the world, in the view: a corner of a box is its centre plus each, times
    /// its half size on that axis and its side.
    basis: [Vec3; AXES],
    /// Where the light comes from, of length one, and the light of each face of [`CUBE_FACES`] of a
    /// box that is not turned.
    light: Vec3,
    shades: [f32; FACES],
    /// The planes of the sides of the field of view, through the eye, in the view: the outward
    /// normal of each, of length one (right, left, top, bottom).
    sides: [Vec3; QUAD],
    /// The tangent of half the field of view from top to bottom.
    reach: f32,
}

impl Scene {
    /// The scene of `camera` on `viewport`, through its field of view.
    pub(crate) fn new(camera: &Camera, viewport: Rect, towards_light: Option<Vec3>) -> Self {
        let aspect = viewport.w.max(1) as f32 / viewport.h.max(1) as f32;
        let view = camera.view();
        let light = towards_light.unwrap_or(light_towards().normalize());
        // The eye looks down -z: a point is past a side when it is further across than its
        // distance ahead times the tangent of half the field that way.
        let down = tan_f32(camera.field() * HALF);
        let across = down * aspect;
        Self {
            projection: perspective_infinite_reverse(camera.field(), aspect, near()),
            reach: down,
            view,
            eye: camera.eye(),
            viewport,
            basis: axes_in_view(&view),
            light,
            shades: shades_of(light),
            sides: [
                Vec3::new(1.0, 0.0, across),
                Vec3::new(BACK, 0.0, across),
                Vec3::new(0.0, 1.0, down),
                Vec3::new(0.0, BACK, down),
            ]
            .map(Vec3::normalize),
        }
    }

    /// Whether the ball at `centre` of the view, `reach` in radius, lies wholly past a side of the
    /// field of view: nothing of it shows.
    fn beside_the_field(&self, centre: Vec3, reach: f32) -> bool {
        self.sides.iter().any(|side| side.dot(centre) > reach)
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

    /// The floor the view sees, its lines [`axis_lift()`] above the ground, `scale` pixels to the
    /// point (see [`FloorGrid`]): the inverse of the map of the floor onto the screen, and its
    /// measures in pixels. Towards the horizon it fades by the distance ahead, in heights of the
    /// camera ([`floor_far()`]). Its finest cells are `step` metres wide, the step of the grid
    /// chosen in the bar of the view: never a finer line; the larger sizes take over only where its
    /// lines come too close together on the screen.
    fn floor_grid(&self, scale: f64, step: f64) -> FloorGrid {
        let viewport = self.viewport;
        let (half_width, half_height) = (viewport.w as f32 * HALF, viewport.h as f32 * HALF);
        // The image on the screen of a metre along x, of a metre along z and of the origin of the
        // floor: the place across and down times the weight, and the weight (the distance ahead).
        let image = |point: Vec4| {
            let clip = clip_of(&self.projection, point);
            Vec3::new(
                (viewport.x as f32 + half_width) * clip.w + half_width * clip.x,
                (viewport.y as f32 + half_height) * clip.w - half_height * clip.y,
                clip.w,
            )
        };
        let direction = |axis: Vec3| Vec4::new(axis.x, axis.y, axis.z, 0.0);
        let origin = self.in_view(Vec3::new(0.0, axis_lift(), 0.0));
        let (along_x, along_z, at_origin) = (
            image(direction(self.basis[0])),
            image(direction(self.basis[2])),
            image(Vec4::new(origin.x, origin.y, origin.z, 1.0)),
        );
        let height = f64::from((self.eye.y - axis_lift()).abs()).max(floor_far_least());
        let width = |points: f64| {
            let pixels = (points * scale) as f32;
            (pixels.max(1.0), pixels.min(1.0))
        };
        let (line, axis) = (width(grid_points()), width(axis_points()));
        let faintest = grid_faintest();
        let shares = (grid_ink_share() * line.1, AXIS_INK_SHARE * axis.1);
        let softness = grid_softness();
        let sizes = usize::try_from(grid_sizes())
            .unwrap_or(GRID_SIZES_MOST)
            .clamp(1, GRID_SIZES_MOST);
        let mut steps = [step as f32; GRID_SIZES_MOST];
        for size in 1..sizes {
            steps[size] = steps[size - 1] * grid_major() as f32;
        }
        FloorGrid {
            x_of: along_z.cross(at_origin),
            z_of: at_origin.cross(along_x),
            weight_of: along_x.cross(along_z),
            ahead: along_x.dot(along_z.cross(at_origin)),
            depth_at_one: project(&self.projection, viewport, Vec3::new(0.0, 0.0, BACK))
                .map_or(FAR, |point| point.depth),
            haze: (
                (floor_far().0 * height) as f32,
                (floor_far().1 * height) as f32,
            ),
            covers: [line.0, axis.0].map(|width| Cover::of(width, softness)),
            shares,
            fade: (
                (floor_fade().0 * scale) as f32,
                (floor_fade().1 * scale) as f32,
            ),
            steps,
            sizes,
            faintest,
            per_faint: [shares.0, shares.1].map(|top| top / (top - faintest).max(f32::EPSILON)),
            tinted: grid_average_tint(),
            major: grid_major(),
            inks: (grid_ink(), grid_major_ink()),
            axes: floor_axes(),
            rows: (viewport.y, viewport.bottom()),
        }
    }

    /// The outline of the cube of the entity `chosen`, over everything or in the scene
    /// (`editor.chart.chosen_over_scene`).
    fn chosen(&self, target: &mut impl Draw, chosen: Solid, scale: f64) {
        let size = to_pixels(chosen_points(), scale);
        let over = theme::chart().chosen_over_scene;
        for edge in box_edges(chosen) {
            self.segment(target, edge, chosen_ink(), size, over);
        }
    }

    /// The height of the view in metres at the depth of `at`, and how many pixels a metre is
    /// there.
    fn height_at(&self, at: Vec3) -> (f32, f32) {
        let depth = (-self.in_view(at).z).max(near());
        let height = TWICE_F32 * depth * self.reach;
        (height, self.viewport.h.max(1) as f32 / height)
    }

    /// The length of a handle of the entity chosen, `at` with its half size `half`, in metres: the
    /// share of the height of the view the web editor gives it, by the distance of the entity
    /// from the eye rather than its depth (as the web's, a little longer off the middle), never
    /// past the reach it allows round the entity.
    fn handle_length(&self, Solid { at, half, .. }: Solid) -> f32 {
        let (height, _) = self.height_at(at);
        let seen = self.in_view(at);
        let off_middle = seen.length().max(near()) / (-seen.z).max(near());
        let length = handle_share() * height * off_middle;
        let radius = half.length();
        if radius > 0.0 {
            length.min(theme::chart().handle_reach as f32 * radius)
        } else {
            length
        }
    }

    /// The points of the ring of the axis `axis` round `at`, `radius` metres from it, the first
    /// again at its end.
    fn ring(at: Vec3, axis: usize, radius: f32) -> impl Iterator<Item = Vec3> {
        let across = AXIS_DIRECTIONS[(axis + 1) % AXES] * radius;
        let up = AXIS_DIRECTIONS[(axis + AXES - 1) % AXES] * radius;
        (0..=RING_PIECES).map(move |piece| {
            let (sine, cosine) = sin_cos_f32(piece as f32 * (TAU / RING_PIECES as f32));
            at + across * cosine + up * sine
        })
    }

    /// Gives `each` the parts of the handles of `tool` on the entity `chosen`, in the world, with
    /// their axis: what every view draws, and what the pointer takes. Arrows along the axes of the
    /// world to move, rings about them to turn, arms along its own axes to scale.
    fn each_stroke(&self, chosen: Solid, tool: PoseWay, mut each: impl FnMut(usize, Stroke)) {
        let length = self.handle_length(chosen);
        let (shaft, tip) = (
            theme::chart().handle_shaft_radius as f32 * length,
            HANDLE_TIP_RADIUS * length,
        );
        let at = chosen.at;
        let (directions, point) = match tool {
            PoseWay::Turn => {
                for axis in 0..AXES {
                    let radii = (shaft, shaft);
                    let starts = Self::ring(at, axis, length);
                    for ends in starts.zip(Self::ring(at, axis, length).skip(1)) {
                        each(axis, Stroke { ends, radii });
                    }
                }
                return;
            }
            PoseWay::Move => (AXIS_DIRECTIONS, 0.0),
            PoseWay::Scale => (chosen.axes(), tip),
        };
        let base = length * (1.0 - HANDLE_TIP);
        for (axis, along) in directions.into_iter().enumerate() {
            each(
                axis,
                Stroke {
                    ends: (at, at + along * base),
                    radii: (shaft, shaft),
                },
            );
            for side in [1.0, BACK] {
                let ends = (at + along * (side * base), at + along * (side * length));
                let radii = (tip, point);
                each(axis, Stroke { ends, radii });
            }
        }
    }

    /// The axis of the handle of `tool` on the entity `chosen` under `point`, in pixels, `scale`
    /// pixels to the point, if any: the nearest within [`grab_points()`].
    pub(crate) fn handle_under(
        &self,
        (chosen, tool): (Solid, PoseWay),
        point: (f64, f64),
        scale: f64,
    ) -> Option<usize> {
        let grab = grab_points() * scale;
        let mut nearest: Option<(f64, usize)> = None;
        self.each_stroke(chosen, tool, |axis, stroke| {
            let (from, to) = stroke.ends;
            let (Some(from), Some(to)) = (self.screen_of(from), self.screen_of(to)) else {
                return;
            };
            let distance = distance_to_segment(point, from, to);
            if distance <= grab && nearest.is_none_or(|(best, _)| distance < best) {
                nearest = Some((distance, axis));
            }
        });
        nearest.map(|(_, axis)| axis)
    }

    /// Where the view shows the point of the arrow along x of the entity `chosen`, in pixels.
    #[cfg(feature = "self-test")]
    pub(crate) fn arrow_point(&self, chosen: Solid) -> Option<(f64, f64)> {
        self.screen_of(chosen.at + Vec3::X * self.handle_length(chosen))
    }

    /// The handle `axis` of `tool` on the entity `chosen`, taken at `point` of the view, in pixels,
    /// `ray` the ray through it: a ring slides along its tangent there.
    pub(crate) fn grip(
        &self,
        (chosen, tool): (Solid, PoseWay),
        axis: usize,
        (point, ray): ((f64, f64), &Ray),
    ) -> Option<Grip> {
        let at = chosen.at;
        let reach = self.handle_length(chosen);
        let (origin, along) = match tool {
            PoseWay::Move => (at, *AXIS_DIRECTIONS.get(axis)?),
            PoseWay::Scale => {
                let along = *chosen.axes().get(axis)?;
                // Taken on the other side, it is drawn outwards from there.
                let side = along_axis(ray, at, along)?;
                (at, if side < 0.0 { -along } else { along })
            }
            PoseWay::Turn => {
                let away = |on: &Vec3| {
                    self.screen_of(*on)
                        .map_or(f64::INFINITY, |(x, y)| (x - point.0).hypot(y - point.1))
                };
                // Seen by its edge, a ring shows two points at one place: within half a piece of
                // the pointer, the nearest to the eye is the one a person takes.
                let (_, per_metre) = self.height_at(at);
                let half_piece = f64::from(reach * per_metre * HALF * TAU / RING_PIECES as f32);
                let nearest = Self::ring(at, axis, reach)
                    .map(|on| away(&on))
                    .fold(f64::INFINITY, f64::min);
                let from_eye = |on: &Vec3| (*on - self.eye).length();
                let on = Self::ring(at, axis, reach)
                    .filter(|on| away(on) <= nearest + half_piece)
                    .min_by(|one, other| from_eye(one).total_cmp(&from_eye(other)))?;
                let about = *AXIS_DIRECTIONS.get(axis)?;
                let tangent = about.cross(on - at);
                // Across the view: towards the eye, the pointer would slide it without an end.
                let sight = ray.direction().normalize();
                (on, (tangent - sight * tangent.dot(sight)).try_normalize()?)
            }
        };
        let grab = along_axis(ray, origin, along)?;
        Some(Grip {
            origin,
            along,
            grab,
            reach,
        })
    }

    /// The handles of `tool` on the entity `chosen`, over everything, as the web editor's: to move,
    /// on each axis a thin shaft from its centre to the base of a tip, the tip, and a tip alone on
    /// the other side; the axis `lit` (under the pointer or dragged) in yellow.
    fn handles(
        &self,
        target: &mut impl Draw,
        (chosen, tool): (Solid, PoseWay),
        lit: Option<usize>,
    ) {
        let (_, per_metre) = self.height_at(chosen.at);
        let inks = handle_inks_lit(lit);
        self.each_stroke(chosen, tool, |axis, Stroke { ends, radii }| {
            let ink = inks[axis];
            if radii.1 == 0.0 {
                self.tip(target, ends, radii.0 * per_metre, ink);
            } else {
                let size = ((TWICE_F32 * radii.0 * per_metre).round() as i64).max(1);
                self.segment(target, ends, ink, size, true);
            }
        });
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
            corner(base.0, base.1, BACK),
            peak,
            ink,
        );
    }

    /// Where the point `at` of the world is in the view, in pixels, if in front of the eye.
    pub(crate) fn screen_of(&self, at: Vec3) -> Option<(f64, f64)> {
        self.point_on_screen(at)
            .map(|point| (f64::from(point.x), f64::from(point.y)))
    }

    /// The point `at` of the world on the screen, with its depth, if in front of the near plane.
    fn point_on_screen(&self, at: Vec3) -> Option<ScreenPoint> {
        let in_view = self.in_view(at);
        if near_plane().signed_distance(in_view) < 0.0 {
            return None;
        }
        project(&self.projection, self.viewport, in_view)
    }

    /// The box `solid` of an entity, of colour `tint`: its faces turned to the eye, lit, cut at
    /// the near plane. Nothing when the eye is inside it, nor when it lies wholly behind the eye or
    /// beside the field of view (nothing projected).
    pub(crate) fn cube(&self, target: &mut impl Draw, solid: Solid, tint: Pixel) {
        let Solid { at, half, turn } = solid;
        let turned = turn != Quat::IDENTITY;
        let centre = self.in_view(at);
        let near = near_plane();
        let reach = half.length();
        let distance = near.signed_distance(centre);
        if distance < -reach || self.beside_the_field(centre, reach) {
            return;
        }
        let corners: [Vec3; CORNERS] = std::array::from_fn(|corner| {
            let mut offset = corner_offset(corner) * half;
            if turned {
                offset = turn.rotate(offset);
            }
            centre + self.basis[0] * offset.x + self.basis[1] * offset.y + self.basis[2] * offset.z
        });
        let whole = distance >= reach;
        let projected: [Option<ScreenPoint>; CORNERS] = if whole {
            corners.map(|corner| project(&self.projection, self.viewport, corner))
        } else {
            [None; CORNERS]
        };
        // The eye as the box sees it, from its centre along its own axes.
        let mut from_eye = self.eye - at;
        let mut shades = self.shades;
        if turned {
            from_eye = turn.conjugate().rotate(from_eye);
            shades = shades_of(turn.conjugate().rotate(self.light));
        }
        for (face, shade) in CUBE_FACES.iter().zip(shades) {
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
                for pair in points[1..count].windows(SPAN_ENDS) {
                    if let [Some(b), Some(c)] = pair {
                        target.fill_triangle(first, *b, *c, color);
                    }
                }
            }
        }
    }

    /// The dot of an entity at `at`, of colour `tint`, `size` pixels.
    fn dot(&self, target: &mut impl Draw, at: Vec3, tint: Pixel, size: i64) {
        if let Some(point) = self.point_on_screen(at) {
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

/// The light of each face of a box, `light` where it comes from along the axes of the box.
fn shades_of(light: Vec3) -> [f32; FACES] {
    CUBE_FACES.map(|face| ambient() + diffuse() * face.normal.dot(light).max(0.0))
}

/// The pixels of `points` points at `scale`, at least one.
fn to_pixels(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}

/// The ray from the eye of `camera` through the point `point` of `viewport`, in pixels, into the
/// world, through its field of view: what a click there points at.
pub(crate) fn ray_through(camera: &Camera, viewport: Rect, (x, y): (f64, f64)) -> Ray {
    let (width, height) = (viewport.w.max(1) as f64, viewport.h.max(1) as f64);
    let across = ((x - viewport.x as f64) / width * TWICE_F64 - 1.0) as f32;
    let up = (1.0 - (y - viewport.y as f64) / height * TWICE_F64) as f32;
    let reach = tan_f32(camera.field() * HALF);
    let aspect = (width / height) as f32;
    let direction = camera
        .rotation()
        .rotate(Vec3::new(across * reach * aspect, up * reach, BACK));
    Ray::new(camera.eye(), direction, f32::INFINITY)
}

/// How far along `ray` it enters the box `solid`, in lengths of its direction, if it meets it.
fn enters(ray: &Ray, solid: Solid) -> Option<f32> {
    // Seen from the box: its own axes, its centre at the origin.
    let into = solid.turn.conjugate();
    let own = Ray::new(
        into.rotate(ray.origin() - solid.at),
        into.rotate(ray.direction()),
        f32::INFINITY,
    );
    own.enters_aabb(&Aabb::from_center_half_extent(Vec3::ZERO, solid.half))
}

/// How far from the start of `ray` is the centre of the box `solid` of an entity, if the ray meets
/// it: of two met, the nearer is the one seen.
pub(crate) fn hit(ray: &Ray, solid: Solid) -> Option<f32> {
    enters(ray, solid).map(|_| (solid.at - ray.origin()).length())
}

/// Where `ray` enters the box `solid` of an entity, if it meets it.
pub(crate) fn met(ray: &Ray, solid: Solid) -> Option<Vec3> {
    enters(ray, solid).map(|way| ray.origin() + ray.direction() * way)
}

/// Where `ray` meets the floor, no farther than the camera ever goes from its target.
pub(crate) fn met_floor(ray: &Ray) -> Option<Vec3> {
    let way = -ray.origin().y / ray.direction().y;
    let at = ray.origin() + ray.direction() * way;
    (way > 0.0 && way.is_finite() && (at - ray.origin()).length() <= max_distance()).then_some(at)
}

/// What an orbit turns around, but the target of `camera`, as the settings `rules` say: the middle
/// `chosen` of what is chosen, while `viewport` shows it; else what is `under` the pointer.
pub(crate) fn orbit_pivot(
    (camera, viewport): (&Camera, Rect),
    rules: &crate::settings::NavigationSettings,
    chosen: Option<Vec3>,
    under: impl FnOnce() -> Option<Vec3>,
) -> Option<Vec3> {
    let shown = |at: &Vec3| {
        (Scene::new(camera, viewport, None).screen_of(*at)).is_some_and(|(x, y)| {
            let (left, top) = (viewport.x as f64, viewport.y as f64);
            (left..=left + viewport.w as f64).contains(&x)
                && (top..=top + viewport.h as f64).contains(&y)
        })
    };
    chosen
        .filter(|_| rules.orbit_selection)
        .filter(shown)
        .or_else(|| rules.orbit_pointer.then(under).flatten())
}

/// Fixed (math): the sides of a rectangle, as many as its corners.
pub(crate) const SIDES: usize = 4;

/// The corners, in the world, of the rectangle `drawn` of the view `viewport` of `camera`: as far as
/// what it looks at, so that they are drawn as what is chosen is.
pub(crate) fn rectangle_corners(camera: &Camera, viewport: Rect, drawn: Rect) -> [Vec3; SIDES] {
    let (left, top) = (drawn.x as f64, drawn.y as f64);
    let (right, bottom) = (drawn.right() as f64, drawn.bottom() as f64);
    [(left, top), (right, top), (right, bottom), (left, bottom)].map(|at| {
        let ray = ray_through(camera, viewport, at);
        ray.origin() + ray.direction().normalize() * camera.distance
    })
}

/// The sides of the rectangle of these corners.
fn sides_of(corners: [Vec3; SIDES]) -> impl Iterator<Item = (Vec3, Vec3)> {
    (0..SIDES).map(move |side| (corners[side], corners[(side + 1) % SIDES]))
}

/// A rectangle of the view of a camera, in shares of the view, and what it touches.
pub(crate) struct SharedArea {
    scene: Scene,
    /// Left, top, right, bottom.
    sides: [f64; SIDES],
}

/// Fixed (math): the height, in pixels, of the view [`SharedArea`] lays what it reads on; shares
/// are read from it, whatever the size of the view shown.
const SHARED_HEIGHT: i64 = 1 << 16;

impl SharedArea {
    /// The rectangle between the corners `one` and `other`, seen by `camera`.
    pub(crate) fn new(camera: &Camera, (one, other): ((f32, f32), (f32, f32))) -> Self {
        let (_, aspect) = camera.lens;
        let width = (f64::from(aspect) * SHARED_HEIGHT as f64) as i64;
        let across = |x: f32| f64::from(x) * width as f64;
        let down = |y: f32| f64::from(y) * SHARED_HEIGHT as f64;
        Self {
            scene: Scene::new(camera, Rect::new(0, 0, width, SHARED_HEIGHT), None),
            sides: [
                across(one.0.min(other.0)),
                down(one.1.min(other.1)),
                across(one.0.max(other.0)),
                down(one.1.max(other.1)),
            ],
        }
    }

    /// Whether it touches the box of an entity as the view shows it, or holds it `whole`.
    pub(crate) fn takes(&self, solid: Solid, whole: bool) -> bool {
        let [left, top, right, bottom] = self.sides;
        let mut bounds: Option<[f64; SIDES]> = None;
        for corner in 0..CORNERS {
            let Some((x, y)) = self.scene.screen_of(solid.point(corner_offset(corner))) else {
                // Behind the eye: never whole in the view.
                if whole {
                    return false;
                }
                continue;
            };
            let [low_x, low_y, high_x, high_y] = bounds.unwrap_or([x, y, x, y]);
            bounds = Some([low_x.min(x), low_y.min(y), high_x.max(x), high_y.max(y)]);
        }
        bounds.is_some_and(|[low_x, low_y, high_x, high_y]| {
            if whole {
                left <= low_x && top <= low_y && high_x <= right && high_y <= bottom
            } else {
                low_x <= right && left <= high_x && low_y <= bottom && top <= high_y
            }
        })
    }
}

/// The three axes of the world, x, y and z: those an entity is moved along.
/// Fixed (math): the directions of the axes x, y and z.
pub(crate) const AXIS_DIRECTIONS: [Vec3; AXES] = [Vec3::X, Vec3::Y, Vec3::Z];

/// How near a handle of the entity chosen the mouse takes it, in points, as the web editor's.
fn grab_points() -> f64 {
    theme::chart().handle_grab_points
}

/// Fixed (math): below this, a ray runs along an axis: no point of the axis is nearer it than
/// another.
const PARALLEL: f32 = 1.0e-6;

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
    let side = |bit: usize| if corner & bit == 0 { BACK } else { 1.0 };
    let [x, y, z] = CORNER_BITS;
    Vec3::new(side(x), side(y), side(z))
}

/// The twelve edges of the box `solid`.
fn box_edges(solid: Solid) -> impl Iterator<Item = (Vec3, Vec3)> {
    let corner_at = move |corner: usize| solid.point(corner_offset(corner));
    (0..CORNERS).flat_map(move |corner| {
        let ends = CORNER_BITS.into_iter().filter(move |bit| corner & bit == 0);
        ends.map(move |bit| (corner_at(corner), corner_at(corner | bit)))
    })
}

/// An ink as the engine takes it: red, green, blue, opaque.
fn engine_ink([blue, green, red, _]: Pixel) -> [u8; CHANNELS] {
    [red, green, blue, u8::MAX]
}

/// The grid of the floor as the engine draws it: the measures of [`Scene::floor_grid`], the engine
/// reading the camera itself. `scale` pixels to the point, its finest cells `step` metres wide.
fn engine_grid(scale: f64, step: f64) -> GridLines {
    let pixels = |points: f64| (points * scale) as f32;
    let ends = |(first, last): (f64, f64)| [first as f32, last as f32];
    let [(_, axis_z), (_, axis_x)] = floor_axes();
    GridLines {
        step: step as f32,
        sizes: grid_sizes(),
        major: t3dd_base::saturated_u32_of(grid_major().unsigned_abs()),
        shares: [grid_ink_share(), AXIS_INK_SHARE],
        widths_px: [pixels(grid_points()), pixels(axis_points())],
        softness: grid_softness(),
        fade_px: [pixels(floor_fade().0), pixels(floor_fade().1)],
        faintest: grid_faintest(),
        haze: ends(floor_far()),
        haze_least_m: floor_far_least() as f32,
        inks: [grid_ink(), grid_major_ink()].map(engine_ink),
        axes: [axis_x, axis_z].map(engine_ink),
        tinted: grid_average_tint(),
    }
}

/// What the engine draws over the entities of the view: the grid and the axes of the floor, which
/// they hide, then the outline of the entities chosen (hidden too when the person asks it), the
/// handles and the rectangle that chooses, seen through them. The room of the lists is used again
/// from one image to the next.
#[derive(Debug, Default)]
pub(crate) struct ViewAids {
    batches: [HelperBatch; AID_BATCHES],
}

/// Fixed (structure): the grid, the outline, the handles, the rectangle that chooses.
const AID_BATCHES: usize = 4;

impl ViewAids {
    /// What `shot` shows in `view`, `scale` pixels to the point. Allocates nothing once warm.
    pub(crate) fn of(&mut self, view: Rect, scale: f64, shot: &Shot<'_>) -> &[HelperBatch] {
        let [floor, outline, handles, rectangle] = &mut self.batches;
        // A batch of lines without a line draws nothing.
        floor.kind = if theme::chart().floor_shown {
            HelperKind::Grid
        } else {
            HelperKind::Lines
        };
        floor.origin = in_world(Vec3::new(0.0, axis_lift(), 0.0));
        floor.grid = engine_grid(scale, shot.grid_step);
        outline.kind = HelperKind::Lines;
        handles.kind = HelperKind::Handles;
        rectangle.kind = HelperKind::Lines;
        for batch in [&mut *outline, &mut *handles, &mut *rectangle] {
            batch.depth = HelperDepth::OnTop;
            batch.items.clear();
        }
        if !theme::chart().chosen_over_scene {
            outline.depth = HelperDepth::Tested;
        }
        // Their points are counted from the centre of the entity that leads: a move alone changes
        // that; without it, from what else shows.
        let chosen = shot.chosen.into_iter().chain(shot.others.iter().copied());
        let from =
            (chosen.clone().next().map(|solid| solid.at)).or(shot.rectangle.map(|[at, ..]| at));
        let Some(centre) = from else {
            return &self.batches;
        };
        outline.origin = in_world(centre);
        (handles.origin, rectangle.origin) = (outline.origin, outline.origin);
        let item = |(from, to): (Vec3, Vec3), ink, widths| HelperItem {
            from,
            to,
            color: engine_ink(ink),
            widths,
        };
        let size = to_pixels(chosen_points(), scale) as f32;
        let edge_from_centre = |(from, to): (Vec3, Vec3)| {
            item(
                (from - centre, to - centre),
                chosen_ink(),
                [size; SPAN_ENDS],
            )
        };
        if theme::chart().chosen_shown {
            let edges = chosen.flat_map(box_edges).map(edge_from_centre);
            outline.items.extend(edges);
        }
        let sides = shot.rectangle.into_iter().flat_map(sides_of);
        rectangle.items.extend(sides.map(edge_from_centre));
        if let Some(on) = shot.chosen.zip(shot.handles) {
            let scene = Scene::new(shot.camera, view, None);
            let inks = handle_inks_lit(shot.lit);
            scene.each_stroke(on.0, on.1, |axis, Stroke { ends, radii }| {
                let from_centre = (ends.0 - centre, ends.1 - centre);
                let widths = [TWICE_F32 * radii.0, TWICE_F32 * radii.1];
                handles.items.push(item(from_centre, inks[axis], widths));
            });
        }
        &self.batches
    }
}

/// What the view draws, besides the world: the camera, the entity chosen that leads (its box) and
/// the others chosen, the direction towards the sun; the tool whose handles show on the entity
/// chosen (the tool that chooses has none), and the axis of the one lit;
/// the step of the grid chosen in the bar of the view, in metres: the finest cells of the floor.
pub(crate) struct Shot<'a> {
    pub(crate) camera: &'a Camera,
    pub(crate) grid_step: f64,
    pub(crate) chosen: Option<Solid>,
    pub(crate) others: &'a [Solid],
    /// The corners of the rectangle that chooses, while it is drawn ([`rectangle_corners`]).
    pub(crate) rectangle: Option<[Vec3; SIDES]>,
    pub(crate) towards_light: Option<Vec3>,
    pub(crate) handles: Option<PoseWay>,
    pub(crate) lit: Option<usize>,
}

/// The axes x, y and z of the world as `camera` sees them: right, up, towards the eye; for the
/// mark of the axes over the view.
pub(crate) fn axes_seen(camera: &Camera) -> [[f32; AXES]; AXES] {
    axes_in_view(&camera.view()).map(|seen| [seen.x, seen.y, seen.z])
}

/// The axes x, y and z of the world through `view`.
fn axes_in_view(view: &Affine) -> [Vec3; AXES] {
    AXIS_DIRECTIONS.map(|axis| view.transform_vector(axis.to_aligned()).store())
}

/// Draws what the view of `scene` shows into `target`, `scale` pixels to the point, after its
/// ground: every entity of `swarm` shown that has a shape as a box (a dot past [`cubes_at_most()`]),
/// the grid and the axes of the floor laid under them, the entity chosen of `shot` outlined with
/// its axes.
fn sketch(
    target: &mut impl Draw,
    scene: &Scene,
    (scale, swarm, shot): (f64, &mut Swarm, &Shot<'_>),
) -> Result<(), String> {
    let as_dots = swarm.entities() > cubes_at_most();
    let dot = to_pixels(dot_entity_points(), scale);
    swarm.visit(|_, seen| {
        if !seen.shown || !seen.kind.has_shape() {
            return;
        }
        if as_dots {
            scene.dot(target, seen.at, seen.tint.pixel(), dot);
        } else {
            scene.cube(target, seen.solid(), seen.tint.pixel());
        }
    })?;
    // The floor over what lies under it (the ground, a plane on the floor), under the entities.
    if theme::chart().floor_shown {
        target.floor(&scene.floor_grid(scale, shot.grid_step));
    }
    if theme::chart().chosen_shown {
        for other in shot.others {
            scene.chosen(target, *other, scale);
        }
    }
    for side in shot.rectangle.into_iter().flat_map(sides_of) {
        let size = to_pixels(chosen_points(), scale);
        scene.segment(target, side, chosen_ink(), size, true);
    }
    if let Some(chosen) = shot.chosen {
        if theme::chart().chosen_shown {
            scene.chosen(target, chosen, scale);
        }
        if let Some(tool) = shot.handles {
            scene.handles(target, (chosen, tool), shot.lit);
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
    /// Its rows are cut into bands as the settings `view` say (`editor.view.*`).
    pub(crate) fn new(largest_pixels: usize, view: &crate::settings::ViewSettings) -> Self {
        let threads = crate::bands::threads(usize::try_from(view.threads_most).unwrap_or(1));
        // The bands asked, exactly; else the rule, so many bands a thread.
        let count = match usize::try_from(view.bands).unwrap_or(0) {
            0 => threads * usize::try_from(view.bands_per_thread).unwrap_or(1),
            bands => bands,
        };
        Self::with_threads(largest_pixels, (threads, count))
    }

    /// The same, drawn on `threads` threads (the one that draws among them), `count` bands in all.
    pub(crate) fn with_threads(largest_pixels: usize, threads: (usize, usize)) -> Self {
        Self {
            bands: Bands::new(largest_pixels, threads),
        }
    }

    /// Draws the world of `swarm` into the `viewport` of `canvas`, `scale` pixels to the point:
    /// the sky, the grid, the axes, every entity shown that has a shape as a box (a dot past
    /// [`cubes_at_most()`]), the entity chosen outlined with its axes. No allocation once the marks
    /// of a first image and the bands of the largest view are reserved.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        viewport: Rect,
        scale: f64,
        swarm: &mut Swarm,
        shot: &Shot<'_>,
    ) -> Result<(), String> {
        if !viewport.fits(canvas) {
            return Ok(());
        }
        let scene = Scene::new(shot.camera, viewport, shot.towards_light);
        sketch(self.bands.sketch(viewport), &scene, (scale, swarm, shot))?;
        self.bands.draw(canvas)
    }

    /// Lays the last image of the view drawn into `canvas` again, where it was drawn: an image for
    /// the interface alone draws no view.
    pub(crate) fn lay_kept(&self, canvas: &mut Canvas) {
        self.bands.lay(canvas);
    }
}

/// Leaves nothing painted in `area` of `canvas`: the view of the engine shows through it, under what
/// the interface draws there next, each pixel by its opacity.
pub(crate) fn clear(canvas: &mut Canvas, area: Rect) {
    let (x, y, w, h) = area.numbers();
    canvas.fill(x, y, w, h, Pixel::default());
}

/// A fingerprint of the pixels of `viewport` in `canvas`: one in [`FINGERPRINT_STRIDE`] across and
/// down. Two images that differ in what the view shows differ in it, but for a change smaller than
/// its stride. What lies in `live` is not read: it follows the time, not the view (the pill of the
/// debugging, whose numbers are those of the images).
#[cfg(any(test, feature = "self-test"))]
pub(crate) fn fingerprint(canvas: &Canvas, viewport: Rect, live: Option<Rect>) -> u64 {
    let lives = |x: i64, y: i64| {
        live.is_some_and(|live| {
            (live.x..live.right()).contains(&x) && (live.y..live.bottom()).contains(&y)
        })
    };
    let mut hash = t3dd_base::Fnv::start();
    for y in (viewport.y..viewport.bottom()).step_by(FINGERPRINT_STRIDE) {
        for x in (viewport.x..viewport.right()).step_by(FINGERPRINT_STRIDE) {
            if lives(x, y) {
                continue;
            }
            hash = hash.bytes(&canvas.pixel(x, y).unwrap_or_default());
        }
    }
    hash.value()
}

// The tests of the drawing read the canvas by the aids of the tests of the controls, held only with
// the debug assertions (`t3dd_controls`, option `test-support`); the measure below is built for
// release, without them.
#[cfg(all(test, debug_assertions))]
mod tests {
    use super::measure::{camera_written, maintainer_cameras};
    use super::*;
    use t3dd_controls::canvas::rgb;
    use t3dd_controls::widgets::test_kit::{canvas as test_canvas, count_of};
    use t3dd_renderer::helpers::grid::{GridView, Inks, color_at};

    const VIEW: Rect = Rect {
        x: 10,
        y: 20,
        w: 200,
        h: 100,
    };
    const RED: Pixel = rgb(255, 0, 0);
    const BLUE: Pixel = rgb(0, 0, 255);

    /// An orbit around a point leaves it where the view shows it, as far from the eye; around what
    /// the camera looks at, it is its own turn. Fault posed: the point not taken → it slides away.
    #[test]
    fn an_orbit_around_a_point_leaves_it_where_it_is_seen() {
        let pivot = Vec3::new(3.0, 1.0, -2.0);
        let start = Camera::start();
        let mut camera = start;
        camera.turn_around(pivot, 0.7, 0.2);
        let seen = |camera: &Camera| Scene::new(camera, VIEW, None).screen_of(pivot);
        let (Some(before), Some(after)) = (seen(&start), seen(&camera)) else {
            panic!("in front of the eye");
        };
        assert!((before.0 - after.0).hypot(before.1 - after.1) < 0.1);
        let far = |camera: &Camera| (camera.eye() - pivot).length();
        assert!(near(far(&start), far(&camera)));
        assert_ne!(start.yaw_pitch(), camera.yaw_pitch());
        let (mut around, mut turned) = (start, start);
        around.turn_around(start.target(), 0.3, 0.1);
        turned.turn(0.3, 0.1);
        assert!((around.eye() - turned.eye()).length() < 1.0e-4);
    }

    /// Each side stands the eye on it, the target and the distance kept.
    #[test]
    fn a_side_stands_the_eye_on_it() {
        for (side, way) in [
            (ViewSide::Front, Vec3::Z),
            (ViewSide::Back, -Vec3::Z),
            (ViewSide::Right, Vec3::X),
            (ViewSide::Left, -Vec3::X),
            (ViewSide::Top, Vec3::Y),
            (ViewSide::Bottom, -Vec3::Y),
        ] {
            let mut camera = Camera::start();
            let far = (camera.eye() - camera.target()).length();
            camera.face(side);
            let from = camera.eye() - camera.target();
            assert!((from - way * far).length() < 1.0e-4, "{side:?}: {from:?}");
        }
    }

    /// The corners of the rectangle that chooses are seen where the pointer drew them.
    #[test]
    fn the_rectangle_is_seen_where_it_is_drawn() {
        let camera = Camera::start();
        let drawn = Rect::new(VIEW.x + 20, VIEW.y + 10, 80, 40);
        let scene = Scene::new(&camera, VIEW, None);
        let seen = rectangle_corners(&camera, VIEW, drawn).map(|at| scene.screen_of(at));
        for (seen, x, y) in [
            (seen[0], drawn.x, drawn.y),
            (seen[2], drawn.right(), drawn.bottom()),
        ] {
            let Some(at) = seen else {
                panic!("in front of the eye");
            };
            assert!((at.0 - x as f64).hypot(at.1 - y as f64) < 0.1, "{at:?}");
        }
    }

    /// An orbit turns around what is chosen while the view shows it, else around what is under the
    /// pointer, each as its setting says; else around what the camera looks at.
    #[test]
    fn an_orbit_turns_around_what_its_settings_say() {
        let camera = Camera::start();
        let mut rules = crate::settings::NavigationSettings::default();
        let chosen = camera.target();
        let behind = camera.eye() + (camera.eye() - chosen);
        let under = Vec3::new(1.0, 0.0, 1.0);
        let pivot = |rules: &_, chosen| orbit_pivot((&camera, VIEW), rules, chosen, || Some(under));
        assert_eq!(pivot(&rules, Some(chosen)), Some(chosen));
        assert_eq!(pivot(&rules, Some(behind)), None, "out of the view");
        assert_eq!(pivot(&rules, None), None);
        rules.orbit_pointer = true;
        assert_eq!(pivot(&rules, Some(chosen)), Some(chosen), "chosen first");
        assert_eq!(pivot(&rules, None), Some(under));
        rules.orbit_selection = false;
        assert_eq!(pivot(&rules, Some(chosen)), Some(under));
    }

    /// The point under the pointer: where the ray enters a cube, or meets the floor ahead.
    #[test]
    fn a_ray_meets_the_face_of_a_cube_and_the_floor_ahead() {
        let down = Ray::new(Vec3::new(0.0, 5.0, 0.0), -Vec3::Y, f32::INFINITY);
        let cube = Solid::still(Vec3::new(0.0, 1.0, 0.0), Vec3::splat(0.5));
        assert_eq!(met(&down, cube), Some(Vec3::new(0.0, 1.5, 0.0)));
        assert_eq!(
            met(&down, Solid::still(Vec3::new(9.0, 1.0, 0.0), Vec3::ONE)),
            None
        );
        assert_eq!(met_floor(&down), Some(Vec3::ZERO));
        let up = Ray::new(Vec3::Y, Vec3::Y, f32::INFINITY);
        assert_eq!(met_floor(&up), None);
    }

    fn projection() -> Mat4 {
        perspective_infinite_reverse(field_of_view(), 2.0, super::near())
    }

    fn canvas() -> Canvas {
        test_canvas(240, 140)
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
        assert!(near(middle.depth, super::near() / 5.0));
        // At the top edge of the field of view, the top of the view; at the side, its side.
        let half_height = 5.0 * t3dd_math::transcendental::tan_f32(field_of_view() * HALF);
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
        assert!(near(to.z, -super::near()));
        assert_eq!(cut_segment(&plane, Vec3::Z, Vec3::Z * 2.0), None);
    }

    #[test]
    fn a_triangle_out_of_view_draws_nothing() {
        let mut image = canvas();
        let before = image.bytes().to_vec();
        let mut depth = vec![FAR; 200 * 100];
        let mut floor_kept = FloorKept::default();
        let Some(mut target) = Target::new(&mut image, (&mut depth, &mut floor_kept), VIEW) else {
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
        let mut floor_kept = FloorKept::default();
        let Some(mut target) = Target::new(&mut image, (&mut depth, &mut floor_kept), VIEW) else {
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
                let inside = VIEW.contains_exact((x as f64, y as f64));
                assert_eq!(
                    inside,
                    image.pixel(x, y) != Some(Pixel::default()),
                    "{x}, {y}"
                );
            }
        }
    }

    /// What is laid over everything lies over what was laid so before it, a triangle as a line:
    /// the tip of a handle covers the outline and the shaft of another axis under it.
    #[test]
    fn a_tip_over_everything_covers_a_line_over_everything_laid_before_it() {
        let point = |x: f32, y: f32| ScreenPoint {
            x,
            y,
            depth: ON_TOP,
        };
        let mut image = canvas();
        let mut depth = vec![FAR; 200 * 100];
        {
            let mut floor_kept = FloorKept::default();
            let Some(mut target) = Target::new(&mut image, (&mut depth, &mut floor_kept), VIEW)
            else {
                panic!("a view");
            };
            target.line(point(40.0, 50.5), point(120.0, 50.5), RED, 3);
            let tip = [point(30.0, 20.0), point(130.0, 20.0), point(80.0, 90.0)];
            target.fill_triangle(tip[0], tip[1], tip[2], BLUE);
            // And a line over everything over the tip laid before it.
            target.line(point(60.0, 30.5), point(100.0, 30.5), RED, 3);
        }
        assert_eq!(image.pixel(80, 50), Some(BLUE), "the tip over the outline");
        assert_eq!(image.pixel(80, 30), Some(RED), "the outline over the tip");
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
        let mut camera = Camera::start();
        assert!(near(
            (camera.eye() - start_target()).length(),
            start_distance()
        ));
        camera.turn(0.1, 0.0);
        assert_ne!(camera.eye(), Camera::start().eye());
        camera.turn(0.0, 10.0);
        assert_eq!(camera.pitch, max_pitch());
        camera.approach(1000.0);
        assert_eq!(camera.distance, min_distance());
        camera.approach(-1000.0);
        assert_eq!(camera.distance, max_distance());
        camera = Camera::start();
        assert_eq!(camera, Camera::start());
        // The target is straight ahead: in the middle of the view.
        let scene = Scene::new(&camera, VIEW, None);
        let Some(middle) = project(&scene.projection, VIEW, scene.in_view(start_target())) else {
            panic!("in front");
        };
        assert!(near(middle.x, 110.0) && near(middle.y, 70.0), "{middle:?}");
    }

    /// Its head turned where it stands, the camera keeps its place and looks the other way, never
    /// past its bounds; a walk goes along the floor the way it looks, never up nor down, its target
    /// carried ahead; a flight goes the ways given at their length; a slide moves it in the plane of
    /// its view; the speed and the lens are kept when it goes back to its start.
    #[test]
    fn the_camera_turns_its_head_walks_flies_and_slides_its_target_carried_along() {
        let close = |a: Vec3, b: Vec3| (a - b).length() < 1e-4;
        let mut camera = Camera::start();
        let eye = camera.eye();
        camera.look(0.5, 0.2, 0.0);
        assert!(close(camera.eye(), eye), "the head turns where it stands");
        assert_ne!(camera.target, start_target());
        assert!(near(camera.yaw, start_yaw() + 0.5));
        assert!(
            near(camera.pitch, start_pitch() - 0.2),
            "looking up lowers the pitch"
        );
        camera.look(0.0, -100.0, 0.0);
        assert_eq!(camera.pitch, max_pitch(), "within its bounds");
        // A walk forward: along the floor, as far as asked, the target as far.
        let mut walker = Camera::start();
        let (eye, target) = (walker.eye(), walker.target);
        walker.look(0.0, 0.0, 2.0);
        let went = walker.eye() - eye;
        assert!(near(went.y, 0.0) && near(went.length(), 2.0), "{went:?}");
        assert!(close(walker.target - target, went));
        let gaze = walker.rotation().rotate(-Vec3::Z);
        assert!(went.dot(gaze) > 0.0, "forward is the way it looks");
        // A flight up and to the right, two metres along their sum.
        let mut flyer = Camera::start();
        let eye = flyer.eye();
        flyer.fly((0.0, 1.0, 1.0), 2.0);
        let went = flyer.eye() - eye;
        assert!(near(went.length(), 2.0) && went.y > 0.0, "{went:?}");
        let right = flyer.rotation().rotate(Vec3::X);
        assert!(went.dot(right) > 0.0);
        flyer.fly((0.0, 0.0, 0.0), 5.0);
        assert!(close(flyer.eye() - eye, went), "no way given: it stays");
        // A slide: its rotation and distance kept.
        let mut slider = Camera::start();
        slider.slide(1.0, -0.5);
        assert!(close(slider.target - start_target(), {
            let rotation = slider.rotation();
            rotation.rotate(Vec3::X) - rotation.rotate(Vec3::Y) * 0.5
        }));
        assert_eq!(slider.yaw_pitch(), Camera::start().yaw_pitch());
        // Back to its start, its speed kept.
        slider.set_speed(16.0);
        slider.restart();
        assert_eq!(slider.speed(), 16.0);
        assert_eq!(slider.target, start_target());
    }

    #[test]
    fn the_camera_frames_a_box_from_its_side_whole_in_view_and_a_point_on_where_it_stands() {
        let mut camera = Camera::start();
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
        assert!(near(reach, sin_f32(field_of_view() * HALF)), "{reach}");
        // In the middle of the view.
        let scene = Scene::new(&camera, VIEW, None);
        let Some(seen) = project(&scene.projection, VIEW, scene.in_view(middle)) else {
            panic!("in front");
        };
        assert!(near(seen.x, 110.0) && near(seen.y, 70.0), "{seen:?}");
        // A point, no shape: framed in its small box, within the bounds of the distance.
        camera.frame(Vec3::ZERO, Vec3::ZERO);
        let small = Vec3::splat(shapeless_frame()).length() / sin_f32(field_of_view() * HALF);
        assert!(near((camera.eye()).length(), small.max(min_distance())));
        // A box larger than the world: as far as the camera goes.
        camera.frame(Vec3::ZERO, Vec3::splat(1000.0));
        assert_eq!(camera.distance, max_distance());
    }

    /// A box framed in a view higher than wide is whole across it too: framed by the narrower of
    /// the two fields; and the camera sees through the field it is given, the image as a click.
    #[test]
    fn a_box_framed_in_a_tall_view_is_whole_across_it_and_the_field_given_is_the_one_seen() {
        let tall = Rect {
            x: 0,
            y: 0,
            w: 60,
            h: 200,
        };
        let aspect = tall.w as f32 / tall.h as f32;
        let middle = Vec3::new(2.0, 1.0, -1.0);
        let half = Vec3::new(1.0, 1.0, 1.0);
        for field in [30.0_f32, 50.0, 90.0].map(f32::to_radians) {
            let mut camera = Camera::start();
            camera.turn(0.3, 0.1);
            assert!(camera.set_lens(field, aspect));
            assert!(!camera.set_lens(field, aspect), "unchanged");
            camera.frame(middle, half);
            let scene = Scene::new(&camera, tall, None);
            for corner in 0..CORNERS {
                let at = middle + corner_offset(corner) * half;
                let Some(seen) = project(&scene.projection, tall, scene.in_view(at)) else {
                    panic!("in front");
                };
                assert!(
                    (0.0..=60.0).contains(&seen.x) && (0.0..=200.0).contains(&seen.y),
                    "{field}: the corner {corner} at {seen:?}"
                );
            }
            // A click at the top of the view points half the field above the middle.
            let ray = ray_through(&camera, tall, (30.0, 0.0));
            let ahead = ray_through(&camera, tall, (30.0, 100.0));
            let angle = ray
                .direction()
                .normalize()
                .dot(ahead.direction().normalize())
                .acos();
            assert!(near(angle, field * HALF), "{angle} for {field}");
        }
    }

    /// What a scene lays, counted.
    #[derive(Default)]
    struct Laid(usize);

    impl Draw for Laid {
        fn line(&mut self, _: ScreenPoint, _: ScreenPoint, _: Pixel, _: i64) {
            self.0 += 1;
        }

        fn floor(&mut self, _: &FloorGrid) {
            self.0 += 1;
        }

        fn fill_triangle(&mut self, _: ScreenPoint, _: ScreenPoint, _: ScreenPoint, _: Pixel) {
            self.0 += 1;
        }

        fn plot(&mut self, _: i64, _: i64, _: f32, _: Pixel, _: i64) {
            self.0 += 1;
        }
    }

    /// A box wholly beside the field of view, its corners all past one edge of the view, lays
    /// nothing (it is not projected); one whose middle shows is drawn.
    #[test]
    fn a_cube_beside_the_field_of_view_lays_nothing_and_one_in_it_is_drawn() {
        let scene = Scene::new(&Camera::start(), VIEW, None);
        let half = Vec3::splat(0.2);
        let (mut beside, mut seen) = (0, 0);
        for (x, z) in (-20..=20).flat_map(|x| (-20..=20).map(move |z| (x, z))) {
            let at = start_target() + Vec3::new(x as f32 * 1.5, 0.5, z as f32 * 1.5);
            let corners: [Option<ScreenPoint>; CORNERS] = std::array::from_fn(|corner| {
                project(
                    &scene.projection,
                    VIEW,
                    scene.in_view(at + corner_offset(corner) * half),
                )
            });
            let Some(corners) = corners.into_iter().collect::<Option<Vec<_>>>() else {
                continue;
            };
            let (left, top) = (VIEW.x as f32, VIEW.y as f32);
            let (right, bottom) = (left + VIEW.w as f32, top + VIEW.h as f32);
            // Past an edge by as much again as the box is wide on the screen: its ball too.
            let (low, high) = corners.iter().fold(
                ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)),
                |(low, high), point| {
                    (
                        (low.0.min(point.x), low.1.min(point.y)),
                        (high.0.max(point.x), high.1.max(point.y)),
                    )
                },
            );
            let wide = (high.0 - low.0).max(high.1 - low.1);
            let past = [
                high.0 + wide < left,
                low.0 - wide > right,
                high.1 + wide < top,
                low.1 - wide > bottom,
            ];
            let mut laid = Laid::default();
            scene.cube(&mut laid, Solid::still(at, half), rgb(200, 100, 50));
            if past.contains(&true) {
                beside += 1;
                assert_eq!(laid.0, 0, "a box beside the view at {at:?} laid {}", laid.0);
            }
            let middle = project(&scene.projection, VIEW, scene.in_view(at));
            if middle.is_some_and(|middle| {
                (left..right).contains(&middle.x) && (top..bottom).contains(&middle.y)
            }) {
                seen += 1;
                assert!(laid.0 > 0, "a box in view at {at:?} laid nothing");
            }
        }
        assert!(beside > 100 && seen > 100, "{beside} beside, {seen} seen");
    }

    #[test]
    fn a_cube_is_drawn_lit_and_a_camera_inside_it_sees_nothing() {
        // Some five metres away: the cube some twenty pixels wide.
        let mut camera = Camera::start();
        camera.approach(15.0);
        let scene = Scene::new(&camera, VIEW, None);
        let mut image = canvas();
        let mut depth = vec![FAR; 200 * 100];
        let mut floor_kept = FloorKept::default();
        let Some(mut target) = Target::new(&mut image, (&mut depth, &mut floor_kept), VIEW) else {
            panic!("a view");
        };
        let white = rgb(200, 200, 200);
        scene.cube(
            &mut target,
            Solid::still(start_target(), Vec3::splat(CUBE_HALF)),
            white,
        );
        let drawn = image
            .pixels()
            .iter()
            .filter(|pixel| **pixel != Pixel::default())
            .count();
        assert!(drawn > 100, "the cube shows ({drawn} pixels)");
        // Its faces turned to the light are lighter than the one turned away.
        let lit: Vec<Pixel> = image
            .pixels()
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
        let mut close = Camera::start();
        close.approach(1000.0);
        let scene = Scene::new(&close, VIEW, None);
        let mut image = canvas();
        let mut depth = vec![FAR; 200 * 100];
        let mut floor_kept = FloorKept::default();
        let Some(mut target) = Target::new(&mut image, (&mut depth, &mut floor_kept), VIEW) else {
            panic!("a view");
        };
        scene.cube(
            &mut target,
            Solid::still(scene.eye, Vec3::splat(CUBE_HALF)),
            white,
        );
        assert!(
            depth.iter().all(|value| *value == FAR),
            "inside a cube, nothing"
        );
        let mut floor_kept = FloorKept::default();
        let Some(mut target) = Target::new(&mut image, (&mut depth, &mut floor_kept), VIEW) else {
            panic!("a view");
        };
        // Its centre just past the reach of its side, the near plane through its corners.
        let ahead = scene.eye
            + (start_target() - scene.eye).normalize()
                * (CUBE_HALF * SQRT_3 + super::near() * HALF);
        scene.cube(
            &mut target,
            Solid::still(ahead, Vec3::splat(CUBE_HALF)),
            white,
        );
        for y in 0..140 {
            for x in 0..240 {
                let drawn = image.pixel(x, y) != Some(Pixel::default());
                assert!(
                    !drawn || VIEW.contains_exact((x as f64, y as f64)),
                    "{x}, {y}"
                );
            }
        }
        assert!(
            depth.iter().any(|value| *value != FAR),
            "the faces in front are drawn"
        );
    }

    #[test]
    fn a_click_picks_the_nearer_entity_under_it_and_nothing_beside() {
        let camera = Camera::start();
        let middle = VIEW.centre();
        let ray = ray_through(&camera, VIEW, middle);
        // Through the middle of the view: the target, straight ahead.
        let Some(at_target) = hit(&ray, Solid::still(start_target(), Vec3::splat(CUBE_HALF)))
        else {
            panic!("the target is met");
        };
        assert!(near(at_target, start_distance()));
        let nearer = start_target() + (camera.eye() - start_target()).normalize() * 3.0;
        assert!(
            hit(&ray, Solid::still(nearer, Vec3::splat(CUBE_HALF)))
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
                Solid::still(aside, Vec3::splat(CUBE_HALF))
            )
            .is_some()
        );
        assert_eq!(
            hit(
                &ray_through(&camera, VIEW, (12.0, 22.0)),
                Solid::still(start_target(), Vec3::splat(CUBE_HALF))
            ),
            None
        );
    }

    #[test]
    fn a_point_of_an_axis_is_found_again_under_the_mouse() {
        // The mouse at the place of a point of the axis gives that point back.
        let camera = Camera::start();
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

    /// Whether `image` has a pixel of `ink` within `reach` pixels of `point`.
    fn ink_near(image: &Canvas, ink: Pixel, point: (f64, f64), reach: i64) -> bool {
        ink_within(image, ink, point, (reach, 0))
    }

    /// Whether a pixel of `image` within `reach` pixels of `point` is of the ink `ink`, its three
    /// channels `off` from it at most, summed.
    fn ink_within(image: &Canvas, ink: Pixel, point: (f64, f64), (reach, off): (i64, u32)) -> bool {
        let (x, y) = (point.0 as i64, point.1 as i64);
        (x - reach..=x + reach)
            .flat_map(|x| (y - reach..=y + reach).map(move |y| (x, y)))
            .filter_map(|(x, y)| image.pixel(x, y))
            .any(|pixel| ink_of(Some(pixel), Some(ink)) <= off as f32)
    }

    /// How far, its three channels summed, a pixel at the middle of an axis of the floor may be
    /// from its ink: an axis thinner than its kernel (one point and a half, at a pixel a point)
    /// lays a little less than all its ink at its middle.
    const AXIS_MIDDLE_OFF: u32 = 48;

    #[test]
    fn the_handles_wear_a_shaft_and_a_tip_per_axis_in_pure_colours_the_one_lit_in_yellow() {
        // A view as tall as a window's, where a tip is many pixels long.
        let view = Rect {
            x: 0,
            y: 0,
            w: 1200,
            h: 800,
        };
        let camera = Camera::start();
        let scene = Scene::new(&camera, view, None);
        let chosen = Solid::still(start_target(), Vec3::splat(CUBE_HALF));
        let draw = |lit| {
            let mut image = test_canvas(1200, 800);
            let mut depth = vec![FAR; 1200 * 800];
            let mut floor_kept = FloorKept::default();
            let Some(mut target) = Target::new(&mut image, (&mut depth, &mut floor_kept), view)
            else {
                panic!("a view");
            };
            scene.handles(&mut target, (chosen, PoseWay::Move), lit);
            image
        };
        let image = draw(None);
        for ink in handle_inks() {
            assert!(count_of(&image, ink) > 0, "each axis in its pure colour");
        }
        assert_eq!(count_of(&image, handle_lit()), 0);
        // The tip of the arrow x is wider than its shaft; the other side has a tip and no shaft.
        let length = scene.handle_length(chosen);
        let x = Vec3::X;
        let place = |along: f32| {
            let Some(point) = scene.screen_of(start_target() + x * along) else {
                panic!("in front");
            };
            point
        };
        let red = handle_inks()[0];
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
        assert_eq!(count_of(&lit, red), 0, "the axis lit is yellow");
        assert!(count_of(&lit, handle_lit()) >= count_of(&image, red));
    }

    /// What a person chooses of the floor and of the handles is what the view draws: the lines of a
    /// size per line of the next, the thickness and the colour of a line, the step at the opening;
    /// the size and the thickness of the handles of each tool, how far they reach round a small
    /// entity, and how near the mouse takes them. Fault to see failing: any of them read as its
    /// default. The chart is that of the process, one a test.
    #[test]
    fn the_floor_and_the_handles_follow_the_settings_of_the_person() {
        let camera = Camera::start();
        let scene = Scene::new(&camera, VIEW, None);
        let chosen = Solid::still(start_target(), Vec3::splat(100.0));
        let tiny = Solid::still(start_target(), Vec3::splat(0.05));
        // Of each tool: how far its handles go from the entity, and the radius of a shaft, an arm
        // or a ring.
        let read = || {
            let handles = PoseWay::ALL.map(|tool| {
                let (mut length, mut radius) = (0.0_f32, f32::INFINITY);
                scene.each_stroke(chosen, tool, |_, Stroke { ends, radii }| {
                    length = length.max((ends.1 - chosen.at).length());
                    radius = radius.min(radii.0);
                });
                (length, radius)
            });
            let grid = scene.floor_grid(2.0, theme::chart().grid_step);
            (grid, handles, scene.handle_length(tiny))
        };
        // Eight points to the right of all the handles of `tool`: so far from the nearest one. The
        // axis of that one, and the one the mouse takes there.
        let taken = |tool| {
            let (mut right, mut nearest) = ((f64::NEG_INFINITY, 0.0), None);
            scene.each_stroke(chosen, tool, |axis, Stroke { ends, .. }| {
                for end in [ends.0, ends.1] {
                    let Some(point) = scene.screen_of(end) else {
                        panic!("in front");
                    };
                    if point.0 > right.0 {
                        (right, nearest) = (point, Some(axis));
                    }
                }
            });
            let beside = (right.0 + 8.0, right.1);
            (nearest, scene.handle_under((chosen, tool), beside, 1.0))
        };
        let (grid, handles, reach) = read();
        for tool in PoseWay::ALL {
            assert_eq!(
                taken(tool).1,
                None,
                "{tool:?}: past the reach of the default"
            );
        }
        let values = crate::settings::ChartValues {
            floor_major: 4,
            grid_step: 2.0,
            floor_line_points: 3.0,
            viewport_line: 0x12_34_56,
            handle_size: 1.5,
            handle_shaft_radius: 0.044,
            handle_reach: 2.0 * crate::settings::ChartValues::HANDLE_REACH_DEFAULT,
            handle_grab_points: 12.0,
            ..crate::settings::ChartValues::default()
        };
        let look = t3dd_controls::settings::LookValues::default();
        let chart = theme::Chart::of(&values, None, &look, None);
        theme::replace(chart.clone(), chart, false);
        let (set, changed, farther) = read();
        assert_eq!((grid.steps[0], grid.steps[1]), (0.5, 5.0));
        assert_eq!((set.steps[0], set.steps[1], set.major), (2.0, 8.0, 4));
        assert_eq!((grid.covers[0].width, set.covers[0].width), (2.0, 6.0));
        assert_ne!(grid.inks.0, set.inks.0);
        assert_eq!(set.inks.0, rgb(0x12, 0x34, 0x56));
        assert!((farther / reach - 2.0).abs() < 1e-4, "{reach} {farther}");
        for (tool, (was, now)) in PoseWay::ALL
            .into_iter()
            .zip(handles.into_iter().zip(changed))
        {
            // Twice as long, and twice as thick for its length.
            assert!(
                (now.0 / was.0 - 2.0).abs() < 1e-4,
                "{tool:?}: {was:?} {now:?}"
            );
            assert!(
                (now.1 / was.1 - 4.0).abs() < 1e-4,
                "{tool:?}: {was:?} {now:?}"
            );
            let (nearest, under) = taken(tool);
            assert!(under.is_some(), "{tool:?}: within the reach chosen");
            assert_eq!(under, nearest, "{tool:?}");
        }
    }

    /// The floor and the mark of the entity chosen are taken off the view by their settings, drawn
    /// by the engine or by the processor; the handles stay, over the scene when the mark is in it.
    /// Fault to see failing: one of the two drawn whatever its setting; the mark over the scene
    /// always.
    #[test]
    fn the_floor_and_the_mark_of_the_entity_chosen_are_taken_off_by_their_settings() {
        let camera = Camera::start();
        let shot = Shot {
            camera: &camera,
            grid_step: 1.0,
            chosen: Some(Solid::still(start_target(), Vec3::splat(0.5))),
            others: &[],
            rectangle: None,
            towards_light: None,
            handles: Some(PoseWay::Move),
            lit: None,
        };
        let mut swarm = match Swarm::new(0, Some(120)) {
            Ok(swarm) => swarm,
            Err(message) => panic!("the entities: {message}"),
        };
        let mut drawn = || {
            let mut aids = ViewAids::default();
            let [floor, outline, handles, _] = aids.of(VIEW, 2.0, &shot) else {
                panic!("four batches");
            };
            let engine = (
                floor.kind,
                outline.items.len(),
                handles.items.len(),
                outline.depth,
            );
            assert_eq!(handles.depth, HelperDepth::OnTop, "the handles, always");
            assert!(floor.items.is_empty());
            let mut image = canvas();
            let mut depth = vec![FAR; (VIEW.w * VIEW.h) as usize];
            let mut kept = FloorKept::default();
            let Some(mut target) = Target::new(&mut image, (&mut depth, &mut kept), VIEW) else {
                panic!("the view is within the image");
            };
            let scene = Scene::new(&camera, VIEW, None);
            assert_eq!(
                sketch(&mut target, &scene, (2.0, &mut swarm, &shot)),
                Ok(())
            );
            let [axis_x, ..] = handle_inks();
            (
                engine,
                count_of(&image, chosen_ink()) > 0,
                count_of(&image, axis_x) > 0,
            )
        };
        let (engine, marked, handled) = drawn();
        assert_eq!(engine, (HelperKind::Grid, 12, 9, HelperDepth::OnTop));
        assert!(marked && handled, "the mark and the handles, by default");
        let values = crate::settings::ChartValues {
            floor_shown: false,
            chosen_shown: false,
            chosen_over_scene: false,
            ..crate::settings::ChartValues::default()
        };
        let chart = theme::Chart::of(
            &values,
            None,
            &t3dd_controls::settings::LookValues::default(),
            None,
        );
        theme::replace(chart.clone(), chart, false);
        let (engine, marked, handled) = drawn();
        assert_eq!(engine, (HelperKind::Lines, 0, 9, HelperDepth::Tested));
        assert!(!marked && handled, "the handles alone");
    }

    /// With the mark in the scene (`editor.chart.chosen_over_scene` off), what stands before the
    /// entities chosen hides their marks on the processor too, and nothing hides the rectangle that
    /// chooses, whoever draws it. Fault to see failing: the marks laid over everything whatever the
    /// setting; the rectangle in the batch of the marks.
    #[test]
    fn the_scene_hides_the_marks_put_in_it_and_never_the_rectangle_that_chooses() {
        let camera = Camera::start();
        let half = Vec3::splat(0.5);
        let others = [Solid::still(
            start_target() + Vec3::new(1.5, 0.0, 0.0),
            half,
        )];
        let corners = rectangle_corners(&camera, VIEW, VIEW);
        let mut swarm = match Swarm::new(0, Some(120)) {
            Ok(swarm) => swarm,
            Err(message) => panic!("the entities: {message}"),
        };
        // Whether a mark shows over an empty scene, or behind something as near as can be.
        let mut seen = |before: f32, rectangle| {
            let shot = Shot {
                camera: &camera,
                grid_step: 1.0,
                chosen: Some(Solid::still(start_target(), half)),
                others: &others,
                rectangle,
                towards_light: None,
                handles: None,
                lit: None,
            };
            let mut aids = ViewAids::default();
            let [_, marks, _, drawn] = aids.of(VIEW, 2.0, &shot) else {
                panic!("four batches");
            };
            assert_eq!(drawn.depth, HelperDepth::OnTop, "the rectangle, always");
            let engine = (marks.items.len(), drawn.items.len());
            let mut image = canvas();
            let mut depth = vec![FAR; (VIEW.w * VIEW.h) as usize];
            let mut kept = FloorKept::default();
            let Some(mut target) = Target::new(&mut image, (&mut depth, &mut kept), VIEW) else {
                panic!("the view is within the image");
            };
            // Set once the target is made, which clears it.
            target.depth.fill(before);
            let scene = Scene::new(&camera, VIEW, None);
            let done = sketch(&mut target, &scene, (2.0, &mut swarm, &shot));
            assert_eq!(done, Ok(()));
            (engine, count_of(&image, chosen_ink()) > 0)
        };
        let nearest = f32::MAX / 2.0;
        assert_eq!(seen(nearest, None), ((24, 0), true), "over the scene");
        let set = |values: crate::settings::ChartValues| {
            let look = t3dd_controls::settings::LookValues::default();
            let chart = theme::Chart::of(&values, None, &look, None);
            theme::replace(chart.clone(), chart, false);
        };
        let in_scene = crate::settings::ChartValues {
            chosen_over_scene: false,
            ..crate::settings::ChartValues::default()
        };
        set(in_scene.clone());
        assert_eq!(seen(FAR, None), ((24, 0), true), "nothing before them");
        assert_eq!(seen(nearest, None), ((24, 0), false), "hidden");
        assert_eq!(seen(nearest, Some(corners)), ((24, 4), true));
        // Taken off, the marks of all of them go; the rectangle stays.
        set(crate::settings::ChartValues {
            chosen_shown: false,
            ..in_scene
        });
        assert_eq!(seen(FAR, None), ((0, 0), false));
        assert_eq!(seen(nearest, Some(corners)), ((0, 4), true));
    }

    #[test]
    fn the_handles_stand_a_share_of_the_view_and_no_farther_than_a_small_entity() {
        let camera = Camera::start();
        let scene = Scene::new(&camera, VIEW, None);
        // The web's: a gizmo of its preferred size, 0.75, scaled by a quarter of three's factor
        // (the distance times 1.9 times the tangent of half the field), its arrow to 0.6.
        let web = |at: Vec3| {
            let factor = scene.in_view(at).length() * 1.9 * tan_f32(field_of_view() * HALF);
            factor * 0.75 / 4.0 * 0.6
        };
        let large = scene.handle_length(Solid::still(start_target(), Vec3::splat(100.0)));
        assert!((large - web(start_target())).abs() < 1e-4, "{large}");
        let aside = start_target() + Vec3::new(3.0, 0.0, -2.0);
        let off = scene.handle_length(Solid::still(aside, Vec3::splat(100.0)));
        assert!((off - web(aside)).abs() < 1e-4, "off the middle: {off}");
        let half = Vec3::splat(0.01);
        let small = scene.handle_length(Solid::still(start_target(), half));
        assert!(
            (small - crate::settings::ChartValues::HANDLE_REACH_DEFAULT as f32 * half.length())
                .abs()
                < 1e-6,
            "{small}"
        );
    }

    #[test]
    fn the_floor_shows_its_axes_x_and_z_across_it_and_none_standing_up() {
        let mut swarm = match crate::swarm::Swarm::new(0, Some(120)) {
            Ok(swarm) => swarm,
            Err(message) => panic!("{message}"),
        };
        let mut space = Space::new(240 * 140, &crate::settings::ViewSettings::default());
        let mut image = canvas();
        let camera = Camera::start();
        let shot = Shot {
            camera: &camera,
            grid_step: theme::chart().grid_step,
            chosen: None,
            others: &[],
            rectangle: None,
            towards_light: None,
            handles: None,
            lit: None,
        };
        if let Err(message) = space.draw(&mut image, VIEW, 1.0, &mut swarm, &shot) {
            panic!("{message}");
        }
        let scene = Scene::new(&camera, VIEW, None);
        let lift = Vec3::new(0.0, axis_lift(), 0.0);
        for (axis, ink) in floor_axes() {
            // Past where the old axes ended, on both sides of the origin.
            for along in [-4.0, 4.0] {
                if let Some(point) = scene
                    .screen_of(lift + axis * along)
                    .filter(|point| VIEW.contains_exact(*point))
                {
                    assert!(
                        ink_within(&image, ink, point, (1, AXIS_MIDDLE_OFF)),
                        "{axis:?} at {along}"
                    );
                }
            }
        }
        assert_eq!(
            count_of(
                &image,
                t3dd_controls::canvas::rgb_word(t3dd_controls::theme::AXIS_Y)
            ),
            0,
            "no axis standing up"
        );
        // As thick as the web's: its lines one point, its axes one point and a half (three pixels
        // at two pixels a point).
        assert_eq!(
            (to_pixels(grid_points(), 2.0), to_pixels(axis_points(), 2.0)),
            (2, 3)
        );
        // At least as far as the web's floor reaches: fifty metres each way.
        let far = [-40.0, 40.0]
            .into_iter()
            .flat_map(|along| floor_axes().map(|(axis, ink)| (lift + axis * along, ink)))
            .filter_map(|(at, ink)| Some((scene.screen_of(at)?, ink)))
            .filter(|(point, _)| VIEW.contains_exact(*point))
            .collect::<Vec<_>>();
        assert!(!far.is_empty(), "a far end of an axis is in the view");
        for (point, ink) in far {
            assert!(
                ink_within(&image, ink, point, (1, AXIS_MIDDLE_OFF)),
                "{point:?}"
            );
        }
    }

    /// How many times each pixel of `view` the runs of `strokes` write, rows packed top to bottom.
    fn writes(view: Rect, strokes: &[((ScreenPoint, ScreenPoint), i64)]) -> Vec<u32> {
        let mut writes = vec![0_u32; (view.w * view.h) as usize];
        for (ends, size) in strokes {
            line_runs(view, (view.y, view.bottom()), *ends, *size, |run| {
                for k in 0..run.count {
                    let (x, y) = if run.across {
                        (run.x + k, run.y)
                    } else {
                        (run.x, run.y + k)
                    };
                    assert!(view.contains_exact((x as f64, y as f64)), "{x}, {y}");
                    writes[((y - view.y) * view.w + x - view.x) as usize] += 1;
                }
            });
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
            let counted = writes(VIEW, &[(ends, size)]);
            assert!(counted.iter().all(|count| *count <= 1), "{ends:?}: once");
            // Every column (or row) it crosses holds a run as thick as the line across its
            // length: the size times its length over its run along.
            let mut runs = 0;
            line_runs(VIEW, (VIEW.y, VIEW.bottom()), ends, size, |run| {
                runs += 1;
                let edge = if run.across {
                    run.x == VIEW.x || run.x + run.count == VIEW.right()
                } else {
                    run.y == VIEW.y || run.y + run.count == VIEW.bottom()
                };
                assert!(run.count == thick || edge, "{ends:?}: {run:?}");
            });
            assert!(runs > 0, "{ends:?}");
        }
        // A point is a square of its size.
        let counted = writes(VIEW, &[((point(50.0, 50.0), point(50.0, 50.0)), 3)]);
        assert_eq!(counted.iter().sum::<u32>(), 9);
    }

    /// The lines of the floor alone, without its axes, seen by `camera` on `view` at `scale`, the
    /// step of the grid at the start, over its ground (the sky of the view), and the ground alone.
    fn floor_and_ground(camera: &Camera, view: Rect, scale: f64) -> (Canvas, Canvas) {
        floor_and_ground_stepped(camera, view, (scale, theme::chart().grid_step))
    }

    /// [`floor_and_ground`], the finest cells `step` metres wide.
    fn floor_and_ground_stepped(
        camera: &Camera,
        view: Rect,
        (scale, step): (f64, f64),
    ) -> (Canvas, Canvas) {
        let mut grid = Scene::new(camera, view, None).floor_grid(scale, step);
        grid.shares.1 = 0.0;
        floor_of(&grid, view)
    }

    /// The lines of the floor of `grid` on `view` over its ground, and the ground alone (the sky
    /// under the average tint of the faded lines, in both).
    fn floor_of(grid: &FloorGrid, view: Rect) -> (Canvas, Canvas) {
        let pixels = (view.w * view.h) as usize;
        let blank = || {
            let mut image = test_canvas(view.w as u32, view.h as u32);
            let mut depth = vec![FAR; pixels];
            let mut floor_kept = FloorKept::default();
            if let Some(mut target) = Target::new(&mut image, (&mut depth, &mut floor_kept), view) {
                target.ground(Some(grid));
            }
            image
        };
        let (mut floor, ground) = (blank(), blank());
        let mut depth = vec![FAR; pixels];
        let mut floor_kept = FloorKept::default();
        let Some(mut target) = Target::new(&mut floor, (&mut depth, &mut floor_kept), view) else {
            panic!("the view is within the image");
        };
        target.floor(grid);
        (floor, ground)
    }

    /// The grid the engine draws, reckoned as its shader does, is that of this view: pixel by pixel,
    /// from near and from far, the inks mixed as they are written. Fault to see failing: the fade of
    /// the lines read in points, not in pixels; the two axes exchanged.
    #[test]
    fn the_grid_of_the_engine_is_that_of_this_view() {
        /// Fixed (test): the most a channel may differ on average, and at the pixels that differ
        /// most, one in a hundred, in steps of eight bits.
        const MEAN: f32 = 1.0;
        const FAR_OFF: f32 = 24.0;
        let view = Rect {
            x: 0,
            y: 0,
            w: 600,
            h: 400,
        };
        let step = theme::chart().grid_step;
        for (mut camera, name) in floor_cameras() {
            camera.set_lens(camera.field(), view.w as f32 / view.h as f32);
            let grid = Scene::new(&camera, view, None).floor_grid(2.0, step);
            let (floor, _) = floor_of(&grid, view);
            let mut sky = test_canvas(view.w as u32, view.h as u32);
            let mut depth = vec![FAR; (view.w * view.h) as usize];
            let mut kept = FloorKept::default();
            if let Some(mut target) = Target::new(&mut sky, (&mut depth, &mut kept), view) {
                target.ground(None);
            }
            let lines = engine_grid(2.0, step);
            let seen_from = GridView {
                extent: [600, 400],
                rotation: camera.rotation(),
                vertical_fov_rad: camera.field(),
                origin: Vec3::new(0.0, axis_lift(), 0.0) - camera.eye(),
            };
            let (mut sum, mut far_off) = (0.0, 0);
            for (x, y) in (0..view.h).flat_map(|y| (0..view.w).map(move |x| (x, y))) {
                let (Some(here), Some(under)) = (floor.pixel(x, y), sky.pixel(x, y)) else {
                    panic!("a pixel of the view");
                };
                let at = [x as u32, y as u32];
                let [red, green, blue, opacity] =
                    color_at(&lines, &seen_from, at, (true, Inks::Shown));
                let laid = [blue, green, red].map(|channel| channel * f32::from(u8::MAX));
                let mut worst = 0.0_f32;
                for channel in 0..RGB_CHANNELS {
                    let drawn = f32::from(under[channel]) * (1.0 - opacity) + laid[channel];
                    worst = worst.max((drawn - f32::from(here[channel])).abs());
                }
                sum += worst;
                far_off += i64::from(worst > FAR_OFF);
            }
            let mean = sum / (view.w * view.h) as f32;
            assert!(mean <= MEAN, "{name}: {mean} on average");
            assert!(
                far_off * 100 <= view.w * view.h,
                "{name}: {far_off} pixels far off"
            );
        }
    }

    /// Each part of a handle the engine draws is taken by the pointer, for its axis; the outline has
    /// its twelve edges; without the tool that moves, no handle is drawn. Fault to see failing: the
    /// points of the handles given in the world, not from the entity.
    #[test]
    fn the_handles_the_engine_draws_are_those_the_pointer_takes() {
        let camera = Camera::start();
        let chosen = Solid::still(start_target(), Vec3::splat(0.5));
        let mut shot = Shot {
            camera: &camera,
            grid_step: 1.0,
            chosen: Some(chosen),
            others: &[],
            rectangle: None,
            towards_light: None,
            handles: Some(PoseWay::Move),
            lit: Some(1),
        };
        let mut aids = ViewAids::default();
        let scene = Scene::new(&camera, VIEW, None);
        let [floor, outline, handles, _] = aids.of(VIEW, 2.0, &shot) else {
            panic!("four batches");
        };
        assert_eq!(floor.kind, HelperKind::Grid);
        assert_eq!(floor.depth, HelperDepth::Tested);
        assert_eq!((outline.items.len(), handles.items.len()), (12, 9));
        assert_eq!(handles.depth, HelperDepth::OnTop);
        for (rank, part) in handles.items.iter().enumerate() {
            // Near its end: at the centre the three shafts meet.
            let near_end = part.from + (part.to - part.from) * 0.9;
            let Some(point) = scene.screen_of(chosen.at + near_end) else {
                panic!("the part is before the eye");
            };
            let under = scene.handle_under((chosen, PoseWay::Move), point, 1.0);
            assert_eq!(under, Some(rank / 3));
            let is_lit = part.color == engine_ink(handle_lit());
            assert_eq!(is_lit, rank / 3 == 1, "the part {rank}");
        }
        shot.handles = None;
        assert!(aids.of(VIEW, 2.0, &shot)[2].items.is_empty());
        shot.chosen = None;
        assert!(aids.of(VIEW, 2.0, &shot)[1].items.is_empty());
    }

    /// The rings that turn and the arms that scale, drawn by the engine, are those the pointer
    /// takes, on a box turned too: the arms along its own axes, the rings about those of the world;
    /// the pointer slid outwards along an arm, or on along a ring, says how far. Fault posed: the
    /// arms along the axes of the world.
    #[test]
    fn the_rings_and_the_arms_drawn_are_those_the_pointer_takes() {
        let camera = Camera::start();
        let chosen = Solid {
            turn: crate::pose::turn_of(Vec3::new(20.0, 35.0, 10.0)),
            ..Solid::still(start_target(), Vec3::splat(0.5))
        };
        let scene = Scene::new(&camera, VIEW, None);
        let grip = |tool, axis, point| {
            let ray = ray_through(&camera, VIEW, point);
            match scene.grip((chosen, tool), axis, (point, &ray)) {
                Some(grip) => grip,
                None => panic!("{tool:?}: the handle {axis} is held"),
            }
        };
        let seen = |at: Vec3| match scene.screen_of(at) {
            Some(point) => point,
            None => panic!("before the eye"),
        };
        let length = scene.handle_length(chosen);
        for (axis, along) in chosen.axes().into_iter().enumerate() {
            let point = seen(chosen.at + along * length * 0.8);
            let under = scene.handle_under((chosen, PoseWay::Scale), point, 1.0);
            assert_eq!(under, Some(axis));
            let held = grip(PoseWay::Scale, axis, point);
            let further = seen(chosen.at + along * length * 1.1);
            let slid = held.slid(&ray_through(&camera, VIEW, further));
            assert!(
                slid.is_some_and(|slid| (slid - length * 0.3).abs() < length * 0.05),
                "{axis}: {slid:?} of {length}"
            );
        }
        for axis in 0..AXES {
            let ring: Vec<Vec3> = Scene::ring(chosen.at, axis, length).collect();
            assert!((ring[0] - ring[RING_PIECES]).length() < 1e-4, "closed");
            let taken = (ring.iter())
                .filter(|on| {
                    scene.handle_under((chosen, PoseWay::Turn), seen(**on), 1.0) == Some(axis)
                })
                .count();
            // Where two rings cross in the view, the nearer has the pointer.
            assert!(taken > RING_PIECES * 3 / 4, "{axis}: {taken} points taken");
            let held = grip(PoseWay::Turn, axis, seen(ring[3]));
            let slid = held.slid(&ray_through(&camera, VIEW, seen(ring[4])));
            assert!(slid.is_some_and(|slid| slid > 0.0), "{axis}: on along it");
        }
        let mut aids = ViewAids::default();
        for (tool, count) in [(PoseWay::Turn, AXES * RING_PIECES), (PoseWay::Scale, 9)] {
            let shot = Shot {
                camera: &camera,
                grid_step: 1.0,
                chosen: Some(chosen),
                others: &[],
                rectangle: None,
                towards_light: None,
                handles: Some(tool),
                lit: None,
            };
            let [_, outline, handles, _] = aids.of(VIEW, 2.0, &shot) else {
                panic!("four batches");
            };
            assert_eq!(handles.items.len(), count, "{tool:?}");
            // The outline is turned with the box: its corners are those of the box.
            let corner = chosen.point(Vec3::ONE) - chosen.at;
            assert!(outline.items.iter().any(|edge| {
                (edge.from - corner).length() < 1e-3 || (edge.to - corner).length() < 1e-3
            }));
        }
    }

    /// A ring seen by its edge follows the pointer as the side seen does, in its middle and at its
    /// end, as far as the pointer slides. Fault posed: the ring slid along its tangent, which at its
    /// end runs towards the eye.
    #[test]
    fn a_ring_seen_by_its_edge_follows_the_pointer() {
        let mut camera = Camera::start();
        camera.face(ViewSide::Front);
        let chosen = Solid::still(camera.target(), Vec3::splat(0.5));
        let scene = Scene::new(&camera, VIEW, None);
        let length = scene.handle_length(chosen);
        let sight = (camera.eye() - chosen.at).normalize();
        assert!(sight.y.abs() < 1e-3, "at the height of the entity");
        let right = Vec3::Y.cross(sight);
        let seen = |at: Vec3| match scene.screen_of(at) {
            Some(point) => point,
            None => panic!("before the eye"),
        };
        for (from, by) in [(0.0, 0.5), (0.0, -0.5), (1.0, 0.3), (-1.0, -0.3)] {
            let place = |along: f32| seen(chosen.at + right * (along * length));
            let ray = ray_through(&camera, VIEW, place(from));
            let Some(held) = scene.grip((chosen, PoseWay::Turn), 1, (place(from), &ray)) else {
                panic!("{from}: the ring is held");
            };
            let slid = held.slid(&ray_through(&camera, VIEW, place(from + by)));
            assert!(
                slid.is_some_and(|slid| (slid / length - by).abs() < 0.15),
                "{from}: {slid:?} of {length}"
            );
        }
    }

    /// A box turned is met where it is drawn: a plank turned a quarter about y is met along z, no
    /// more along x; the rectangle takes it there too. Fault posed: the box met not turned.
    #[test]
    fn a_box_turned_is_met_where_it_is_drawn() {
        let still = Solid::still(Vec3::ZERO, Vec3::new(3.0, 0.5, 0.5));
        let turned = Solid {
            turn: crate::pose::turn_of(Vec3::Y * 90.0),
            ..still
        };
        let down = |x: f32, z: f32| {
            Ray::new(
                Vec3::new(x, 9.0, z),
                Vec3::new(0.0, -1.0, 0.0),
                f32::INFINITY,
            )
        };
        for (solid, along_x) in [(still, true), (turned, false)] {
            assert_eq!(hit(&down(2.5, 0.0), solid).is_some(), along_x);
            assert_eq!(hit(&down(0.0, 2.5), solid).is_some(), !along_x);
        }
        let reach = turned.reach();
        assert!(
            (reach - Vec3::new(0.5, 0.5, 3.0)).length() < 1e-3,
            "{reach:?}"
        );
    }

    /// What the engine draws over the view is written again at each image without an allocation.
    /// Fault to see failing: the lists made again at each image.
    #[test]
    fn the_aids_of_the_engine_allocate_nothing_once_warm() {
        let camera = Camera::start();
        let shot = Shot {
            camera: &camera,
            grid_step: 1.0,
            chosen: Some(Solid::still(start_target(), Vec3::splat(0.5))),
            others: &[],
            rectangle: None,
            towards_light: None,
            handles: Some(PoseWay::Move),
            lit: None,
        };
        let mut aids = ViewAids::default();
        let _ = aids.of(VIEW, 2.0, &shot);
        let made = t3dd_base::test_support::allocations_of!(|| {
            let _ = aids.of(VIEW, 2.0, &shot);
        });
        assert_eq!(made, 0);
    }

    #[test]
    fn far_away_the_lines_of_the_floor_fade_into_the_ground_with_no_jump_and_no_dash() {
        let view = Rect {
            x: 0,
            y: 0,
            w: 1200,
            h: 800,
        };
        let mut grazing = Camera::start();
        grazing.turn(0.0, -0.36);
        grazing.approach(-6.0);
        for (camera, name) in [(Camera::start(), "start"), (grazing, "grazing")] {
            let (floor, ground) = floor_and_ground(&camera, view, 2.0);
            // How far each row is from the ground under it: the mean over the row of the
            // difference of its pixels from the ground's, summed over the three channels.
            let ink = (view.y..view.bottom())
                .map(|y| {
                    let sum: f32 = (view.x..view.right())
                        .map(|x| ink_of(floor.pixel(x, y), ground.pixel(x, y)))
                        .sum();
                    f64::from(sum) / view.w as f64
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
    fn the_grid_finds_the_point_of_the_floor_under_a_pixel_and_what_a_pixel_spans_there() {
        let view = Rect {
            x: 30,
            y: 10,
            w: 1200,
            h: 800,
        };
        for (camera, name) in floor_cameras() {
            let scene = Scene::new(&camera, view, None);
            let grid = scene.floor_grid(2.0, theme::chart().grid_step);
            for (x, z) in [(0.3, -2.0), (5.0, 7.5), (-40.0, 12.0), (1.0, 1.0)] {
                let at = Vec3::new(x, axis_lift(), z);
                let Some((across, down)) = scene.screen_of(at) else {
                    continue;
                };
                let point =
                    |dx: f32, dy: f32| grid.row(down as f32 + dy).on_floor(across as f32 + dx);
                let found = point(0.0, 0.0);
                let ahead = grid.ahead * found.inverse;
                assert!(
                    ahead > 0.0,
                    "{name}: {at:?} seen at {across}, {down} is before the eye"
                );
                let off = (found.x - x).hypot(found.z - z);
                assert!(off < 1.0e-3 * ahead, "{name}: {at:?} found at {found:?}");
                // What a pixel spans: as far as the point moves a pixel across or down.
                let (span_x, span_z) = grid.spans(found);
                let moved = |dx: f32, dy: f32| {
                    let next = point(dx, dy);
                    (next.x - found.x, next.z - found.z)
                };
                let ((xa, za), (xd, zd)) = (moved(1.0, 0.0), moved(0.0, 1.0));
                for (span, moved) in [(span_x, xa.hypot(xd)), (span_z, za.hypot(zd))] {
                    assert!(
                        (span - moved).abs() <= 0.05 * moved.max(1.0e-4),
                        "{name}: {at:?}: spans {span}, moves {moved}"
                    );
                }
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
            ..Camera::start()
        };
        [
            (at(0.82, 0.2, 0.6), "near the ground"),
            (Camera::start(), "start"),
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
        ink_of(drawn, under) >= 6.0
    }

    #[test]
    fn the_floor_has_no_large_empty_cell_and_no_edge_whatever_the_height_of_the_camera() {
        let view = Rect {
            x: 0,
            y: 0,
            w: 1200,
            h: 800,
        };
        let scale = 2.0;
        // No stretch of a row of the floor with no line is longer than a cell of the larger
        // size when the smaller lines in it have just faded, crossed aslant: the floor drawn
        // with cells of one size only leaves cells of hundreds of pixels near the ground, and
        // ends in an edge seen from far above.
        let widest = (floor_fade().0 * scale) as i64 * grid_major();
        for (camera, name) in floor_cameras() {
            let (floor, ground) = floor_and_ground(&camera, view, scale);
            let height = (camera.eye().y - axis_lift()).abs();
            let reach = tan_f32(field_of_view() * HALF);
            let mut rows = 0;
            for y in (view.y..view.bottom()).step_by(8) {
                // Only the rows where the floor is seen from above, not near the horizon, where
                // its cells shrink to slivers that no drawing can show without shimmering.
                let up = 1.0 - (y as f32 + HALF) / view.h as f32 * 2.0;
                let ray = camera.rotation().rotate(Vec3::new(0.0, up * reach, -1.0));
                let ahead = (axis_lift() - camera.eye().y) / ray.y;
                if !(ahead > 0.0 && ahead < height * SEEN_FROM_ABOVE) {
                    continue;
                }
                rows += 1;
                // Every point of the floor has a line within half a cell across or down.
                let ink_at = |x: i64, y: i64| inked(floor.pixel(x, y), ground.pixel(x, y));
                for x in (view.x..view.right()).step_by(8) {
                    // The finest cells are the step of the grid, never finer: near the ground a
                    // cell of the step may be wider than that, and is left whole.
                    let cell = cell_pixels(&camera, view, (x, y), theme::chart().grid_step);
                    let window = widest.max(cell * 2);
                    let near = (-window / 2..=window / 2)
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
                inked += usize::from(self::inked(
                    floor.pixel(column, row),
                    ground.pixel(column, row),
                ));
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

    #[test]
    fn a_size_of_cells_shows_only_when_its_cells_read_as_cells_both_ways_never_as_a_hatching() {
        // The maintainer's view: the camera high over the floor, looking down aslant, the near
        // floor at the bottom of the view; there a smaller size of cells came in one way only,
        // its lines across crowded on the screen while those along stood apart: a hatching.
        let view = Rect {
            x: 0,
            y: 0,
            w: 2160,
            h: 1720,
        };
        let scale = 2.0;
        let cameras = [
            (5.6, 0.84, 12.7),
            (0.82, 0.6, 6.0),
            (2.4, 0.45, 9.0),
            (4.0, 1.0, 3.0),
        ];
        let side = (floor_fade().0 * scale) as i64 * 2;
        // The finest step the bar offers: the most sizes of cells come and go in the view.
        let step = theme::chart().grid_steps[0];
        for (yaw, pitch, distance) in cameras {
            let camera = Camera {
                yaw,
                pitch,
                distance,
                ..Camera::start()
            };
            let (floor, ground) = floor_and_ground_stepped(&camera, view, (scale, step));
            let height = (camera.eye().y - axis_lift()).abs();
            let reach = tan_f32(field_of_view() * HALF);
            let mut dense = 0;
            for y in (view.y + 1..view.bottom() - side - 1).step_by(side as usize) {
                // Only where the floor is seen well from above (no farther ahead than half the
                // reach of the other tests), not towards the horizon, where its cells flatten
                // into slivers whose lines across stand closer than those along by nature.
                let up = 1.0 - (y as f32 + HALF) / view.h as f32 * 2.0;
                let ray = camera.rotation().rotate(Vec3::new(0.0, up * reach, -1.0));
                let ahead = (axis_lift() - camera.eye().y) / ray.y;
                if !(ahead > 0.0 && ahead < height * SEEN_FROM_ABOVE * HALF) {
                    continue;
                }
                for x in (view.x + 1..view.right() - side - 1).step_by(side as usize) {
                    // Only a square that holds two cells of the step of the grid each way at
                    // least, the finest the floor draws: in a larger cell, a square sees a line or
                    // two, too few to read which way its edges run.
                    if cell_pixels(&camera, view, (x, y), step) * 2 > side {
                        continue;
                    }
                    // Only a square where the two ways cross at twice [`OTHER_WAY`] at least on
                    // the screen: crossing more aslant (cells seen flattened into diamonds), the
                    // edges of both ways lie within it of their middle way, and read as one.
                    let middle = (x + side / 2, y + side / 2);
                    if crossing_angle(&camera, view, middle)
                        .is_none_or(|angle| angle < 2.0 * OTHER_WAY)
                    {
                        continue;
                    }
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
    fn the_camera_is_placed_where_the_bar_of_the_view_says_it_stood() {
        for (camera, name) in maintainer_cameras().into_iter().take(2) {
            let eye = camera.eye();
            let (yaw, pitch) = camera.yaw_pitch();
            let asked = match name {
                "165" => (Vec3::new(-6.60, 4.78, -9.07), 216.0_f32, -21.0_f32),
                _ => (Vec3::new(-5.00, 9.47, 6.21), 321.0, -48.0),
            };
            // Within what the bar's whole degrees allow at twelve metres (half a degree, a tenth
            // of a metre), and its degrees.
            assert!((eye - asked.0).length() < 0.1, "{name}: {eye:?}");
            assert!((yaw.to_degrees() - asked.1).abs() < 0.5, "{name}: {yaw}");
            assert!(
                (-pitch.to_degrees() - asked.2).abs() < 0.5,
                "{name}: {pitch}"
            );
        }
    }

    /// Where the middle of the pixel `x`, `y` of `view` lies on the floor seen by `camera` (its x
    /// and its z, in metres), if its ray meets the floor ahead.
    fn on_floor(camera: &Camera, view: Rect, (x, y): (i64, i64)) -> Option<(f32, f32)> {
        let ray = ray_through(camera, view, (x as f64 + 0.5, y as f64 + 0.5));
        let (origin, way) = (ray.origin(), ray.direction());
        let ahead = (axis_lift() - origin.y) / way.y;
        (ahead > 0.0 && ahead.is_finite())
            .then_some((origin.x + way.x * ahead, origin.z + way.z * ahead))
    }

    /// Where the floor seen by `camera` lies under the pixel at `x`, `y` of `view`, under the one to
    /// its right and under the one below it; none where the floor is not seen there.
    fn floor_around(camera: &Camera, view: Rect, (x, y): (i64, i64)) -> Option<[(f32, f32); 3]> {
        let at = |dx: i64, dy: i64| on_floor(camera, view, (x + dx, y + dy));
        Some([at(0, 0)?, at(1, 0)?, at(0, 1)?])
    }

    /// What the pixel `at` of `view` spans on the floor seen by `camera`, in metres: how far
    /// its place moves across x and across z from one pixel to the next, across and down; none
    /// where the floor is not seen there.
    fn pixel_spans(camera: &Camera, view: Rect, at: (i64, i64)) -> Option<(f32, f32)> {
        let [here, right, down] = floor_around(camera, view, at)?;
        Some((
            (right.0 - here.0).hypot(down.0 - here.0),
            (right.1 - here.1).hypot(down.1 - here.1),
        ))
    }

    /// The angle on the screen at which the lines of the two ways of the floor cross at `at` of
    /// `view` seen by `camera`, from none to a right angle; none where the floor is not seen.
    fn crossing_angle(camera: &Camera, view: Rect, at: (i64, i64)) -> Option<f32> {
        let [here, right, down] = floor_around(camera, view, at)?;
        // A line runs across the change of its way on the screen: the angle between the changes.
        let turn = |way: usize| {
            let along = |point: (f32, f32)| if way == 0 { point.0 } else { point.1 };
            (along(down) - along(here)).atan2(along(right) - along(here))
        };
        let apart = (turn(0) - turn(1)).rem_euclid(std::f32::consts::PI);
        Some(apart.min(std::f32::consts::PI - apart))
    }

    /// The most pixels a cell `step` metres wide spans at `at` of `view` seen by `camera`, one way
    /// or the other; none where the floor is not seen.
    fn cell_pixels(camera: &Camera, view: Rect, at: (i64, i64), step: f64) -> i64 {
        pixel_spans(camera, view, at).map_or(0, |(across_x, across_z)| {
            (step as f32 / across_x.min(across_z)) as i64
        })
    }

    /// The finest line of the floor is the step of the grid chosen in the bar, never finer: from
    /// the camera of the maintainer's view near the floor (where a metre spans many pixels and a
    /// finer grid would show in the cells), every pixel inked lies on a multiple of the step,
    /// within the width of a line; with a step of 1 m, nothing on the lines at half a metre.
    #[test]
    fn the_floor_draws_no_line_finer_than_the_step_of_the_grid() {
        let view = Rect {
            x: 0,
            y: 0,
            w: 2214,
            h: 1772,
        };
        let camera = camera_written([6.74, 4.95, 8.87], 37.0, -22.0);
        for step in [theme::chart().grid_step, 1.0] {
            let mut grid = Scene::new(&camera, view, None).floor_grid(2.0, step);
            grid.shares.1 = 0.0;
            let (floor, ground) = floor_of(&grid, view);
            let step = step as f32;
            let (mut checked, mut astray) = (0, Vec::new());
            for y in (view.y..view.bottom()).step_by(3) {
                for x in (view.x..view.right()).step_by(3) {
                    // Only an inked pixel where a metre spans 40 pixels and more: a finer grid is
                    // plain there.
                    if !inked(floor.pixel(x, y), ground.pixel(x, y)) {
                        continue;
                    }
                    let (Some((across_x, across_z)), Some(here)) = (
                        pixel_spans(&camera, view, (x, y)),
                        on_floor(&camera, view, (x, y)),
                    ) else {
                        continue;
                    };
                    let span = across_x.max(across_z);
                    if span * 40.0 > 1.0 {
                        continue;
                    }
                    checked += 1;
                    // How far the pixel is from the nearest multiple of the step, in pixels.
                    let off = |value: f32| (value - (value / step).round() * step).abs();
                    if off(here.0).min(off(here.1)) / span > 3.0 {
                        astray.push((x, y, here));
                    }
                }
            }
            assert!(checked > 100, "step {step}: {checked} pixels checked");
            assert!(
                astray.is_empty(),
                "step {step}: {} pixels off its lines, as {:?}",
                astray.len(),
                &astray[..astray.len().min(5)]
            );
        }
    }

    /// The ink of the pixel `drawn` over `under`: the sum of its channels' differences.
    fn ink_of(drawn: Option<Pixel>, under: Option<Pixel>) -> f32 {
        match (drawn, under) {
            (Some(drawn), Some(under)) => {
                (0..3).map(|k| f32::from(drawn[k].abs_diff(under[k]))).sum()
            }
            _ => 0.0,
        }
    }

    /// In the strip of `width` by `height` pixels at `x`, `y` of the floor seen by `camera` on
    /// `view` (a few rows: as far ahead all along, as far faded towards the horizon), for each
    /// size of cells `step` metres wide whose cells span [`CELL_READ`] pixels at least there: the
    /// mean ink over the middles of its own lines (not those of a larger size) of each way, across
    /// x and across z, away from where they cross; the size and the two means, for each size whose
    /// two ways have [`LINE_PIXELS`] such pixels at least.
    fn ink_by_way(
        (camera, view): (&Camera, Rect),
        (floor, ground): (&Canvas, &Canvas),
        (x, y, (width, height)): (i64, i64, (i64, i64)),
    ) -> Vec<(f32, f32, f32)> {
        let mut found = Vec::new();
        let mut step = theme::chart().grid_step as f32;
        for _ in 0..grid_sizes() {
            let mut sums = [(0.0_f32, 0_u32); 2];
            for row in y..y + height {
                // Each row counted only where it holds the middles of lines of both ways: rows
                // apart in a view seen grazing stand at different distances, differently faded.
                let mut in_row = [(0.0_f32, 0_u32); 2];
                for column in x..x + width {
                    let at = |dx: i64, dy: i64| on_floor(camera, view, (column + dx, row + dy));
                    let (Some(here), Some(right), Some(down)) = (at(0, 0), at(1, 0), at(0, 1))
                    else {
                        continue;
                    };
                    // How far, in pixels, the pixel is from the nearest line of each way, and
                    // whether that line is one of this size alone.
                    let way = |value: f32, right: f32, down: f32| {
                        let spread = (right - value).hypot(down - value);
                        let line = (value / step).round();
                        let own = (line as i64) % grid_major() != 0;
                        ((value - line * step).abs() / spread, step / spread, own)
                    };
                    let ways = [way(here.0, right.0, down.0), way(here.1, right.1, down.1)];
                    if ways.iter().any(|(_, cell, _)| *cell < CELL_READ) {
                        continue;
                    }
                    for (index, (off, _, own)) in ways.iter().enumerate() {
                        let other = ways[1 - index].0;
                        if *own && *off < HALF && other > 3.0 {
                            let ink = ink_of(floor.pixel(column, row), ground.pixel(column, row));
                            in_row[index] = (in_row[index].0 + ink, in_row[index].1 + 1);
                        }
                    }
                }
                if in_row.iter().all(|(_, count)| *count > 0) {
                    for (sum, row_sum) in sums.iter_mut().zip(in_row) {
                        *sum = (sum.0 + row_sum.0, sum.1 + row_sum.1);
                    }
                }
            }
            if sums.iter().all(|(_, count)| *count >= LINE_PIXELS) {
                let [x_way, z_way] = sums.map(|(sum, count)| sum / count as f32);
                found.push((step, x_way, z_way));
            }
            step *= grid_major() as f32;
        }
        found
    }

    /// A size of cells is read in a square only where its cells span so many pixels, and only
    /// through so many pixels of the middles of its lines of each way.
    const CELL_READ: f32 = 4.0;
    const LINE_PIXELS: u32 = 8;

    /// The least share of the ink of the lines of one way the lines of the other way of the same
    /// size lay in a strip of so many rows (as far ahead all along it).
    const ONE_WAY_LEAST: f32 = 0.5;
    const STRIP_ROWS: i64 = 8;

    #[test]
    fn a_size_of_cells_shows_as_much_one_way_as_the_other_on_the_maintainer_s_views() {
        // His view of the main window on his screen, at two pixels a point, from his cameras: a
        // size of cells must never show its lines one way while those of the other way fade (a
        // hatching, image 165: a size coming in one way first, a band of parallel lines).
        let view = Rect {
            x: 0,
            y: 0,
            w: 2214,
            h: 1772,
        };
        let scale = 2.0;
        let side = (floor_fade().0 * scale) as i64 * 2;
        // The first square of each camera where a size shows more one way than the other.
        let mut hatched = Vec::new();
        for (camera, name) in maintainer_cameras() {
            let (floor, ground) = floor_and_ground(&camera, view, scale);
            let mut read = 0;
            let first = view.y + view.h / 3;
            let squares = (first..view.bottom() - side - 1)
                .step_by(side as usize * 2)
                .flat_map(|y| {
                    (view.x..view.right() - side - 1)
                        .step_by(side as usize * 2)
                        .map(move |x| (x, y))
                });
            for (x, y) in squares {
                let strip = (side * 2, STRIP_ROWS);
                let ways = ink_by_way((&camera, view), (&floor, &ground), (x, y, strip));
                for (step, x_way, z_way) in ways {
                    let (low, high) = (x_way.min(z_way), x_way.max(z_way));
                    if high < 6.0 {
                        continue;
                    }
                    read += 1;
                    if low < high * ONE_WAY_LEAST
                        && hatched.last().is_none_or(|(seen, _)| *seen != name)
                    {
                        hatched.push((name, format!("{step} m at {x}, {y}: {x_way} / {z_way}")));
                    }
                }
            }
            assert!(read > 0, "{name}: some lines are read");
        }
        assert!(hatched.is_empty(), "{hatched:?}");
    }

    #[test]
    fn a_line_of_the_floor_is_smoothed_with_no_steps_and_never_thinner_than_a_pixel() {
        // Across a line, the pixels hold exactly its width of ink, centred where it passes (the
        // widths a line takes at one and two pixels a point), whatever its softness: drawn in
        // whole pixels, the middle of the ink would jump by a pixel, half a pixel from it. Exactly
        // within the rounding of the closed form: less than a 256th, the step of an opacity.
        let most = *crate::settings::ChartValues::FLOOR_LINE_SOFTNESS_RANGE.end() as f32;
        for softness in [0.0, 0.5, 1.0, 1.7, most] {
            for width in [1.0, 2.0, 3.0] {
                let cover = Cover::of(width, softness);
                for centre in [10.0, 10.3, 10.5, 10.75] {
                    let (mut sum, mut moment) = (0.0_f32, 0.0_f32);
                    for pixel in 2..19 {
                        let middle = pixel as f32 + HALF;
                        let ink = cover.share((middle - centre).abs());
                        sum += ink;
                        moment += ink * middle;
                    }
                    assert!(
                        (sum - width).abs() < 1.0 / LAY_ONE,
                        "{softness} {width} at {centre}: {sum}"
                    );
                    let middle = moment / sum;
                    assert!((middle - centre).abs() < 1.0 / LAY_ONE, "{width}: {middle}");
                }
                // Past its reach, it covers nothing that is laid (less than half a 256th).
                let past = cover.share(cover.reach + 1.0e-3);
                assert!(past < HALF / LAY_ONE, "{softness} {width}: {past}");
            }
        }
        // Spread by no softness, a line is seen through a box of a pixel: whole within half a
        // pixel less than its half width, linear to naught at half a pixel more.
        let sharp = Cover::of(2.0, 0.0);
        for (off, share) in [(0.25, 1.0), (1.25, 0.25), (1.75, 0.0)] {
            assert!((sharp.share(off) - share).abs() < 1.0 / LAY_ONE, "{off}");
        }
        // A wide line is whole at its core, at every softness, and lays nothing past its reach:
        // no grain of rounding on it (16 points at two pixels a point).
        for softness in [0.0, 1.0] {
            let wide = Cover::of(32.0, softness);
            let core = wide.half_width - wide.kernel;
            for step in 0..=(core * 16.0) as u32 {
                let off = step as f32 / 16.0;
                assert_eq!(wide.share(off), 1.0, "{softness} at {off}");
            }
            let past = wide.share(wide.reach + 1.0e-3);
            assert!(past.abs() < HALF / LAY_ONE, "{softness}: {past}");
        }
        // At half a pixel a point, a line of a point would be half a pixel: a pixel wide, paled by
        // half (the same ink).
        let grid =
            Scene::new(&Camera::start(), VIEW, None).floor_grid(0.5, theme::chart().grid_step);
        assert_eq!(grid.covers[0].width, 1.0);
        assert!((grid.shares.0 - grid_ink_share() * 0.5).abs() < 1.0e-6);
    }

    #[test]
    fn the_lines_of_the_floor_are_discreet_and_the_axes_whole() {
        let view = Rect {
            x: 0,
            y: 0,
            w: 1200,
            h: 800,
        };
        for (camera, name) in floor_cameras() {
            let grid = Scene::new(&camera, view, None).floor_grid(2.0, theme::chart().grid_step);
            assert_eq!(grid.shares, (grid_ink_share(), AXIS_INK_SHARE), "{name}");
            let (floor, ground) = floor_and_ground(&camera, view, 2.0);
            // No pixel of a line lays more than its share of the brightest ink over the ground,
            // and the near lines lay all of it.
            let mut most = 0.0_f32;
            for y in view.y..view.bottom() {
                for x in view.x..view.right() {
                    let (Some(drawn), Some(under)) = (floor.pixel(x, y), ground.pixel(x, y)) else {
                        continue;
                    };
                    for k in 0..3 {
                        let under_k = f32::from(under[k]);
                        let room = [grid_ink()[k], grid_major_ink()[k]]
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
            let crossed = 1.0 - (1.0 - grid_ink_share()) * (1.0 - grid_ink_share());
            assert!(
                most <= crossed + 0.05 && most >= grid_ink_share() * 0.5,
                "{name}: a line lays {most} of its ink"
            );
        }
    }

    #[test]
    fn the_floor_changes_little_from_one_step_of_the_wheel_to_the_next_from_far_to_near() {
        let view = Rect {
            x: 0,
            y: 0,
            w: 600,
            h: 400,
        };
        let mut camera = Camera {
            yaw: 0.82,
            pitch: 0.5,
            distance: max_distance(),
            ..Camera::start()
        };
        // All the ink the floor lays over its ground, summed over the view.
        let ink = |camera: &Camera| {
            let (floor, ground) = floor_and_ground(camera, view, 2.0);
            let mut sum = 0_u64;
            for y in view.y..view.bottom() {
                for x in view.x..view.right() {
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
        while camera.distance > min_distance() * 1.5 {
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
        let per_thread = crate::settings::ViewSettings::BANDS_PER_THREAD_DEFAULT as usize;
        let mut space = Space::with_threads(240 * 140, (3, 3 * per_thread));
        let mut image = canvas();
        let mut camera = Camera::start();
        let mut draw = |space: &mut Space, camera: &Camera, image: &mut Canvas| {
            let shot = Shot {
                camera,
                grid_step: theme::chart().grid_step,
                chosen: Some(Solid::still(start_target(), Vec3::splat(CUBE_HALF))),
                others: &[],
                rectangle: None,
                towards_light: None,
                handles: Some(PoseWay::Move),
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

    /// The pitch the camera of the test of the tinted floor starts at, in radians, and how much it
    /// is raised a step.
    const GRAZING_PITCH: f32 = 0.02;
    const RAISE_STEP: f32 = 0.12;

    /// The view the test of the tinted floor grows to, wider than a piece of the floor, and its
    /// image.
    const GROWN: Rect = Rect {
        x: 0,
        y: 0,
        w: 1280,
        h: 360,
    };
    const GROWN_IMAGE: (u32, u32) = (1300, 400);

    /// The floor tinted by its faded lines, on three threads, over a box that writes depths: in a
    /// view grown past the one its bands were made for, wider than a piece of the floor, then
    /// drawn again and again as the camera turns and discovers more of it, nothing is allocated,
    /// the samples of the floor kept by each band included (made when the view grew, for all
    /// the floor that view can show).
    #[test]
    fn the_tinted_floor_is_drawn_again_with_no_allocation() {
        let per_thread = crate::settings::ViewSettings::BANDS_PER_THREAD_DEFAULT as usize;
        let mut space = Space::with_threads(240 * 140, (3, 3 * per_thread));
        let mut image = test_canvas(GROWN_IMAGE.0, GROWN_IMAGE.1);
        // From grazing the floor, where its rows are few, then raised step by step to look down on
        // it: each image shows more of it than the first.
        let mut camera = Camera::start();
        camera.turn(0.0, GRAZING_PITCH - start_pitch());
        let draw = |space: &mut Space, camera: &Camera, (image, view): (&mut Canvas, Rect)| {
            let scene = Scene::new(camera, view, None);
            let mut grid = scene.floor_grid(2.0, theme::chart().grid_step);
            grid.tinted = true;
            let sketch = space.bands.sketch(view);
            scene.cube(
                sketch,
                Solid::still(start_target(), Vec3::splat(CUBE_HALF)),
                RED,
            );
            sketch.floor(&grid);
            if let Err(message) = space.bands.draw(image) {
                panic!("{message}");
            }
        };
        // The view its bands were made for, then the view grown.
        draw(&mut space, &camera, (&mut image, VIEW));
        draw(&mut space, &camera, (&mut image, GROWN));
        let before = space.bands.worker_allocations;
        let counted = allocation_counter::measure(|| {
            for _ in 0..8 {
                camera.turn(0.3, RAISE_STEP);
                draw(&mut space, &camera, (&mut image, GROWN));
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
        let view = Rect {
            x: 7,
            y: 5,
            w: 300,
            h: 211,
        };
        let (width, height) = (320_u32, 230_u32);
        let pixels = (width * height) as usize;
        let mut swarm = match crate::swarm::Swarm::new(0, Some(120)) {
            Ok(swarm) => swarm,
            Err(message) => panic!("{message}"),
        };
        let mut low = Camera::start();
        low.turn(0.3, -0.33);
        let mut above = Camera::start();
        above.turn(-0.8, 0.5);
        let per_thread = crate::settings::ViewSettings::BANDS_PER_THREAD_DEFAULT as usize;
        let mut spaces =
            [2, 3, 5].map(|threads| Space::with_threads(pixels, (threads, threads * per_thread)));
        for camera in [Camera::start(), low, above] {
            let shot = Shot {
                camera: &camera,
                grid_step: theme::chart().grid_step,
                chosen: Some(Solid::still(start_target(), Vec3::splat(CUBE_HALF))),
                others: &[],
                rectangle: None,
                towards_light: None,
                handles: Some(PoseWay::Move),
                lit: Some(2),
            };
            let blank = || test_canvas(width, height);
            // Drawn whole, at once, on this thread.
            let mut whole = blank();
            let mut depth = vec![FAR; pixels];
            let mut floor_kept = FloorKept::default();
            let Some(mut target) = Target::new(&mut whole, (&mut depth, &mut floor_kept), view)
            else {
                panic!("the view is within the image");
            };
            let scene = Scene::new(&camera, view, None);
            target.ground(Some(&scene.floor_grid(2.0, shot.grid_step)));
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

    /// Fault posed: the live area read too, and a number of the pill makes a view still another one.
    #[test]
    fn the_fingerprint_sees_a_change_in_the_view() {
        let mut image = canvas();
        let before = fingerprint(&image, VIEW, None);
        image.fill(10, 20, 10, 10, RED);
        assert_ne!(fingerprint(&image, VIEW, None), before);
        image.fill(10, 20, 10, 10, Pixel::default());
        assert_eq!(fingerprint(&image, VIEW, None), before);
        // A number that follows the time changes in its place alone, which is not read; what
        // changes beside it is.
        let live = Some(Rect::new(40, 40, 30, 20));
        let still = fingerprint(&image, VIEW, live);
        image.fill(45, 45, 20, 10, RED);
        assert_eq!(fingerprint(&image, VIEW, live), still);
        image.fill(80, 45, 10, 10, RED);
        assert_ne!(fingerprint(&image, VIEW, live), still);
    }
}

// The noise of the floor, in space and in time.
#[cfg(all(test, debug_assertions))]
mod floor_noise_tests;

/// The measure of the floor, built for release, and the cameras it draws from.
#[cfg(test)]
mod measure {
    use super::*;

    /// A camera as the bar of the view writes it: where it stands (x, y, z, in metres), its turn
    /// and its tilt in degrees; placed as `--camera` places it, by the moves of the camera from
    /// the start.
    pub(super) fn camera_written(eye: [f32; 3], yaw: f32, tilt: f32) -> Camera {
        let mut camera = Camera::start();
        let (across, up, closer) = Camera::moves_to(Vec3::new(eye[0], eye[1], eye[2]), (yaw, tilt));
        camera.turn(across, up);
        camera.approach(closer);
        camera
    }

    /// The cameras of the maintainer's images: 165 (low, aslant) and 153 (high, aslant), and one
    /// that grazes the floor.
    pub(super) fn maintainer_cameras() -> [(Camera, &'static str); 3] {
        [
            (camera_written([-6.60, 4.78, -9.07], 216.0, -21.0), "165"),
            (camera_written([-5.00, 9.47, 6.21], 321.0, -48.0), "153"),
            (camera_written([-3.0, 0.9, 8.0], 340.0, -3.0), "grazing"),
        ]
    }

    /// The most the median of the floor of the full screen of the maintainer (4112 by 2658 pixels)
    /// and its ground may take, drawn on one thread band after band as the view draws it, in
    /// milliseconds, its kernel that of the settings: plain, then tinted by the faded lines. A
    /// guard of this test run by its name, not a measure: not measured in calm, to be measured by
    /// the conductor before the merge (`009-editeur`), and these
    /// bounds set from that measure.
    const FLOOR_FULL_SCREEN_MOST_MS: f64 = 7.0;
    const FLOOR_TINTED_FULL_SCREEN_MOST_MS: f64 = 9.0;

    /// The images drawn for each figure of the measure.
    const MEASURED_IMAGES: usize = 101;
    /// Fixed (math): the quarters of a sorted list, the first and the third.
    const QUARTERS: (usize, usize) = (1, 3);
    const QUARTER: usize = 4;

    /// The cost of the floor and its ground at full screen, from the maintainer's camera of image
    /// 165, the camera of the start and one near: drawn band after band (32 bands, as the threads
    /// of the view draw it), [`MEASURED_IMAGES`] images; for each, the median and the first and
    /// third quartiles, in milliseconds, of the lines drawn with a box of a pixel (the kernel of
    /// the floor before this rule) and with the kernel of the settings, the ground plain, then
    /// tinted. A measure, run by its name in calm, the editor built for release; its aids of the
    /// tests kept by the debug assertions of the crates of the controls and of the base alone.
    #[test]
    #[ignore = "a measure, built for release: cargo test --release -p t3dd_editor --lib --config profile.release.package.t3dd_base.debug-assertions=true --config profile.release.package.t3dd_controls.debug-assertions=true floor_of_a_full_screen -- --ignored --nocapture"]
    fn the_floor_of_a_full_screen_costs_a_few_milliseconds_on_one_thread() {
        let view = Rect {
            x: 0,
            y: 0,
            w: 4112,
            h: 2658,
        };
        let bands = 32;
        let rows = view.h / bands + 1;
        let mut pixels = vec![Pixel::default(); (rows * view.w) as usize];
        let mut depth = vec![FAR; (rows * view.w) as usize];
        let mut kept = FloorKept::default();
        kept.make_room((rows as usize, view.w as usize));
        let near = camera_written([6.74, 4.95, 8.87], 37.0, -22.0);
        let mut medians = Vec::new();
        for (camera, name) in [
            (maintainer_cameras()[0].0, "165"),
            (Camera::start(), "start"),
            (near, "near"),
        ] {
            let soft = Scene::new(&camera, view, None).floor_grid(2.0, theme::chart().grid_step);
            let sharp = FloorGrid {
                covers: soft.covers.map(|cover| Cover::of(cover.width, 0.0)),
                ..soft
            };
            for (kernel, lines) in [("box", sharp), ("kernel", soft)] {
                // The ground plain, then tinted by the faded lines.
                for tinted in [false, true] {
                    let grid = FloorGrid { tinted, ..lines };
                    let mut totals = (0..MEASURED_IMAGES)
                        .map(|_| {
                            let mut total = 0.0;
                            for band in 0..bands {
                                let top = (band * rows).min(view.h);
                                let bottom = (top + rows).min(view.h);
                                let buffers = (&mut pixels[..], &mut depth[..], &mut kept);
                                let mut target = Target::band(buffers, view, (top, bottom), 0);
                                let started = std::time::Instant::now();
                                target.ground(Some(&grid));
                                target.floor(&grid);
                                total += started.elapsed().as_secs_f64() * 1.0e3;
                            }
                            total
                        })
                        .collect::<Vec<_>>();
                    totals.sort_by(f64::total_cmp);
                    let at = |share: usize| totals[(totals.len() - 1) * share / QUARTER];
                    let (first, median, third) = (at(QUARTERS.0), at(QUARTER / 2), at(QUARTERS.1));
                    println!(
                        "{name}, {kernel}, tinted {tinted}: median {median:.2} ms, quartiles \
                         {first:.2} to {third:.2} ms"
                    );
                    if kernel == "kernel" {
                        medians.push((name, tinted, median));
                    }
                }
            }
        }
        assert!(
            medians.iter().all(|(_, tinted, median)| {
                *median
                    <= if *tinted {
                        FLOOR_TINTED_FULL_SCREEN_MOST_MS
                    } else {
                        FLOOR_FULL_SCREEN_MOST_MS
                    }
            }),
            "{medians:?}"
        );
    }

    /// A count of bands asked is the count drawn: three are three, on no more threads than
    /// bands (finding 33).
    #[test]
    fn the_bands_asked_are_the_bands_drawn() {
        let view = crate::settings::ViewSettings {
            bands: 3,
            ..crate::settings::ViewSettings::default()
        };
        let space = Space::new(240 * 140, &view);
        assert_eq!(space.bands.count(), 3);
    }
}
