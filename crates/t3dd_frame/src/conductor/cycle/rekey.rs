//! The exchange of the types of a track between two of its lots
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A40.4 (d)): the graphs of the track leave their slots, the lot of rekey gives its world the new
//! keys on a worker of the frame, and the graphs built for them take the slots before any step. The
//! track counts as out meanwhile: no step, no service and no loan of it, and its steps late are
//! caught up under `frame.sim.max_backlog_ticks`. A conductor whose tracks exchange nothing pays
//! one comparison per cycle.

use super::*;
use crate::service::{RekeyLoad, graphs_not_built};

impl FrameConductor {
    /// A lot of service of `track` came back with `lot`. New keys prepared: the track leaves its
    /// graphs for the lot of rekey, from `now`. Otherwise, a reload its world waits for is told to
    /// the facade, once; a facade that builds no graph refuses it, and the outcome says it.
    pub(super) fn follow_types(
        services: &mut dyn ServiceSource,
        (sim, entry): (&SimTrack, &mut TrackEntry),
        lot: &mut TrackLot,
        rekeying: &mut u32,
        now: Nanos,
    ) {
        if lot.service.rekey.is_some() {
            StepSystems::emptied(&mut lot.world);
            lot.wait_retry = false;
            lot.types_told = false;
            entry.retry_at = None;
            entry.flight = Some(Flight {
                kind: LotKind::Service,
                plan: lot.plan,
            });
            entry.left_over_half = false;
            entry.rekey_since = Some(now);
            *rekeying += 1;
            return;
        }
        let waits = lot.world.types_waiting();
        if waits == lot.types_told {
            return;
        }
        lot.types_told = waits;
        if waits && !services.types_wait(lot.track()) {
            lot.types_told = false;
            // The world waits: the outcome has its call.
            let _ = lot.world.types_reloaded(Err(graphs_not_built()));
            tell_soon(sim, lot);
        }
    }

    /// The bundle of a lot of service back, unless the lot prepared new keys: it then goes back
    /// with the graphs of those keys, once they are installed.
    pub(super) fn keep_for_exchange(
        &mut self,
        track: TrackId,
        bundle: ServiceBundle,
    ) -> Option<ServiceBundle> {
        if self.rekeying == 0 {
            return Some(bundle);
        }
        let Some(load) = entry_in(&mut self.entries, track)
            .and_then(|entry| track_lot(&mut entry.carrier))
            .and_then(|lot| lot.service.rekey.as_deref_mut())
        else {
            return Some(bundle);
        };
        load.bundle = Some(bundle);
        None
    }

    /// The loop stops with exchanges not done: what the facade lent each of them goes back — the
    /// modules of the main track, which stop in its world. No lot is out.
    pub(super) fn give_exchanges_back(&mut self, services: &mut dyn ServiceSource) {
        if self.rekeying == 0 {
            return;
        }
        for entry in self.entries.iter_mut().flatten() {
            let bundle = track_lot(&mut entry.carrier)
                .and_then(|lot| lot.service.rekey.as_deref_mut())
                .and_then(|load| load.bundle.take());
            if let Some(bundle) = bundle {
                services.give_back(bundle);
            }
        }
    }

    /// For each track that exchanges its types, its lot home: its slots emptied, then the lot of
    /// rekey launched once no worker holds a graph before. One comparison when none does.
    pub(super) fn launch_rekeys(
        &mut self,
        scheduler: &Scheduler,
        now: Nanos,
        report: &mut CycleReport,
    ) {
        if self.rekeying == 0 {
            return;
        }
        let mut place = 0;
        while let Some(track) = next_track(&mut place, self.entries.len()) {
            self.launch_rekey(scheduler, track, now, report);
        }
    }

