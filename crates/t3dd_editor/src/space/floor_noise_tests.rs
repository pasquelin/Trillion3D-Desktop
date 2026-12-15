//! The noise of the lines of the floor, measured (docs/references/editeur-grille-sans-bruit.md
//! §6; docs/design/editeur.md, amendment 26), from the cameras of the maintainer's images and the
//! one at the start, in three bands of distance ahead of the eye: near, middle, and far towards the
//! horizon, where the floor fades. The axes are left out: the grid alone is measured.
//!
//! - **In space**: the floor against the same floor drawn four times finer each way and brought
//!   back to the pixels by the kernel the lines are drawn with (the same kernel, so that the gap
//!   measures what the drawing gets wrong, not the choice of its kernel): the energy of the high
//!   frequencies of the gap, a Laplace filter over it, squared.
//! - **In time**: the camera walks ahead by an eighth of a pixel of the band (at the middle of its
//!   nearest row; away from the middle, the floor slides aside faster, as when the camera walks),
//!   thirty-two times: the energy of the second difference of each pixel from one position to the
//!   next. A pixel that changes smoothly while the floor slides by under it bends little; one that
//!   flickers, much.
//!
//! The bounds were set on the first measure, between the floor drawn with a box of a pixel and the
//! floor drawn with its kernel (the figures are in the amendment): the box fails them.

use super::measure::maintainer_cameras;
use super::*;
use t3dd_controls::widgets::test_kit::canvas as test_canvas;

/// The view the floor is measured on (16 by 9), at two pixels the point.
const VIEW: Rect = Rect {
    x: 0,
    y: 0,
    w: 960,
    h: 540,
};
const SCALE: f64 = 2.0;
/// The reference is drawn so many pixels finer each way.
const FINER: i64 = 4;
/// The positions of the walk, and the share of a pixel the floor slides by between two.
const STEPS: usize = 32;
const STEP_SHARE: f32 = 0.125;
/// The walk, in metres, that tells how fast the floor slides on the screen as the camera walks.
const TRIAL_WALK: f32 = 0.01;
/// The pixels of the edges of the view left out of a measure: a filter reads past them.
const EDGE: i64 = 2;
/// The bands of distance: near (closer than a quarter of where the floor starts to fade), middle
/// (to where it starts to fade), far (to where it is gone).
const BANDS: usize = 3;
const BAND_NAMES: [&str; BANDS] = ["near", "middle", "far"];
const NEAR_SHARE: f32 = 0.25;

/// The most noise in space of a band, its mean over the cameras that see it: near and middle,
/// where the box of a pixel measured 8.2 and 2.2 (the kernel, 4.0 and 1.7); far, a ceiling (the
/// box 0.19, the kernel 0.28: what is left is the gap between the kernel across a line and the
/// kernel of the reference, square to the pixels, on a few slanted lines).
const SPACE_MOST: [f64; BANDS] = [5.0, 2.0, 0.4];
/// The most flicker of a band as the camera walks, its mean over the cameras that see it: the box
/// of a pixel measured 0.252, 0.213 and 4.11 (the kernel, 0.219, 0.145 and 3.02).
const TIME_MOST: [f64; BANDS] = [0.235, 0.17, 3.5];

/// The ink drawn over a pixel, channel by channel (blue, green, red).
type Ink = [f32; RGB_CHANNELS];

