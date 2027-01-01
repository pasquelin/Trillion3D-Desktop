//! The bursts: a track that went back plays its steps again (`crate::resim`) in lots of their own,
//! ahead of every lot of steps and of service of the track, in the band `Urgent`. A burst longer than
//! its budget leaves in several lots, one per cycle. Its last step leaves alone, the one that
//! publishes.
//!
//! Cost: nothing for a track that plays no step again but the test of an empty field per cycle. No
//! allocation once the graph is installed.

use t3dd_base::{NS_PER_US, Nanos, PERMILLE, TickIndex, TrackId};
use t3dd_command::InvocationId;
use t3dd_ecs::World;
use t3dd_ecs::rollback::RollbackScope;
use t3dd_tasks::{Band, BoundGraph, GraphSlot, RunOutcome, Scheduler};

use super::{
    Flight, FrameConductor, LotKind, count_change, count_folded, drop_graph_apart, entry_in,
    fault_code, retry_at, some_duration, step_systems_installed, steps_played, track_lot,
};
use crate::clock::LotPlan;
use crate::commands::{
    ControlEnd, ControlFailure, ControlFinish, Fault, MemberFact, StepSystems, alone,
};
use crate::conductor::port::Returned;
use crate::conductor::{CycleReport, TrackLot, errors as loop_errors};
use crate::history::StepHistory;
use crate::resim::{Again, PlayedAgain, ReplayGraphs, Rewind, budget_permille, replay_slot};
use crate::step::errors;
use crate::track::{FrameError, TrackState};

/// The steps a track plays again.
pub(super) struct Burst {
    graph: GraphSlot,
    asked: Again,
    /// The next step to play again.
    next: TickIndex,
    /// The time a lot of the burst takes at most.
    budget_ns: u64,
    /// The steps its next lot plays at most.
    steps: u32,
    /// The lots that left before the last step.
    lots: u32,
    /// When it began.
    began: Nanos,
    /// The history of the track, set apart: it holds the steps as they were first played.
    history: Option<StepHistory>,
}

/// The places of the graphs that play the steps of a track again, one per scope: a track that
/// changes its scope finds the graph of each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReplaySlots([Option<GraphSlot>; Self::LEN]);

impl ReplaySlots {
    /// Fixed (structure): one place per scope.
    pub(super) const LEN: usize = 2;

    /// The rank of `scope`.
    const fn rank(scope: RollbackScope) -> usize {
        match scope {
            RollbackScope::All => 0,
            RollbackScope::Marked => 1,
        }
    }

    /// The place of the graph of `scope`, once it was installed.
    fn of(&self, scope: RollbackScope) -> Option<GraphSlot> {
        self.0[Self::rank(scope)]
    }

    /// Those taken.
    pub(super) fn all(self) -> impl Iterator<Item = GraphSlot> {
        self.0.into_iter().flatten()
    }
}

/// Installs `graph` in `place`, a slot reserved the first time. Rare.
fn place_replay(
    scheduler: &Scheduler,
    place: &mut Option<GraphSlot>,
    graph: BoundGraph,
) -> Result<GraphSlot, FrameError> {
    let slot = match *place {
        Some(slot) => slot,
        None => {
            let slot = scheduler
                .reserve_graph_slot()
                .map_err(|error| loop_errors::graph(&error))?;
            *place = Some(slot);
            slot
        }
    };
    scheduler
        .install_graph(slot, graph)
        .map_err(|refused| loop_errors::graph(&refused.error))?;
    Ok(slot)
}

