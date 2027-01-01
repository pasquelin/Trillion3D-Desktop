//! The settings on their way to the worlds and the output stages (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md`
//! `002-architecture-conducteur-et-lots.md` A7): the route a service lot of the main track fills, the mailbox of each track
//! and stage, the list of what each applied, and the deadline of the service.
//!
//! Every container here is reserved once, when its owner is born, and never grows in a
//! steady state: a buffer of a version moves from the route to a mailbox, from the mailbox
//! to the dated queue or the copies of a stage, then to a list of returns, and back to the
//! settings service, which recycles it. Only pointers move.

use std::collections::VecDeque;

#[cfg(feature = "paired-tracks")]
use t3dd_base::TrackId;
use t3dd_base::{Nanos, TickIndex};
use t3dd_settings::{PublishTarget, TrackDelta};

/// Fixed (structure): the places of a list of returns for each place of a mailbox, the
/// double buffer of
/// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A7.3: one mailbox filling while the buffers of the one before are on their way
/// back, so that the list is never full. Its half is the back-pressure: a list more than half full
/// holds the main track's service lot back.
pub(crate) const RETURNS_PER_MAILBOX_SLOT: usize = 2;

/// Room for `total` values in all in `values`
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A9.4): the one rule of every reservation of the conductor, made when a track or
/// a stage is added, off the steady state. `reserve_exact` counts from the length, so the room
/// asked is what lacks.
pub(crate) fn reserve_total<T>(values: &mut Vec<T>, total: usize) {
    values.reserve_exact(total.saturating_sub(values.len()));
}

/// Gives `values` the room of `spare`, a list reserved off the frame while `values` was out
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A9.29 and 30): when `spare` is empty and larger, what `values` holds moves into
/// it (within its room, no allocation) and the two lists change places; the smaller one waits in
/// `spare`, dropped at the next change, off the frame.
pub(crate) fn exchange_room<T>(values: &mut Vec<T>, spare: &mut Vec<T>) {
    if spare.is_empty() && spare.capacity() > values.capacity() {
        spare.append(values);
        core::mem::swap(values, spare);
    }
}

/// The deadline of the service of the main track: the nearer of the deadline of the settings
/// service (`SettingsService::next_due`) and of the due of service of the modules
/// (`MainServiceLoad::modules_due`). Written by the main track's service lot on its return
/// (node S6, frame-L3), read by the conductor in the deadline of its sleep. `None`: nothing is
/// due.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ServiceDue(pub Option<Nanos>);

/// The mailbox of a track or an output stage: a ring of `frame.settings.mailbox_slots`
/// buffers, each with the first step not planned when its version was born. It leaves with
/// each lot of its owner; node 1 of a step lot (the root node of an image) empties it. Only
/// the conductor makes one, of the places it checked: a mailbox of no place, always full,
/// would hold the service back for ever.
///
/// ```compile_fail,E0624
/// let mailbox = t3dd_frame::conductor::SettingsMailbox::new(0);
/// ```
#[derive(Debug)]
pub struct SettingsMailbox {
    slots: VecDeque<(TrackDelta, TickIndex)>,
    capacity: usize,
}

impl SettingsMailbox {
    /// A mailbox of `capacity` places, reserved now: `frame.settings.mailbox_slots`, which
    /// arrives checked against its bounds (`FrameSettings::check`); nothing is raised here.
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            slots: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Places a buffer dated `at`; gives it back when the mailbox is full.
    #[inline]
    pub fn push(
        &mut self,
        delta: TrackDelta,
        at: TickIndex,
    ) -> Result<(), (TrackDelta, TickIndex)> {
        if self.is_full() {
            return Err((delta, at));
        }
        self.slots.push_back((delta, at));
        Ok(())
    }

    /// The oldest buffer, with its step.
    #[inline]
    pub fn pop(&mut self) -> Option<(TrackDelta, TickIndex)> {
        self.slots.pop_front()
    }

    /// The buffers waiting.
    #[inline]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether none waits.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Whether no place is left.
    #[inline]
    pub fn is_full(&self) -> bool {
        self.slots.len() >= self.capacity
    }
}