    /// The lot of rekey of `track`, if it exchanges its types. While a worker holds a graph before,
    /// it is looked at by each cycle, and by one at the retry at the latest; once a lot of rekey
    /// was refused, at the retry only.
    fn launch_rekey(
        &mut self,
        scheduler: &Scheduler,
        track: TrackId,
        now: Nanos,
        report: &mut CycleReport,
    ) {
        let period = self.target_period;
        let port_room = self.port.capacity();
        let (Some(sim), Some(entry)) = (
            self.tracks.get(track),
            entry_in(&mut self.entries, track)
                .filter(|entry| entry.rekey_since.is_some() && entry.carrier.is_some()),
        ) else {
            return;
        };
        let Some(load) =
            track_lot(&mut entry.carrier).and_then(|lot| lot.service.rekey.as_deref_mut())
        else {
            return;
        };
        if load.lot.is_none() && entry.retry_at.is_some_and(|retry| retry.holds(now)) {
            return;
        }
        // Until the lot leaves, it is tried again at this instant at the latest.
        let step = some_duration(sim.clock.step().duration_ns);
        entry.retry_at = Some(retry_at(now, step, period));
        if self.port_flight >= port_room {
            return;
        }
        let kept = entry.step_kept.take().map(|(graph, _)| graph);
        let Some(lot) = track_lot(&mut entry.carrier) else {
            return;
        };
        let Some(load) = lot.service.rekey.as_deref_mut() else {
            return;
        };
        load.old.extend(kept);
        if !take_slots(scheduler, &entry.slots, load) {
            return;
        }
        load.out = true;
        lot.prepare(LotKind::Service, true);
        let over_half = lot.returns.over_half();
        let Some(carrier) = entry.carrier.take() else {
            return;
        };
        self.touched.track(track);
        match self.attached.run_graph_owned(
            entry.slots.service,
            Band::Frame,
            entry.version_base,
            carrier,
            self.port_id,
        ) {
            Ok(_) => {
                count_change(&mut self.returns_over_half, over_half, false);
                entry.lots[LotKind::Service.rank()] += 1;
                self.in_flight += 1;
                self.port_flight += 1;
                report.launched += 1;
            }
            Err(refused) => {
                entry.refused[LotKind::Service.rank()] += 1;
                self.status.run_refused[LotKind::Service.rank()] += 1;
                entry.carrier = Some(refused.input);
                if let Some(load) =
                    track_lot(&mut entry.carrier).and_then(|lot| lot.service.rekey.as_deref_mut())
                {
                    load.out = false;
                }
            }
        }
    }

    /// The lot of rekey of `track` came back: the graphs of the new keys take the slots of the
    /// track, its graph of steps last, before any lot of it leaves; the facade takes back what it
    /// lent. Not done, failed — counted —, or a slot refused an instant: the track stays out, and
    /// the lot goes again at the retry.
    pub(super) fn rekey_back(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        track: TrackId,
        mut back: Returned,
    ) {
        let now = self.last_now;
        let (Some(sim), Some(entry), Some(lot)) = (
            self.tracks.get_mut(track),
            entry_in(&mut self.entries, track),
            back.input.as_any_mut().downcast_mut::<TrackLot>(),
        ) else {
            return;
        };
        if matches!(back.outcome, RunOutcome::Failed { .. }) {
            self.status.stage_failed[LotKind::Service.rank()] += 1;
            entry.failed[LotKind::Service.rank()] += 1;
        }
        entry.version_base = back.report.version_base_end;
        self.touched.track(track);
        count_change(&mut self.returns_over_half, false, lot.returns.over_half());
        let Some(mut load) = lot.service.rekey.take() else {
            return;
        };
        load.out = false;
        if !load.is_done() || !place_graphs(scheduler, entry, &mut load) {
            lot.service.rekey = Some(load);
            entry.carrier = Some(back.input);
            return;
        }
        entry.retry_at = None;
        // Its slot of steps is empty until the graph below takes it: refused, it is kept and the
        // track paused, as for a mode of authority.
        entry.step_retired = true;
        let mut unplaced = None;
        if let Some(step) = load.bound_step.take() {
            let nodes = step.node_count();
            let refused = Self::install_step(
                scheduler,
                track,
                (sim, entry),
                step,
                false,
                (&mut self.status, &mut self.rest, now),
                &mut lot.world,
            );
            if let Some(refused) = refused {
                unplaced = entry.step_refusal().map(Fault::Graph);
                if let Some(bundle) = load.bundle.as_mut() {
                    bundle.step_graph_refused = Some(refused);
                }
            } else {
                // Its publication goes on from the last version published: the entities and their
                // versions did not move.
                if entry.resume.is_none() && !lot.resume_waits() {
                    entry.resume = entry.through;
                }
                lot.reserve_writers(nodes);
                services.step_graph_installed(track);
            }
        }
        if entry.step_retired {
            lot.wait_retry = true;
            let step = some_duration(sim.clock.step().duration_ns);
            entry.retry_at = Some(retry_at(now, step, self.target_period));
        }
        if unplaced.is_some() && entry.hold.is_some() {
            control_alone(
                (sim, entry),
                &mut lot.control,
                (None, true, unplaced),
                (track, now),
                (&mut self.finishes_due, &mut self.alone_holds),
            );
        }
        if !matches!(sim.state, TrackState::Paused { .. }) && StepSystems::came_in(&lot.world) {
            self.rest.wake(sim, now);
            if wakes_with_images(&sim.clock) {
                entry.images_wanted = ImagesWanted::Each;
            }
        }
        tell_soon(sim, lot);
        entry.flight = None;
        entry.carrier = Some(back.input);
        self.rekeying = self.rekeying.saturating_sub(1);
        let pause = entry
            .rekey_since
            .take()
            .map_or(0, |since| now.0.saturating_sub(since.0));
        let events = &mut self.status.events;
        events.rekeys += 1;
        events.rekey_pause_ns_max = events.rekey_pause_ns_max.max(pause);
        if let Some(bundle) = load.bundle.take() {
            services.give_back(bundle);
        }
        if let Err(refused) = drop_apart(scheduler, load) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "what a reload of the types no longer needs was freed on the conductor: the background refused it ({})",
                refused.code().as_str()
            );
        }
        if unplaced.is_some() {
            self.group_service_back(track, None, (true, unplaced), now);
        }
    }
}

