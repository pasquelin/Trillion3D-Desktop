//! The modes of the interpolation (`frame.interpolation.mode`) and the instant an image shows.

use crate::clock::SimInstant;

/// How an image places what moves: `frame.interpolation.mode`, a choice named by its variants
/// in `snake_case` (`auto`, `interpolate`, `latest`, `extrapolate`, `follow_sim`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, t3dd_settings::SettingChoice, t3dd_reflect::Reflect,
)]
#[reflect(name = "frame.interpolation_mode_choice")]
pub enum InterpolationMode {
    /// The case the cadences of the display and of the steps give (`cadence`): the image
    /// shows the step just published when the phase is locked, interpolates otherwise, and
    /// follows the simulation where the display allows it.
    Auto,
    /// Between the two states around the instant shown, at the measured delay.
    Interpolate,
    /// The last state published, without delay.
    Latest,
    /// Past the last state published, along its last step, at most
    /// `frame.interpolation.extrapolate_max_ticks` steps ahead.
    Extrapolate,
    /// The image leaves when a step has just been published and shows it: refused on a
    /// display that does not allow it (`frame.follow_sim_unavailable`).
    FollowSim,
}

/// The instant an image shows, and where it falls in the step that holds it: the one number a
/// consumer on the graphics card needs (`fraction`), the instant itself for the processor.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DisplayInstant {
    /// The simulated instant shown.
    pub tau: SimInstant,
    /// Where `tau` falls in the step that holds it, from 0 at its start to 1 at its end.
    pub fraction: f32,
}
