//! The nodes of the graph of service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8), each
//! exclusive: it receives the lot of its track, in `&mut`, while no other node runs.

use core::any::{Any, TypeId};
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::HasErrorCode;
use t3dd_base::{MonotonicClock, NanoDuration, Nanos, TickIndex, TrackId};
use t3dd_collections::InlineVec;
use t3dd_command::{
    LENT_TRACKS_MOST, LendRefusal, LentReads, LentWorlds, Registry, WorldAccess, WorldRead,
};
use t3dd_ecs::{RoomToFree, World};
use t3dd_settings::PublishTarget;
use t3dd_settings::commands::{PendingCommonReload, PendingReload, SettingsService};
use t3dd_tasks::{BoundGraph, ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use super::birth::{CompiledTrackGraphs, clear_costs, give_birth, give_costs};
use super::template::ServiceBindRefused;
use crate::conductor::{
    COMPLETION_PORT, ClockReload, LotBudget, MainServiceLoad, ServiceDemand, ServiceDue,
    ServiceLoad, TrackLot,
};
use crate::history::{FRAME_HISTORY, HistoryWaits};
use crate::publish::{GoneLanes, KeptLanes, PublishFeed, PublishReserves, TrimBytes};
use crate::ring::{FrameRing, FrameSlot, JoinRoom};
use crate::settings::{FrameServiceSettings, FrameTracksSettings, read_copy, trim_keep_permille};
use crate::step::{
    CLOCK_RELOADS, ClockWaits, StepBindRefused, Waiting, give_ends, lot_of, play_calls,
};
use crate::track::GROUP_TRACKS;

/// Node S1, the intake of the settings service: the lot begins and its budget is read, the
/// entries the facade gave (new facts) are pushed, the buffers the tracks and the stages
/// applied go back to the service (the main track's own list, those the conductor exchanged at
/// launch, and those the route kept for a target gone), the entries waiting are applied, then
/// the saves of the files of the player that are due start, by the source of the saves
/// (`start_due_saves`): a save started is no longer due, so a write of
/// the source `user` never launches a lot of service at each cycle. Adds to the progress of the
/// lot the answers of the entries it applied, the buffers it gave back and the saves it started.
pub(crate) struct SettingsIntake {
    pub(crate) commands: Arc<Registry>,
    pub(crate) clock: MonotonicClock,
}

impl ExclusiveTask for SettingsIntake {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let step_ns = lot.plan.step.duration_ns;
        let TrackLot {
            returns,
            world,
            boundary,
            service: served,
            ..
        } = lot;
        let ServiceLoad { main, progress, .. } = served;
        let Some(load) = main.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let MainServiceLoad {
            settings,
            route,
            returned,
            saves,
            reloaded,
            entries,
            entries_spare,
            budget,
            counts,
            budget_step_ns,
            ..
        } = load;
        let Some(service) = settings.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        // The instant the lot began, read only for the settings service: a lot without it reads
        // no clock.
        let now = self.clock.now();
        // The budget is read again in the copies only after a version was applied to them, or
        // for another nominal step: a lot where nothing changed
        // takes no borrow for it.
        let mut duration = budget.duration;
        if boundary.take_budget_moved() || *budget_step_ns != step_ns {
            duration = lot_budget(world, step_ns);
            *budget_step_ns = step_ns;
            counts.budget_reads = counts.budget_reads.saturating_add(1);
        }
        *budget = LotBudget {
            started: now,
            duration,
        };
        service.begin_lot(now, &self.commands);
        // The rings and clocks the conductor said reloaded first, then the entries the facade
        // gave, before the entries waiting are applied: one the full queue refuses waits for the
        // next lot, in its order, in the spare list, which then changes places with the list of
        // the entries. While nothing is refused, the facade fills the same list, which keeps its
        // room: the spare list takes room only on a refusal.
        // The lot of the service is empty here, the last node S1 having applied it all: what it
        // applies now is what is pushed now, one answer each.
        let mut answered = 0_u32;
        for entry in reloaded.drain(..).chain(entries.drain(..)) {
            match service.push(entry) {
                Ok(()) => answered = answered.saturating_add(1),
                Err(entry) => entries_spare.push(entry),
            }
        }
        if !entries_spare.is_empty() {
            core::mem::swap(entries, entries_spare);
        }
        // Each buffer given back is work: the service keeps it for the next version.
        let mut given_back = 0_u32;
        while let Some(delta) = returns.pop() {
            service.give_back(delta);
            given_back = given_back.saturating_add(1);
        }
        for list in returned.iter_mut() {
            while let Some(delta) = list.pop() {
                service.give_back(delta);
                given_back = given_back.saturating_add(1);
            }
        }
        for left in route.drain() {
            service.give_back(left.delta);
            given_back = given_back.saturating_add(1);
        }
        service.apply_waiting();
        let started = saves.as_mut().map_or(0, |source| {
            service.start_due_saves(&self.commands, source, now)
        });
        *progress = progress
            .saturating_add(answered)
            .saturating_add(given_back)
            .saturating_add(started);
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Node S2, the global commands, the births and the publication of the settings: the global
/// commands the boundary of the main track accepted run first (`apply_global_writes`), on what
/// the lot lends (the settings service, the world of the main track), each written to the
/// global ring; then each track of the bundle is born, in its order; then the pass of the lot
/// closes, which gives one version at most, and its notes go to the journal; the fan-out is
/// told of each buffer of a track (`SettingsFanout`), which goes on the route dated at the
/// first step the track had not planned when the lot left (step 0 for a track the conductor
/// does not know yet: born in this lot); a profile's goes back to the service at once, no owner
/// holding copies per profile in P1; then the shell of the version goes back. What the lot took
/// up to its end is measured against the budget of the lot: node S2 reads the clock once per lot
/// of service of the main track, for that measure; the global pass receives the end of the budget
/// as an instant, without a read. Adds to the progress of the lot the commands played, the
/// slices of ends applied, the envelopes given to the outbound queue and the starts held
/// spawned, the tracks born, and one for a version closed (a fact that matured alone makes
/// one).
pub(crate) struct SettingsPublication {
    pub(crate) commands: Arc<Registry>,
    pub(crate) clock: MonotonicClock,
}

impl ExclusiveTask for SettingsPublication {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let track = lot.track();
        let TrackLot {
            service: served,
            world,
            boundary,
            history,
            ..
        } = lot;
        let ServiceLoad {
            bundle,
            born,
            costs,
            main,
            progress,
            ..
        } = served;
        let Some(load) = main.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let MainServiceLoad {
            settings,
            global_record,
            global,
            fanout,
            route,
            #[cfg(feature = "paired-tracks")]
            pairs,
            first_unplanned,
            budget,
            counts,
            clock_waits,
            history_waits,
            limit_wait,
            removed,
            wanted,
            lent: lots,
            never_lent,
            lent_written,
            lends_served,
            lends_looked,
            lent_room,
            ..
        } = load;
        let Some(service) = settings.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        // The version a replay forces on another track applies there at the step it holds it at. Read
        // before the pass: a command it applies was given before, its answer lets the hold go.
        for (id, first) in (0..=u16::MAX)
            .map(TrackId::from_raw)
            .zip(first_unplanned.iter_mut())
        {
            if id != track
                && let Some(hold) = self.commands.version_hold(id)
            {
                *first = hold.max(*first);
            }
        }
        let planned = |track: TrackId| {
            first_unplanned
                .get(usize::from(track.to_raw()))
                .copied()
                .unwrap_or(TickIndex(0))
        };
        if let Some(global) = global.as_mut() {
            // The last step the main track played before this lot: the boundary of that step
            // accepted the newest of these commands.
            let tick = TickIndex(planned(track).0.saturating_sub(1));
            let mut lent = ServiceLent {
                service,
                world,
                main: track,
                lots: worlds_of(lots, core::mem::take(lent_room)),
                asks: LendAsks::Next {
                    wanted: &mut *wanted,
                    never: never_lent.as_slice(),
                },
                written: &mut *lent_written,
            };
            // The pass receives the end of the budget of the lot, an instant on the clock of the
            // registry, on which node S1 dated the lot: what it does not begin by then waits for
            // the next pass. No read of the clock here.
            let report = t3dd_command::apply_global_writes(
                &self.commands,
                global.input(
                    &mut lent,
                    &mut *boundary.steps,
                    tick,
                    global_record.as_mut(),
                    Some(budget.end()),
                ),
            );
            *lent_room = emptied(lent.lots);
            *progress = progress
                .saturating_add(report.applied)
                .saturating_add(report.slices)
                .saturating_add(report.passed_on)
                // A call that begins to wait for worlds moved on too.
                .saturating_add(u32::from(!wanted.is_empty()));
            *lends_served = lends_served.saturating_add(report.lends);
            *lends_looked = true;
            // The pass in the history of the main track, after the step its boundary accepted
            // the commands at
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
            // `002-architecture-conducteur-et-lots.md` A14.128 (b)).
            if let Some(history) = history.as_mut() {
                history.write_service(tick, report.applied);
            }
        }
        // The tracks the conductor removed leave the registry first: a track born in this lot at
        // the place of one of them takes values of its own, never those of the track before.
        for gone in removed.drain(..) {
            service.registry_mut().track_removed(gone);
            *progress = progress.saturating_add(1);
        }
        // The tracks to be born, in the order of the bundle, after the global commands: a
        // refusal goes back with the bundle.
        if let Some(bundle) = bundle.as_mut() {
            for birth in bundle
                .births
                .iter_mut()
                .filter(|birth| birth.refused.is_none() && birth.place.is_some())
            {
                match give_birth(birth, service, *costs) {
                    Ok(made) => {
                        // The pair it forms once added: one value of its settings from the start.
                        #[cfg(feature = "paired-tracks")]
                        pairs.0.extend(made.pair.as_ref().map(|(pair, _)| {
                            crate::pairing::TrackPair {
                                authority: made.place,
                                mirror: pair.mirror,
                            }
                        }));
                        born.push(made);
                        *progress = progress.saturating_add(1);
                    }
                    Err(error) => birth.refused = Some(error),
                }
            }
        }
        #[cfg(feature = "paired-tracks")]
        crate::pairing::impose_settings(service, &pairs.0, &mut pairs.1);
        let version = service.close_pass(&self.commands);
        // A version closed is something done, a fact that matured alone included.
        if version.is_some() {
            *progress = progress.saturating_add(1);
        }
        // The notes of a series this lot closed, each once: a refusal no answer took, a value
        // brought back within its bounds. None, and nothing is written.
        say_notes(service);
        take_clock_waits(service, clock_waits);
        take_history_waits(service, history_waits);
        take_limit_wait(service, limit_wait);
        // A read of its own: the pass, the births and the closing of the pass took a time the
        // read of the budget cannot see.
        let ended = self.clock.now();
        counts.s2_ns = ended.0.saturating_sub(budget.started.0);
        if ended > budget.end() {
            counts.overran = counts.overran.saturating_add(1);
        }
        let Some(mut version) = version else {
            return Ok(ExclusiveOutcome::Continue);
        };
        self.commands.note_version_closed(version.number());
        if let Some(fanout) = fanout.as_deref_mut() {
            for delta in version.deltas() {
                if let PublishTarget::Track(track) = delta.target() {
                    fanout.deposited(track, &version, planned(track));
                }
            }
        }
        for delta in version.drain() {
            let target = delta.target();
            let at = match target {
                PublishTarget::Track(track) => planned(track),
                // A stage applies its buffers at the start of its next image.
                PublishTarget::Output(_) => TickIndex(0),
                PublishTarget::User(_) => {
                    service.give_back(delta);
                    continue;
                }
            };
            if let Some(refused) = route.push(target, delta, at) {
                service.give_back(refused.delta);
            }
        }
        service.give_back_version(version);
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The pass of the service without a lot, at the stop of the host, on the load `load` and the lot
/// `lot` of the main track, both at home, its plan holding no step: at `now`, the entries of the
/// settings that wait are applied and, with `starts_saves`, the write of every file of the player
/// that waits starts, its delay ended; the calls of the main track are played as in a lot without
/// a step, which hands the global ones on; the global commands and the ends of jobs that wait are
/// applied, none begun past `until`; the version of the settings it closes goes back at once, no
/// track playing a step any more. Whether it served: `false` without the settings service.
pub(crate) fn global_pass_at_the_stop(
    load: &mut MainServiceLoad,
    lot: &mut TrackLot,
    commands: &Registry,
    (now, until): (Nanos, Nanos),
    starts_saves: bool,
) -> bool {
    let (Some(service), Some(global)) = (load.settings.as_deref_mut(), load.global.as_mut()) else {
        return false;
    };
    service.begin_lot(now, commands);
    service.apply_waiting();
    if starts_saves && let Some(source) = load.saves.as_mut() {
        service.start_saves_at_the_stop(commands, source);
    }
    if let Err(fault) = play_calls(lot) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the calls of the main track were not played at the stop: {}",
            fault.code.as_str()
        );
    }
    let tick = TickIndex(lot.plan.first.0.saturating_sub(1));
    let main = lot.track();
    let mut lent = ServiceLent {
        service,
        world: &mut lot.world,
        main,
        lots: worlds_of(&mut load.lent, core::mem::take(&mut load.lent_room)),
        asks: LendAsks::Over,
        written: &mut load.lent_written,
    };
    let _applied = t3dd_command::apply_global_writes(
        commands,
        global.input(
            &mut lent,
            &mut *lot.boundary.steps,
            tick,
            load.global_record.as_mut(),
            Some(until),
        ),
    );
    load.lent_room = emptied(lent.lots);
    let version = service.close_pass(commands);
    say_notes(service);
    if let Some(version) = version {
        service.give_back_version(version);
    }
    true
}

/// The notes of the series `service` closed in this lot in the journal, one line each: what a
/// refusal said that no answer took.
fn say_notes(service: &SettingsService) {
    for note in service.notes() {
        t3dd_journal::journal!(
            warn,
            t3dd_settings::CHANNEL,
            t3dd_journal::joined_text!("{}", t3dd_journal::CODE_SEPARATOR, "{}"),
            note.code.as_str(),
            &*note.message
        );
    }
}

/// The waits of the settings of the clock for the reload of the ring or of the clock of a track
/// that began, changed or ended in the series, track by track, into `waits` for the conductor:
/// two reads of empty lists when none moved.
fn take_clock_waits(service: &SettingsService, waits: &mut Vec<(TrackId, ClockWaits)>) {
    let index = service.registry().decl_index();
    for target in CLOCK_RELOADS {
        for PendingReload { track, key, value } in service.pending_reloads(target) {
            let Some(location) = index.location(*key) else {
                continue;
            };
            let at = match waits.iter().position(|(held, _)| held == track) {
                Some(at) => at,
                None => {
                    waits.push((*track, ClockWaits::default()));
                    waits.len() - 1
                }
            };
            if let Some((_, held)) = waits.get_mut(at) {
                held.tell(location, value.as_ref());
            }
        }
    }
}

/// The waits of `frame.history.span_ms` and `frame.history.image_rate_ceiling_hz` for the
/// reload of the rings of the history that began, changed or ended in the series, into `waits`
/// for the conductor: one read of an empty list when none moved.
fn take_history_waits(service: &SettingsService, waits: &mut HistoryWaits) {
    let index = service.registry().decl_index();
    for PendingCommonReload { key, value } in service.pending_common_reloads(FRAME_HISTORY) {
        if let Some(location) = index.location(*key) {
            waits.tell(location, value.as_ref());
        }
    }
}

/// The wait of `frame.tracks.limit` for the reload of the port of end that began, changed or
/// ended in the series, into `wait` for the conductor: one read of an empty list when none
/// moved.
fn take_limit_wait(service: &SettingsService, wait: &mut Waiting<u16>) {
    let index = service.registry().decl_index();
    let limit = FrameTracksSettings::LIMIT;
    for PendingCommonReload { key, value } in service.pending_common_reloads(COMPLETION_PORT) {
        if index
            .location(*key)
            .is_some_and(|(set, field)| core::ptr::eq(set, limit.set) && field == limit.field)
        {
            wait.tell(value.as_ref(), |value| {
                <u16 as t3dd_settings::SettingType>::from_value(value).ok()
            });
        }
    }
}

/// The budget of a lot of service of a track of `step_ns` nanoseconds per nominal step: the
/// step divided by `frame.service.budget_fraction`, read in the copies of `world`, its declared
/// default where it holds none.
fn lot_budget(world: &World, step_ns: u64) -> NanoDuration {
    let fraction = read_copy(world, FrameServiceSettings::DECL, |copy| {
        copy.read(FrameServiceSettings::BUDGET_FRACTION.field)
            .as_unsigned()
    })
    .unwrap_or(u64::from(FrameServiceSettings::default().budget_fraction));
    // The copy holds a value within the bounds of the setting: never zero.
    NanoDuration(step_ns.checked_div(fraction).unwrap_or(step_ns))
}

/// What node S2 lends the global commands, as resources: the settings service, then the world
/// of the main track for every other type. Borrowed from the lot for the pass only. The worlds of
/// the tracks held besides, by their number (`LentWorlds`, `LentReads`).
struct ServiceLent<'a> {
    service: &'a mut SettingsService,
    world: &'a mut World,
    /// The main track, whose world is always lent.
    main: TrackId,
    /// The worlds of the tracks lent to this pass.
    lots: Vec<(TrackId, &'a mut World)>,
    /// What becomes of a world asked for that is not lent.
    asks: LendAsks<'a>,
    /// Raised as a lent world is given to write.
    written: &'a mut bool,
}

/// What becomes of the world of a track a call asks for.
enum LendAsks<'a> {
    /// The conductor holds the track and lends it to a next lot, unless it is one of `never`,
    /// which it found it cannot lend.
    Next {
        wanted: &'a mut Vec<TrackId>,
        never: &'a [TrackId],
    },
    /// The host stops: no lot lends any more.
    Over,
}