/// An outcome the world keeps for `world.types_reloaded`: told by the next step of a track awake,
/// else by a lot of service, asked here.
fn tell_soon(sim: &SimTrack, lot: &mut TrackLot) {
    if sim.state != TrackState::Awake {
        lot.wants_service = true;
    }
}

/// Takes the graphs of the track out of `slots` into `load`, and puts the graph of the lot of rekey
/// in the slot of service once no worker holds them any more: whether the lot may leave. A slot
/// already empty gives nothing; done once, the graph stays for a lot made again.
fn take_slots(scheduler: &Scheduler, slots: &TrackSlots, load: &mut RekeyLoad) -> bool {
    if load.lot.is_none() {
        return true;
    }
    for slot in slots.all() {
        match scheduler.clear_graph(slot) {
            Ok(graph) => load.old.extend(graph),
            // A worker still ends its last run, or the list of the graphs retired is full.
            Err(_) => return false,
        }
    }
    if !load.old.iter().all(BoundGraph::is_sole_holder) {
        return false;
    }
    let Some(lot) = load.lot.take() else {
        return true;
    };
    match scheduler.install_graph(slots.service, lot) {
        Ok(()) => true,
        Err(refused) => {
            load.lot = Some(refused.graph);
            false
        }
    }
}

/// Installs the other graphs of the track, then its graph of service, at the new keys: whether each
/// slot took its own. A slot that refuses keeps its graph in `load` for the next try.
fn place_graphs(scheduler: &Scheduler, entry: &mut TrackEntry, load: &mut RekeyLoad) -> bool {
    while let Some(graph) = load.bound_more.pop() {
        // The last of the list is that of the last slot not filled yet.
        let Some(&slot) = entry.slots.more.get(load.bound_more.len()) else {
            continue;
        };
        if let Err(refused) = scheduler.install_graph(slot, graph) {
            load.bound_more.push(refused.graph);
            return false;
        }
    }
    let Some(ServiceGraph { graph, main, trim }) = load.bound_service.take() else {
        return false;
    };
    match scheduler.install_graph(entry.slots.service, graph) {
        Ok(()) => {
            entry.main_service = main;
            entry.trim_nodes = trim;
            true
        }
        Err(refused) => {
            load.bound_service = Some(ServiceGraph {
                graph: refused.graph,
                main,
                trim,
            });
            false
        }
    }
}
