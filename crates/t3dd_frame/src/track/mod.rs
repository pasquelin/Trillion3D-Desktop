//! Simulation tracks: what describes a track (its rate, step mode and role), its state,
//! the groups of tracks paused and resumed together, the dated queue of each track, and
//! the table of tracks, which grows without a restart.
//!
//! Written by the lot frame-L1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.4, §3.15; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.10).
//!
//! A track is a world of the ECS that advances by fixed steps at its own rate, in parallel
//! with the others: there is no "current" world. Its role says what its world is to the
//! others (DEC-136); a solo game has one track, `Authority`, alone in no group. Its dated
//! queue holds what applies at the boundary of a given step: a version of the settings is
//! dated at the first step the track has not begun, or at the step a replay forces.

mod dated;
mod group;
mod table;

use t3dd_base::{EngineError, Rate, TickIndex, TrackId};
use t3dd_collections::NameId;

use crate::clock::StepMode;

pub use dated::{DatedEntry, DatedItem, DatedQueue, ReplayedValues, StepValue};
pub(crate) use group::PerMember;
pub use group::{GROUP_TRACKS, GroupCheck, GroupId, TrackGroup};
pub use table::{SimTrack, TrackTable};

/// The error of the frame loop: the engine's error, with a code of the domain `frame` and a
/// message encoded without allocation. Every part of the loop builds it from its own codes.
pub type FrameError = EngineError;

/// The codes of the domain `frame` that tracks give.
pub mod codes {
    t3dd_base::error_codes! {
        /// No track has this identifier.
        pub UNKNOWN_TRACK = "frame.unknown_track";
        /// The table of tracks holds `frame.tracks.limit` tracks.
        pub TRACK_LIMIT = "frame.track_limit";
        /// A group that names no track, a track twice, or a track already in a group.
        pub GROUP_INVALID = "frame.group_invalid";
    }
}

/// The errors of tracks, built off the frame.
mod errors {
    use t3dd_base::{EngineError, TrackId, joined_text, message};

    use super::{FrameError, codes};
    use crate::settings::FrameTracksSettings;

    /// No track `track`.
    pub(super) fn unknown_track(track: TrackId) -> FrameError {
        EngineError::new(
            codes::UNKNOWN_TRACK,
            message!("no track {track}", track = track;
                     hint = "list the tracks"; hint_command = crate::commands::FrameTrackListCommand::NAME),
        )
    }

    /// The table holds its limit.
    pub(super) fn track_limit(limit: usize) -> FrameError {
        EngineError::new(
            codes::TRACK_LIMIT,
            message!("the table of tracks holds its limit of {limit} tracks", limit = limit;
                     hint = joined_text!("raise ", FrameTracksSettings::LIMIT_NAME);
                     hint_command = t3dd_settings::commands::commands::SetCommand::NAME),
        )
    }

    /// The only places left are those of tracks just removed, whose values a lot of service of the
    /// main track takes out of the registry of the settings first: the limit is not the cause.
    pub(super) fn places_not_emptied(limit: usize) -> FrameError {
        EngineError::new(
            codes::TRACK_LIMIT,
            message!("the only places left of the {limit} of the table of tracks are those of tracks just removed, not emptied yet",
                     limit = limit;
                     hint = "add the track again after the next lot of service of the main track"),
        )
    }

    /// A group of no track.
    pub(super) fn group_empty() -> FrameError {
        EngineError::new(
            codes::GROUP_INVALID,
            message!("a group holds one track at least"),
        )
    }

    /// A track named twice in one group.
    pub(super) fn group_named_twice(track: TrackId) -> FrameError {
        EngineError::new(
            codes::GROUP_INVALID,
            message!("track {track} is named twice in the group", track = track;
                     hint = "name each track of a group once"),
        )
    }

    /// A track already in a group.
    pub(super) fn group_member_grouped(track: TrackId) -> FrameError {
        EngineError::new(
            codes::GROUP_INVALID,
            message!("track {track} is already in a group", track = track;
                     hint = "dissolve its group first"),
        )
    }
}

/// What a track's world is to the others (DEC-136). A solo game has one `Authority`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TrackRole {
    /// The world that holds the truth: the only world of a solo game, a server's, the
    /// authority track of a host.
    Authority,
    /// A copy that replays everything in lockstep with its authority (§3.15).
    Mirror {
        /// The track it follows.
        authority: TrackId,
    },
    /// A world that predicts and corrects itself; its authority is local (`None`, a game
    /// that rewinds) or another track.
    Predicting {
        /// The track that holds the truth for it, if it is local and known.
        authority: Option<TrackId>,
    },
    /// A preview or the editor's world: no game action.
    View,
}

/// What a new track is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TrackSpec {
    /// Its name.
    pub name: NameId,
    /// Its rate: `frame.sim.rate_hz` of the track, rational (DEC-181).
    pub rate: Rate,
    /// Its step mode.
    pub step_mode: StepMode,
    /// Whether it is born paused, as a track that a scene creates.
    pub paused: bool,
    /// Its role.
    pub role: TrackRole,
}

/// Whether a track plays.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TrackState {
    /// It plays its steps when they are due.
    Awake,
    /// Its steps are proven empty and are not played (§3.10).
    Asleep {
        /// The first step not played.
        since: TickIndex,
        /// The step it wakes at by itself, if one was asked.
        until: Option<TickIndex>,
    },
    /// It plays no step; its lots hold the boundary only.
    Paused {
        /// The first step it has not played.
        at: TickIndex,
    },
}