/// The worlds of `lots`, in the list `room`, given empty.
fn worlds_of<'a>(
    lots: &'a mut [(TrackId, Box<dyn RunInput>)],
    mut room: Vec<(TrackId, &'a mut World)>,
) -> Vec<(TrackId, &'a mut World)> {
    room.extend(lots.iter_mut().filter_map(|(track, lot)| {
        let lot = lot.as_any_mut().downcast_mut::<TrackLot>()?;
        Some((*track, &mut lot.world))
    }));
    room
}

/// The list `worlds` given back empty, its room kept for the next pass: collected in place, which
/// the test `the_room_of_the_worlds_lent_is_kept` watches.
pub(super) fn emptied(worlds: Vec<(TrackId, &mut World)>) -> Vec<(TrackId, &'static mut World)> {
    worlds.into_iter().map_while(|_| None).collect()
}

/// The rank of `track` among the worlds lent.
fn lent_rank(lots: &[(TrackId, &mut World)], track: TrackId) -> Result<usize, LendRefusal> {
    lots.iter()
        .position(|(lent, _)| *lent == track)
        .ok_or(LendRefusal::NotLent)
}

impl LentWorlds for ServiceLent<'_> {
    fn has(&self, track: TrackId) -> bool {
        track == self.main || lent_rank(&self.lots, track).is_ok()
    }

    fn may_lend(&self, track: TrackId) -> Result<(), LendRefusal> {
        match &self.asks {
            LendAsks::Next { never, .. } if !never.contains(&track) => Ok(()),
            LendAsks::Next { .. } | LendAsks::Over => Err(LendRefusal::NotLent),
        }
    }

    fn want(&mut self, track: TrackId) {
        if let LendAsks::Next { wanted, .. } = &mut self.asks
            && track != self.main
            && !wanted.contains(&track)
        {
            wanted.push(track);
        }
    }

    fn world(&mut self, track: TrackId) -> Result<&mut dyn WorldAccess, LendRefusal> {
        let world = if track == self.main {
            &mut *self.world
        } else {
            let at = lent_rank(&self.lots, track)?;
            let (_, world) = self.lots.get_mut(at).ok_or(LendRefusal::NotLent)?;
            &mut **world
        };
        if world.pair_running() {
            return Err(LendRefusal::PairRunning);
        }
        *self.written = true;
        Ok(world)
    }

    fn two(
        &mut self,
        a: TrackId,
        b: TrackId,
    ) -> Result<[&mut dyn WorldAccess; LENT_TRACKS_MOST], LendRefusal> {
        let (first, second) = if a == self.main || b == self.main {
            let at = lent_rank(&self.lots, if a == self.main { b } else { a })?;
            let (_, other) = self.lots.get_mut(at).ok_or(LendRefusal::NotLent)?;
            let other = &mut **other;
            if a == self.main {
                (&mut *self.world, other)
            } else {
                (other, &mut *self.world)
            }
        } else {
            let ranks = [lent_rank(&self.lots, a)?, lent_rank(&self.lots, b)?];
            // The same track twice is refused here: two distinct worlds, never two borrows of one.
            let [(_, first), (_, second)] = self
                .lots
                .get_disjoint_mut(ranks)
                .map_err(|_| LendRefusal::NotLent)?;
            (&mut **first, &mut **second)
        };
        if first.pair_running() || second.pair_running() {
            return Err(LendRefusal::PairRunning);
        }
        *self.written = true;
        Ok([first, second])
    }
}