/// The cameras the noise is measured from.
fn cameras() -> [(Camera, &'static str); 4] {
    let [low, high, grazing] = maintainer_cameras();
    [low, high, grazing, (Camera::start(), "start")]
}

/// The kernel the lines of the floor are drawn with, across a line: a box of a pixel spread by a
/// box of `softness` pixels (none, a box of a pixel alone). Its weight `u` pixels from its middle.
fn kernel(softness: f32, u: f32) -> f32 {
    if softness <= 0.0 {
        return if u.abs() < HALF { 1.0 } else { 0.0 };
    }
    let reach = softness * HALF;
    ((u + HALF).min(reach) - (u - HALF).max(-reach)).max(0.0) / softness
}

/// The ink the lines of the floor lay over the sky on `view` seen by `camera` at `scale`, pixel
/// by pixel, row after row: what the floor makes of each pixel, the sky taken off.
fn ink(camera: &Camera, view: Rect, scale: f64) -> Vec<Ink> {
    let mut grid = Scene::new(camera, view, None).floor_grid(scale, theme::chart().grid_step);
    grid.shares.1 = 0.0;
    let pixels = (view.w * view.h) as usize;
    let draw = |floor: bool| {
        let mut image = test_canvas(view.w as u32, view.h as u32);
        let mut depth = vec![FAR; pixels];
        let Some(mut target) = Target::new(&mut image, &mut depth, view) else {
            panic!("the view is within the image");
        };
        if floor {
            target.ground(Some(&grid));
            target.floor(&grid);
        } else {
            target.ground(None);
        }
        image
    };
    let (floor, sky) = (draw(true), draw(false));
    floor
        .pixels()
        .iter()
        .zip(sky.pixels())
        .map(|(drawn, under)| std::array::from_fn(|k| f32::from(drawn[k]) - f32::from(under[k])))
        .collect()
}

/// The ink of the floor drawn [`FINER`] times finer each way, brought back to the pixels of
/// [`VIEW`] by the kernel of the lines, each way in turn.
fn reference(camera: &Camera) -> Vec<Ink> {
    let softness = grid_softness();
    let fine_view = Rect {
        x: 0,
        y: 0,
        w: VIEW.w * FINER,
        h: VIEW.h * FINER,
    };
    let fine = ink(camera, fine_view, SCALE * FINER as f64);
    // The weight of each fine pixel from the first of a pixel, past it on both sides.
    let reach = ((1.0 + softness) * HALF * FINER as f32).ceil() as i64;
    let weights = (-reach..FINER + reach)
        .map(|d| (d, kernel(softness, (d as f32 + HALF) / FINER as f32 - HALF)))
        .filter(|(_, weight)| *weight > 0.0)
        .collect::<Vec<_>>();
    let total: f32 = weights.iter().map(|(_, weight)| weight).sum();
    // Across, then down; a fine pixel past the image is the nearest within.
    let filter = |source: &[Ink], (width, height): (i64, i64), across: bool| {
        let (out_w, out_h) = if across {
            (width / FINER, height)
        } else {
            (width, height / FINER)
        };
        let mut out = vec![[0.0; RGB_CHANNELS]; (out_w * out_h) as usize];
        for y in 0..out_h {
            for x in 0..out_w {
                let mut sum = [0.0; RGB_CHANNELS];
                for (d, weight) in &weights {
                    let (sx, sy) = if across {
                        ((x * FINER + d).clamp(0, width - 1), y)
                    } else {
                        (x, (y * FINER + d).clamp(0, height - 1))
                    };
                    let from = source[(sy * width + sx) as usize];
                    for (channel, from) in sum.iter_mut().zip(from) {
                        *channel += from * weight;
                    }
                }
                out[(y * out_w + x) as usize] = sum.map(|channel| channel / total);
            }
        }
        out
    };
    let across = filter(&fine, (fine_view.w, fine_view.h), true);
    filter(&across, (VIEW.w, fine_view.h), false)
}

/// The band of distance of each row of [`VIEW`] seen by `camera`; none for a row of the sky, or
/// past where the floor is gone.
fn bands_of_rows(camera: &Camera) -> Vec<Option<usize>> {
    let grid = Scene::new(camera, VIEW, None).floor_grid(SCALE, theme::chart().grid_step);
    let height = f64::from((camera.eye().y - axis_lift()).abs()).max(floor_far_least()) as f32;
    let (fading, gone) = (floor_far().0 as f32 * height, floor_far().1 as f32 * height);
    (VIEW.y..VIEW.bottom())
        .map(|y| {
            let at = grid
                .row(y as f32 + HALF)
                .on_floor((VIEW.x + VIEW.w / 2) as f32);
            let ahead = grid.ahead * at.inverse;
            if !(ahead > 0.0 && ahead < gone) {
                None
            } else if ahead < fading * NEAR_SHARE {
                Some(0)
            } else if ahead < fading {
                Some(1)
            } else {
                Some(2)
            }
        })
        .collect()
}

/// The places of the pixels measured in the band `band`: its rows, the edges of the view left out.
fn measured(bands: &[Option<usize>], band: usize) -> impl Iterator<Item = (i64, i64)> + '_ {
    (VIEW.y + EDGE..VIEW.bottom() - EDGE)
        .filter(move |y| bands[(y - VIEW.y) as usize] == Some(band))
        .flat_map(|y| (VIEW.x + EDGE..VIEW.right() - EDGE).map(move |x| (x, y)))
}

/// The place of the pixel `x`, `y` of [`VIEW`] among its pixels.
fn at(x: i64, y: i64) -> usize {
    (y * VIEW.w + x) as usize
}