impl FrameConductor {
    /// The turn `again` a call left in a lot of `track`, back home: its graph installed if it was
    /// bound for it, its burst leaves from the next launch. Rare.
    #[cold]
    pub(super) fn begin_burst(&mut self, scheduler: &Scheduler, track: TrackId, again: Again) {
        let now = self.last_now;
        let installed = self.install_replay(scheduler, track);
        let (Some(sim), Some(entry)) = (
            self.tracks.get_mut(track),
            entry_in(&mut self.entries, track),
        ) else {
            return;
        };
        if matches!(sim.state, TrackState::Asleep { .. }) {
            self.rest.wake(sim, now);
        }
        let step_ns = sim.clock.step().duration_ns;
        let first = TickIndex(again.from.0.saturating_add(1));
        entry.ring.go_back(again.before, first);
        let Some(lot) = track_lot(&mut entry.carrier) else {
            return;
        };
        let budget_ns = u64::from(budget_permille(&lot.world))
            .saturating_mul(step_ns)
            .checked_div(PERMILLE)
            .unwrap_or(step_ns);
        let steps = lot
            .control
            .rewind
            .as_deref_mut()
            .map_or(u32::MAX, |rewind| rewind.steps_in(budget_ns));
        let history = lot.history.take();
        let graph = installed.as_ref().ok().copied().flatten();
        entry.burst = Some(Burst {
            graph: graph.unwrap_or(entry.slots.step),
            asked: again,
            next: first,
            budget_ns,
            steps,
            lots: 0,
            began: now,
            history,
        });
        self.touched.track(track);
        if graph.is_none() {
            // No graph plays the steps again: the track stays where its world went back to, paused.
            self.end_burst(track, Some(None));
        }
    }