impl LentReads for ServiceLent<'_> {
    fn read(&self, track: TrackId) -> Result<&dyn WorldRead, LendRefusal> {
        if track == self.main {
            return Ok(&*self.world);
        }
        let at = lent_rank(&self.lots, track)?;
        let (_, world) = self.lots.get(at).ok_or(LendRefusal::NotLent)?;
        Ok(&**world)
    }
}

impl WorldRead for ServiceLent<'_> {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id == TypeId::of::<SettingsService>() {
            f(&*self.service);
            return true;
        }
        self.world.with_resource(id, f)
    }

    fn as_any(&self) -> &dyn Any {
        WorldRead::as_any(&*self.world)
    }

    fn lent_reads(&self) -> Option<&dyn LentReads> {
        Some(self)
    }
}

impl WorldAccess for ServiceLent<'_> {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id == TypeId::of::<SettingsService>() {
            f(&mut *self.service);
            return true;
        }
        self.world.with_resource_mut(id, f)
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        WorldAccess::as_any_mut(&mut *self.world)
    }

    fn lent_worlds(&mut self) -> Option<&mut dyn LentWorlds> {
        Some(self)
    }
}

/// What the trim the demand of the lot carries (`ServiceDemand::TRIM`) covers: the scope asked, or
/// everything; none without a trim, one read.
fn trim_asked(lot: &TrackLot) -> Option<TrimScope> {
    let bundle = lot.service.bundle.as_ref()?;
    bundle.demand.contains(ServiceDemand::TRIM).then(|| {
        bundle
            .trim
            .as_ref()
            .map_or(TrimScope::All, |trim| trim.scope())
    })
}

