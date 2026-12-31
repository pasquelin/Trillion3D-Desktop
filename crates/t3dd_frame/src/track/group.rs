//! The groups of tracks: tracks paused and resumed together, with a check before they
//! resume (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15, DEC-136). A generic hook: it knows nothing of the
//! options of the crate, and a track alone, as in a solo game, has no group and pays one
//! empty field.

use core::fmt;

use t3dd_base::TrackId;
use t3dd_collections::InlineVec;
use t3dd_ecs::World;

use super::FrameError;

/// Fixed (format): the most tracks a group holds, the two tracks of a pair, the form of the
/// pair in this work package (one authority, one mirror, §3.15). Not a setting: more tracks
/// come with predicting tracks, not with a number.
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

/// At most one value per track of a group, in the order of the group, kept in place and
/// `Copy`: what a hold and the ends of its calls copy whole where they need it, never cloned.
/// The values sit first, the empty places after them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct PerMember<T: Copy> {
    values: [Option<T>; GROUP_TRACKS],
}

impl<T: Copy> Default for PerMember<T> {
    fn default() -> Self {
        Self {
            values: [None; GROUP_TRACKS],
        }
    }
}

impl<T: Copy> PerMember<T> {
    /// Appends `value`, or gives it back when every place holds one.
    pub(crate) fn push(&mut self, value: T) -> Result<(), T> {
        match self.values.iter_mut().find(|place| place.is_none()) {
            Some(place) => {
                *place = Some(value);
                Ok(())
            }
            None => Err(value),
        }
    }

    /// The values, in their order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &T> {
        self.values.iter().map_while(Option::as_ref)
    }

    /// The values held.
    pub(crate) fn len(&self) -> usize {
        self.iter().count()
    }

    /// Whether it holds none.
    pub(crate) fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    /// The value at `rank`.
    pub(crate) fn get(&self, rank: usize) -> Option<&T> {
        self.values.get(rank).and_then(Option::as_ref)
    }

    /// Removes the value at `rank`, the values after it moved up one place.
    pub(crate) fn remove(&mut self, rank: usize) {
        if rank < GROUP_TRACKS {
            self.values[rank..].rotate_left(1);
            self.values[GROUP_TRACKS - 1] = None;
        }
    }

    /// Empties it.
    pub(crate) fn clear(&mut self) {
        self.values = [None; GROUP_TRACKS];
    }
}

impl<T: Copy + PartialEq> PerMember<T> {
    /// Whether it holds `value`.
    pub(crate) fn contains(&self, value: &T) -> bool {
        self.iter().any(|held| held == value)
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