/// The buffers a track or a stage applied, on their way back to the settings service: a list
/// of twice the places of a mailbox, reserved at the birth of its owner. It leaves with each
/// lot; the conductor exchanges it for an empty one when it launches a service lot of the
/// main track, whose node S1 gives the buffers back to the service. Only the conductor makes
/// one, of the places it checked: a list of no place would refuse every buffer, and never
/// hold the service back.
///
/// ```compile_fail,E0624
/// let returns = t3dd_frame::conductor::SettingsReturns::new(0);
/// ```
#[derive(Debug)]
pub struct SettingsReturns {
    applied: Vec<TrackDelta>,
    capacity: usize,
}

impl SettingsReturns {
    /// A list of `capacity` places, reserved now: `RETURNS_PER_MAILBOX_SLOT` times the places
    /// of a mailbox, checked with them; nothing is raised here.
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            applied: Vec::with_capacity(capacity),
            capacity,
        }
    }

    /// Places an applied buffer; gives it back when the list is full.
    #[inline]
    pub fn push(&mut self, delta: TrackDelta) -> Result<(), TrackDelta> {
        if self.applied.len() >= self.capacity {
            return Err(delta);
        }
        self.applied.push(delta);
        Ok(())
    }

    /// The buffers, taken one by one: what node S1 gives back to the service.
    #[inline]
    pub fn pop(&mut self) -> Option<TrackDelta> {
        self.applied.pop()
    }

    /// The buffers held.
    #[inline]
    pub fn len(&self) -> usize {
        self.applied.len()
    }

    /// Whether it holds none.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.applied.is_empty()
    }

    /// Places free.
    #[inline]
    pub fn free(&self) -> usize {
        self.capacity - self.applied.len()
    }

    /// Whether it is more than half full: a track home with such a list asks for the main
    /// track's service lot; one that left with such a list holds that lot back.
    #[inline]
    pub fn over_half(&self) -> bool {
        self.applied.len() * RETURNS_PER_MAILBOX_SLOT > self.capacity
    }
}

/// A buffer of a version on its way: its target, and the first step its track had not
/// planned when the version was born (for a stage, unused).
#[derive(Debug)]
pub struct RouteEntry {
    /// Who applies it.
    pub target: PublishTarget,
    /// The buffer.
    pub delta: TrackDelta,
    /// The first step not planned of its track when the version was born.
    pub at: TickIndex,
}

/// The route of the buffers of a version: filled at the end of node S2 of the main track's
/// service lot (frame-L3), emptied by the conductor into the mailboxes when the lot comes
/// back. Reserved to the table of tracks plus the output stages; it grows only with them,
/// off the steady state.
#[derive(Debug, Default)]
pub struct SettingsRoute {
    entries: Vec<RouteEntry>,
}