/// Fixed (text): the owner a trim names for the chunks the nodes of the stores gave back.
const STORES_OWNER: &str = "ecs.stores";

/// Fixed (text): the owner a trim names for the free slots, the room of the joins and the
/// reserve of the publication.
const SLOTS_OWNER: &str = "frame.slots";

/// Node S0, the check of a group
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A17.153): only in the graph of service of the first track of a group that has a
/// check. In a lot the conductor launched for the check, it holds the lots of the other tracks of
/// the group and the check itself; it asks the check on the worlds of all, read only, and leaves
/// the verdict for the conductor. In any other lot of service it reads one empty field.
pub(crate) struct GroupCheckNode;

impl ExclusiveTask for GroupCheckNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let TrackLot { world, service, .. } = lot_of(input)?;
        let ServiceLoad {
            group_lots,
            group_check,
            group_verdict,
            ..
        } = service;
        let Some(check) = group_check.as_deref() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let mut worlds = InlineVec::<&World, GROUP_TRACKS>::default();
        // The group holds at most `GROUP_TRACKS` tracks: every push has its place.
        let _ = worlds.push(&*world);
        for other in group_lots.iter_mut() {
            if let Some(other) = other.as_any_mut().downcast_mut::<TrackLot>() {
                let _ = worlds.push(&other.world);
            }
        }
        *group_verdict = Some(check.may_resume(worlds.as_slice()));
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Node S5, the trim: what the settings service released is freed, off the frame of the
/// track's steps; when the demand of the lot carries the trim (`ServiceDemand::TRIM`), and only
/// then, the world of the track gives back what it keeps beyond its need (`World::trim`), the
/// free slots the conductor lent the lot give back the room of their lanes above their need
/// (`FrameSlot::release_capacity_keeping`, by `frame.pipeline.trim_keep_permille`), and the
/// journal says how much, the stores' nodes included. The demand of the world stays up: the
/// conductor lets it down when the lot comes back (`TrackEntry::end_trim`). A lot that gives back
/// the memory of a peak of publication (`ServiceLoad::after_peak`) trims the free slots and the
/// reserve of the publication only, never the world. Either way what the stores, the world, the
/// slots and the reserve give up is not freed here, where the steps of the track wait: it leaves
/// with the lot (`ServiceLoad::gone`), for a worker of the background. A lot without a trim pays
/// one read of its demand, one of that flag and one of the chunks released
/// (`World::take_released`). A trim that gave something back adds one to the progress of the lot.
pub(crate) struct ServiceTrim;

