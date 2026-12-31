//! The nodes of the modules in the service lot of the main track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8;
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7), which the recipe of the graphs places (`GraphRecipe::compile`).
//!
//! - **Node S3, the modules**: exclusive, it reaches the lot in `&mut`; the host of the modules
//!   travels in the load of the facade (`ServiceBundle::load`), lent to every lot of the main
//!   track, and node S3 serves it (`ModuleHost::serve`) with the world of the track, the
//!   settings service and the budget of the lot. In a lot that came without the host, it
//!   still takes the sets that changed, so that no pass piles up, notes that they are to be
//!   told, and says it in the journal (`module.host_not_lent`). At the end of the node, the
//!   nearest due of service of the modules goes in the load of the main track
//!   (`MainServiceLoad::modules_due`), which node S6 puts in the deadline of the lot; `None` in
//!   a lot that came without the host. Before its pass, the host is given the nominal step of
//!   the main track (`ModuleHost::set_main_step`), the default of its gaps; after it, what the
//!   pass did is added to the progress of the lot (`ServiceLoad::progress`).
//! - **The trim of the modules, the exclusive part of S5**: when the demand of the lot carries
//!   the trim, each module running and present gives back what it keeps, from where the last
//!   trim stopped; a module stopped by node S3 of the same lot is skipped; a trim that gave
//!   something back adds one to the progress of the lot. What the modules give up is not freed
//!   there: it leaves with the lot (`ServiceLoad::free_apart`), with what node S5 gave up, for a
//!   worker of the background.
//!
//! A lot of the main track pays, at node S3, the test of an `Option`, one downcast, what
//! `ModuleHost::serve` pays at rest and the write of an `Option`; at the trim, the test of the
//! demand.

use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{MonotonicClock, NanoDuration};
use t3dd_ecs::RoomToFree;
use t3dd_frame::conductor::{LotTrim, MainServiceLoad, ServiceBundle, ServiceDemand, TrackLot};
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::contract::ServiceContext;
use crate::host::{ModuleBoard, ModuleHost, ServeLent};

/// The lot of a track, from the input of a run.
fn lot_of(input: &mut dyn RunInput) -> Result<&mut TrackLot, TaskFault> {
    input
        .as_any_mut()
        .downcast_mut::<TrackLot>()
        .ok_or(TaskFault {
            code: crate::codes::NOT_A_TRACK_LOT,
        })
}

/// The host of the modules the facade lends the lot, if it lends it.
fn host_of(bundle: &mut Option<ServiceBundle>) -> Option<&mut ModuleHost> {
    bundle.as_mut()?.load.as_mut()?.downcast_mut::<ModuleHost>()
}

/// The trim the facade asked of the lot, when it waits for an answer.
fn asked_trim(bundle: &mut Option<ServiceBundle>) -> Option<&mut LotTrim> {
    bundle.as_mut()?.trim.as_deref_mut()
}

/// Node S3 of the service lot: the modules. It holds the board of its host, so that a lot
/// that came without the host loses no set changed.
#[derive(Debug)]
pub(crate) struct ModuleServiceNode {
    board: Arc<ModuleBoard>,
}

impl ModuleServiceNode {
    /// The node of the host whose board is `board`.
    pub(crate) fn new(board: Arc<ModuleBoard>) -> Self {
        Self { board }
    }
}

impl ExclusiveTask for ModuleServiceNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let track = lot.track();
        let step = NanoDuration(lot.plan.step.duration_ns);
        let TrackLot { world, service, .. } = lot;
        let (settings, budget, modules_due, output) = match service.main.as_deref_mut() {
            Some(MainServiceLoad {
                settings,
                budget,
                modules_due,
                output,
                ..
            }) => (
                settings.as_deref_mut(),
                Some(*budget),
                Some(modules_due),
                output.as_ref(),
            ),
            None => (None, None, None, None),
        };
        let Some(host) = host_of(&mut service.bundle) else {
            // Off the steady state: a fault of the facade, said and counted. No due of a module
            // is given: a due passed would make the conductor run lots for nothing; the first
            // lot that lends the host gives it again.
            self.board.take_missed(settings);
            if let Some(modules_due) = modules_due {
                *modules_due = None;
            }
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                code = crate::codes::HOST_NOT_LENT,
                "a lot of the main track {} came without the host of the modules; the sets that changed are told, and the dues of the modules given, at the first lot that lends it",
                track.to_raw()
            );
            return Ok(ExclusiveOutcome::Continue);
        };
        host.set_main_step(step);
        let report = host.serve(
            &mut ServiceContext {
                track,
                world,
                output,
            },
            ServeLent { settings, budget },
        );
        service.progress = service.progress.saturating_add(report.work());
        if let Some(modules_due) = modules_due {
            *modules_due = host.service_due();
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The exclusive part of node S5 for the modules: their trim, when the demand of the lot
/// carries it.
pub(crate) struct ModuleTrimNode {
    clock: MonotonicClock,
}

impl ModuleTrimNode {
    /// The node, with the clock of the engine its journal line is dated by.
    pub(crate) fn new(clock: MonotonicClock) -> Self {
        Self { clock }
    }
}

impl ExclusiveTask for ModuleTrimNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let asked = lot
            .service
            .bundle
            .as_ref()
            .is_some_and(|bundle| bundle.demand.contains(ServiceDemand::TRIM));
        if !asked {
            return Ok(ExclusiveOutcome::Continue);
        }
        let end = lot.service.main.as_deref().map(|load| load.budget.end());
        let scope = asked_trim(&mut lot.service.bundle).map_or(TrimScope::All, |trim| trim.scope());
        let Some(host) = host_of(&mut lot.service.bundle) else {
            // Without the host, no module gives anything back: the answer does not wait for it.
            if let Some(trim) = asked_trim(&mut lot.service.bundle) {
                trim.modules_ran(&TrimReport::new(), true);
            }
            return Ok(ExclusiveOutcome::Continue);
        };
        // Off the steady state: the report allocates.
        let started = self.clock.now();
        let mut report = TrimReport::new();
        let mut gone = RoomToFree::default();
        let finished = host.trim(scope, &mut report, &mut gone, end);
        // What the modules gave up leaves with the lot, freed by a worker of the background.
        lot.service.free_apart(gone);
        // The answer of the trim asked, when one waits for it: the bytes of this lot only.
        if let Some(trim) = asked_trim(&mut lot.service.bundle) {
            trim.modules_ran(&report, finished);
        }
        if report.total_bytes() > 0 {
            lot.service.progress = lot.service.progress.saturating_add(1);
        }
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            "the trim of the modules gave back {} bytes in {} ns{}",
            report.total_bytes(),
            self.clock.now().saturating_since(started).0,
            if finished {
                ""
            } else {
                "; it goes on at the next lot"
            }
        );
        Ok(ExclusiveOutcome::Continue)
    }
}
