//! Interpolation (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9, §3.12, §3.16): the modes, the instant an
//! image shows, and the processor's interpolation of the entities it follows, sampled at the
//! instant of an image, at an exact instant, or at several instants of one image.
//!
//! - **The rule.** A consumer keeps two states per entity in motion, and only the last
//!   published state is needed: on the state at the end of step k, the previous becomes the
//!   last (or the state itself, at a jump) and the last becomes that state. Between the start
//!   and the end of the step that last moved an entity, the image slides from one to the
//!   other; after it, the entity rests where it is.
//! - **Steps taken in order, never ahead.** A step is applied only once the instant shown has
//!   reached its start: the steps published ahead of the image wait in the interpolator, so
//!   that every instant between the oldest step not passed and the newest published has its
//!   two neighbouring states, exact, however many steps a slot holds. An instant outside them
//!   is refused (`frame.instant_not_kept`), never guessed.
//! - **The cost follows the set.** The processor reads only the lane of the display sets of
//!   each step, never the world's transforms: what it pays is proportional to the entities it
//!   follows (`CpuInterpolated`) and to what they did.

mod cpu;
mod mode;

pub use cpu::{CpuInterpolation, InterpolatedTransform};
pub use mode::{DisplayInstant, InterpolationMode};

/// The codes of the domain `frame` that the interpolation gives.
pub mod codes {
    t3dd_base::error_codes! {
        /// An instant asked of the interpolation falls outside the states it keeps.
        pub INSTANT_NOT_KEPT = "frame.instant_not_kept";
        /// The mode `follow_sim` is asked of a display whose presentation clock does not
        /// allow an image to leave as soon as it is ready.
        pub FOLLOW_SIM_UNAVAILABLE = "frame.follow_sim_unavailable";
    }
}

/// The errors of the interpolation.
pub(crate) mod errors {
    use t3dd_base::{EngineError, message};

    use super::codes;
    use crate::clock::SimInstant;
    use crate::track::FrameError;

    /// The instant `at` falls outside the states kept, from `first` to `last`.
    pub(crate) fn instant_not_kept(
        at: SimInstant,
        first: SimInstant,
        last: SimInstant,
    ) -> FrameError {
        EngineError::new(
            codes::INSTANT_NOT_KEPT,
            message!("the instant {at} ns falls outside the states kept, from {first} to {last} ns", at = at.0, first = first.0, last = last.0;
                     hint = "ask an instant between the oldest step not passed and the newest published, in increasing order"),
        )
    }

    /// An instant asked before any step is kept.
    pub(crate) fn nothing_kept(at: SimInstant) -> FrameError {
        EngineError::new(
            codes::INSTANT_NOT_KEPT,
            message!("the instant {at} ns is asked before any state is kept", at = at.0;
                     hint = "ask an instant once a slot of the track has been applied"),
        )
    }

    /// The instants asked are not in increasing order.
    pub(crate) fn instants_out_of_order(before: SimInstant, after: SimInstant) -> FrameError {
        EngineError::new(
            codes::INSTANT_NOT_KEPT,
            message!("the instant {after} ns, given after {before} ns, is earlier: a step passed is not kept", before = before.0, after = after.0;
                     hint = "give the instants of an image in increasing order"),
        )
    }

    /// `follow_sim` asked of a display that does not allow it.
    pub(crate) fn follow_sim_unavailable() -> FrameError {
        EngineError::new(
            codes::FOLLOW_SIM_UNAVAILABLE,
            message!("the display does not let an image leave as soon as it is ready: follow_sim is unavailable";
                     hint = "choose auto, which takes follow_sim when the display allows it"; hint_command = t3dd_settings::commands::commands::SetCommand::NAME),
        )
    }
}