impl ExclusiveTask for ServiceTrim {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        if let Some(service) = lot
            .service
            .main
            .as_deref_mut()
            .and_then(|load| load.settings.as_deref_mut())
        {
            service.free_released();
        }
        let after_peak = core::mem::take(&mut lot.service.after_peak);
        let mut gone = GoneLanes::default();
        let asked = trim_asked(lot);
        // Off the steady state: a report allocates once an owner writes in it.
        let mut report = TrimReport::new();
        let (stores, world) = if let Some(scope) = asked {
            let stores = lot.world.take_trimmed_by_nodes();
            trim_world(&mut lot.world, scope, &mut report, gone.world());
            (stores, report.total_bytes())
        } else {
            // What the nodes of a lot that failed before this one left in the stores.
            lot.world.take_released(gone.world());
            (0, 0)
        };
        if asked.is_none() && !after_peak {
            lot.service.gone = gone.into_task();
            return Ok(ExclusiveOutcome::Continue);
        }
        // The free slots, the joins and the reserve are buffers: a trim of the pools leaves them
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
        // A21.5), unless a peak asks them itself.
        let slots_asked = asked.is_some_and(TrimScope::covers_buffers);
        let slots = if slots_asked || after_peak {
            trim_slots(
                &lot.world,
                (&mut lot.service.trim_slots, &mut lot.service.join_room),
                (&mut lot.reserves, after_peak, &mut gone),
                lot.publication.as_deref(),
            )
        } else {
            TrimBytes { freed: 0, made: 0 }
        };
        lot.reserves.take_gone(&mut gone);
        lot.service.gone = gone.into_task();
        // What the trim gave back in all, net of what the reserve of the publication made again
        // at its room; the journal says both apart.
        let given = stores
            .saturating_add(world)
            .saturating_add(slots.freed.saturating_sub(slots.made));
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            "the trim of the track {} gave back {} bytes: {} by the nodes of the stores, {} by the world, {} by its free slots and the reserve of its publication, which made {} bytes again at its room",
            lot.track().to_raw(),
            given,
            stores,
            world,
            slots.freed,
            slots.made
        );
        if given > 0 {
            lot.service.progress = lot.service.progress.saturating_add(1);
        }
        // The answer of the trim asked, when one waits for it.
        if asked.is_some()
            && let Some(answer) = lot
                .service
                .bundle
                .as_mut()
                .and_then(|bundle| bundle.trim.as_mut())
        {
            report.record(STORES_OWNER, stores);
            if slots_asked {
                report.record(SLOTS_OWNER, slots.freed.saturating_sub(slots.made));
            }
            answer.track_ran(&report);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The trim of `world`, asked by the demand of the lot, of what `scope` covers beyond its need,
/// since the lot of service is the moment it is out of a step; the nudge of the allocator is not
/// the world's. The stores of columns
/// are not walked again when the nodes of the trim of the stores ended each of them in this lot
/// (`World::trim_after_store_nodes`); where they did not (memory that never returns to the
/// system, a graph of service without them), the world walks the columns itself. Off the steady
/// state: the report allocates. What it gives up is left in `gone`, also on a failure. The bytes
/// given back go in `report`; none on a failure, said in the journal.
fn trim_world(world: &mut World, scope: TrimScope, report: &mut TrimReport, gone: &mut RoomToFree) {
    if let Err(error) = world.trim_after_store_nodes(scope, report, gone) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the trim of the world failed ({}): the world keeps it until a trim is asked again",
            error.code().as_str()
        );
    }
}

