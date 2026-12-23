//! The reckoning of `shaders/grid.slang` on the processor, step for step, for the tests, save that the
//! lines are counted from the origin of the floor, which the tests give near: the grid
//! drawn is compared with it on a card, and it is compared with the grid of an interface elsewhere.

use t3dd_gpu::EXTENT_AXES;
use t3dd_math::color::{TransferCurve, TransferMath as _};
use t3dd_math::{Quat, Vec3};

use super::batch::{ENDS, GridLines, INK_CHANNELS};
use crate::scene::at;

/// Fixed (structure): the most sizes of cells, that of the shader.
const SIZES_MOST: u32 = 8;
/// Fixed (math): the least softness, that of the shader.
const SOFTNESS_LEAST: f32 = 0.015_625;
/// Fixed (math): the least span of a pixel, that of the shader.
const SPREAD_LEAST: f32 = 1e-12;
/// Fixed (math): the least room left over the faintest, that of the shader.
const SHARE_LEAST: f32 = 1e-7;
/// Fixed (format): the channels of a colour without its opacity.
const COLORS: usize = 3;

/// An ink times its opacity, then its opacity.
type Layer = [f32; INK_CHANNELS];

/// What a grid is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridView {
    /// The pixels of the view.
    pub extent: [u32; EXTENT_AXES],
    /// How the camera is turned.
    pub rotation: Quat,
    /// The field of view from the top to the bottom, in radians.
    pub vertical_fov_rad: f32,
    /// Where the origin of the floor is from the camera, in the axes of the world.
    pub origin: Vec3,
}

/// Which inks a colour is mixed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inks {
    /// Linear, as a card mixes them.
    Linear,
    /// As an interface writes them.
    Shown,
}

impl Inks {
    fn of(self, shown: [f32; COLORS]) -> [f32; COLORS] {
        match self {
            Self::Linear => shown.map(|channel| TransferCurve::Srgb.decode(channel)),
            Self::Shown => shown,
        }
    }
}

/// From 0 to 1, without a corner at its two ends.
fn faded(share: f32) -> f32 {
    let within = share.clamp(0.0, 1.0);
    within * within * (3.0 - 2.0 * within)
}

/// What the box of a pixel spread by a box `softness` wide adds up to, up to `x` from its middle.
fn kernel_below(x: f32, softness: f32) -> f32 {
    let kernel = (1.0 + softness) * 0.5;
    let level = (1.0 - softness).abs() * 0.5;
    let within = x.clamp(-kernel, kernel);
    let first = within + kernel;
    let second = (within + level).max(0.0);
    let third = (within - level).max(0.0);
    (first * first - second * second - third * third) * 0.5 / softness
}

/// The share of a pixel a line `width` pixels wide covers, `off` pixels from its middle.
fn cover_of(off: f32, width: f32, softness: f32) -> f32 {
    let half = width * 0.5;
    let left = kernel_below(-off - half, softness) + kernel_below(off - half, softness);
    (1.0 - left).clamp(0.0, 1.0)
}

/// What a layer over others leaves.
fn laid_over(under: Layer, [red, green, blue]: [f32; COLORS], opacity: f32) -> Layer {
    let over = [red * opacity, green * opacity, blue * opacity, opacity];
    core::array::from_fn(|channel| under[channel] * (1.0 - opacity) + over[channel])
}

/// The opacity of a line whose look gives `opacity`, `share` at most.
fn without_the_faintest(opacity: f32, share: f32, faintest: f32) -> f32 {
    (opacity - faintest).max(0.0) * share / (share - faintest).max(SHARE_LEAST)
}

/// The ink between `from` and `to`, from 0 to 1.
fn mixed(from: [f32; COLORS], to: [f32; COLORS], share: f32) -> [f32; COLORS] {
    core::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * share)
}