    /// The graph a call bound in the cell of `track`, installed in the place of the track for it, and
    /// that place; the place alone when none was bound.
    fn install_replay(
        &mut self,
        scheduler: &Scheduler,
        track: TrackId,
    ) -> Result<Option<GraphSlot>, FrameError> {
        let Some(entry) = entry_in(&mut self.entries, track) else {
            return Ok(None);
        };
        let Some(lot) = track_lot(&mut entry.carrier) else {
            return Ok(None);
        };
        let Some(scope) = lot.control.rewind.as_deref().map(Rewind::scope) else {
            return Ok(None);
        };
        let Some(graph) = lot.control.replay_graph.take() else {
            return Ok(entry.slots.replay.of(scope));
        };
        let place = &mut entry.slots.replay.0[ReplaySlots::rank(scope)];
        let installed = place_replay(scheduler, place, graph);
        match &installed {
            Ok(slot) => {
                step_systems_installed(scheduler, &mut lot.world, replay_slot(scope), *slot);
            }
            Err(error) => {
                ReplayGraphs::forget(&mut lot.world);
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the graph that plays the steps of the track {} again was refused ({}): it plays none again until its next graph of steps",
                    track.to_raw(),
                    error.code.as_str()
                );
            }
        }
        installed.map(Some)
    }

    /// The graph a call bound in the cell of `track` is installed, off any burst.
    #[cold]
    pub(super) fn follow_replay(&mut self, scheduler: &Scheduler, track: TrackId) {
        // A refusal is said there: the next call that plays steps again says it has no graph.
        let _installed = self.install_replay(scheduler, track);
    }

    /// The next lot of the burst of `track`, its lot at home: whether the track has one, which then
    /// leaves before any other lot of the track.
    pub(super) fn launch_burst(
        &mut self,
        track: TrackId,
        now: Nanos,
        report: &mut CycleReport,
    ) -> bool {
        let period = self.target_period;
        let (Some(sim), Some(entry)) = (
            self.tracks.get_mut(track),
            entry_in(&mut self.entries, track),
        ) else {
            return false;
        };
        let Some(burst) = entry.burst.as_mut() else {
            return false;
        };
        if entry.retry_at.is_some_and(|retry| retry.holds(now)) {
            return true;
        }
        let Some(mut carrier) = entry.carrier.take() else {
            return true;
        };
        let Some(lot) = carrier.as_any_mut().downcast_mut::<TrackLot>() else {
            entry.carrier = Some(carrier);
            return true;
        };
        let last = burst.next >= burst.asked.last;
        let ticks = if last {
            1
        } else {
            let left = burst.asked.last.0.saturating_sub(burst.next.0);
            burst.steps.min(t3dd_base::saturated_u32_of(left))
        };
        // Only the last step publishes; while a view is late, or without a place, the next step
        // the track plays says it all.
        let slot = if last && !entry.ring.views_wait() {
            let taken = entry.ring.take_for_steps(burst.next);
            taken.map(|slot| slot.anchored(sim.clock.real_pace()))
        } else {
            None
        };
        lot.prepare(LotKind::Step, true);
        lot.reserves.follow_ring(&mut entry.ring);
        lot.plan = LotPlan {
            ticks,
            ..LotPlan::none(burst.next, sim.clock.anchor(), sim.clock.step())
        };
        let plan = lot.plan;
        lot.slot = slot;
        if let Some(slot) = lot.slot.as_mut() {
            lot.reserves.make_missing(slot);
            if slot.ticks() > 0 {
                slot.reserve_steps(1);
                lot.reserves.make_ready(slot, 1);
            }
            let through = entry
                .through
                .unwrap_or(crate::publish::PublishCursor::NEVER);
            lot.add_resume(through);
            if entry.ring.joins_ahead(plan.end()) {
                entry.ring.ready_joins(plan.end(), &mut lot.reserves);
            }
        }
        let over_half = lot.returns.over_half();
        match self.attached.run_graph_owned(
            burst.graph,
            Band::Urgent,
            entry.version_base,
            carrier,
            self.port_id,
        ) {
            Ok(_) => {
                burst.lots = burst.lots.saturating_add(u32::from(!last));
                entry.flight = Some(Flight {
                    kind: LotKind::Step,
                    plan,
                });
                entry.left_over_half = over_half;
                count_change(&mut self.returns_over_half, over_half, false);
                count_change(&mut self.out_over_half, false, over_half);
                entry.retry_at = None;
                self.in_flight += 1;
                self.port_flight += 1;
                report.launched += 1;
            }
            Err(refused) => {
                entry.refused[LotKind::Step.rank()] += 1;
                self.status.run_refused[LotKind::Step.rank()] += 1;
                let mut input = refused.input;
                if let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() {
                    let _resume = lot.take_publish_from(false);
                    if let Some(slot) = lot.slot.take() {
                        entry.ring.publish(slot, &self.news_only);
                    }
                }
                entry.carrier = Some(input);
                let step = some_duration(sim.clock.step().duration_ns);
                entry.retry_at = Some(retry_at(now, step, period));
            }
        }
        count_folded(
            entry,
            &self.ring_stages,
            &mut self.stages,
            &mut self.touched,
        );
        true
    }

    /// A lot of the burst of `track` came back: the next one may leave, or the burst ends. `Err` with
    /// the lot of a track that plays no step again.
    pub(super) fn burst_back(
        &mut self,
        track: TrackId,
        mut back: Returned,
    ) -> Result<(), Returned> {
        let Some(entry) = entry_in(&mut self.entries, track) else {
            return Err(back);
        };
        let Some(burst) = entry.burst.as_mut() else {
            return Err(back);
        };
        let Some(lot) = back.input.as_any_mut().downcast_mut::<TrackLot>() else {
            return Err(back);
        };
        let Some(flight) = entry.flight.take() else {
            return Err(back);
        };
        let failed = !matches!(back.outcome, RunOutcome::Done);
        let fault = fault_code(&back.outcome);
        let played = steps_played(&flight.plan, &back.report, back.outcome);
        burst.next = TickIndex(burst.next.0.saturating_add(u64::from(played)));
        if let Some(rewind) = lot.control.rewind.as_deref_mut() {
            burst.steps = rewind.steps_in(burst.budget_ns);
        }
        count_change(&mut self.out_over_half, entry.left_over_half, false);
        count_change(&mut self.returns_over_half, false, lot.returns.over_half());
        entry.version_base = back.report.version_base_end;
        if let Some(mut slot) = lot.slot.take() {
            if failed {
                // The next graph of the steps goes on from where it was.
                let _resume = slot.take_back_resume();
            }
            if let Some(through) = slot.publication().through() {
                entry.through = Some(through);
            }
            entry.changed_until = Some(self.last_now);
            entry.ring.publish(slot, &self.news_only);
        }
        let done = failed || burst.next > burst.asked.last;
        entry.carrier = Some(back.input);
        count_folded(
            entry,
            &self.ring_stages,
            &mut self.stages,
            &mut self.touched,
        );
        self.touched.track(track);
        if failed {
            self.status.stage_failed[LotKind::Step.rank()] += 1;
        }
        if done {
            self.end_burst(track, failed.then(|| fault.map(Fault::Lot)));
        }
        Ok(())
    }

    /// The burst of `track` ends, its lot at home: by the fault of a lot or for want of a graph
    /// (`fault`), the track then paused at the step it reached. Its call is answered by its next lot
    /// of no step.
    fn end_burst(&mut self, track: TrackId, fault: Option<Option<Fault>>) {
        let now = self.last_now;
        let (Some(sim), Some(entry)) = (
            self.tracks.get_mut(track),
            entry_in(&mut self.entries, track),
        ) else {
            return;
        };
        let Some(burst) = entry.burst.take() else {
            return;
        };
        let Some(lot) = track_lot(&mut entry.carrier) else {
            return;
        };
        lot.history = burst.history;
        let reached = TickIndex(burst.next.0.saturating_sub(1));
        let failed = fault.is_some();
        let start = lot.control.rewind.as_deref_mut().and_then(|rewind| {
            rewind.note_played_again(reached);
            rewind.start_of(burst.next)
        });
        let played = PlayedAgain {
            track,
            from: burst.asked.from,
            to: reached,
            duration_us: now.0.saturating_sub(burst.began.0) / NS_PER_US,
        };
        ReplayGraphs::note(&mut lot.world, played, burst.lots > 1);
        if failed && let Some(journal) = lot.boundary.journal.as_deref_mut() {
            journal.stop_at(reached, TickIndex(burst.asked.before.0.saturating_sub(1)));
        }
        let before = sim.state;
        if failed {
            sim.pause(now);
            entry.paused_by = InvocationId::NONE;
        }
        if failed || burst.asked.branch {
            sim.go_back(burst.next, start, now);
        }
        lot.boundary.planned_up_to(track, sim.clock.next_tick());
        self.rest.moved(before, sim.state);
        let end = match fault {
            None => ControlEnd::PlayedAgain(played),
            Some(fault) => ControlEnd::FailedWith(ControlFailure::LotFailed {
                track,
                tick: burst.next,
                fault,
                members: alone(MemberFact {
                    track,
                    paused_at: burst.next,
                    waited: None,
                }),
                steps_played: Some(reached.0.saturating_sub(burst.asked.from.0)),
            }),
        };
        self.post_finish(
            track,
            ControlFinish {
                held: burst.asked.held,
                end,
            },
        );
    }
}

/// The graphs that play the steps of a track again leave their `places`, let go apart: its graph of
/// steps changes, or is given back. Two tests for a track without one.
pub(super) fn let_replay_go(scheduler: &Scheduler, places: &ReplaySlots, world: &mut World) {
    let mut forgotten = false;
    for slot in places.all() {
        if !core::mem::replace(&mut forgotten, true) {
            ReplayGraphs::forget(world);
            StepSystems::forget_replay(world);
        }
        // Busy an instant at most, no lot of the track being out: the next installation empties it
        // then.
        if let Ok(Some(graph)) = scheduler.clear_graph(slot) {
            drop_graph_apart(scheduler, graph);
        }
    }
}