/// The free slots the conductor lent the lot that trims give back the room of their lanes above
/// `frame.pipeline.trim_keep_permille` thousandths of their need, read in the copies of `world`
/// (its declared default where it holds none), on the worker of the lot: the conductor never
/// gives memory back. The lanes of the placements and of the display sets a step marked the
/// reserve of are not shrunk there: the reserve of the publication, `reserves`, comes down to
/// that part of what the last lots of those slots needed, brings their lanes, its spares and the
/// cases of the publication `feed` to its room, and each slot takes the shape the families of its
/// consumers must have now (`PublishReserves::trim`,
/// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71):
/// every buffer a trim makes is made here, off the steps; those the slots give up are left in
/// `gone`, those of the reserve wait in it (`PublishReserves::take_gone`). `after_peak`: the
/// reserve comes down to what the window of the conductor saw, even with no slot free. None lent
/// otherwise — memory never returns to the system here. The room of the joins lent with the slots,
/// `room`, takes what the vectors of the slots hold past their own (`FrameSlot::give_room_to`),
/// then gives it all back below the whole share (`JoinRoom::trim`), its vectors given up left in
/// `gone` too. The bytes given back, by the slots, the room of the joins and the reserve, and made.
fn trim_slots(
    world: &World,
    (slots, room): (&mut [FrameSlot], &mut JoinRoom),
    (reserves, after_peak, gone): (&mut PublishReserves, bool, &mut GoneLanes),
    feed: Option<&PublishFeed>,
) -> TrimBytes {
    let keep = trim_keep_permille(world);
    if slots.is_empty() && !after_peak {
        let joins = u64::try_from(room.trim(keep, gone)).unwrap_or(u64::MAX);
        return TrimBytes {
            freed: joins,
            made: 0,
        };
    }
    let mut kept: (Option<KeptLanes>, Option<KeptLanes>) = (None, None);
    let reserved = reserves.reserved();
    let given = slots.iter_mut().fold(0_u64, |given, slot| {
        let (bytes, transforms, sets) = slot.trim_measured(keep, reserved, gone);
        kept.0 = KeptLanes::join(kept.0, transforms);
        kept.1 = KeptLanes::join(kept.1, sets);
        given.saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX))
    });
    let mut bytes = reserves.trim(kept, (keep, after_peak), slots, feed);
    // The slots trimmed, their lanes brought to the reserve: what their vectors hold past their
    // own goes to the room of the joins, which then gives it all back below the whole share.
    let make = keep < t3dd_base::PERMILLE_U32;
    for slot in slots.iter_mut() {
        slot.give_room_to(room, make);
    }
    let joins = u64::try_from(room.trim(keep, gone)).unwrap_or(u64::MAX);
    bytes.freed = bytes.freed.saturating_add(given).saturating_add(joins);
    bytes
}