impl SettingsRoute {
    /// A route of `capacity` places.
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity),
        }
    }

    /// Places a buffer for `target`, dated `at`; gives it back when the route is full, which
    /// a route reserved to its targets never is: `None` when it is placed.
    pub fn push(
        &mut self,
        target: PublishTarget,
        delta: TrackDelta,
        at: TickIndex,
    ) -> Option<RouteEntry> {
        let entry = RouteEntry { target, delta, at };
        if self.entries.len() >= self.entries.capacity() {
            return Some(entry);
        }
        self.entries.push(entry);
        None
    }

    /// Takes every buffer left: node S1 gives back those whose target vanished.
    pub fn drain(&mut self) -> impl Iterator<Item = RouteEntry> + '_ {
        self.entries.drain(..)
    }

    /// The buffers it holds without growing: one per track and stage, reserved off the steady
    /// state.
    pub fn capacity(&self) -> usize {
        self.entries.capacity()
    }

    /// Whether none waits.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The targets of the buffers waiting.
    pub(crate) fn targets(&self) -> impl Iterator<Item = PublishTarget> + '_ {
        self.entries.iter().map(|entry| entry.target)
    }

    /// Whether a buffer waits for one of `tracks`.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn waits_for(&self, tracks: &[TrackId]) -> bool {
        self.targets()
            .any(|target| matches!(target, PublishTarget::Track(track) if tracks.contains(&track)))
    }

    /// Dates at `at` each buffer of `tracks`.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn date(&mut self, tracks: &[TrackId], at: TickIndex) {
        for entry in &mut self.entries {
            if matches!(entry.target, PublishTarget::Track(track) if tracks.contains(&track)) {
                entry.at = at;
            }
        }
    }

    /// Room for `capacity` buffers in all: when a track or a stage is added, off the steady
    /// state.
    pub(crate) fn reserve_for(&mut self, capacity: usize) {
        reserve_total(&mut self.entries, capacity);
    }

    /// Takes the room of `spare`, reserved off the frame while the route was out
    /// (`exchange_room`).
    pub(crate) fn exchange_room(&mut self, spare: &mut Vec<RouteEntry>) {
        exchange_room(&mut self.entries, spare);
    }

    /// Moves each buffer its target can take now: `deliver` is given each, and gives back
    /// those it could not place, which stay. A route holds one version at a time for a
    /// living target (the main service lot is held back while a buffer waits), so the order
    /// of what stays does not matter. No allocation.
    pub(crate) fn deliver(&mut self, mut deliver: impl FnMut(RouteEntry) -> Option<RouteEntry>) {
        let mut at = 0;
        while at < self.entries.len() {
            // The last entry takes the place of the one delivered: it is seen next.
            let entry = self.entries.swap_remove(at);
            if let Some(back) = deliver(entry) {
                self.entries.push(back);
                let last = self.entries.len() - 1;
                self.entries.swap(at, last);
                at += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::TrackId;
    use t3dd_base::test_support::Outcome;
    use t3dd_settings::{SettingValue, SettingsBatch, VersionOut};

    use super::*;
    use crate::settings::FrameFamilySettings;
    use crate::step::FRAME_MODULE;
    use crate::step::tests::{commands, facts};

    /// `count` buffers, one per track of one version: what the containers move.
    fn deltas(count: u16) -> Outcome<Vec<TrackDelta>> {
        let mut registry = facts::registry_of(&[(FRAME_MODULE.0, FrameFamilySettings::DECL)]);
        for raw in 0..count {
            let _ = registry.track_born(TrackId::from_raw(raw), None, None);
        }
        let mut batch = SettingsBatch::new();
        batch.push(
            1,
            commands::project_write(
                registry.decl_index(),
                FrameFamilySettings::QUOTA_WEIGHT_NAME,
                SettingValue::Float(0.25),
                1,
            ),
        );
        let mut version = registry
            .apply_batch(&mut batch, &mut VersionOut::new())
            .ok_or("a version")?;
        let deltas: Vec<TrackDelta> = version.drain().collect();
        if deltas.len() != usize::from(count) {
            return Err(format!("{} buffers for {count} tracks", deltas.len()).into());
        }
        Ok(deltas)
    }

    /// A route of `count` entries, the step of each its rank, for a track of that number.
    fn route(count: u16) -> Outcome<SettingsRoute> {
        let mut route = SettingsRoute::new(usize::from(count));
        for (raw, delta) in (0..count).zip(deltas(count)?) {
            let target = PublishTarget::Track(TrackId::from_raw(raw));
            if route
                .push(target, delta, TickIndex(u64::from(raw)))
                .is_some()
            {
                return Err("the route has room for each".into());
            }
        }
        Ok(route)
    }

    /// The steps of the entries of `route`, sorted: the order of what stays does not matter.
    fn steps(route: &mut SettingsRoute) -> Vec<u64> {
        let mut steps: Vec<u64> = route.drain().map(|entry| entry.at.0).collect();
        steps.sort_unstable();
        steps
    }

    /// Each entry is offered once; those not delivered stay, and only they; the route keeps
    /// its room.
    #[test]
    fn delivery_offers_each_entry_once_and_keeps_those_not_delivered() -> Outcome {
        let mut route = route(5)?;
        let room = route.capacity();
        let mut offered = Vec::new();
        route.deliver(|entry| {
            offered.push(entry.at.0);
            entry.at.0.is_multiple_of(2).then_some(entry)
        });
        offered.sort_unstable();
        assert_eq!(offered, [0, 1, 2, 3, 4], "each entry offered once");
        assert_eq!(route.capacity(), room, "no room gained or lost");
        assert_eq!(steps(&mut route), [0, 2, 4], "the entries not delivered");
        // Everything taken, nothing kept: the route is empty.
        let mut route = self::route(3)?;
        route.deliver(|_| None);
        assert!(route.is_empty());
        // Everything kept: the same entries.
        let mut route = self::route(3)?;
        route.deliver(Some);
        assert_eq!(steps(&mut route), [0, 1, 2]);
        Ok(())
    }

    /// A list of returns is more than half full from one buffer past half its places, for an
    /// even count of places and an odd one; its free places are those left.
    #[test]
    fn returns_hold_back_past_half_and_count_their_free_places() -> Outcome {
        for (places, first_over) in [(4, 3), (5, 3)] {
            let mut returns = SettingsReturns::new(places);
            for (held, delta) in (1..).zip(deltas(u16::try_from(places)? + 1)?) {
                let placed = returns.push(delta).is_ok();
                assert_eq!(placed, held <= places, "{held} in {places}");
                assert_eq!(returns.free(), places - held.min(places));
                assert_eq!(
                    returns.over_half(),
                    held >= first_over,
                    "{held} in {places}"
                );
            }
            let _ = returns.pop();
            assert_eq!(returns.free(), 1);
        }
        // A list of no place refuses every buffer, a mailbox of no place is full.
        let mut none = SettingsReturns::new(0);
        assert!(
            deltas(1)?
                .into_iter()
                .all(|delta| none.push(delta).is_err())
        );
        assert!(SettingsMailbox::new(0).is_full());
        Ok(())
    }

    /// Three values held in a list reserved for them.
    fn three_held() -> Vec<u32> {
        let mut values = Vec::with_capacity(3);
        values.extend([1, 2, 3]);
        values
    }

    /// The reservation of « at least n in all » asks only what lacks, and never shrinks: it
    /// gives at least the room asked, less than a list reserved for n more than it holds.
    #[test]
    fn a_reservation_counts_what_is_held() {
        let mut values = three_held();
        reserve_total(&mut values, 10);
        let room = values.capacity();
        assert!(room >= 10, "{room}");
        // The same list, given room for 10 past what it holds.
        let mut witness = three_held();
        witness.reserve_exact(10);
        assert!(
            room < witness.capacity(),
            "{room} not under {}",
            witness.capacity()
        );
        // Room enough: nothing asked, nothing moves.
        reserve_total(&mut values, 4);
        assert_eq!(values.capacity(), room);
        assert_eq!(values, [1, 2, 3]);
    }

    /// A list takes the room of an empty and larger spare, what it holds moved in without an
    /// allocation, and its own room waits in the spare; otherwise nothing moves.
    #[test]
    fn a_list_takes_the_room_of_a_larger_empty_spare() {
        let mut values: Vec<u32> = Vec::with_capacity(2);
        values.extend([1, 2]);
        let mut spare: Vec<u32> = Vec::with_capacity(8);
        let (small, large) = (values.capacity(), spare.capacity());
        assert!(large > small, "a larger spare");
        let counted =
            t3dd_base::test_support::allocations_of!(|| exchange_room(&mut values, &mut spare));
        assert_eq!(counted, 0);
        assert_eq!(values, [1, 2]);
        assert_eq!(values.capacity(), large);
        assert!(spare.is_empty());
        assert_eq!(spare.capacity(), small, "the smaller waits in the spare");
        // A spare not larger, or not empty, is left alone.
        exchange_room(&mut values, &mut spare);
        assert_eq!((values.capacity(), spare.capacity()), (large, small));
        let mut full: Vec<u32> = Vec::with_capacity(2 * large);
        full.push(9);
        let roomy = full.capacity();
        assert!(roomy > large, "a larger spare");
        exchange_room(&mut values, &mut full);
        assert_eq!(values, [1, 2]);
        assert_eq!((values.capacity(), full.capacity()), (large, roomy));
        assert_eq!(full, [9]);
    }
}
