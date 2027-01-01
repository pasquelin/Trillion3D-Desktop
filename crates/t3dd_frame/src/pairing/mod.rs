//! Paired tracks in one process, under the option `paired-tracks`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15, DEC-136,
//! DEC-168): an authority and its one mirror, whose worlds stay equal. Both play the ordinary graph
//! of a step; the pair plugs into the generic points of the loop only:
//!
//! - a hook of track on each (`march`): the bound march. The authority plays only steps the mirror
//!   has finished, the mirror never leads by more than `PairSpec::lead` steps;
//! - a hook of boundary on each (`boundary`): the mirror copies its game actions, with their
//!   whole stamp, in a queue reserved when the pair forms; the authority plays them at the same
//!   step, with the same checks. A change of players is dated, in both worlds, at the first step
//!   neither may have begun;
//! - node S2 of the main service (`settings`): the settings of simulation are those of the
//!   authority, those of the clock those of the mirror, each change at one step in both worlds;
//! - a group with a check (`check`): a pause stops both at one step, and they play again only when
//!   the fingerprints of the components of their two worlds are equal.
//!
//! Without the option, its codes alone are compiled, for the table of the codes of the host; a
//! track alone pays what an empty hook costs.

#[cfg(feature = "paired-tracks")]
mod boundary;
#[cfg(feature = "paired-tracks")]
mod check;
#[cfg(feature = "paired-tracks")]
mod form;
#[cfg(feature = "paired-tracks")]
mod link;
#[cfg(feature = "paired-tracks")]
mod march;
#[cfg(feature = "paired-tracks")]
mod prints;
#[cfg(feature = "paired-tracks")]
mod settings;

#[cfg(feature = "paired-tracks")]
pub(crate) use form::{FormedPair, SharedPair, parts_at_birth};
#[cfg(feature = "paired-tracks")]
pub use form::{PairParts, PairSpec, PairStatus, TrackPair};
#[cfg(feature = "paired-tracks")]
pub(crate) use settings::{impose_settings, settings_came_late};

/// The marker of the option in the binary: read by the entry of its code.
#[cfg(feature = "paired-tracks")]
const MARKER: &str = "t3dd-option:t3dd_frame:paired-tracks";

/// The codes of the domain `frame` that the pairs give: in every build, as the table of the host lists
/// each code its foundation declares.
pub mod codes {
    t3dd_base::error_codes! {
        /// The components or the players of the two worlds of a pair differ: it does not play again.
        pub PAIRING_OUT_OF_STEP = "frame.pairing_out_of_step";
        /// A pair is formed of tracks that played no step, paused at home.
        pub PAIRING_NEEDS_FRESH_TRACK = "frame.pairing_needs_fresh_track";
        /// One of the two tracks is in a group already, or plays a role that no pair gives.
        pub PAIRING_EXISTS = "frame.pairing_exists";
        /// The track is of no pair.
        pub PAIRING_UNKNOWN = "frame.pairing_unknown";
        /// The two tracks play at another rate, under other bounds of the game actions, or one of
        /// them at a variable step.
        pub PAIRING_SETTINGS_DIFFER = "frame.pairing_settings_differ";
        /// A game action sent to the authority of a pair: its mirror takes them.
        pub PAIRING_INPUT_TO_AUTHORITY = "frame.pairing_input_to_authority";
    }
}

/// The errors of the pairs, built off the frame but the one a game action refused gives.
#[cfg(feature = "paired-tracks")]
mod errors {
    use t3dd_base::{EngineError, TrackId, message};

    use super::codes;
    use crate::track::FrameError;

    /// The two worlds differ by `types`.
    pub(super) fn out_of_step(types: &str) -> FrameError {
        EngineError::new(
            codes::PAIRING_OUT_OF_STEP,
            message!("the two worlds of the pair differ: {types}", types = types;
                     hint = "wait for the load of each world to end, then resume; worlds that parted for good are paired anew"),
        )
    }

    /// `track` played steps already, or is not paused at home.
    pub(super) fn needs_fresh_track(track: TrackId) -> FrameError {
        EngineError::new(
            codes::PAIRING_NEEDS_FRESH_TRACK,
            message!("track {track} is not fresh: a pair forms before the first step of its tracks, both paused", track = track;
                     hint = "pair the track before it plays, paused"),
        )
    }

    /// `track` is taken already.
    pub(super) fn exists(track: TrackId) -> FrameError {
        EngineError::new(
            codes::PAIRING_EXISTS,
            message!("track {track} is of a pair or of a group already, or is no authority", track = track;
                     hint = "an authority has one mirror"),
        )
    }

    /// `track` is of no pair.
    pub(super) fn unknown(track: TrackId) -> FrameError {
        EngineError::new(
            codes::PAIRING_UNKNOWN,
            message!("track {track} is of no pair", track = track),
        )
    }

    /// The settings of the steps of the two tracks differ.
    pub(super) fn settings_differ() -> FrameError {
        EngineError::new(
            codes::PAIRING_SETTINGS_DIFFER,
            message!("the two tracks of a pair need one rate, a fixed step and the same bounds of game actions";
                     hint = "give both worlds the same frame.sim.rate_hz and command.play.*, and frame.sim.step_mode fixed"),
        )
    }
}