/// What `lines` lay at `pixel` of `view`, before nothing that hides them: the inks times their
/// opacity, then their opacity. `on_background` when nothing is drawn there, where the lines that
/// fade leave their tint.
pub fn color_at(
    lines: &GridLines,
    view: &GridView,
    [column, row]: [u32; EXTENT_AXES],
    (on_background, inks): (bool, Inks),
) -> Layer {
    const NOTHING: Layer = [0.0; INK_CHANNELS];
    let grid = lines.record();
    let [width, height] = view.extent.map(|side| side as f32);
    let half_height = t3dd_math::transcendental::tan_f32(view.vertical_fov_rad * 0.5);
    let per_pixel = [
        2.0 * half_height * (width / height) / width,
        -2.0 * half_height / height,
    ];
    let middle = [
        (column as f32 + 0.5 - width * 0.5) * per_pixel[0],
        (row as f32 + 0.5 - height * 0.5) * per_pixel[1],
    ];
    let right = view.rotation.rotate(Vec3::X);
    let up = view.rotation.rotate(Vec3::Y);
    let ray = view.rotation.rotate(-Vec3::Z) + right * middle[0] + up * middle[1];
    let ahead = view.origin.y / ray.y;
    let over = view.origin.y.abs().max(grid.haze_least);
    let haze_end = grid.haze_end * over;
    if ahead.is_nan() || ahead <= 0.0 || ahead >= haze_end {
        return NOTHING;
    }
    let haze = faded((haze_end - ahead) / (haze_end - grid.haze_start * over));

    let point = ray * ahead - view.origin;
    let place = [point.x, point.z];
    let [across, down] = [right * per_pixel[0], up * per_pixel[1]].map(|change| {
        let slide = change.y / ray.y;
        [
            (change.x - ray.x * slide) * ahead,
            (change.z - ray.z * slide) * ahead,
        ]
    });
    let spread: [f32; ENDS] = core::array::from_fn(|way| {
        let moved = across[way] * across[way] + down[way] * down[way];
        moved.sqrt().max(SPREAD_LEAST)
    });
    let foot = spread[0].max(spread[1]);

    let sizes = grid.sizes.clamp(1, SIZES_MOST);
    let share = grid.ink_share * grid.line_px.min(1.0);
    let axis_share = grid.axis_share * grid.axis_px.min(1.0);
    let line = grid.line_px.max(1.0);
    let softness = grid.softness.max(SOFTNESS_LEAST);
    let ink = |packed: u32| {
        let [red, green, blue, _] = packed.to_le_bytes();
        [red, green, blue].map(|channel| f32::from(channel) / f32::from(u8::MAX))
    };
    let (dim, bold) = (ink(grid.ink_line), ink(grid.ink_major));

    let (mut opacity, mut bright, mut off) = ([0.0; ENDS], [0.0; ENDS], [0.0; ENDS]);
    let mut tint = NOTHING;
    let mut step = grid.step;
    let mut finer = 0.0;
    for size in 0..at(sizes) {
        let shows = faded((step / foot - grid.fade_gone) / (grid.fade_whole - grid.fade_gone));
        for way in 0..ENDS {
            let away = (place[way] - (place[way] / step).round_ties_even() * step).abs();
            let away = away / spread[way];
            let laid = shows * cover_of(away, line, softness);
            if laid > 0.0 && laid >= opacity[way] {
                (opacity[way], bright[way], off[way]) = (laid, finer, away);
            }
        }
        if lines.tinted && on_background && shows < 1.0 {
            let covered = spread.map(|spread| {
                let densest = line / grid.fade_gone;
                (line * spread / step).min(densest).min(1.0)
            });
            let left = if size + 1 < at(sizes) {
                1.0 - 1.0 / grid.major
            } else {
                1.0
            };
            let mean = 1.0 - (1.0 - covered[0]) * (1.0 - covered[1]);
            let mean = (1.0 - shows) * mean * left * share;
            tint = laid_over(tint, inks.of(mixed(dim, bold, finer)), mean);
        }
        finer = shows;
        step *= grid.major;
    }

    let mut color = tint.map(|channel| channel * haze);
    for way in 0..ENDS {
        let covered = cover_of(off[way], line, softness);
        if opacity[way] > 0.0 && covered > 0.0 {
            let shows = opacity[way] / covered;
            let look = without_the_faintest(shows * share * haze, share, grid.faintest);
            color = laid_over(
                color,
                inks.of(mixed(dim, bold, bright[way])),
                look * covered,
            );
        }
    }
    let axis = without_the_faintest(axis_share * haze, axis_share, grid.faintest);
    let axis_px = grid.axis_px.max(1.0);
    // The line where x is zero is the axis z, and the other way round.
    for (way, packed) in [grid.ink_axis_z, grid.ink_axis_x].into_iter().enumerate() {
        let covered = cover_of(place[way].abs() / spread[way], axis_px, softness);
        color = laid_over(color, inks.of(ink(packed)), axis * covered);
    }
    color
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looking down a slope at a floor `height` metres under the eye.
    fn view(pitch: f32, height: f32) -> GridView {
        GridView {
            extent: [320, 240],
            rotation: Quat::from_axis_angle(Vec3::X, -pitch),
            vertical_fov_rad: core::f32::consts::FRAC_PI_3,
            origin: Vec3::new(0.3, -height, -4.0),
        }
    }

    /// The opacity of the pixel at `at`.
    fn opacity(view: &GridView, at: [u32; EXTENT_AXES]) -> f32 {
        color_at(&GridLines::USUAL, view, at, (true, Inks::Linear))[COLORS]
    }

    /// Nothing over the horizon, lines under the eye, and nothing at the horizon itself. Fault to see
    /// failing: the floor drawn behind the eye.
    #[test]
    fn the_grid_lies_under_the_horizon() {
        let level = view(0.0, 1.5);
        let pixels = |rows: core::ops::Range<u32>| {
            rows.flat_map(|y| (0..320).map(move |x| [x, y]))
                .map(|at| opacity(&level, at))
                .fold(0.0, f32::max)
        };
        assert_eq!(pixels(0..121), 0.0);
        assert!(pixels(200..240) > 0.4);
    }

    /// Lines nearer to each other than `fade_px` allows lay nothing, before the floor fades towards the
    /// horizon. Fault to see failing: the lines not faded as they come together.
    #[test]
    fn lines_that_come_together_are_gone() {
        let level = view(0.0, 1.5);
        let one_size = GridLines {
            sizes: 1,
            // No axis: a line of its own, which does not fade so.
            shares: [0.5, 0.0],
            ..GridLines::USUAL
        };
        let most = |rows: core::ops::Range<u32>| {
            rows.flat_map(|y| (0..320).map(move |x| [x, y]))
                .map(|at| color_at(&one_size, &level, at, (true, Inks::Linear))[COLORS])
                .fold(0.0, f32::max)
        };
        // Thirty rows under the horizon, a metre of the floor spans three pixels.
        assert_eq!(most(121..150), 0.0);
        assert!(most(200..240) > 0.4);
    }

    /// A camera that turns by a hundredth of a pixel changes no pixel by more than a few hundredths,
    /// near nor far: no line shimmers. Fault to see failing: the edge of a line without softness.
    #[test]
    fn a_small_turn_changes_every_pixel_a_little() {
        let turned = |more: f32| view(0.12 + more, 1.5);
        let (before, after) = (turned(0.0), turned(0.000_04));
        for y in 0..240 {
            for x in 0..320 {
                let change = opacity(&before, [x, y]) - opacity(&after, [x, y]);
                assert!(change.abs() < 0.05, "the pixel {x}, {y}: {change}");
            }
        }
    }

    /// The line where x is zero has the ink of the axis z. Fault to see failing: the two inks
    /// exchanged.
    #[test]
    fn each_axis_has_its_ink() {
        let mut down = view(core::f32::consts::FRAC_PI_2, 2.0);
        down.origin = Vec3::new(0.0, -2.0, 0.0);
        let color = |at| color_at(&GridLines::USUAL, &down, at, (true, Inks::Shown));
        // Seen from above, x goes right and z goes down.
        let [red, _, blue, _] = color([159, 200]);
        assert!(blue > red, "{red}, {blue}");
        let [red, _, blue, _] = color([250, 119]);
        assert!(red > blue, "{red}, {blue}");
    }
}
