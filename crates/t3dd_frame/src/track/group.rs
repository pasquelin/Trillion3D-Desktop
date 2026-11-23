//! The groups of tracks: tracks paused and resumed together, with a check before they
//! resume (`docs/design/frame.md` §3.15, DEC-136). A generic hook: it knows nothing of the
//! options of the crate, and a track alone, as in a solo game, has no group and pays one
//! empty field.

use core::fmt;

use t3dd_base::TrackId;
use t3dd_collections::InlineVec;
use t3dd_ecs::World;

use super::FrameError;

/// The most tracks a group holds: the two tracks of a pair, the form of the pair in this
/// work package (one authority, one mirror, §3.15). A constant of format, not a setting:
/// more tracks come with predicting tracks, not with a number.
pub const GROUP_TRACKS: usize = 2;

/// The check a group runs before it resumes, on the worlds of its tracks, all paused at
/// the same step: a pair resumes only when the fingerprints of its two worlds are equal.
/// It runs in a lot of service, never on the conductor's thread.
pub trait GroupCheck: Send {
    /// Whether the group may resume; the error says why not.
    fn may_resume(&self, worlds: &[&World]) -> Result<(), FrameError>;
}

/// Tracks paused and resumed together: a pause stops them all at a common step, a step
/// advances them all, a resume restarts them all after the check, if any.
pub struct TrackGroup {
    /// The tracks of the group.
    pub tracks: InlineVec<TrackId, GROUP_TRACKS>,
    /// The check before the group resumes; none resumes at once.
    pub check: Option<Box<dyn GroupCheck>>,
}

impl fmt::Debug for TrackGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrackGroup")
            .field("tracks", &self.tracks)
            .field("check", &self.check.is_some())
            .finish()
    }
}

/// The identifier of a group in the table of tracks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct GroupId(pub(crate) u16);

impl GroupId {
    /// The number of the group.
    pub const fn to_raw(self) -> u16 {
        self.0
    }
}