/// The head node, before every other: in the lot that follows a lot of service that failed, the
/// answers node S6 gives otherwise (`answer_calls`), since this one may fail before it too. In any
/// other lot, one test of a flag.
pub(crate) struct ServiceAnswers;

impl ExclusiveTask for ServiceAnswers {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        // The nodes of the stores give back chunks, which are pools: a trim that leaves the pools
        // lets down their request, before the first of them plans.
        if trim_asked(lot).is_some_and(|scope| !scope.covers_pools()) {
            lot.world.set_trim_requested(false);
        }
        if lot.service.answers_first {
            answer_calls(lot)?;
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The ends of the calls of control the conductor posted given back (`give_ends`), with the calls
/// that wait for the track when its slot of steps is empty (`play_calls`), which count one in the
/// progress of the lot.
fn answer_calls(lot: &mut TrackLot) -> Result<(), TaskFault> {
    if lot.service.plays_calls {
        play_calls(lot)?;
        lot.service.progress = lot.service.progress.saturating_add(1);
    } else {
        give_ends(lot);
    }
    Ok(())
}

/// Node S6, the binding and the end of the lot, out of a step: the reload of the clock the lot
/// carries (the facts of the step given to the world, `World::apply_step_facts`, then the ring of
/// the new `max_pending_ticks` reserved); the graph of steps refused before let go; the mode of
/// authority the graphs of the bundle were compiled for set on the world, then those graphs
/// bound, for the conductor to install on the return of the lot; the costs of the propagation
/// given when they changed, or taken back when `costs` is `None`; the answers of the calls
/// (`answer_calls`), unless the head node gave them; the mode of authority
/// the world waits for noted; the deadline of the lot, which the conductor keeps in its sleep: the
/// nearer of the deadline of the settings service and the due of the modules node S3 posed
/// (`MainServiceLoad::modules_due`). A lot without an end, calls, a reload, graphs nor costs pays
/// two tests of a flag, five of an `Option`, one comparison, and the comparison of two `Option`.
/// The last node of the graph. Adds to the progress of the lot the graphs it bound, one for calls
/// played, one for a reload of the clock taken and one for the costs given or taken back.
pub(crate) struct ServiceEnd;

impl ExclusiveTask for ServiceEnd {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let track = lot.track();
        let TrackLot {
            world,
            service: served,
            history,
            ..
        } = lot;
        // The reload of the clock first: the rings of the history follow the rate it takes.
        let mut reloaded = false;
        if let Some(reload) = served.clock_reload.as_mut() {
            let before = reload.done;
            served.new_ring = take_reload(world, track, reload);
            reloaded = reload.done && !before;
            if reloaded {
                served.progress = served.progress.saturating_add(1);
            }
        }
        // The rings of the history reserved anew, those before dropped here, off the steps
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A67.8):
        // for a new span, or for the rate of this track alone, at the rate the reload
        // just gave it (`009-surface-de-commande.md` A69.17).
        if let Some(reserve) = served.history_reserve.as_mut() {
            let steps = match reserve.steps_reloaded {
                Some(steps) if reloaded => steps,
                _ => reserve.steps,
            };
            if (reserve.owed || reserve.held != Some(steps))
                && let Some(history) = history.as_mut()
            {
                history.reserve_anew(steps);
                reserve.held = Some(steps);
            }
            // Handled, reserved or found of the right size: what the lot was launched for is
            // done, never counted a lot for nothing.
            reserve.done = true;
            served.progress = served.progress.saturating_add(1);
        }
        // The ring of the fingerprints, too short for the interval node 1 read: reserved anew
        // here, off the steps. A test of a flag when it holds.
        if let Some(history) = history.as_mut()
            && history.reserve_short()
        {
            served.progress = served.progress.saturating_add(1);
        }
        if let Some(load) = served.main.as_deref_mut()
            && load.image_rings.reserve()
        {
            served.progress = served.progress.saturating_add(1);
        }
        // The port of end reserved for a new `frame.tracks.limit`, off the steps; the one the
        // conductor let go, and a port replaced whose lots all came back, dropped here.
        if let Some(load) = served.main.as_deref_mut()
            && load.port_order.reserve()
        {
            served.progress = served.progress.saturating_add(1);
        }
        // Bound to the world, it would refuse the mode of the graphs below.
        drop(served.superseded_graph.take());
        let ServiceLoad {
            bundle,
            next_step_graph,
            next_service_graph,
            progress,
            ..
        } = served;
        if let Some(graphs) = bundle
            .as_mut()
            .and_then(|bundle| bundle.graphs.as_deref_mut())
        {
            bind_graphs(world, graphs, (next_step_graph, next_service_graph));
            // A graph of steps bound: the history of the quotas follows its families.
            if next_step_graph.is_some()
                && let Some(history) = history.as_mut()
            {
                history.follow_families(crate::family::FamilySteps::count_in(world));
            }
            let bound =
                u32::from(next_step_graph.is_some()) + u32::from(next_service_graph.is_some());
            *progress = progress.saturating_add(bound);
        }
        // The costs of the measure in force, or none — the frame workers no longer share the
        // work —, which takes them back.
        if served.costs_due
            && match served.costs {
                Some(costs) => give_costs(world, costs),
                None => clear_costs(world),
            }
        {
            served.progress = served.progress.saturating_add(1);
        }
        // After the graphs: a call that asks to play is judged on the one this lot brings.
        if !served.answers_first {
            answer_calls(lot)?;
        }
        // A track that plays no step says here what its structure changed since it last said, its
        // calls and the global ones included: nothing when nothing moved.
        if lot.service.tells_structure
            && let Some(registry) = lot.boundary.registry()
        {
            let told = lot.world.tell_structure(&registry, track, lot.plan.first);
            lot.service.progress = lot.service.progress.saturating_add(told);
        }
        let TrackLot {
            world,
            service: served,
            ..
        } = lot;
        served.authority_waiting = world.authority_check_waiting();
        if let Some(load) = served.main.as_deref_mut() {
            let settings = load.settings.as_deref().and_then(SettingsService::next_due);
            load.due = ServiceDue(nearer(settings, load.modules_due));
        }
        Ok(ExclusiveOutcome::Finish)
    }
}

