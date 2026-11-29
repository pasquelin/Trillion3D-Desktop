//! The nodes of the modules in the service lot of a track (`docs/design/frame.md` §3.8;
//! `docs/design/core.md` §3.7), and the graphs of a track compiled for its modules.
//!
//! - **Node S3, the modules**: exclusive, it reaches the lot in `&mut`; the host of the modules
//!   travels in the load of the facade (`ServiceBundle::load`) and node S3 serves it
//!   (`ModuleHost::serve`) with the world of the track, the settings service of the main track
//!   and its share of the budget of the lot, `module.install_budget_fraction`.
//! - **The trim of the modules, the exclusive part of S5**: when the demand of the lot carries
//!   the trim, each module running and present gives back what it keeps; a module stopped by
//!   node S3 of the same lot is skipped.
//!
//! A lot without the host of the modules pays, at each of these nodes, the test of an
//! `Option` and one downcast.

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{MonotonicClock, NanoDuration, Nanos};
use t3dd_ecs::AuthorityCheck;
use t3dd_frame::conductor::{ServiceDemand, TrackLot};
use t3dd_frame::service::{CompiledTrackGraphs, ServiceTemplate};
use t3dd_frame::step::{StepTarget, StepTemplate};
use t3dd_frame::track::FrameError;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, Scheduler, TaskContext, TaskFault};

use crate::contract::ServiceContext;
use crate::host::{ModuleHost, ServeLent};

t3dd_base::error_code!(
    /// A node of the modules received an input that is not the lot of a track.
    pub NOT_A_TRACK_LOT = "module.not_a_track_lot"
);

/// The lot of a track, from the input of a run.
fn lot_of(input: &mut dyn RunInput) -> Result<&mut TrackLot, TaskFault> {
    input
        .as_any_mut()
        .downcast_mut::<TrackLot>()
        .ok_or(TaskFault {
            code: NOT_A_TRACK_LOT,
        })
}

/// The host of the modules the facade lends the lot, if it lends it.
fn host_of(lot: &mut TrackLot) -> Option<&mut ModuleHost> {
    lot.service
        .bundle
        .as_mut()?
        .load
        .as_mut()?
        .downcast_mut::<ModuleHost>()
}

/// Node S3 of the service lot: the modules.
#[derive(Clone, Copy, Debug, Default)]
pub struct ModuleServiceNode;

impl ExclusiveTask for ModuleServiceNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let track = lot.track();
        let TrackLot { world, service, .. } = lot;
        let Some(host) = service
            .bundle
            .as_mut()
            .and_then(|bundle| bundle.load.as_mut())
            .and_then(|load| load.downcast_mut::<ModuleHost>())
        else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let main = service.main.as_deref_mut();
        let deadline = main.as_ref().map(|load| {
            share_end(
                load.budget.started,
                load.budget.duration,
                host.install_share(),
            )
        });
        let settings = main.and_then(|load| load.settings.as_deref_mut());
        host.serve(
            &mut ServiceContext { track, world },
            ServeLent { settings, deadline },
        );
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The instant node S3 stops at: `share` of a lot of `duration` begun at `started`, rounded
/// down.
fn share_end(started: Nanos, duration: NanoDuration, share: f64) -> Nanos {
    let part = t3dd_base::noise::whole_of(t3dd_base::noise::real(duration.0) * share);
    Nanos(started.0.saturating_add(part))
}

/// The exclusive part of node S5 for the modules: their trim, when the demand of the lot
/// carries it.
pub struct ModuleTrimNode {
    clock: MonotonicClock,
}

impl ModuleTrimNode {
    /// The node, with the clock of the engine its journal line is dated by.
    pub fn new(clock: MonotonicClock) -> Self {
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
        let Some(host) = host_of(lot) else {
            return Ok(ExclusiveOutcome::Continue);
        };
        // Off the steady state: the report allocates.
        let started = self.clock.now();
        let mut report = TrimReport::new();
        host.trim(TrimScope::All, &mut report);
        t3dd_journal::journal!(
            info,
            "module",
            "the trim of the modules gave back {} bytes in {} ns",
            report.total_bytes(),
            self.clock.now().saturating_since(started).0
        );
        Ok(ExclusiveOutcome::Continue)
    }
}

impl ModuleHost {
    /// The share of the service lot node S3 takes: `module.install_budget_fraction`.
    pub(crate) fn install_share(&self) -> f64 {
        self.values.install_budget_fraction
    }

    /// The graphs of a track compiled for the modules installed, off the frame: the graph of
    /// its steps, assembled from `template` with the families of the modules and their systems
    /// in the order of the project, for `target`; and its graph of service. With `authority`,
    /// the graphs of a mode of authority the world of the track waits for: the target is
    /// compiled for it, and the graphs carry it, so that node S6 sets it on the world before it
    /// binds them.
    ///
    /// # Errors
    ///
    /// The families of the modules refused (`setting.out_of_range`), the template refused the
    /// systems, or the scheduler refused a graph.
    pub fn compile_track_graphs(
        &self,
        scheduler: &Scheduler,
        template: StepTemplate,
        target: StepTarget<'_>,
        service: ServiceTemplate,
        authority: Option<AuthorityCheck>,
    ) -> Result<CompiledTrackGraphs, FrameError> {
        let target = StepTarget {
            authority: authority.unwrap_or(target.authority),
            ..target
        };
        let step = template
            .with_families(self.families()?)
            .assemble(&target, &self.step_systems())?
            .compile(scheduler, None)?;
        let service = service.compile(scheduler)?;
        Ok(CompiledTrackGraphs {
            step: Some(step),
            service: Some(service),
            authority,
        })
    }
}
