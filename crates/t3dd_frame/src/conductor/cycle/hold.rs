//! The holds of the groups of tracks under a control
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` A17.151 to 155,
//! A19.174 and 177). A call of control on a track of a group
//! leaves its order in the cell of the track; the conductor judges it when the lot of the track
//! comes back, against the hold of the group at that instant (the table of decisions, A17.154), and
//! answers through the cells. A hold stops the tracks of the group at one common step, plays their
//! steps together, runs the check of the group in a lot of service of its first track, and ends
//! with one answer for each call it keeps.
//!
//! Cost: nothing without a group under a control (an empty list, an empty field per track). A
//! hold lives in a list whose room is reserved when a track is added: no allocation in a cycle.

use t3dd_base::{NS_PER_MS, Nanos, TickIndex, TrackId};
use t3dd_collections::InlineVec;
use t3dd_command::{CommandError, HeldCall, InvocationId};
use t3dd_tasks::RunInput;

use super::{FrameConductor, LotKind, entry_in, next_track};
use crate::clock::{ClockMode, Due};
use crate::commands::{
    ControlAsk, ControlEnd, ControlFailure, ControlFinish, ControlOrder, Fault, HoldWord,
    LOOP_HELD_PLACES, MemberFact, MemberFacts, MemberSteps, TrackControl, TrackHold, Waited,
    control_errors, stepped,
};
use crate::conductor::TrackLot;
use crate::track::{
    FrameError, GROUP_TRACKS, GroupCheck, GroupId, PerMember, SimTrack, TrackState,
};

/// Fixed (structure): the receipts a hold keeps, two per track of its group
/// (`003-graphe-d-un-pas.md` A17.156 (a)).
const HOLD_RECEIPTS: usize = LOOP_HELD_PLACES * GROUP_TRACKS;

/// What a hold of its group asks of a track, kept in its entry.
#[derive(Debug, Default)]
pub(super) struct MemberHold {
    /// Whether a hold of its group counts it: it never sleeps.
    pub(super) held: bool,
    /// The step it pauses at, its lots capped there; none when it plays freely or waits paused.
    pub(super) stop: Option<TickIndex>,
    /// Paused by a fault of one of its lots, and not played since (`006-multijoueur-par-defaut.md`
    /// A17.155 (a)).
    pub(super) faulted: bool,
    /// The code of that fault; none for a lot ended inside a step without one.
    pub(super) fault: Option<Fault>,
    /// Its next lot of service runs the check of its group (node S0,
    /// `004-point-de-service-et-publication.md` A17.153).
    pub(super) checks: bool,
    /// The steps its group plays are those of a `frame.idle.check`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A66.16):
    /// its lots carry the check of the sleep, as those of a track alone do.
    pub(super) idle_check: bool,
    /// The ends of the calls it received that the hold posted: moved into its cell when its lot
    /// of no step leaves (`003-graphe-d-un-pas.md` A17.156 (c)).
    pub(super) finishes: InlineVec<ControlFinish, LOOP_HELD_PLACES>,
}

impl MemberHold {
    /// The ends a hold posted, in their order, moved into the cell `control` of the track, for the
    /// lot that leaves to give back.
    pub(super) fn hand_ends(&mut self, control: &mut TrackControl) {
        while let Some(finish) = self.finishes.remove(0) {
            control.post(finish);
        }
    }
}

/// A call whose answer a hold keeps: the track that received it, its receipt, what it asked,
/// and, for a `frame.step`, the step its steps began at.
#[derive(Clone, Copy, Debug)]
struct Receipt {
    track: TrackId,
    held: HeldCall,
    ask: ControlAsk,
    from: TickIndex,
    /// Whether its steps began, from `from`.
    began: bool,
}

/// What a hold does once the group is paused at its step, and checked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Next {
    /// Play this many steps, then pause again.
    Steps(u64),
    /// Play this many steps under the check of the sleep of a `frame.idle.check`, then pause
    /// again.
    Check(u64),
    /// Play again.
    Resume,
}

/// The four states of a hold (`006-multijoueur-par-defaut.md` A17.151 to 155).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HoldKind {
    /// Each track plays up to `at` and pauses there; then `next`, if a step or a resume waits
    /// for the group to be realigned (`006-multijoueur-par-defaut.md` A19.177).
    Stopping { at: TickIndex, next: Option<Next> },
    /// Each track plays its steps from `from` and pauses at `until`.
    Stepping { from: TickIndex, until: TickIndex },
    /// The group, paused at `at`, is checked in a lot of service of its first track before
    /// `next`; `paused` once a pause came meanwhile, which wins (`006-multijoueur-par-defaut.md` A19.174).
    Checking {
        next: Next,
        at: TickIndex,
        paused: Option<InvocationId>,
    },
    /// A lot of `track` failed at `tick`: each track stops at its first step not planned, and
    /// every call kept fails.
    Failing {
        track: TrackId,
        tick: TickIndex,
        fault: Option<Fault>,
    },
}

/// The hold of a group under a control.
pub(super) struct GroupHold {
    group: GroupId,
    kind: HoldKind,
    /// The tracks it counts: those of the group when it began, less those that left.
    members: PerMember<TrackId>,
    /// The calls it answers, in the order they came.
    receipts: InlineVec<Receipt, HOLD_RECEIPTS>,
    /// The steps the tracks were at when a realignment began; empty without one.
    realigned_from: MemberSteps,
    /// `frame.command.hold_stall_ms`, as the boundary of the order that opened it read it.
    stall_after_ms: u64,
    /// Since when every track it counts waits for what will not come; none while one advances.
    quiet_since: Option<Nanos>,
}

/// What a lot of service launched for the check of a group carries besides its own: the lots of
/// the other tracks of the group, and the check.
pub(super) struct GroupLent {
    pub(super) lots: InlineVec<Box<dyn RunInput>, { GROUP_TRACKS - 1 }>,
    pub(super) check: Option<Box<dyn GroupCheck>>,
}

/// What `lot`, back or refused, was lent for the check of its group, taken out of it; none for
/// any other lot: two empty fields read.
pub(super) fn take_group_lent(lot: &mut TrackLot) -> Option<GroupLent> {
    let service = &mut lot.service;
    if service.group_lots.is_empty() && service.group_check.is_none() {
        return None;
    }
    Some(GroupLent {
        lots: core::mem::take(&mut service.group_lots),
        check: service.group_check.take(),
    })
}

impl FrameConductor {
    /// What a lot of service of `track` that did not leave was lent for the check of its group,
    /// given back, the check asked again.
    pub(super) fn lent_back(&mut self, track: TrackId, lent: Option<GroupLent>) {
        if let Some(lent) = lent {
            self.give_group_back(track, lent, true);
        }
    }

    /// A lot of `track`, held, that played steps came back: the hold that counts it advanced. A
    /// lot that plays none says nothing of a hold that waits.
    pub(super) fn hold_advanced(&mut self, track: TrackId) {
        if let Some(place) = self.hold_of(track)
            && let Some(hold) = self.holds.get_mut(place)
        {
            hold.quiet_since = None;
        }
    }

    /// A lot of `track`, of a group or counted by a hold, came back at `now`: a fault noted and
    /// the hold made to fail, the track paused at the step its hold stops it at, the order the
    /// lot carried judged, and the hold moved on.
    pub(super) fn group_lot_back(
        &mut self,
        track: TrackId,
        order: Option<ControlOrder>,
        (failed, fault): (bool, Option<Fault>),
        now: Nanos,
    ) {
        let Some((state, next)) = self
            .tracks
            .get(track)
            .map(|sim| (sim.state, sim.clock.next_tick()))
        else {
            return;
        };
        let paused = matches!(state, TrackState::Paused { .. });
        let mut reached = false;
        if let Some(member) = self.member(track) {
            if failed {
                member.faulted = true;
                member.fault = fault;
                member.stop = None;
            } else {
                // A track that plays is no longer paused at its fault.
                member.faulted &= paused;
                if member.stop.is_some_and(|stop| next >= stop) {
                    member.stop = None;
                    reached = !paused;
                }
            }
        }
        if reached {
            self.set_paused(track, true, now);
        }
        if failed && let Some(place) = self.hold_of(track) {
            self.fail_hold(place, (track, next, fault), now);
        }
        if let Some(order) = order
            && let Some(group) = self.tracks.get(track).and_then(SimTrack::group)
        {
            self.judge(track, group, order, now);
        }
        if let Some(place) = self.hold_of(track) {
            self.advance(place, now);
        }
    }

    /// A lot of service of `track` came back at `now` with the order a call left at its node S6, or
    /// failed, or left the track paused, its graph of steps refused, without the check of its
    /// group: judged as a lot of steps, for a track of a group or counted by a hold. Any other says
    /// nothing to a hold: it plays no step, and a hold stops and plays its track while it is out
    /// (`step_flight_end`).
    pub(super) fn group_service_back(
        &mut self,
        track: TrackId,
        order: Option<ControlOrder>,
        (failed, fault): (bool, Option<Fault>),
        now: Nanos,
    ) {
        let grouped = self
            .tracks
            .get(track)
            .is_some_and(|sim| sim.group().is_some());
        let counted = self
            .member(track)
            .is_some_and(|member| member.held || member.stop.is_some());
        if grouped || counted {
            self.group_lot_back(track, order, (failed, fault), now);
        }
    }

    /// Each hold looked at, once per cycle while one exists: a track removed or out of its group
    /// leaves it, and a hold whose tracks all reached its step ends
    /// (`006-multijoueur-par-defaut.md` A17.155 (b)).
    pub(super) fn sweep_holds(&mut self, now: Nanos) {
        let mut place = self.holds.len();
        // From the end: a hold that ends takes the place of the last one, already seen.
        while place > 0 {
            place -= 1;
            // What the board says of each track it counts follows it: a mark each.
            if let Some(hold) = self.holds.get(place) {
                for member in hold.members.iter() {
                    self.touched.track(*member);
                }
            }
            if self.watch_stall(place, now) {
                continue;
            }
            self.advance(place, now);
        }
    }

    /// The hold at `place`, looked at for a stall at `now`: the delay runs while every track it
    /// counts waits for what will not come, one of them at least playing, and starts again as soon
    /// as one does not; past `frame.command.hold_stall_ms`, the hold ends, each track paused where
    /// it is, each call failed `frame.control_stalled`. Whether it ended. A hold that checks its
    /// group waits for its lot of service, which comes back.
    fn watch_stall(&mut self, place: usize, now: Nanos) -> bool {
        let Some(hold) = self.holds.get(place) else {
            return false;
        };
        if matches!(hold.kind, HoldKind::Checking { .. }) {
            return false;
        }
        let members = hold.members;
        let stalls = members
            .iter()
            .all(|member| self.waits_on(*member).is_some())
            && members
                .iter()
                .any(|member| self.paused_at(*member).is_none());
        let Some(hold) = self.holds.get_mut(place) else {
            return false;
        };
        if !stalls {
            hold.quiet_since = None;
            return false;
        }
        let since = *hold.quiet_since.get_or_insert(now);
        let after = hold.stall_after_ms.saturating_mul(NS_PER_MS);
        if now.0.saturating_sub(since.0) < after {
            return false;
        }
        let stall_after_ms = hold.stall_after_ms;
        // What each track waited for, read before it is paused.
        let mut waited = [None; GROUP_TRACKS];
        for (slot, member) in waited.iter_mut().zip(members.iter()) {
            *slot = self.waits_on(*member);
        }
        let hold = self.end_hold(place);
        for member in hold.members.iter() {
            if self.paused_at(*member).is_none() {
                self.set_paused(*member, true, now);
            }
        }
        let facts = self.member_facts(&members, &waited);
        for receipt in hold.receipts.iter() {
            let end = ControlEnd::FailedWith(ControlFailure::Stalled {
                track: receipt.track,
                stall_after_ms,
                members: facts,
                steps_played: steps_of(receipt, self.next_of(receipt.track)),
            });
            self.post_end(receipt, end);
        }
        true
    }

    /// The steps of a `frame.step` on each track alone looked at for a stall at `now`, as
    /// `watch_stall` does for a group: the delay runs while the track waits for what will not come;
    /// past it, the track is paused where it is, its call failed `frame.control_stalled`. A pass
    /// over the tracks only while one plays such steps.
    pub(super) fn sweep_alone_holds(&mut self, now: Nanos) {
        let mut left = self.alone_holds;
        let mut place = 0;
        while left > 0
            && let Some(track) = next_track(&mut place, self.entries.len())
        {
            if !self.entry(track).is_some_and(|entry| entry.hold.is_some()) {
                continue;
            }
            left -= 1;
            let waited = self.waits_on(track);
            let stalls = waited.is_some() && self.paused_at(track).is_none();
            let Some(entry) = entry_in(&mut self.entries, track) else {
                continue;
            };
            let Some(hold) = entry.hold.as_mut() else {
                continue;
            };
            if !stalls {
                hold.quiet_since = None;
                continue;
            }
            let since = *hold.quiet_since.get_or_insert(now);
            if now.0.saturating_sub(since.0) < hold.stall_after_ms.saturating_mul(NS_PER_MS) {
                continue;
            }
            let ended = entry.hold.take();
            self.alone_holds = self.alone_holds.saturating_sub(1);
            self.set_paused(track, true, now);
            // Its steps end where it is paused.
            let at = self.next_of(track);
            self.steps_end(track, Some(at));
            let member = MemberFact {
                track,
                paused_at: at,
                waited,
            };
            if let Some(finish) = ended.and_then(|ended| ended.stalled(member)) {
                self.post_finish(track, finish);
            }
        }
    }

    /// The instant the first hold that waits for nothing stalls, a hold of a group or the steps
    /// of a track alone, for the sleep of the conductor: only while one waits so.
    pub(super) fn stall_deadline(&self) -> Option<Nanos> {
        let at = |since: Option<Nanos>, stall_after_ms: u64| {
            since.map(|since| {
                Nanos(
                    since
                        .0
                        .saturating_add(stall_after_ms.saturating_mul(NS_PER_MS)),
                )
            })
        };
        let groups = self
            .holds
            .iter()
            .filter_map(|hold| at(hold.quiet_since, hold.stall_after_ms))
            .min();
        if self.alone_holds == 0 {
            return groups;
        }
        let alone = self
            .entries
            .iter()
            .flatten()
            .filter_map(|entry| {
                entry
                    .hold
                    .and_then(|hold| at(hold.quiet_since, hold.stall_after_ms))
            })
            .min();
        match (groups, alone) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// What `track`, counted by a hold, waits for when it is what will not come, none otherwise:
    /// paused, it waits for the others; its slot of steps empty, whatever lot of service tries to
    /// fill it; or an image no stage will draw, a beat with no source, or a place of its ring no
    /// image will free. Only a lot of steps in flight moves it: one that plays none (its service,
    /// its settings, its calls) changes nothing to what it waits for. A wait for the hour of a step
    /// never stalls: the clock brings it, at any time scale.
    fn waits_on(&self, track: TrackId) -> Option<Waited> {
        let (Some(entry), Some(sim)) = (self.entry(track), self.tracks.get(track)) else {
            return None;
        };
        let steps_out = entry
            .flight
            .as_ref()
            .is_some_and(|flight| flight.plan.ticks > 0);
        if steps_out {
            return None;
        }
        match sim.state {
            TrackState::Paused { .. } => Some(Waited::Paused),
            _ if entry.step_retired => Some(Waited::Graph),
            TrackState::Asleep { .. } => None,
            TrackState::Awake if entry.blocked != super::Blocked::No => {
                (self.held_stages == 0).then_some(Waited::Place)
            }
            TrackState::Awake => match sim.clock.next_due() {
                Due::At(_) | Due::Now => None,
                // A source lost lets its tracks run in real time: only no source at all stalls.
                Due::NextBeat => self.source.is_none().then_some(Waited::Beat),
                // In lockstep the images of the master pace the steps; at a variable step, one
                // step per image, or per cycle without a master: only a master at rest, its
                // image refused for want of news, draws none.
                Due::NextImage => match self.master_stage() {
                    None => (sim.clock.mode() == ClockMode::Lockstep).then_some(Waited::Image),
                    Some(master) => master.rested_at.is_some().then_some(Waited::Image),
                },
            },
        }
    }

    /// Each track of `members`, the step it is paused at (or plays next), and what it waited
    /// for, at its rank in `waited` (none past it): the facts of a control that failed. No
    /// allocation: a fixed table.
    fn member_facts(&self, members: &PerMember<TrackId>, waited: &[Option<Waited>]) -> MemberFacts {
        let mut facts = MemberFacts::default();
        for (rank, member) in members.iter().enumerate() {
            // One place per track of the group.
            let _ = facts.push(MemberFact {
                track: *member,
                paused_at: self.next_of(*member),
                waited: waited.get(rank).copied().flatten(),
            });
        }
        facts
    }

    /// The check of the hold at `place`, of `group` paused at `at`, superseded by the pause `by`:
    /// the group stays paused, the pause answered unchanged, every other call superseded.
    fn end_superseded_check(
        &mut self,
        place: usize,
        (group, at): (GroupId, TickIndex),
        by: InvocationId,
    ) {
        let steps = self.paused_steps(place);
        let hold = self.end_hold(place);
        for receipt in hold.receipts.iter() {
            let end = match receipt.ask {
                ControlAsk::Pause => ControlEnd::Paused {
                    paused_at: at,
                    unchanged: true,
                    group,
                    members: steps,
                },
                _ => ControlEnd::FailedWith(ControlFailure::Superseded {
                    track: receipt.track,
                    by,
                }),
            };
            self.post_end(receipt, end);
        }
    }

    /// Whether the lot of service of `track` may run the check of its group now: every other
    /// track of the group home, its lot to lend. A pause that came before the check left wins
    /// at once: the check, whose verdict the pause would set aside, never runs.
    pub(super) fn group_check_ready(&mut self, track: TrackId) -> bool {
        if let Some(place) = self.checking(track)
            && let Some(&GroupHold {
                group,
                kind:
                    HoldKind::Checking {
                        at,
                        paused: Some(by),
                        ..
                    },
                ..
            }) = self.holds.get(place)
        {
            if let Some(member) = self.member(track) {
                member.checks = false;
            }
            self.end_superseded_check(place, (group, at), by);
            return false;
        }
        let Some(place) = self.checking(track) else {
            if let Some(member) = self.member(track) {
                member.checks = false;
            }
            return false;
        };
        let members = self.holds.get(place).map(|hold| hold.members);
        members.is_some_and(|members| {
            members
                .iter()
                .filter(|other| **other != track)
                .all(|other| {
                    entry_in(&mut self.entries, *other)
                        .is_some_and(|entry| entry.flight.is_none() && entry.carrier.is_some())
                })
        })
    }

    /// The lots of the other tracks of the group of `track` and its check, lent to the lot of
    /// service of `track` that runs the check.
    pub(super) fn lend_group(&mut self, track: TrackId) -> Option<GroupLent> {
        let place = self.checking(track)?;
        let hold = self.holds.get(place)?;
        let (group, members) = (hold.group, hold.members);
        let mut lots = InlineVec::default();
        for other in members.iter().filter(|other| **other != track) {
            if let Some(carrier) =
                entry_in(&mut self.entries, *other).and_then(|entry| entry.carrier.take())
            {
                // One place per other track of the group: always room.
                let _ = lots.push(carrier);
            }
        }
        let check = self
            .tracks
            .group_mut(group)
            .and_then(|found| found.check.take());
        if let Some(member) = self.member(track) {
            member.checks = false;
        }
        Some(GroupLent { lots, check })
    }

    /// What a lot of service of `track` lent for the check comes home: the lots to their tracks,
    /// the check to its group. A lot that did not leave asks the check again.
    pub(super) fn give_group_back(&mut self, track: TrackId, lent: GroupLent, again: bool) {
        let GroupLent { mut lots, check } = lent;
        while let Some(mut lot) = lots.pop() {
            let owner = lot
                .as_any_mut()
                .downcast_mut::<TrackLot>()
                .map(|lot| lot.track());
            if let Some(entry) = owner.and_then(|owner| entry_in(&mut self.entries, owner)) {
                entry.carrier = Some(lot);
            }
        }
        let group = self
            .checking(track)
            .and_then(|place| self.holds.get(place))
            .map(|hold| hold.group)
            .or_else(|| self.tracks.get(track).and_then(SimTrack::group));
        if let Some(found) = group.and_then(|group| self.tracks.group_mut(group))
            && found.check.is_none()
        {
            found.check = check;
        }
        if again && let Some(member) = self.member(track) {
            member.checks = true;
        }
    }

    /// The lot of service of `track` that ran the check of its group came back at `now`: what it
    /// lent goes home, then the group plays or stays paused (`006-multijoueur-par-defaut.md`
    /// A17.153), a pause that came meanwhile winning (`006-multijoueur-par-defaut.md` A19.174).
    pub(super) fn group_check_back(
        &mut self,
        track: TrackId,
        lent: GroupLent,
        verdict: Option<Result<(), FrameError>>,
        (failed, fault): (bool, Option<Fault>),
        now: Nanos,
    ) {
        self.give_group_back(track, lent, false);
        let Some(place) = self.checking(track) else {
            return;
        };
        let Some(&GroupHold {
            group,
            kind: HoldKind::Checking { next, at, paused },
            ..
        }) = self.holds.get(place)
        else {
            return;
        };
        if let Some(by) = paused {
            self.end_superseded_check(place, (group, at), by);
            return;
        }
        // None: the lot of the check failed.
        let refused = match verdict {
            _ if failed => None,
            Some(Ok(())) => return self.proceed(place, next, at, now),
            Some(Err(error)) => Some(ControlEnd::Failed(CommandError::from(error))),
            None => Some(ControlEnd::Failed(control_errors::check_missing(track))),
        };
        // The check never played a step: none played, each track paused where it was.
        let members = if refused.is_none() {
            self.member_facts(&self.members_at(place), &[])
        } else {
            MemberFacts::default()
        };
        let hold = self.end_hold(place);
        for receipt in hold.receipts.iter() {
            let end = match &refused {
                Some(end) => end.clone(),
                None => lot_failed(receipt, (track, at, fault), members, at),
            };
            self.post_end(receipt, end);
        }
    }

    /// The group `group` of `track` plays, checked first, as `frame.resume` asks it, answering
    /// nobody.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn resume_group(
        &mut self,
        track: TrackId,
        group: GroupId,
        stall_after_ms: u64,
        now: Nanos,
    ) {
        let order = ControlOrder {
            ask: ControlAsk::Resume,
            held: None,
            retry_after_ms: 0,
            stall_after_ms,
            by: InvocationId::NONE,
        };
        self.judge(track, group, order, now);
    }

    /// The order `order`, left by a handler on `track` of `group`, judged by the table of
    /// decisions (`006-multijoueur-par-defaut.md` A17.154) against the hold of the group at `now`.
    fn judge(&mut self, track: TrackId, group: GroupId, order: ControlOrder, now: Nanos) {
        let receipt = order.held.map(|held| Receipt {
            track,
            held,
            ask: order.ask,
            from: TickIndex(0),
            began: false,
        });
        match self.holds.iter().position(|hold| hold.group == group) {
            Some(place) => self.judge_held(place, track, order, receipt, now),
            None => self.judge_free(track, group, order, receipt, now),
        }
    }

    /// An order on a group without a hold.
    fn judge_free(
        &mut self,
        track: TrackId,
        group: GroupId,
        order: ControlOrder,
        receipt: Option<Receipt>,
        now: Nanos,
    ) {
        let members = self.members_of(group);
        let mut steps = MemberSteps::default();
        for member in members.iter() {
            if let Some(at) = self.paused_at(*member) {
                // One place per track of the group.
                let _ = steps.push((*member, at));
            }
        }
        let all = steps.len() == members.len();
        let stall = order.stall_after_ms;
        // A track whose graph of steps the scheduler refuses cannot play: nor can its group.
        if order.ask != ControlAsk::Pause
            && let Some(refused) = members.iter().find_map(|member| {
                let code = self.entry(*member)?.step_refusal()?;
                Some((*member, self.next_of(*member), Some(Fault::Graph(code))))
            })
        {
            if let Some(receipt) = receipt {
                let facts = self.member_facts(&members, &[]);
                let end = lot_failed(&receipt, refused, facts, refused.1);
                self.post_end(&receipt, end);
            }
            return;
        }
        match order.ask {
            ControlAsk::Pause if all => {
                let paused_at = self.paused_at(track).unwrap_or(TickIndex(0));
                let end = ControlEnd::Paused {
                    paused_at,
                    unchanged: true,
                    group,
                    members: steps,
                };
                self.answer(receipt, end);
            }
            ControlAsk::Pause => self.open_stop(group, &members, receipt, (None, stall), now),
            ControlAsk::Step { .. } | ControlAsk::IdleCheck { .. } if !all => {
                self.answer(
                    receipt,
                    ControlEnd::Failed(control_errors::not_paused(track)),
                );
            }
            ControlAsk::Resume if steps.is_empty() => {
                let resumed_at = self.next_of(track);
                let end = ControlEnd::Resumed {
                    resumed_at,
                    unchanged: true,
                    realigned_from: MemberSteps::default(),
                };
                self.answer(receipt, end);
            }
            ControlAsk::Step { steps } => {
                self.open_stop(
                    group,
                    &members,
                    receipt,
                    (Some(Next::Steps(steps)), stall),
                    now,
                );
            }
            ControlAsk::Resume => {
                self.open_stop(group, &members, receipt, (Some(Next::Resume), stall), now)
            }
            // The steps of a step, each track of the group checked as a track alone is
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md`
            // A66.16).
            ControlAsk::IdleCheck { ticks } => {
                self.open_stop(
                    group,
                    &members,
                    receipt,
                    (Some(Next::Check(ticks)), stall),
                    now,
                );
            }
        }
    }

    /// An order on a group whose hold is at `place`.
    fn judge_held(
        &mut self,
        place: usize,
        track: TrackId,
        order: ControlOrder,
        receipt: Option<Receipt>,
        now: Nanos,
    ) {
        let Some(kind) = self.holds.get(place).map(|hold| hold.kind) else {
            return;
        };
        let refused = ControlEnd::Failed(control_errors::in_progress(
            track,
            order.retry_after_ms,
            hold_word(kind).as_str(),
        ));
        match (kind, order.ask) {
            // A pause joins the hold: the same answer at the same step.
            (HoldKind::Stopping { next: None, .. }, ControlAsk::Pause) => {
                self.keep(place, receipt, refused);
            }
            // A pause during a realignment: the group stays paused there, and the step or the
            // resume that waited for it does not happen.
            (HoldKind::Stopping { at, next: Some(_) }, ControlAsk::Pause) => {
                let mut superseded = InlineVec::<Receipt, HOLD_RECEIPTS>::default();
                if let Some(hold) = self.holds.get_mut(place) {
                    superseded = core::mem::take(&mut hold.receipts);
                    hold.kind = HoldKind::Stopping { at, next: None };
                    hold.realigned_from.clear();
                }
                for kept in superseded.iter() {
                    let end = ControlEnd::FailedWith(ControlFailure::Superseded {
                        track: kept.track,
                        by: order.by,
                    });
                    self.post_end(kept, end);
                }
                self.keep(place, receipt, refused);
            }
            // A pause stops the steps at the common step of the group
            // (`006-multijoueur-par-defaut.md` A17.152).
            (HoldKind::Stepping { .. }, ControlAsk::Pause) => {
                let members = self.members_at(place);
                let mut at = TickIndex(0);
                for member in members.iter() {
                    at = at.max(self.first_unplanned(*member, now));
                }
                if let Some(hold) = self.holds.get_mut(place) {
                    hold.kind = HoldKind::Stopping { at, next: None };
                }
                self.keep(place, receipt, refused);
                for member in members.iter() {
                    self.steps_end(*member, Some(at));
                    self.stop_member(*member, Some(at), now);
                }
            }
            // A resume ends the steps: each track plays on from where it is.
            (HoldKind::Stepping { from, .. }, ControlAsk::Resume) => {
                let hold = self.end_hold(place);
                for member in hold.members.iter() {
                    if self.paused_at(*member).is_some() {
                        self.set_paused(*member, false, now);
                    }
                }
                for kept in hold.receipts.iter() {
                    let next = self.first_unplanned(kept.track, now);
                    let end = steps_end(kept, from, next, hold.realigned_from);
                    self.post_end(kept, end);
                }
                let resumed_at = self.next_of(track);
                let end = ControlEnd::Resumed {
                    resumed_at,
                    unchanged: false,
                    realigned_from: MemberSteps::default(),
                };
                self.answer(receipt, end);
            }
            // A pause during the check wins: noted, answered when the check comes back.
            (HoldKind::Checking { next, at, paused }, ControlAsk::Pause) => {
                if let Some(hold) = self.holds.get_mut(place) {
                    hold.kind = HoldKind::Checking {
                        next,
                        at,
                        paused: paused.or(Some(order.by)),
                    };
                }
                self.keep(place, receipt, refused);
            }
            _ => self.answer(receipt, refused),
        }
    }

    /// A hold opened on `group`, for `receipt`: each track stops at the common step, the
    /// greatest of the first steps the tracks have not planned (`006-multijoueur-par-defaut.md`
    /// A17.151), then `next` if a step or a resume waits. A track paused by a fault when a pause
    /// opens the hold makes it fail (A17.155 (a)); a step or a resume makes it play again,
    /// realigned.
    fn open_stop(
        &mut self,
        group: GroupId,
        members: &PerMember<TrackId>,
        receipt: Option<Receipt>,
        (next, stall_after_ms): (Option<Next>, u64),
        now: Nanos,
    ) {
        let mut at = TickIndex(0);
        let mut from = MemberSteps::default();
        let mut fault = None;
        let mut all_paused = true;
        for member in members.iter() {
            let first = self.first_unplanned(*member, now);
            at = at.max(first);
            let _ = from.push((*member, first));
            let paused = self.paused_at(*member).is_some();
            all_paused &= paused;
            if fault.is_none()
                && paused
                && let Some(held) = self.member(*member)
                && held.faulted
            {
                fault = Some((*member, first, held.fault));
            }
        }
        let kind = match (next, fault) {
            (None, Some((track, tick, fault))) => HoldKind::Failing { track, tick, fault },
            _ => HoldKind::Stopping { at, next },
        };
        let aligned = all_paused && from.iter().all(|(_, first)| *first == at);
        let mut receipts = InlineVec::default();
        if let Some(receipt) = receipt {
            let _ = receipts.push(receipt);
        }
        // Room for one hold per track, reserved when the track was added.
        self.holds.push(GroupHold {
            group,
            kind,
            members: *members,
            receipts,
            realigned_from: if next.is_some() && !aligned {
                from
            } else {
                MemberSteps::default()
            },
            stall_after_ms,
            quiet_since: None,
        });
        let stop = match kind {
            HoldKind::Failing { .. } => None,
            _ => Some(at),
        };
        for member in members.iter() {
            if let Some(held) = self.member(*member) {
                held.held = true;
            }
            self.stop_member(*member, stop, now);
        }
    }

    /// The hold at `place` moved on: a track gone out of it, and the hold ended once its tracks
    /// all reached its step.
    fn advance(&mut self, place: usize, now: Nanos) {
        self.check_members(place, now);
        let Some(hold) = self.holds.get(place) else {
            return;
        };
        let (group, kind) = (hold.group, hold.kind);
        if hold.members.is_empty() {
            self.end_hold(place);
            return;
        }
        let members = hold.members;
        let all_at = |this: &Self, step: Option<TickIndex>| {
            members.iter().all(|member| match this.paused_at(*member) {
                Some(at) => step.is_none_or(|step| step == at),
                None => false,
            })
        };
        match kind {
            HoldKind::Stopping { at, next } if all_at(self, Some(at)) => match next {
                None => {
                    let steps = self.paused_steps(place);
                    let hold = self.end_hold(place);
                    for receipt in hold.receipts.iter() {
                        let end = match receipt.ask {
                            ControlAsk::Step { .. } | ControlAsk::IdleCheck { .. } => {
                                steps_end(receipt, receipt.from, at, hold.realigned_from)
                            }
                            _ => ControlEnd::Paused {
                                paused_at: at,
                                unchanged: false,
                                group,
                                members: steps,
                            },
                        };
                        self.post_end(receipt, end);
                    }
                }
                Some(next) => self.start(place, next, at, now),
            },
            HoldKind::Stepping { from, until } if all_at(self, Some(until)) => {
                let hold = self.end_hold(place);
                for receipt in hold.receipts.iter() {
                    let end = steps_end(receipt, from, until, hold.realigned_from);
                    self.post_end(receipt, end);
                }
            }
            HoldKind::Failing { track, tick, fault } if all_at(self, None) => {
                let members = self.member_facts(&self.members_at(place), &[]);
                let hold = self.end_hold(place);
                for receipt in hold.receipts.iter() {
                    let next = self.next_of(receipt.track);
                    let end = lot_failed(receipt, (track, tick, fault), members, next);
                    self.post_end(receipt, end);
                }
            }
            _ => {}
        }
    }

    /// The group of the hold at `place`, paused at `at`, aligned: checked first if it has a
    /// check (`006-multijoueur-par-defaut.md` A17.153), else `next` at once.
    fn start(&mut self, place: usize, next: Next, at: TickIndex, now: Nanos) {
        let Some(group) = self.holds.get(place).map(|hold| hold.group) else {
            return;
        };
        let first = self
            .tracks
            .group(group)
            .filter(|found| found.check.is_some())
            .and_then(|found| found.tracks.first().copied());
        if let Some(first) = first {
            if let Some(hold) = self.holds.get_mut(place) {
                hold.kind = HoldKind::Checking {
                    next,
                    at,
                    paused: None,
                };
            }
            if let Some(member) = self.member(first) {
                member.checks = true;
            }
            return;
        }
        self.proceed(place, next, at, now);
    }

    /// The group of the hold at `place`, paused at `at` and checked, plays: its steps, to pause
    /// again at their end, or freely, the hold ended and the resume answered.
    fn proceed(&mut self, place: usize, next: Next, at: TickIndex, now: Nanos) {
        let members = self.members_at(place);
        match next {
            Next::Steps(steps) | Next::Check(steps) => {
                let idle_check = matches!(next, Next::Check(_));
                let until = TickIndex(at.0.saturating_add(steps));
                if let Some(hold) = self.holds.get_mut(place) {
                    hold.kind = HoldKind::Stepping { from: at, until };
                    for receipt in hold.receipts.iter_mut() {
                        receipt.from = at;
                        receipt.began = true;
                    }
                }
                for member in members.iter() {
                    self.set_paused(*member, false, now);
                    self.steps_end(*member, None);
                    if let Some(held) = self.member(*member) {
                        held.stop = Some(until);
                        held.idle_check = idle_check;
                    }
                }
            }
            Next::Resume => {
                let hold = self.end_hold(place);
                for member in members.iter() {
                    self.set_paused(*member, false, now);
                }
                for receipt in hold.receipts.iter() {
                    let end = ControlEnd::Resumed {
                        resumed_at: at,
                        unchanged: false,
                        realigned_from: hold.realigned_from,
                    };
                    self.post_end(receipt, end);
                }
            }
        }
    }

    /// A lot of `track`, of the hold at `place`, failed at `tick`: the hold fails, each track
    /// stopping at its first step not planned (`006-multijoueur-par-defaut.md` A17.155 (a)).
    fn fail_hold(
        &mut self,
        place: usize,
        (track, tick, fault): (TrackId, TickIndex, Option<Fault>),
        now: Nanos,
    ) {
        let Some(hold) = self.holds.get_mut(place) else {
            return;
        };
        if matches!(hold.kind, HoldKind::Failing { .. }) {
            return;
        }
        let stepping = matches!(hold.kind, HoldKind::Stepping { .. });
        hold.kind = HoldKind::Failing { track, tick, fault };
        let members = hold.members;
        for member in members.iter() {
            if stepping {
                let ended = self.first_unplanned(*member, now);
                self.steps_end(*member, Some(ended));
            }
            self.stop_member(*member, None, now);
        }
    }

    /// The tracks of the hold at `place` that left it: removed, their receipts gone with their
    /// table; out of the group, theirs failed `frame.control_group_changed` and the track
    /// stopped at its first step not planned (`006-multijoueur-par-defaut.md` A17.155 (b)).
    fn check_members(&mut self, place: usize, now: Nanos) {
        let Some(group) = self.holds.get(place).map(|hold| hold.group) else {
            return;
        };
        let mut rank = 0;
        while let Some(member) = self
            .holds
            .get(place)
            .and_then(|hold| hold.members.get(rank).copied())
        {
            let alive = self.tracks.get(member).is_some();
            if alive && self.tracks.get(member).and_then(SimTrack::group) == Some(group) {
                rank += 1;
                continue;
            }
            // A track that leaves steps of its group: they end where it stops.
            let stepping = self
                .holds
                .get(place)
                .is_some_and(|hold| matches!(hold.kind, HoldKind::Stepping { .. }));
            if alive && stepping {
                self.steps_end_planned(member);
            }
            let mut gone = InlineVec::<Receipt, HOLD_RECEIPTS>::default();
            if let Some(hold) = self.holds.get_mut(place) {
                hold.members.remove(rank);
                let mut kept = 0;
                while let Some(receipt) = hold.receipts.get(kept).copied() {
                    if receipt.track == member {
                        hold.receipts.remove(kept);
                        let _ = gone.push(receipt);
                    } else {
                        kept += 1;
                    }
                }
            }
            if alive {
                for receipt in gone.iter() {
                    let end = ControlEnd::Failed(control_errors::group_changed(member));
                    self.post_end(receipt, end);
                }
                if let Some(held) = self.member(member) {
                    held.held = false;
                    held.idle_check = false;
                }
                self.stop_member(member, None, now);
            }
        }
    }

    /// The hold at `place` taken out, its tracks let go; steps it played end where each track
    /// stops, its last lot planned home (`TrackHold::ended`).
    fn end_hold(&mut self, place: usize) -> GroupHold {
        let hold = self.holds.swap_remove(place);
        let stepping = matches!(hold.kind, HoldKind::Stepping { .. });
        for member in hold.members.iter() {
            if stepping {
                self.steps_end_planned(*member);
            }
            if let Some(held) = self.member(*member) {
                held.held = false;
                held.stop = None;
                held.idle_check = false;
            }
            self.touched.track(*member);
        }
        hold
    }

    /// `receipt` kept by the hold at `place`; a full table refuses it with `refused`.
    fn keep(&mut self, place: usize, receipt: Option<Receipt>, refused: ControlEnd) {
        let Some(receipt) = receipt else {
            return;
        };
        let full = self
            .holds
            .get_mut(place)
            .is_none_or(|hold| hold.receipts.push(receipt).is_err());
        if full {
            self.post_end(&receipt, refused);
        }
    }

    /// `track`, counted by a hold, stops at `at`, or at its first step not planned (`None`): a
    /// lot of steps in flight finishes, never cut; a track without one, a lot of service out or
    /// not, pauses there or plays up to it; a track paused before `at` plays again up to it, a
    /// fault included, a lot of no step out or not.
    fn stop_member(&mut self, track: TrackId, at: Option<TickIndex>, now: Nanos) {
        let flight = self.step_flight_end(track);
        let Some(state) = self.tracks.get(track).map(|sim| sim.state) else {
            return;
        };
        if let TrackState::Paused { at: paused } = state {
            if let Some(at) = at
                && paused < at
            {
                self.set_paused(track, false, now);
                if let Some(held) = self.member(track) {
                    held.stop = Some(at);
                    held.faulted = false;
                }
            }
            return;
        }
        if let Some(end) = flight {
            if let Some(held) = self.member(track) {
                held.stop = Some(at.unwrap_or(end));
            }
            return;
        }
        let next = self.first_unplanned(track, now);
        let stop = at.unwrap_or(next);
        let reached = next >= stop;
        if let Some(held) = self.member(track) {
            // Reached, no stop is left: the track, played again, would pause there by itself.
            held.stop = (!reached).then_some(stop);
        }
        if reached {
            self.set_paused(track, true, now);
        }
    }

    /// The steps of a `frame.step` that `track` played alone end as it enters a group: at its first
    /// step not planned, where it pauses, the call answered. Nothing for a track without any.
    pub(super) fn end_alone_steps(&mut self, track: TrackId, now: Nanos) {
        let at = self.planned_end(track);
        let Some(ended) = entry_in(&mut self.entries, track).and_then(|entry| entry.hold.take())
        else {
            return;
        };
        self.alone_holds = self.alone_holds.saturating_sub(1);
        self.steps_end(track, Some(at));
        if let Some(finish) = ended.end(at, at < ended.until) {
            self.post_finish(track, finish);
        }
        self.stop_member(track, None, now);
    }

    /// The first step `track` has not planned: the end of the plan of a lot of steps in flight;
    /// else its next step, an asleep track woken first, its slept steps counted
    /// (`006-multijoueur-par-defaut.md` A17.151): a lot of service may be out, never one of steps,
    /// while it sleeps.
    fn first_unplanned(&mut self, track: TrackId, now: Nanos) -> TickIndex {
        if let Some(sim) = self.tracks.get_mut(track)
            && matches!(sim.state, TrackState::Asleep { .. })
        {
            self.rest.wake(sim, now);
            self.touched.track(track);
        }
        self.planned_end(track)
    }

    /// `track` paused or played again at `now`, the count of the tracks awake following.
    fn set_paused(&mut self, track: TrackId, pause: bool, now: Nanos) {
        let Some(sim) = self.tracks.get_mut(track) else {
            return;
        };
        let before = sim.state;
        if pause {
            sim.pause(now);
        } else {
            sim.resume(now);
        }
        self.rest.moved(before, sim.state);
        self.touched.track(track);
        // Paused by the hold of its group: by the call of its first receipt, the null invocation
        // for a hold on a fault
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A17.161 (b)).
        if pause && !matches!(before, TrackState::Paused { .. }) {
            let by = self
                .hold_of(track)
                .and_then(|at| self.holds.get(at))
                .filter(|hold| !matches!(hold.kind, HoldKind::Failing { .. }))
                .and_then(|hold| hold.receipts.first())
                .map_or(InvocationId::NONE, |receipt| receipt.held.call());
            if let Some(entry) = entry_in(&mut self.entries, track) {
                entry.paused_by = by;
            }
        }
    }

    /// `end` posted for the call of `receipt`, given back by the next lot of no step of its
    /// track.
    fn post_end(&mut self, receipt: &Receipt, end: ControlEnd) {
        let finish = ControlFinish {
            held: receipt.held,
            end,
        };
        self.post_finish(receipt.track, finish);
    }

    /// `finish` posted in the cell of `track`, given back by its next lot of no step.
    pub(super) fn post_finish(&mut self, track: TrackId, finish: ControlFinish) {
        let Some(entry) = entry_in(&mut self.entries, track) else {
            return;
        };
        if entry.group.finishes.push(finish).is_ok() && !entry.finish_due {
            entry.finish_due = true;
            self.finishes_due += 1;
        }
    }

    /// `end` posted for `receipt`, if the call held its answer.
    fn answer(&mut self, receipt: Option<Receipt>, end: ControlEnd) {
        if let Some(receipt) = receipt {
            self.post_end(&receipt, end);
        }
    }

    /// The control that holds `track`, as the board of the state keeps it
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    /// (e)): the steps of a track alone, or the hold of its group, the step it pauses or stops at,
    /// and the answers held for the calls the track received. One test of a field and of the length
    /// of a list without a control.
    pub(crate) fn track_hold(&self, track: TrackId) -> TrackHold {
        let entry = self.entry(track);
        let ended = entry
            .and_then(|entry| entry.steps_ended_at)
            .map(|tick| tick.0);
        if let Some(stepping) = entry.and_then(|entry| entry.hold) {
            return TrackHold {
                kind: if stepping.check {
                    HoldWord::IdleChecking
                } else {
                    HoldWord::Stepping
                },
                until: Some(stepping.until.0),
                since: Some(stepping.began_at().0),
                ended,
                receipts: u32::from(stepping.holds_answer()),
            };
        }
        let free = TrackHold {
            ended,
            ..TrackHold::FREE
        };
        if self.holds.is_empty() {
            return free;
        }
        let Some(hold) = self.hold_of(track).and_then(|place| self.holds.get(place)) else {
            return free;
        };
        let kind = hold_word(hold.kind);
        let (until, since) = match hold.kind {
            HoldKind::Stopping { at, .. } | HoldKind::Checking { at, .. } => (at, None),
            HoldKind::Stepping { from, until } => (until, Some(from.0)),
            HoldKind::Failing { tick, .. } => (tick, None),
        };
        let receipts = hold
            .receipts
            .iter()
            .filter(|receipt| receipt.track == track)
            .count();
        TrackHold {
            kind,
            until: Some(until.0),
            since,
            ended,
            receipts: t3dd_base::saturated_u32(receipts),
        }
    }

    /// The place of the hold that counts `track`.
    fn hold_of(&self, track: TrackId) -> Option<usize> {
        self.holds
            .iter()
            .position(|hold| hold.members.contains(&track))
    }

    /// The place of the hold that counts `track` and checks its group.
    fn checking(&self, track: TrackId) -> Option<usize> {
        self.holds.iter().position(|hold| {
            matches!(hold.kind, HoldKind::Checking { .. }) && hold.members.contains(&track)
        })
    }

    /// The tracks of `group` in the table.
    fn members_of(&self, group: GroupId) -> PerMember<TrackId> {
        let mut members = PerMember::default();
        if let Some(found) = self.tracks.group(group) {
            for track in found.tracks.iter() {
                if self.tracks.get(*track).is_some() {
                    let _ = members.push(*track);
                }
            }
        }
        members
    }

    /// The tracks the hold at `place` counts.
    fn members_at(&self, place: usize) -> PerMember<TrackId> {
        self.holds
            .get(place)
            .map(|hold| hold.members)
            .unwrap_or_default()
    }

    /// The step each track of the hold at `place` is paused at.
    fn paused_steps(&self, place: usize) -> MemberSteps {
        let mut steps = MemberSteps::default();
        for member in self.members_at(place).iter() {
            if let Some(at) = self.paused_at(*member) {
                let _ = steps.push((*member, at));
            }
        }
        steps
    }

    /// The step `track` is paused at.
    fn paused_at(&self, track: TrackId) -> Option<TickIndex> {
        match self.tracks.get(track)?.state {
            TrackState::Paused { at } => Some(at),
            _ => None,
        }
    }

    /// The step `track` plays next, or is paused at.
    fn next_of(&self, track: TrackId) -> TickIndex {
        self.tracks
            .get(track)
            .map_or(TickIndex(0), |sim| match sim.state {
                TrackState::Paused { at } => at,
                _ => sim.clock.next_tick(),
            })
    }

    /// The first step `track` has not planned, read without waking it: the end of its lot of
    /// steps in flight, or the step it is paused at, or its next step.
    pub(crate) fn planned_end(&self, track: TrackId) -> TickIndex {
        self.step_flight_end(track)
            .unwrap_or_else(|| self.next_of(track))
    }

    /// The end of the plan of the lot of steps of `track` in flight; none for a lot of service,
    /// which plans no step: the track pauses, plays again or wakes while it is out.
    fn step_flight_end(&self, track: TrackId) -> Option<TickIndex> {
        let flight = self.entry(track)?.flight.as_ref()?;
        (flight.kind == LotKind::Step).then(|| flight.plan.end())
    }

    /// The steps of a control `track` played end at its first step not planned
    /// (`planned_end`), kept for the board (`TrackHold::ended`).
    fn steps_end_planned(&mut self, track: TrackId) {
        let at = self.planned_end(track);
        self.steps_end(track, Some(at));
    }

    /// The steps of a control `track` played end at `at`, its next step then, kept for the
    /// board (`TrackHold::ended`); none: other steps begin.
    fn steps_end(&mut self, track: TrackId, at: Option<TickIndex>) {
        if let Some(entry) = entry_in(&mut self.entries, track) {
            entry.steps_ended_at = at;
        }
    }

    /// What a hold asks of `track`.
    fn member(&mut self, track: TrackId) -> Option<&mut MemberHold> {
        entry_in(&mut self.entries, track).map(|entry| &mut entry.group)
    }
}