/// The noise in space of the floor seen by `camera`, band by band: the mean over its pixels of the
/// energy of the high frequencies of the gap between the floor and its reference (a Laplace
/// filter over the gap, squared, summed over the channels); none for a band with no pixel.
fn noise_in_space(camera: &Camera) -> [Option<f64>; BANDS] {
    let drawn = ink(camera, VIEW, SCALE);
    let gap = drawn
        .iter()
        .zip(reference(camera))
        .map(|(a, b)| std::array::from_fn::<_, RGB_CHANNELS, _>(|k| a[k] - b[k]))
        .collect::<Vec<_>>();
    let bands = bands_of_rows(camera);
    std::array::from_fn(|band| {
        let (mut sum, mut count) = (0.0_f64, 0_u32);
        for (x, y) in measured(&bands, band) {
            for k in 0..RGB_CHANNELS {
                let laplace = 4.0 * gap[at(x, y)][k]
                    - gap[at(x - 1, y)][k]
                    - gap[at(x + 1, y)][k]
                    - gap[at(x, y - 1)][k]
                    - gap[at(x, y + 1)][k];
                sum += f64::from(laplace * laplace);
            }
            count += 1;
        }
        (count > 0).then(|| sum / f64::from(count))
    })
}

/// The flicker of the band `band` as `camera` walks ahead, sliding the floor at the middle of the
/// nearest row of the band by [`STEP_SHARE`] of a pixel at each of [`STEPS`] steps: the mean over
/// its pixels of the energy of the second difference of each from one position to the next,
/// summed over the channels; none for a band with no pixel.
fn flicker(camera: &Camera, band: usize) -> Option<f64> {
    let bands = bands_of_rows(camera);
    let nearest = (0..bands.len()).rfind(|row| bands[*row] == Some(band))? as f32 + HALF;
    // How far the point of the floor under the middle of that row slides on the screen for a
    // short trial walk: the walk that slides it by the share of a pixel.
    let grid = Scene::new(camera, VIEW, None).floor_grid(SCALE, theme::chart().grid_step);
    let under = grid
        .row(nearest + VIEW.y as f32)
        .on_floor((VIEW.x + VIEW.w / 2) as f32 + HALF);
    let point = Vec3::new(under.x, axis_lift(), under.z);
    let mut trial = *camera;
    trial.look(0.0, 0.0, TRIAL_WALK);
    let (from, to) = (
        Scene::new(camera, VIEW, None).screen_of(point)?,
        Scene::new(&trial, VIEW, None).screen_of(point)?,
    );
    let slide = (to.0 - from.0).hypot(to.1 - from.1);
    let stride = TRIAL_WALK * STEP_SHARE / slide.max(f64::EPSILON) as f32;
    let mut walking = *camera;
    let frames = (0..=STEPS)
        .map(|_| {
            let frame = ink(&walking, VIEW, SCALE);
            walking.look(0.0, 0.0, stride);
            frame
        })
        .collect::<Vec<_>>();
    let (mut sum, mut count) = (0.0_f64, 0_u32);
    for (x, y) in measured(&bands, band) {
        let place = at(x, y);
        for step in 1..STEPS {
            for k in 0..RGB_CHANNELS {
                let bend = frames[step + 1][place][k] - 2.0 * frames[step][place][k]
                    + frames[step - 1][place][k];
                sum += f64::from(bend * bend);
            }
        }
        count += 1;
    }
    (count > 0).then(|| sum / (f64::from(count) * (STEPS - 1) as f64))
}

/// The mean of the measures of each band over the cameras that see it.
fn means(measures: &[[Option<f64>; BANDS]]) -> [f64; BANDS] {
    std::array::from_fn(|band| {
        let seen = measures
            .iter()
            .filter_map(|of_camera| of_camera[band])
            .collect::<Vec<_>>();
        seen.iter().sum::<f64>() / seen.len().max(1) as f64
    })
}

#[test]
fn the_lines_of_the_floor_have_little_noise_in_space_at_every_distance() {
    let measures = cameras().map(|(camera, name)| {
        let noise = noise_in_space(&camera);
        println!("{name}: noise in space {noise:?}");
        noise
    });
    let means = means(&measures);
    for band in 0..BANDS {
        assert!(
            means[band] <= SPACE_MOST[band],
            "{}: {} over {} ({measures:?})",
            BAND_NAMES[band],
            means[band],
            SPACE_MOST[band]
        );
    }
}

#[test]
fn the_lines_of_the_floor_flicker_little_as_the_camera_walks() {
    let measures = cameras().map(|(camera, name)| {
        let walked = std::array::from_fn(|band| flicker(&camera, band));
        println!("{name}: flicker {walked:?}");
        walked
    });
    let means = means(&measures);
    for band in 0..BANDS {
        assert!(
            means[band] <= TIME_MOST[band],
            "{}: {} over {} ({measures:?})",
            BAND_NAMES[band],
            means[band],
            TIME_MOST[band]
        );
    }
}

