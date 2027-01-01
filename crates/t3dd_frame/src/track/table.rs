//! A track and the table of tracks, which grows without a restart (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! §3.4).

use std::sync::Arc;

use t3dd_base::{Nanos, TickIndex, TrackId};
use t3dd_collections::NameId;
use t3dd_command::Registry;

use super::dated::DatedQueue;
use super::group::{GroupId, TrackGroup};
use super::{FrameError, TrackRole, TrackSpec, TrackState, errors};
use crate::clock::{ClockSettings, LotPlan, TrackClock};
use crate::settings::FrameTracksSettings;

/// The most tracks a table holds: as many as there are identifiers of a track, the upper
/// bound of `frame.tracks.limit`, which its declaration reads from the same width.
const TRACK_IDS: usize = u16::MAX as usize;

// The upper bound the declaration of `frame.tracks.limit` reads is this one: a width of an
// identifier that changed, or an identifier kept aside, stops the compilation. A `u16`
// always fits a `usize`.
const _: () =
    assert!(TRACK_IDS == *crate::settings::FrameTracksSettings::LIMIT_RANGE.end() as usize);

/// A simulation track, as the frame loop keeps it between two lots: its name and role, its
/// state, its clock, its dated queue, and its group. Its world, its slots and its graphs
/// are kept beside it by the parts of the loop that own them.
#[derive(Debug)]
pub struct SimTrack {
    /// The name of the track.
    pub name: NameId,
    /// What the track's world is to the others.
    pub role: TrackRole,
    /// Awake, asleep, or paused.
    pub state: TrackState,
    /// The clock: which step comes next, when it is due, how many steps the next lot plays.
    pub clock: TrackClock,
    /// The dated queue: what applies at the boundary of a given step.
    pub queue: DatedQueue,
    /// The group the track pauses and resumes with, if any; set by the table.
    group: Option<GroupId>,
    /// The steps it skipped asleep, as if they were played, by every way out of its sleep.
    slept: u64,
    /// Resumed from a pause, or woken by the loop, and no lot of steps has left since: the
    /// conductor carries it to that lot, where the steps the sleep would have skipped end
    /// (`frame.idle.verify`).
    resumed: bool,
    /// The tracks of the table that predict, this one among them when it does: what the bound of
    /// the memory of their windows is shared by.
    #[cfg(feature = "rollback")]
    pub(crate) predicting: u32,
    /// What it was before it predicted, when `frame.resim.enable` made it predict.
    #[cfg(feature = "rollback")]
    role_before: Option<TrackRole>,
    /// Where its pauses are said, once its table of commands is open.
    said_to: PauseNote,
}

/// The registry a track says its pauses to, under its number: whoever pauses the track or plays it
/// again, a replay reads it there (`ScriptRun::step_now`). Nothing for a track without commands.
#[derive(Default)]
struct PauseNote(Option<(Arc<Registry>, TrackId)>);

impl PauseNote {
    /// The track stands in `state`: one atomic write, as it is paused or resumed only.
    fn say(&self, state: TrackState) {
        if let Some((registry, track)) = &self.0 {
            match state {
                TrackState::Paused { at } => registry.track_paused_at(*track, at),
                TrackState::Awake | TrackState::Asleep { .. } => registry.track_resumed(*track),
            }
        }
    }
}

impl core::fmt::Debug for PauseNote {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("PauseNote")
            .field(&self.0.as_ref().map(|(_, track)| track))
            .finish()
    }
}

impl SimTrack {
    /// A track born at real instant `now`: step 0 next, paused at it when `spec` says so.
    pub fn new(spec: TrackSpec, settings: ClockSettings, now: Nanos) -> Self {
        Self {
            name: spec.name,
            role: spec.role,
            state: if spec.paused {
                TrackState::Paused { at: TickIndex(0) }
            } else {
                TrackState::Awake
            },
            clock: TrackClock::new(spec.rate, spec.step_mode, settings, now),
            queue: DatedQueue::new(),
            group: None,
            slept: 0,
            resumed: false,
            #[cfg(feature = "rollback")]
            predicting: 0,
            #[cfg(feature = "rollback")]
            role_before: None,
            said_to: PauseNote::default(),
        }
    }