/// The end of the steps `receipt` asked, played from `from` up to `next`: those of a
/// `frame.idle.check` say the steps checked, its notes added by node 1 from the cell of the
/// track that received it; those of a `frame.step`, the steps played. Cut short when fewer than
/// asked: a pause or a resume that comes once the last step is planned cuts none.
fn steps_end(
    receipt: &Receipt,
    from: TickIndex,
    next: TickIndex,
    realigned_from: MemberSteps,
) -> ControlEnd {
    let played = next.0.saturating_sub(from.0);
    match receipt.ask {
        ControlAsk::IdleCheck { ticks } => ControlEnd::IdleChecked {
            ticks_played: played,
            cut_short: played < ticks,
        },
        ControlAsk::Step { steps } => stepped(from, next, played < steps, realigned_from),
        ControlAsk::Pause | ControlAsk::Resume => stepped(from, next, false, realigned_from),
    }
}

/// The steps a `frame.step` or a `frame.idle.check` of `receipt` played up to `next`, once they
/// began; none for a pause or a resume, or before its steps began.
fn steps_of(receipt: &Receipt, next: TickIndex) -> Option<u64> {
    match receipt.ask {
        ControlAsk::Step { .. } | ControlAsk::IdleCheck { .. } => Some(if receipt.began {
            next.0.saturating_sub(receipt.from.0)
        } else {
            0
        }),
        ControlAsk::Pause | ControlAsk::Resume => None,
    }
}

/// The end of `receipt` when a lot of `track` failed at `tick` on `fault`, each track of the
/// group as `members` says it, the steps it played counted up to `next`.
fn lot_failed(
    receipt: &Receipt,
    (track, tick, fault): (TrackId, TickIndex, Option<Fault>),
    members: MemberFacts,
    next: TickIndex,
) -> ControlEnd {
    ControlEnd::FailedWith(ControlFailure::LotFailed {
        track,
        tick,
        fault,
        members,
        steps_played: steps_of(receipt, next),
    })
}

/// The word of `frame.status` of a hold of its kind: what a call refused for it says.
fn hold_word(kind: HoldKind) -> HoldWord {
    match kind {
        HoldKind::Stopping { .. } => HoldWord::GroupStopping,
        HoldKind::Stepping { .. } => HoldWord::GroupStepping,
        HoldKind::Checking { .. } => HoldWord::GroupChecking,
        HoldKind::Failing { .. } => HoldWord::GroupFailing,
    }
}
