//! The generic hooks of the boundary and of the settings (`docs/design/frame.md` §3.15,
//! DEC-136): points the options of the crate plug into (frame-L9) without changing the
//! template. Neither knows anything of an option; without one placed, they cost the read of
//! an empty `Option`.

use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{CommandError, CommandId, PlayArgs, PlayStamp, PlayerChange};
use t3dd_settings::SettingsVersion;

/// Where a change of the players of a world applies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChangeRoute {
    /// Here, at this boundary.
    Here,
    /// Dated by the group of the track, at the same step in each of its worlds.
    DatedForGroup,
}

/// Called by node 1 around each game action of its track, and for a change of its players.
pub trait BoundaryHook: Send {
    /// Before the action is applied: it may refuse it.
    ///
    /// # Errors
    ///
    /// Why the action is refused.
    fn before_input(&mut self, stamp: &PlayStamp, command: CommandId) -> Result<(), CommandError>;
    /// After the action was applied.
    fn after_input(&mut self, stamp: &PlayStamp, command: CommandId, args: &dyn PlayArgs);
    /// A command changes the players of the world: where the change applies.
    fn player_change(&mut self, change: &PlayerChange) -> ChangeRoute;
}

/// Called at the end of node S2 for each track the version of the settings has a buffer for,
/// with the step the buffer is dated at.
pub trait SettingsFanout: Send {
    /// The version `version` was deposited for `track`, at the boundary of step `at`.
    fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex);
}
