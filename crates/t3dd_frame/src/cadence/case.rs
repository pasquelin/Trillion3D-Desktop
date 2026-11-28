//! The case the mode `auto` takes (`docs/design/frame.md` §3.9): from the cadence of the
//! display and the rate of the steps, whether the phase locks, how many images a step lasts or
//! how many steps an image holds, or whether the delay is measured; and the mode that case
//! shows an image in. Exact: the rate of the steps is rational, the period of the display in
//! nanoseconds, every comparison in integers.

use core::num::NonZeroU32;

use t3dd_base::{NS_PER_SECOND, Rate};

use crate::interp::{InterpolationMode, errors};
use crate::pacing::DisplayCadence;
use crate::track::FrameError;

/// Whether the phase of the steps may lock on the images: `frame.cadence.lock`, a choice
/// named by its variants in `snake_case` (`auto`, `off`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, t3dd_settings::SettingChoice, t3dd_reflect::Reflect,
)]
#[reflect(name = "frame.cadence_lock_choice")]
pub enum CadenceLock {
    /// Locked when the cadences agree.
    Auto,
    /// Never locked: the delay is measured.
    Off,
}

/// The case of the cadences.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CadenceCase {
    /// As many images as steps: each image shows the step just published.
    Locked,
    /// A whole number of images per step: the images of a step at evenly spaced instants.
    ImagesPerStep(NonZeroU32),
    /// A whole number of steps per image: the steps of an image leave in one lot just before
    /// it, the image shows the last.
    StepsPerImage(NonZeroU32),
    /// No simple ratio, a variable display, or the lock off: the delay is measured.
    Measured,
    /// A variable display that lets an image leave as soon as it is ready: the image shows the
    /// step just published.
    FollowSim,
}

impl CadenceCase {
    /// Whether the phase of the steps locks on the images in this case.
    pub const fn locks(self) -> bool {
        matches!(
            self,
            Self::Locked | Self::ImagesPerStep(_) | Self::StepsPerImage(_)
        )
    }
}

/// What an output stage chose: its case and the mode its images are shown in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CadenceChoice {
    /// The case of the cadences.
    pub case: CadenceCase,
    /// The mode an image is shown in: never `auto`.
    pub mode: InterpolationMode,
}

/// What the choice reads of the display and of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CadenceInputs {
    /// The cadence of the display.
    pub display: DisplayCadence,
    /// The rate of the steps of the track the stage shows.
    pub steps: Rate,
    /// Whether the presentation clock lets an image leave as soon as it is ready.
    pub may_follow_sim: bool,
    /// `frame.interpolation.mode`.
    pub mode: InterpolationMode,
    /// `frame.cadence.lock`.
    pub lock: CadenceLock,
    /// `frame.cadence.lock_tolerance_ppm`.
    pub tolerance_ppm: u32,
}

/// Fixed (structure): the millionths a tolerance is counted in, the unit of
/// `frame.cadence.lock_tolerance_ppm`.
const PPM: u128 = 1_000_000;

/// The case of `inputs` and the mode of its images. `auto` locks when the cadences agree
/// within the tolerance (one image per step, a whole number of images per step, or of steps
/// per image), takes `follow_sim` on a variable display that allows it, and measures the
/// delay otherwise; a forced mode keeps the case and shows the images its way.
///
/// # Errors
///
/// `frame.follow_sim_unavailable`: `follow_sim` forced on a display that does not allow it.
pub fn choose_cadence(inputs: &CadenceInputs) -> Result<CadenceChoice, FrameError> {
    let case = case_of(inputs);
    let mode = match inputs.mode {
        InterpolationMode::Auto => match case {
            CadenceCase::Locked | CadenceCase::StepsPerImage(_) => InterpolationMode::Latest,
            CadenceCase::ImagesPerStep(_) | CadenceCase::Measured => InterpolationMode::Interpolate,
            CadenceCase::FollowSim => InterpolationMode::FollowSim,
        },
        InterpolationMode::FollowSim if !inputs.may_follow_sim => {
            return Err(errors::follow_sim_unavailable());
        }
        forced => forced,
    };
    Ok(CadenceChoice { case, mode })
}

/// The case of the cadences of `inputs`.
fn case_of(inputs: &CadenceInputs) -> CadenceCase {
    if inputs.display.variable_range.is_some() {
        let follows = matches!(
            inputs.mode,
            InterpolationMode::Auto | InterpolationMode::FollowSim
        );
        return if inputs.may_follow_sim && follows {
            CadenceCase::FollowSim
        } else {
            CadenceCase::Measured
        };
    }
    if inputs.mode == InterpolationMode::FollowSim {
        return CadenceCase::FollowSim;
    }
    if inputs.lock == CadenceLock::Off || inputs.display.nominal_ns == 0 {
        return CadenceCase::Measured;
    }
    // The period of a step is `10⁹ · den / num` nanoseconds; the period of an image `image`.
    let image = u128::from(inputs.display.nominal_ns);
    let num = u128::from(inputs.steps.num());
    let step_scaled = u128::from(NS_PER_SECOND) * u128::from(inputs.steps.den());
    let tolerance = u128::from(inputs.tolerance_ppm);
    // Within the tolerance: `|a − b| · 10⁶ ≤ tolerance · b`, in nanoseconds times `num`.
    let agree = |a: u128, b: u128| a.abs_diff(b) * PPM <= tolerance * b;
    let image_scaled = image * num;
    if agree(image_scaled, step_scaled) {
        return CadenceCase::Locked;
    }
    if step_scaled > image_scaled {
        // A whole number of images per step: the nearest, compared within the tolerance.
        let images = nearest(step_scaled, image_scaled);
        if let Some(count) = whole(images)
            && agree(image_scaled * images, step_scaled)
        {
            return CadenceCase::ImagesPerStep(count);
        }
    } else {
        let steps = nearest(image_scaled, step_scaled);
        if let Some(count) = whole(steps)
            && agree(step_scaled * steps, image_scaled)
        {
            return CadenceCase::StepsPerImage(count);
        }
    }
    CadenceCase::Measured
}

/// Fixed (structure): the fewest images per step, or steps per image, of a whole ratio: one is
/// the case `Locked`.
const LEAST_RATIO: u32 = 2;

/// Fixed (math): the halves of the rounding to the nearest whole number.
const HALVES: u128 = 2;

/// `a / b` rounded to the nearest whole number, a half up; `b` above zero.
#[inline]
fn nearest(a: u128, b: u128) -> u128 {
    (a + b / HALVES) / b
}

/// A count of `LEAST_RATIO` or more that fits a `u32`.
fn whole(count: u128) -> Option<NonZeroU32> {
    u32::try_from(count)
        .ok()
        .filter(|&count| count >= LEAST_RATIO)
        .and_then(NonZeroU32::new)
}