    /// The table of the commands of the track, numbered `track`, is open in `registry`: its state
    /// is said there now, then at each pause and each resume.
    pub(crate) fn say_pauses_to(&mut self, registry: Arc<Registry>, track: TrackId) {
        self.said_to = PauseNote(Some((registry, track)));
        self.said_to.say(self.state);
    }

    /// The same track, its dated queue reserved for `capacity` entries: the queue node 1 fills
    /// while the lot of the track is out, which never grows in a step.
    #[must_use]
    pub fn with_queue_capacity(mut self, capacity: usize) -> Self {
        self.queue = DatedQueue::with_capacity(capacity);
        self
    }

    /// The group of the track, if any.
    #[inline]
    pub fn group(&self) -> Option<GroupId> {
        self.group
    }

    /// The steps the track skipped asleep, as if they were played (`frame.status`).
    #[inline]
    pub fn steps_slept(&self) -> u64 {
        self.slept
    }

    /// The track left its sleep past `steps` steps it skipped.
    #[inline]
    pub(crate) fn count_slept(&mut self, steps: u64) {
        self.slept = self.slept.saturating_add(steps);
    }

    /// Pauses the track at real instant `now`, at its next step, the first not begun; gives
    /// that step back. A paused track plays no step and keeps its clock: its lots hold the
    /// boundary only. An asleep track leaves its sleep first (`crate::idle`): the steps it
    /// slept through before the pause, and in real time the step due at `now`, are skipped and
    /// counted, so that it pauses at the step an awake track would pause at, the first whose
    /// instant has not come.
    pub fn pause(&mut self, now: Nanos) -> TickIndex {
        if matches!(self.state, TrackState::Asleep { .. }) {
            crate::idle::wake_to_pause(self, now);
        }
        let at = self.clock.next_tick();
        self.state = TrackState::Paused { at };
        self.said_to.say(self.state);
        at
    }

    /// The track runs again from real instant `now`, after a pause: its next step is due at
    /// once, and no burst of the steps the pause covered follows (CL-7). An asleep track leaves
    /// its sleep as a wake does (`crate::idle`): its game keeps its time. A track already awake
    /// is left as it is: its steps keep the time they are due at.
    pub fn resume(&mut self, now: Nanos) {
        match self.state {
            TrackState::Awake => {}
            TrackState::Asleep { .. } => crate::idle::wake_track(self, now),
            TrackState::Paused { .. } => {
                self.state = TrackState::Awake;
                self.clock.re_anchor(now);
                self.resumed = true;
                self.said_to.say(self.state);
            }
        }
    }

    /// The track predicts from now on, its authority its own world, or is again what it was.
    #[cfg(feature = "rollback")]
    pub(crate) fn predict(&mut self, predicts: bool) {
        if predicts {
            self.role_before.get_or_insert(self.role);
            self.role = TrackRole::Predicting { authority: None };
        } else if let Some(role) = self.role_before.take() {
            self.role = role;
        }
    }

    /// The track goes back (`TrackClock::go_back`), its lot at home: out of its sleep first, paused
    /// at `next` if it was paused.
    #[cfg(feature = "rollback")]
    pub(crate) fn go_back(
        &mut self,
        next: TickIndex,
        start: Option<crate::clock::SimInstant>,
        now: Nanos,
    ) {
        if matches!(self.state, TrackState::Asleep { .. }) {
            crate::idle::wake_track(self, now);
        }
        self.clock.go_back(next, start, now);
        self.resumed = true;
        if let TrackState::Paused { at } = &mut self.state {
            *at = next;
            self.said_to.say(self.state);
        }
    }

    /// The loop woke the track, or would have had it slept: its next lot of steps ends the
    /// steps the sleep would have skipped, as a resume does.
    #[inline]
    pub(crate) fn mark_woken(&mut self) {
        self.resumed = true;
    }

    /// Whether the track was resumed from a pause, or woken, since the last call: taken by the
    /// conductor as it launches a lot of steps, once.
    #[inline]
    pub(crate) fn take_resumed(&mut self) -> bool {
        core::mem::take(&mut self.resumed)
    }

    /// Plans the next lot of an awake track at real instant `now`, with `pending` steps
    /// published and not yet taken (`TrackClock::plan_lot`); a track that is not awake
    /// plays no step. No allocation.
    #[inline]
    pub fn plan_lot(&mut self, now: Nanos, pending: u32) -> LotPlan {
        match self.state {
            TrackState::Awake => self.clock.plan_lot(now, pending),
            TrackState::Asleep { .. } | TrackState::Paused { .. } => LotPlan::none(
                self.clock.next_tick(),
                self.clock.anchor(),
                self.clock.step(),
            ),
        }
    }
}

