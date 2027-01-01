//! The worlds lent to node S2 of the main track
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A40.2). A global command that needs the worlds of tracks asks for them at a pass of node S2
//! and waits (`LentWorlds::want`); when that lot of service comes back, the conductor holds each
//! track named: no lot of it leaves, of steps or of service. Once all of them are home, a lot of
//! service of the main track leaves with their lots, boxes moved, and gives them back on its
//! return, before any other launch.
//!
//! Every track of a call is taken at once, never one after the other, so that no two calls each
//! hold a world the other waits for. A track whose lot is out is waited for, never refused; one
//! this conductor does not play is said refused to the next pass, which ends the call; one that
//! leaves is let go with its place, and its table, closed, ends the call.
//!
//! Cost: nothing while no call waits (a count at zero, an empty list); nothing allocated in a
//! cycle: a flag per track, and lists whose room is reserved off the frame.

use t3dd_base::Nanos;

use super::{FrameConductor, entry_in, next_track, track_lot};
use crate::conductor::MainServiceLoad;
use crate::track::TrackState;

/// What the conductor keeps of the tracks it holds for a loan.
#[derive(Debug, Default)]
pub(super) struct Lending {
    /// How many tracks are held (`TrackEntry::held_for_lending`).
    held: u32,
    /// Whether a loan just came home and a call asks for one more: the steps due of every track,
    /// those held included, leave at this cycle, before the next loan.
    turn: bool,
    /// Whether that turn left the next loan due at once: the next cycle launches it.
    pub(super) due_again: bool,
}

impl Lending {
    /// A track held leaves the table, or is let go.
    pub(super) fn one_less(&mut self) {
        self.held = self.held.saturating_sub(1);
    }
}

impl FrameConductor {
    /// Whether a loan asks for a lot of service of the main track now: every track held is home,
    /// or one of those asked for will never be lent, which the call must be told. Two comparisons
    /// while none is held; a pass over the tracks otherwise.
    pub(super) fn lend_due(&self) -> bool {
        let Some(load) = self.main_load.as_deref() else {
            return false;
        };
        !load.never_lent.is_empty() || self.held_home()
    }

    /// Whether the tracks held play what is due all the same: at their turn between two loans; while
    /// a buffer of the settings waits for a place in a full mailbox, which holds the lot of
    /// service back, so the loan too, until a step or an image empties it; and while that lot
    /// waits after a failure. One comparison while none is held.
    pub(super) fn held_play(&self, now: Nanos) -> bool {
        self.lending.held != 0
            && (self.lending.turn
                || self.mailbox_full_at_home()
                || self
                    .main_track
                    .and_then(|main| self.entry(main))
                    .and_then(|entry| entry.fail_wait)
                    .is_some_and(|at| at > now))
    }

    /// The tracks launched what they could at this cycle: the turn between two loans is over.
    pub(super) fn end_turn(&mut self) {
        let turn = core::mem::take(&mut self.lending.turn);
        self.lending.due_again = turn && self.lend_due();
    }

    /// Whether tracks are held and all of them can leave now, out of their turn. One whose removal
    /// was accepted never does: it leaves the table as soon as it is home, which lets it go, and
    /// its closed table asks for the pass that ends the call.
    fn held_home(&self) -> bool {
        self.lending.held != 0
            && !self.lending.turn
            && self
                .entries
                .iter()
                .flatten()
                .filter(|entry| entry.held_for_lending.is_some())
                .all(|entry| entry.flight.is_none() && entry.carrier.is_some() && !entry.removing)
    }

    /// The lots of the tracks held, moved into `load`, which leaves with the lot of service of the
    /// main track: all of them, or none when one is not home. Within the room reserved with the
    /// table of the tracks.
    pub(super) fn lend_held(&mut self, load: &mut MainServiceLoad) {
        if !self.held_home() {
            return;
        }
        let mut place = 0;
        while let Some(track) = next_track(&mut place, self.entries.len()) {
            if let Some(entry) = entry_in(&mut self.entries, track)
                && entry.held_for_lending.is_some()
                && let Some(carrier) = entry.carrier.take()
            {
                load.lent.push((track, carrier));
            }
        }
    }

    /// The lots `load` was lent go home. After a call wrote in one of them, the tracks at rest
    /// learn it: one asleep wakes, as after a call of its own; one paused, which plays no step,
    /// asks for its lot of service, whose end says the events of its structure.
    pub(super) fn lent_home(&mut self, load: &mut MainServiceLoad, now: Nanos) {
        let written = core::mem::take(&mut load.lent_written);
        while let Some((track, carrier)) = load.lent.pop() {
            let Some(entry) = entry_in(&mut self.entries, track) else {
                continue;
            };
            entry.carrier = Some(carrier);
            if !written {
                continue;
            }
            let Some(sim) = self.tracks.get_mut(track) else {
                continue;
            };
            match sim.state {
                TrackState::Awake => {}
                TrackState::Asleep { .. } => self.rest.wake(sim, now),
                TrackState::Paused { .. } => {
                    if let Some(lot) = track_lot(&mut entry.carrier) {
                        lot.wants_service = true;
                    }
                }
            }
            self.touched.track(track);
        }
    }

    /// The lot of service of the main track came back with `load`, at `now`: the tracks it was
    /// lent go home and are let go, those no call waits for any more too; each track a call still
    /// asks for is held, or said refused to the next pass when it will never be lent. Held again
    /// after a loan, they first have their turn. Three comparisons when no call waits.
    pub(super) fn follow_lends(&mut self, load: &mut MainServiceLoad, now: Nanos) {
        let looked = core::mem::take(&mut load.lends_looked);
        if self.lending.held == 0 && load.wanted.is_empty() && load.never_lent.is_empty() {
            return;
        }
        if !looked {
            // The lot failed before node S2: no call was served nor asked again, so what was held
            // stays so, for the next lot.
            self.lent_home(load, now);
            return;
        }
        let events = &mut self.status.events;
        events.lend_holds = events
            .lend_holds
            .saturating_add(u64::from(core::mem::take(&mut load.lends_served)));
        load.never_lent.clear();
        let lent = !load.lent.is_empty();
        self.lent_home(load, now);
        let mut place = 0;
        while self.lending.held != 0
            && let Some(track) = next_track(&mut place, self.entries.len())
        {
            if let Some(entry) = entry_in(&mut self.entries, track)
                && let Some(since) = entry.held_for_lending
                && (lent || !load.wanted.contains(&track))
            {
                entry.held_for_lending = None;
                self.lending.one_less();
                let held_ns = now.0.saturating_sub(since.0);
                let longest = &mut self.status.events.lend_held_ns_max;
                *longest = (*longest).max(held_ns);
            }
        }
        for &track in &load.wanted {
            match entry_in(&mut self.entries, track) {
                Some(entry) => {
                    if entry.held_for_lending.is_none() {
                        entry.held_for_lending = Some(now);
                        self.lending.held = self.lending.held.saturating_add(1);
                    }
                }
                None => load.never_lent.push(track),
            }
        }
        self.status.events.lend_wanted = u64::try_from(load.wanted.len()).unwrap_or(u64::MAX);
        load.wanted.clear();
        self.lending.turn = lent && self.lending.held != 0;
    }
}
