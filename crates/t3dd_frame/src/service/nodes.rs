//! The nodes of the graph of service (`docs/design/frame.md` §3.8, amendment 7), each
//! exclusive: it receives the lot of its track, in `&mut`, while no other node runs.

use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::HasErrorCode;
use t3dd_base::{MonotonicClock, TickIndex};
use t3dd_command::Registry;
use t3dd_settings::PublishTarget;
use t3dd_settings::commands::SettingsService;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::conductor::{MainServiceLoad, ServiceDemand, ServiceDue};
use crate::step::lot_of;

/// Node S1, the intake of the settings service: the lot begins, the buffers the tracks and the
/// stages applied go back to the service (the main track's own list, those the conductor
/// exchanged at launch, and those the route kept for a target gone), then the entries waiting
/// are applied.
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
            ..
        } = load;
        let Some(service) = settings.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        service.begin_lot(self.clock.now(), &self.commands);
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
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Node S2, the publication of the settings: the pass of the lot closes, which gives one
/// version at most; each of its buffers goes on the route, a track's dated at the first step
/// the track had not planned when the lot left (step 0 for a track the conductor does not
/// know yet: born in this lot); a profile's goes back to the service at once, no owner holding
/// copies per profile in P1; then the shell of the version goes back.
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
        let Some(load) = lot.service.main.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let MainServiceLoad {
            settings,
            route,
            first_unplanned,
            ..
        } = load;
        let Some(service) = settings.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let Some(mut version) = service.close_pass(&self.commands) else {
            return Ok(ExclusiveOutcome::Continue);
        };
        for delta in version.drain() {
            let target = delta.target();
            let at = match target {
                PublishTarget::Track(track) => first_unplanned
                    .iter()
                    .find(|(of, _)| *of == track)
                    .map_or(TickIndex(0), |(_, at)| *at),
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
            "frame.service_trimmed: the world gave back {} bytes",
            report.total_bytes()
        ),
        Err(error) => t3dd_journal::journal!(
            warn,
            "frame",
            "the trim of the world failed ({}): it is asked again at the next trim",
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