/// The nearer of two deadlines, either of which may be none: two tests of an `Option` and a
/// comparison.
fn nearer(first: Option<Nanos>, second: Option<Nanos>) -> Option<Nanos> {
    match (first, second) {
        (Some(first), Some(second)) => Some(first.min(second)),
        (first, second) => first.or(second),
    }
}

/// Node S6: the world of `track` takes the facts of its step when the steps it tolerates late
/// changed, then the ring of the new `max_pending_ticks` is reserved; `reload` says it was
/// taken. A refusal leaves the world, the clock and the ring as they were: the reload stays
/// waiting, said in the journal, and goes again with the next lot of service.
fn take_reload(world: &mut World, track: TrackId, reload: &mut ClockReload) -> Option<FrameRing> {
    if reload.facts
        && let Err(error) = world.apply_step_facts(reload.step(), reload.limits.max_backlog_ticks)
    {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the reload of the clock of the track {} waits: its world refused the facts of its step ({})",
            track.to_raw(),
            error.code().as_str()
        );
        return None;
    }
    let ring = match reload.ring {
        Some((slots, order)) => {
            let pending = usize::try_from(reload.limits.max_pending_ticks).unwrap_or(usize::MAX);
            match FrameRing::new(track, slots, pending, order) {
                Ok(ring) => Some(ring),
                Err(error) => {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the reload of the clock of the track {} waits: its ring could not be reserved ({})",
                        track.to_raw(),
                        error.code.as_str()
                    );
                    return None;
                }
            }
        }
        None => None,
    };
    reload.done = true;
    ring
}

/// Node S6: the graphs of the bundle bound to `world`, after the mode of authority they were
/// compiled for is set on it; each bound goes in `bound` (steps, service) for the conductor to
/// install, each refused stays in `graphs`, given back with the bundle and tried again at the
/// next service.
fn bind_graphs(
    world: &mut World,
    graphs: &mut CompiledTrackGraphs,
    bound: (&mut Option<BoundGraph>, &mut Option<super::ServiceGraph>),
) {
    if let Some(mode) = graphs.authority {
        // Refused while a graph is still bound to the world (the graph before holds its storage
        // until the scheduler frees its body): the graphs go back with their mode, which the
        // conductor sees, says once and has tried again at the next service.
        if world.set_authority_check(mode).is_err() {
            return;
        }
        graphs.authority = None;
    }
    if let Some(step) = graphs.step.take() {
        match step.bind(world) {
            Ok(graph) => *bound.0 = Some(graph),
            Err(refused) => {
                let StepBindRefused { error, step } = *refused;
                say_refused(&error);
                graphs.step = Some(step);
            }
        }
    }
    if let Some(service) = graphs.service.take() {
        match service.bind(world) {
            Ok(graph) => *bound.1 = Some(graph),
            Err(refused) => {
                let ServiceBindRefused { error, service } = *refused;
                say_refused(&error);
                graphs.service = Some(service);
            }
        }
    }
}

/// A binding refused at node S6, in the journal: the graph before serves until the next service.
fn say_refused(error: &crate::track::FrameError) {
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "a graph was not bound at the point of service ({}): the graph before serves until the next service",
        error.code.as_str()
    );
}
