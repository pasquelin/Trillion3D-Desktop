//! The nodes of the graph of service (`docs/design/frame.md` §3.8, amendment 7), each
//! exclusive: it receives the lot of its track, in `&mut`, while no other node runs.

use core::any::{Any, TypeId};
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::HasErrorCode;
use t3dd_base::{MonotonicClock, Nanos, TickIndex, TrackId};
use t3dd_command::{Registry, WorldAccess, WorldRead};
use t3dd_ecs::World;
use t3dd_settings::PublishTarget;
use t3dd_settings::commands::SettingsService;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::conductor::{MainServiceLoad, ServiceDemand, ServiceDue};
use crate::step::lot_of;

/// Node S1, the intake of the settings service: the lot begins, the buffers the tracks and the
/// stages applied go back to the service (the main track's own list, those the conductor
/// exchanged at launch, and those the route kept for a target gone), the entries waiting are
/// applied, then the saves of the files of the player that are due start, by the source of
/// the saves (`start_due_saves`, amendment 13 point 86): a save started is no longer due, so
/// a write of the source `user` never launches a lot of service at each cycle.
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
        let returns = &mut lot.returns;
        let Some(load) = lot.service.main.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let MainServiceLoad {
            settings,
            route,
            returned,
            saves,
            ..
        } = load;
        let Some(service) = settings.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        // The instant the lot began, read only for the settings service: a lot without it reads
        // no clock.
        let now = self.clock.now();
        service.begin_lot(now, &self.commands);
        while let Some(delta) = returns.pop() {
            service.give_back(delta);
        }
        for list in returned.iter_mut() {
            while let Some(delta) = list.pop() {
                service.give_back(delta);
            }
        }
        for left in route.drain() {
            service.give_back(left.delta);
        }
        service.apply_waiting();
        if let Some(source) = saves.as_mut() {
            service.start_due_saves(&self.commands, source, now);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Node S2, the global commands and the publication of the settings: the global commands the
/// boundary of the main track accepted run first (`apply_global_writes`, amendment 13 point
/// 86), on what the lot lends (the settings service, the world of the main track), each
/// written to the global ring; then the pass of the lot closes, which gives one version at
/// most; the fan-out is told of each buffer of a track (`SettingsFanout`, point 82), which goes
/// on the route dated at the first step the track had not planned when the lot left (step 0
/// for a track the conductor does not know yet: born in this lot); a profile's goes back to
/// the service at once, no owner holding copies per profile in P1; then the shell of the
/// version goes back.
pub(crate) struct SettingsPublication {
    pub(crate) commands: Arc<Registry>,
}

impl ExclusiveTask for SettingsPublication {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let track = lot.track();
        let crate::conductor::TrackLot {
            service: served,
            world,
            boundary,
            ..
        } = lot;
        let Some(load) = served.main.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let MainServiceLoad {
            settings,
            global_record,
            global,
            fanout,
            route,
            first_unplanned,
            ..
        } = load;
        let Some(service) = settings.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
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
            let mut lent = ServiceLent { service, world };
            let _ = t3dd_command::apply_global_writes(
                &self.commands,
                global.input(
                    &mut lent,
                    &mut *boundary.steps,
                    tick,
                    global_record.as_mut(),
                    NO_DEADLINE,
                ),
            );
        }
        let Some(mut version) = service.close_pass(&self.commands) else {
            return Ok(ExclusiveOutcome::Continue);
        };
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

/// Fixed (sentinel): no deadline for the global commands of S2: every element of the pass may
/// begin, the clock of the registry the deadline is read on being its own.
const NO_DEADLINE: Nanos = Nanos(u64::MAX);

/// What node S2 lends the global commands, as resources: the settings service, then the world
/// of the main track for every other type. Borrowed from the lot for the pass only.
struct ServiceLent<'a> {
    service: &'a mut SettingsService,
    world: &'a mut World,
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
}

/// Node S5, the trim: what the settings service released is freed, off the frame of the
/// track's steps; when the demand of the lot carries the trim (`ServiceDemand::TRIM`), and only
/// then, the world of the track gives back what it keeps beyond its need (`World::trim`), and
/// the journal says how much. A lot without the trim pays one read of its demand.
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
        let asked = lot
            .service
            .bundle
            .as_ref()
            .is_some_and(|bundle| bundle.demand.contains(ServiceDemand::TRIM));
        if asked {
            trim_world(&mut lot.world);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The trim of `world`, asked by the demand of the lot: everything the world keeps beyond its
/// need — the pools and the buffers, `TrimScope::All` — since the lot of service is the moment
/// it is out of a step; the nudge of the allocator is not the world's. Off the steady state:
/// the report allocates.
fn trim_world(world: &mut t3dd_ecs::World) {
    let mut report = TrimReport::new();
    match world.trim(TrimScope::All, &mut report) {
        Ok(()) => t3dd_journal::journal!(
            info,
            "frame",
            "the trim of the world gave back {} bytes",
            report.total_bytes()
        ),
        Err(error) => t3dd_journal::journal!(
            warn,
            "frame",
            "the trim of the world failed ({}): the world keeps it until a trim is asked again",
            error.code().as_str()
        ),
    }
}

/// Node S6, the end of the lot: the deadline of the settings service, written in the return
/// of the lot, which the conductor keeps in its sleep (amendment 7, point 6). The last node of
/// the graph.
pub(crate) struct ServiceEnd;

impl ExclusiveTask for ServiceEnd {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        if let Some(load) = lot.service.main.as_deref_mut() {
            load.due = ServiceDue(load.settings.as_deref().and_then(SettingsService::next_due));
        }
        Ok(ExclusiveOutcome::Finish)
    }
}