/// The table of tracks. It starts with room for `frame.tracks.initial` tracks and doubles
/// when a track is added beyond (A3): a track is only added by a command, between two
/// cycles of the conductor, never in a step, so each growth is one allocation off the
/// steady state, counted (`growths`). `frame.tracks.limit` guards against a loop that would
/// create worlds without end, within the identifiers a track may have (`u16::MAX` tracks); read
/// as the table is made, then given again by its reload (`set_limit`). A track's identifier is
/// its place in the table. A removed track leaves room for another at once: its place is given to
/// the next one born, or, while its values are still in the registry of the settings, another
/// place is made for a track added (`add_apart`). What it leaves acts later only in the
/// generation of its own table of commands, never on the track born at its place
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A46.10).
#[derive(Debug)]
pub struct TrackTable {
    tracks: Vec<Option<SimTrack>>,
    /// The places reserved for tracks being born: free, but given to no other track.
    reserved: Vec<TrackId>,
    live: usize,
    limit: usize,
    groups: Vec<Option<TrackGroup>>,
    growths: u32,
}

/// A limit of the table is at most `u16::MAX`, so that every place has an identifier: the
/// setting arrives checked against its bounds.
#[track_caller]
fn debug_check_limit(limit: usize) {
    debug_assert!(
        limit <= TRACK_IDS,
        "a limit past the identifiers of a track: {setting} arrives checked against its bounds",
        setting = FrameTracksSettings::LIMIT_NAME
    );
}

impl TrackTable {
    /// An empty table with room for `initial` tracks, holding at most `limit`, itself at
    /// most `u16::MAX`: every place then has an identifier.
    pub fn new(initial: usize, limit: usize) -> Self {
        debug_check_limit(limit);
        Self {
            tracks: Vec::with_capacity(initial),
            // A place reserved per place of the table at most (`reserve_places_room`).
            reserved: Vec::with_capacity(initial),
            live: 0,
            limit,
            groups: Vec::new(),
            growths: 0,
        }
    }

    /// Adds `track`, in the first free place; when there is none and the table is full, the
    /// table doubles first. Refused at the limit (`frame.track_limit`).
    pub fn add(&mut self, track: SimTrack) -> Result<TrackId, FrameError> {
        self.add_apart(track, &[])
    }

    /// Adds `track` as `add` does, never at a place of `held`: places free in the table whose
    /// removed track still left something to take out. When those are the only places left,
    /// another is made, past the limit if it must: the limit counts the tracks, not the places.
    pub(crate) fn add_apart(
        &mut self,
        track: SimTrack,
        held: &[TrackId],
    ) -> Result<TrackId, FrameError> {
        let id = self.free_place(held)?;
        if let Some(slot) = self.tracks.get_mut(usize::from(id.to_raw())) {
            *slot = Some(track);
        }
        self.live += 1;
        Ok(id)
    }

    /// Reserves the first free place for a track being born: counted
    /// against the limit, given to no other track until it is filled (`fill`) or released
    /// (`release`). When there is none and the table is full, the table doubles first. Refused
    /// at the limit (`frame.track_limit`).
    pub fn reserve(&mut self) -> Result<TrackId, FrameError> {
        let id = self.free_place(&[])?;
        self.reserved.push(id);
        self.live += 1;
        Ok(id)
    }

    /// The first place neither taken, nor reserved, nor in `held`; when there is none and the
    /// table is full, the table doubles first. Refused at the limit (`frame.track_limit`), which
    /// counts the tracks: the places pass it by those of `held` at most, let go at the next lot of
    /// service of the main track and given first again. Refused too when every identifier has its
    /// place and the free ones are held.
    fn free_place(&mut self, held: &[TrackId]) -> Result<TrackId, FrameError> {
        if self.live >= self.limit {
            return Err(errors::track_limit(self.limit));
        }
        self.first_place(held)
    }

    /// Keeps the first free place for a track the loop does not run (the track of a program,
    /// played on a thread of its own): given to no track of the table, for the life of the table,
    /// and not counted against the limit, which counts the tracks of the loop.
    pub(crate) fn set_aside(&mut self) -> Result<TrackId, FrameError> {
        let id = self.first_place(&[])?;
        self.reserved.push(id);
        Ok(id)
    }

