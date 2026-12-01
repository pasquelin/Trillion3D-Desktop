//! The settings on their way to the worlds and the output stages (`docs/design/frame.md`
//! amendment 7): the route a service lot of the main track fills, the mailbox of each track
//! and stage, the list of what each applied, and the deadline of the service.
//!
//! Every container here is reserved once, when its owner is born, and never grows in a
//! steady state: a buffer of a version moves from the route to a mailbox, from the mailbox
//! to the dated queue or the copies of a stage, then to a list of returns, and back to the
//! settings service, which recycles it. Only pointers move.

use std::collections::VecDeque;

use t3dd_base::{Nanos, TickIndex};
use t3dd_settings::{PublishTarget, TrackDelta};

/// Fixed (structure): the places of a list of returns for each place of a mailbox, the
/// double buffer of `frame.md` amendment 7 point 3: one mailbox filling while the buffers of
/// the one before are on their way back, so that the list is never full. Its half is the
/// back-pressure: a list more than half full holds the main track's service lot back.
pub(crate) const RETURNS_PER_MAILBOX_SLOT: usize = 2;

/// Room for `total` values in all in `values` (`frame.md` amendment 9, point 4): the one rule
/// of every reservation of the conductor, made when a track or a stage is added, off the
/// steady state. `reserve_exact` counts from the length, so the room asked is what lacks.
pub(crate) fn reserve_total<T>(values: &mut Vec<T>, total: usize) {
    values.reserve_exact(total.saturating_sub(values.len()));
}

/// Gives `values` the room of `spare`, a list reserved off the frame while `values` was out
/// (`frame.md` amendment 9, points 29 and 30): when `spare` is empty and larger, what `values`
/// holds moves into it (within its room, no allocation) and the two lists change places; the
/// smaller one waits in `spare`, dropped at the next change, off the frame.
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

    /// Its places.
    pub fn capacity(&self) -> usize {
        self.capacity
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

    /// Its places.
    pub fn capacity(&self) -> usize {
        self.capacity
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

    /// The buffers waiting.
    pub fn len(&self) -> usize {
        self.entries.len()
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
    use super::*;

    /// A mailbox and a list of returns hold the places asked, never more: the value arrives
    /// checked, and is no longer raised to one (amendment 11 point 41).
    #[test]
    fn mailbox_and_returns_hold_the_places_asked() {
        assert_eq!(SettingsMailbox::new(0).capacity(), 0);
        assert!(SettingsMailbox::new(0).is_full());
        assert_eq!(SettingsReturns::new(0).capacity(), 0);
        assert_eq!(SettingsMailbox::new(8).capacity(), 8);
        assert_eq!(
            SettingsReturns::new(8 * RETURNS_PER_MAILBOX_SLOT).capacity(),
            8 * RETURNS_PER_MAILBOX_SLOT
        );
    }
}
