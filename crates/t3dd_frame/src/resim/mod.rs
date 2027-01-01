//! Going back in time, under the option `rollback`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md`,
//! `docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`).
//!
//! A track that predicts (`frame.resim.enable`) keeps a window of its last steps: its world its
//! photos (`t3dd_ecs::rollback`), its boundary the game actions it applied (`ActionJournal`), its
//! cell of control where each step began (`Rewind`), its families their laps.
//! `frame.rollback.restore` takes the world back to the end of a step of that window. The handler
//! leaves a `Turn` in the cell, which cuts the lot as an order of control does; the conductor
//! then takes the clock and the ring back (`FrameConductor::follow_turn`). `frame.resim.run` goes back
//! then plays the steps again, in lots of a third graph (`graph`, `burst`), up to where the track was;
//! `frame.rollback.replay` does so with the steps the last going back left. Without the option, the
//! codes alone are compiled, for the table of the codes of the host; with it, a track that does not
//! predict pays the test of an empty field.

#[cfg(feature = "rollback")]
pub(crate) use errors::of_world as refused_by_world;

#[cfg(feature = "rollback")]
mod burst;
#[cfg(feature = "rollback")]
pub mod commands;
#[cfg(feature = "rollback")]
mod graph;
#[cfg(feature = "rollback")]
mod turn;

#[cfg(feature = "rollback")]
pub(crate) use burst::ReplayBoundary;
#[cfg(feature = "rollback")]
pub use graph::PlayedAgain;
#[cfg(feature = "rollback")]
pub(crate) use graph::{
    AbsentNode, BoundReplay, ReplayGraph, ReplayGraphs, budget_permille, predicts, replay_slot,
    replayed_scopes,
};
#[cfg(feature = "rollback")]
pub(crate) use turn::{ActionJournal, Again, Lead, Opened, Rewind, Turn, settle_turn};

/// The codes of the domain `frame` that the going back gives: in every build, as the table of the
/// host lists each code its foundation declares.
pub mod codes {
    t3dd_base::error_codes! {
        /// A track of a group never predicts.
        pub RESIM_IN_GROUP = "frame.resim_in_group";
        /// No type of the world is `predicted`: nothing of it would come back.
        pub RESIM_NOTHING_TO_TRACK = "frame.resim_nothing_to_track";
        /// A system breaks the rule of the scope `all`: it writes what it says not `predicted`, or
        /// writes a type `predicted` without being so itself.
        pub RESIM_UNPREDICTED_WRITER = "frame.resim_unpredicted_writer";
        /// The track keeps no step to go back to.
        pub NO_ROLLBACK_WINDOW = "frame.no_rollback_window";
        /// The track went back and left nothing, or keeps nothing of what it left.
        pub ROLLBACK_NO_BRANCH = "frame.rollback_no_branch";
        /// What the track left is past the steps it keeps.
        pub ROLLBACK_BRANCH_EXPIRED = "frame.rollback_branch_expired";
    }
}

/// The errors of the going back, built at the boundary of a call.
#[cfg(feature = "rollback")]
mod errors {
    use t3dd_base::{EngineError, HasErrorCode, TickIndex, TrackId, message};
    use t3dd_command::CommandError;
    use t3dd_ecs::EcsError;

    use super::codes;

    /// `track` is of a group.
    pub(super) fn in_group(track: TrackId) -> CommandError {
        CommandError::new(
            codes::RESIM_IN_GROUP,
            message!("track {track} is of a group: its tracks play the same steps, none goes back alone", track = track;
                     hint = "end the group first"),
        )
    }

    /// No type of the world of `track` is `predicted`.
    pub(super) fn nothing_to_track(track: TrackId) -> CommandError {
        CommandError::new(
            codes::RESIM_NOTHING_TO_TRACK,
            message!("no component of the world of track {track} is declared `predicted`: nothing would come back", track = track;
                     hint = "declare `predicted` the components of the simulation"),
        )
    }

    /// `track` keeps no step.
    pub(super) fn no_window(track: TrackId) -> CommandError {
        CommandError::new(
            codes::NO_ROLLBACK_WINDOW,
            message!("track {track} keeps no step to go back to", track = track;
                     hint = "open its window first";
                     hint_command = super::commands::FrameResimEnableCommand::NAME),
        )
    }

    /// The world of `track` holds no graph that plays its steps again.
    pub(super) fn no_graph(track: TrackId) -> CommandError {
        CommandError::new(
            codes::NO_ROLLBACK_WINDOW,
            message!("track {track} has no graph to play its steps again yet", track = track;
                     hint = "ask again once its graph of steps is installed"),
        )
    }

    /// The journal of `track` holds the actions of every step from `floor` on alone.
    pub(super) fn actions_gone(track: TrackId, floor: Option<TickIndex>) -> CommandError {
        CommandError::new(
            t3dd_ecs::codes::ROLLBACK_TOO_OLD,
            message!("track {track} no longer keeps every game action played since: the oldest step it plays again the same is {floor}", track = track, floor = floor.map_or(0, |floor| floor.0);
                     hint = "raise `command.play.log_capacity`, or play again from a later step"),
        )
    }

    /// `track` left nothing behind, or its branch left the window that begins at `floor`.
    pub(super) fn no_branch(track: TrackId, expired: Option<TickIndex>) -> CommandError {
        match expired {
            Some(floor) => CommandError::new(
                codes::ROLLBACK_BRANCH_EXPIRED,
                message!("the step track {track} went back to is older than {floor}, the oldest it keeps: what it left is gone", track = track, floor = floor.0;
                         hint = "play it again sooner, or keep more steps (`frame.resim.enable`)"),
            ),
            None => CommandError::new(
                codes::ROLLBACK_NO_BRANCH,
                message!("track {track} left no step behind to play again", track = track;
                         hint = "go back first (`frame.rollback.restore`), with `frame.rollback.keep_abandoned` on"),
            ),
        }
    }

    /// The step asked is not behind `next`, the next step of the track.
    pub(super) fn not_behind(next: TickIndex) -> CommandError {
        // Fixed (format): `tick` is the first field of the arguments of `frame.rollback.restore`.
        let mut field = t3dd_base::FieldPath::EMPTY;
        // A rank of 0 takes one byte: it always fits.
        let _ = field.push(0);
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            message!("the track has not played that step: its next step is {next}", next = next.0;
                     hint = "give a step before it"),
        )
        .at_field(field)
    }

    /// What the world refused: the rule of the scope `all` under the code of the loop, every other
    /// refusal under its own.
    pub(crate) fn of_world(error: &EcsError) -> CommandError {
        let code = match error {
            EcsError::RollbackScopeRefused(_) => codes::RESIM_UNPREDICTED_WRITER,
            _ => error.code(),
        };
        CommandError(EngineError::new(
            code,
            message!("the world refused: {error}", error = error.to_string()),
        ))
    }
}