    /// The first place neither taken, nor reserved, nor in `held`, the table grown when it must,
    /// whatever the limit.
    fn first_place(&mut self, held: &[TrackId]) -> Result<TrackId, FrameError> {
        let reserved = &self.reserved;
        let free = self.tracks.iter().enumerate().position(|(place, track)| {
            let kept = |id: &TrackId| usize::from(id.to_raw()) == place;
            track.is_none() && !reserved.iter().any(kept) && !held.iter().any(kept)
        });
        let place = match free {
            Some(place) => place,
            // No identifier is left for another place, until one held is let go.
            None if self.tracks.len() >= TRACK_IDS => {
                return Err(errors::places_not_emptied(TRACK_IDS));
            }
            None => {
                if self.tracks.len() == self.tracks.capacity() {
                    self.tracks.reserve_exact(self.tracks.capacity().max(1));
                    self.growths = self.growths.saturating_add(1);
                }
                self.tracks.push(None);
                self.tracks.len() - 1
            }
        };
        let Ok(raw) = u16::try_from(place) else {
            return Err(errors::track_limit(self.limit));
        };
        Ok(TrackId::from_raw(raw))
    }

    /// Gives the place `id`, reserved, its track. `frame.unknown_track` for a place not
    /// reserved.
    pub fn fill(&mut self, id: TrackId, track: SimTrack) -> Result<(), FrameError> {
        let Some(at) = self.reserved.iter().position(|reserved| *reserved == id) else {
            return Err(errors::unknown_track(id));
        };
        let Some(slot) = self.tracks.get_mut(usize::from(id.to_raw())) else {
            return Err(errors::unknown_track(id));
        };
        *slot = Some(track);
        let _ = self.reserved.swap_remove(at);
        Ok(())
    }

    /// Gives back the place `id`, reserved for a track that was not born: free again. A place
    /// not reserved is left as it is.
    pub fn release(&mut self, id: TrackId) {
        if let Some(at) = self.reserved.iter().position(|reserved| *reserved == id) {
            let _ = self.reserved.swap_remove(at);
            self.live -= 1;
        }
    }

    /// Gives the list of the places reserved for tracks being born the room of every place of the
    /// table, so that a reservation at the departure of a lot of service (`reserve`) allocates
    /// nothing: called off the steady state, as the table grows.
    pub(crate) fn reserve_places_room(&mut self) {
        let room = self.tracks.capacity().saturating_sub(self.reserved.len());
        self.reserved.reserve_exact(room);
    }

    /// Removes the track `id`; its group, if any, is dissolved, and the other tracks of
    /// the group are alone again.
    pub fn remove(&mut self, id: TrackId) -> Option<SimTrack> {
        let mut track = self.tracks.get_mut(usize::from(id.to_raw()))?.take()?;
        self.live -= 1;
        if let Some(group) = track.group.take() {
            self.dissolve_group(group);
        }
        Some(track)
    }

    /// The track `id`.
    #[inline]
    pub fn get(&self, id: TrackId) -> Option<&SimTrack> {
        self.tracks.get(usize::from(id.to_raw()))?.as_ref()
    }

    /// The track `id`, to change.
    #[inline]
    pub fn get_mut(&mut self, id: TrackId) -> Option<&mut SimTrack> {
        self.tracks.get_mut(usize::from(id.to_raw()))?.as_mut()
    }

    /// The track `id`, or `frame.unknown_track`.
    pub fn find(&self, id: TrackId) -> Result<&SimTrack, FrameError> {
        self.get(id).ok_or_else(|| errors::unknown_track(id))
    }

    /// The track `id` to change, or `frame.unknown_track`.
    pub fn find_mut(&mut self, id: TrackId) -> Result<&mut SimTrack, FrameError> {
        self.get_mut(id).ok_or_else(|| errors::unknown_track(id))
    }

    /// The tracks, by identifier.
    pub fn iter(&self) -> impl Iterator<Item = (TrackId, &SimTrack)> {
        self.tracks.iter().enumerate().filter_map(|(place, track)| {
            Some((
                TrackId::from_raw(u16::try_from(place).ok()?),
                track.as_ref()?,
            ))
        })
    }

    /// The tracks, by identifier, to change.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (TrackId, &mut SimTrack)> {
        self.tracks
            .iter_mut()
            .enumerate()
            .filter_map(|(place, track)| {
                Some((
                    TrackId::from_raw(u16::try_from(place).ok()?),
                    track.as_mut()?,
                ))
            })
    }

    /// The tracks in the table.
    pub fn len(&self) -> usize {
        self.live
    }

    /// Whether the table holds no track.
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// The tracks the table holds before it grows again.
    pub fn capacity(&self) -> usize {
        self.tracks.capacity()
    }

    /// The times the table grew: each an allocation off the steady state.
    pub fn growths(&self) -> u32 {
        self.growths
    }

    /// The most tracks the table holds: `frame.tracks.limit`.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// The most tracks the table holds from now on: a new `frame.tracks.limit`, reloaded while
    /// the loop runs. A limit below the tracks that live removes none: each lives on, and no
    /// track is added until fewer live than the limit. No allocation.
    pub(crate) fn set_limit(&mut self, limit: usize) {
        debug_check_limit(limit);
        self.limit = limit;
    }

    /// Groups `group.tracks`: each must be in the table (`frame.unknown_track`), named once
    /// and in no other group (`frame.group_invalid`), and there must be one at least.
    pub fn form_group(&mut self, group: TrackGroup) -> Result<GroupId, FrameError> {
        if group.tracks.is_empty() {
            return Err(errors::group_empty());
        }
        for (rank, id) in group.tracks.iter().enumerate() {
            let track = self.find(*id)?;
            if group.tracks.iter().take(rank).any(|before| before == id) {
                return Err(errors::group_named_twice(*id));
            }
            if track.group.is_some() {
                return Err(errors::group_member_grouped(*id));
            }
        }
        let place = match self.groups.iter().position(Option::is_none) {
            Some(place) => place,
            None => {
                self.groups.push(None);
                self.groups.len() - 1
            }
        };
        let Ok(raw) = u16::try_from(place) else {
            return Err(errors::track_limit(self.limit));
        };
        let id = GroupId(raw);
        for member in group.tracks.iter() {
            if let Some(track) = self.get_mut(*member) {
                track.group = Some(id);
            }
        }
        if let Some(slot) = self.groups.get_mut(place) {
            *slot = Some(group);
        }
        Ok(id)
    }

    /// Dissolves the group `id`: its tracks are alone again.
    pub fn dissolve_group(&mut self, id: GroupId) -> Option<TrackGroup> {
        let group = self.groups.get_mut(usize::from(id.0))?.take()?;
        for member in group.tracks.iter() {
            if let Some(track) = self.get_mut(*member) {
                track.group = None;
            }
        }
        Some(group)
    }

    /// The group `id`.
    pub fn group(&self, id: GroupId) -> Option<&TrackGroup> {
        self.groups.get(usize::from(id.0))?.as_ref()
    }

    /// The group `id`, to take its check for a lot of service and give it back.
    pub(crate) fn group_mut(&mut self, id: GroupId) -> Option<&mut TrackGroup> {
        self.groups.get_mut(usize::from(id.0))?.as_mut()
    }

    /// The group of the track `id`, if it has one.
    pub fn group_of(&self, id: TrackId) -> Option<(GroupId, &TrackGroup)> {
        let group = self.get(id)?.group?;
        Some((group, self.group(group)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ClockMode, StepMode};
    use crate::conductor::FrameSettings;
    use crate::track::codes;

    /// A track of the tests.
    fn track() -> SimTrack {
        let name = t3dd_collections::intern("track.table")
            .unwrap_or_else(|error| panic!("the name is kept: {error}"));
        let rate = t3dd_base::Rate::whole(120);
        let spec = TrackSpec {
            name,
            rate,
            step_mode: StepMode::Fixed,
            paused: false,
            role: TrackRole::Authority,
        };
        let settings = FrameSettings::default().track_clock;
        let settings = settings.clock_settings(ClockMode::Realtime, rate, None);
        SimTrack::new(spec, settings, Nanos(0))
    }

    /// A place held is given to no track added: another is made, past the limit of tracks if it
    /// must, since a track removed leaves room for one at once. At the limit of tracks the track is
    /// refused, the table as it was. The place let go is given first. Faults caught: the place held
    /// counted against the limit; the limit passed by the tracks.
    #[test]
    fn a_place_held_is_never_given() {
        let mut table = TrackTable::new(1, 2);
        let added = |table: &mut TrackTable, held: &[TrackId]| {
            let added = table.add_apart(track(), held);
            added.map(TrackId::to_raw).map_err(|error| error.code)
        };
        assert_eq!(added(&mut table, &[]), Ok(0));
        assert_eq!(added(&mut table, &[]), Ok(1));
        let held = [TrackId::from_raw(0)];
        assert!(table.remove(held[0]).is_some());
        assert_eq!(added(&mut table, &held), Ok(2));
        assert_eq!(added(&mut table, &held), Err(codes::TRACK_LIMIT));
        assert_eq!(table.len(), 2);
        assert!(hint(&mut table, &held).contains(FrameTracksSettings::LIMIT_NAME));
        assert!(table.remove(TrackId::from_raw(1)).is_some());
        assert_eq!(added(&mut table, &[]), Ok(0));
    }

    /// A place set aside is given to no track, and takes no part of the limit of the tracks.
    /// Faults caught: the place given to the next track; the place counted, the last track of the
    /// limit refused.
    #[test]
    fn a_place_set_aside_is_never_given_nor_counted() {
        let mut table = TrackTable::new(1, 2);
        assert_eq!(table.add(track()).map(TrackId::to_raw), Ok(0));
        assert_eq!(table.set_aside().map(TrackId::to_raw), Ok(1));
        assert_eq!(table.add(track()).map(TrackId::to_raw), Ok(2));
        assert_eq!(
            table.add(track()).map_err(|error| error.code),
            Err(codes::TRACK_LIMIT)
        );
        assert_eq!(table.len(), 2);
    }

    /// What the refusal of a track added to `table`, the places `held` kept, says to do.
    fn hint(table: &mut TrackTable, held: &[TrackId]) -> &'static str {
        let refused = table.add_apart(track(), held);
        let template = match refused.map_err(|error| error.message) {
            Err(t3dd_base::ErrorMessage::Encoded { template, .. }) => template,
            Err(t3dd_base::ErrorMessage::Built(built)) => built.template,
            Ok(added) => panic!("{added} added"),
        };
        template.hint.unwrap_or_default()
    }

    /// Every identifier has its place and the one free is held: the track is refused, told to be
    /// added again, never given the identifier past the last. Fault caught: a place made there.
    #[test]
    fn no_place_is_made_past_the_identifiers() {
        let mut table = TrackTable::new(1, TRACK_IDS);
        table.tracks.resize_with(TRACK_IDS, || Some(track()));
        table.live = TRACK_IDS;
        let held = [TrackId::from_raw(0)];
        assert!(table.remove(held[0]).is_some());
        assert!(hint(&mut table, &held).contains("again after the next lot of service"));
        assert_eq!(table.tracks.len(), TRACK_IDS);
        assert_eq!(table.add(track()).map_err(|error| error.code), Ok(held[0]));
    }

    /// A limit lowered below the tracks that live removes none: each lives on, at its place, and
    /// no track is added until fewer live than the limit. A limit raised takes tracks at once.
    /// Faults caught: a track removed, or one added past the limit lowered.
    #[test]
    fn a_limit_lowered_keeps_the_tracks_past_it() {
        let mut table = TrackTable::new(1, 3);
        for place in 0..3 {
            assert_eq!(table.add(track()).map(TrackId::to_raw), Ok(place));
        }
        table.set_limit(1);
        assert_eq!(table.limit(), 1);
        assert_eq!(table.len(), 3, "no track is removed");
        assert!(
            table.get(TrackId::from_raw(2)).is_some(),
            "the track past the limit lives"
        );
        assert_eq!(
            table.add(track()).map_err(|error| error.code),
            Err(codes::TRACK_LIMIT)
        );
        assert!(table.remove(TrackId::from_raw(2)).is_some());
        assert!(table.remove(TrackId::from_raw(1)).is_some());
        assert_eq!(
            table.add(track()).map_err(|error| error.code),
            Err(codes::TRACK_LIMIT),
            "one track lives: the limit of one is reached"
        );
        table.set_limit(2);
        assert_eq!(table.add(track()).map(TrackId::to_raw), Ok(1));
    }
}
