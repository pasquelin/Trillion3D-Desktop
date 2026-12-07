//! The measure of the costs of the propagation of the placement on this machine
//! (`docs/design/core.md` amendment 25 point 15, `frame.md` amendment 12 point 71): a task on the
//! workers of the frame, off every step, once per process and again at each change of the
//! topology the scheduler runs on (`task.topology.changed`); kept by the process, so that a
//! second host takes it without measuring, and handed to the conductor at the return of a lot of
//! service of the main track, which completes it with the frame workers and the calibrated wake of
//! the scheduler and gives it to each world. The measure times both forms on a world of its own
//! (`t3dd_ecs::spatial::calibrate_propagation`), shaped by `ecs.spatial.calibration_*`.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::EngineError;
use t3dd_collections::BoundedQueue;
use t3dd_ecs::settings::{EcsSpatialSettings, SpatialRules};
use t3dd_ecs::spatial::{PropagationCosts, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{EcsRules, FrozenTypes, TypeRegistry};
use t3dd_module::{ModuleBoard, ModuleDemand};
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::{Band, Scheduler, TaskTraits};

use crate::boot::error;
use crate::settings::resolved;

/// The measure the process keeps: taken by every host of the process, replaced at a change of the
/// topology. Read at the start of a host and written by the task of the measure, never on the
/// path of an image.
static MEASURED: Mutex<Option<PropagationCosts>> = Mutex::new(None);

/// For the tests: the measures made by the process.
#[cfg(test)]
pub(crate) static MEASURES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Fixed (structure): one place in the passage to the conductor; the last measure wins.
const ONE_PLACE: NonZeroUsize = NonZeroUsize::MIN;

/// What the task of the measure reads: a world of the module `spatial` alone, made with the rules
/// of the main world, its tree shaped by `ecs.spatial.calibration_*`.
struct MeasureInputs {
    types: FrozenTypes,
    rules: EcsRules,
    spatial: SpatialRules,
}

/// What the measure shares between the facade, its task and the job of `task.*`.
struct MeasureShared {
    inputs: MeasureInputs,
    /// The measure not yet handed to the conductor.
    out: BoundedQueue<PropagationCosts>,
    /// A task of the measure is posted and has not ended.
    in_flight: AtomicBool,
    /// The topology changed since the last measure was posted: one is due.
    due: AtomicBool,
    /// Raised when a measure is to be handed, so that a lot of the main track comes back.
    board: Arc<ModuleBoard>,
}

/// The measure of the costs of the propagation of a host that runs a conductor.
pub(crate) struct PropagationMeasure {
    shared: Arc<MeasureShared>,
}

/// What follows the topology for the measure: the job of `task.*` tells it when the scheduler
/// took a topology that changed what the process may use.
#[derive(Clone)]
pub(crate) struct TopologyFollow {
    shared: Arc<MeasureShared>,
}

impl TopologyFollow {
    /// The scheduler took a topology that changed (`task.topology.changed`): a measure is due,
    /// posted at the return of the next lot of the main track, which the work raised asks.
    pub(crate) fn topology_changed(&self) {
        self.shared.due.store(true, Ordering::SeqCst);
        self.shared.board.raise(ModuleDemand::WORK);
    }
}

impl PropagationMeasure {
    /// The measure of a host whose main world is made with `rules`, the registry resolved: the
    /// one the process keeps, handed at the first return of a lot of the main track; none kept,
    /// a task posted on the workers of the frame.
    ///
    /// # Errors
    ///
    /// The types of the module `spatial` refused at their freeze.
    pub(crate) fn start(
        registry: &SettingsRegistry,
        rules: EcsRules,
        board: Arc<ModuleBoard>,
        scheduler: &Scheduler,
    ) -> Result<Self, EngineError> {
        let mut types = TypeRegistry::new();
        types.declare(&SPATIAL_TYPES);
        types.declare_resources(&SPATIAL_RESOURCES);
        let types = types.freeze().map_err(|refused| {
            error::part("the types of the measure of the propagation", &refused)
        })?;
        let spatial = SpatialRules::from_settings(&resolved::<EcsSpatialSettings>(
            registry,
            EcsSpatialSettings::DECL,
        ));
        let measure = Self {
            shared: Arc::new(MeasureShared {
                inputs: MeasureInputs {
                    types,
                    rules,
                    spatial,
                },
                out: BoundedQueue::new(ONE_PLACE),
                in_flight: AtomicBool::new(false),
                due: AtomicBool::new(false),
                board,
            }),
        };
        let kept = *MEASURED.lock().unwrap_or_else(PoisonError::into_inner);
        match kept {
            Some(costs) => {
                // Handed at the return of the lot of the main track the work asks.
                super::put_last(&measure.shared.out, costs);
                measure.shared.board.raise(ModuleDemand::WORK);
            }
            None => measure.post(scheduler),
        }
        Ok(measure)
    }

    /// What the job of `task.*` tells of the topology.
    pub(crate) fn follow(&self) -> TopologyFollow {
        TopologyFollow {
            shared: Arc::clone(&self.shared),
        }
    }

    /// At the return of a lot of the main track: a measure due posted, unless one is in flight,
    /// which then posts it at the return after its end. One atomic load when none is due.
    pub(crate) fn post_due(&self, scheduler: &Scheduler) {
        let shared = &self.shared;
        if shared.due.load(Ordering::SeqCst) && !shared.in_flight.load(Ordering::SeqCst) {
            shared.due.store(false, Ordering::SeqCst);
            self.post(scheduler);
        }
    }

    /// The measure not yet handed to the conductor, once: one atomic load when none waits.
    pub(crate) fn take(&self) -> Option<PropagationCosts> {
        self.shared.out.pop()
    }

    /// Posts the task of the measure on the workers of the frame. Without a worker of the frame,
    /// none is posted: the conductor would play it on its own thread, between two images, which
    /// no image may wait for; the next change of the topology tries again. A post refused is said,
    /// and the next change of the topology tries again.
    fn post(&self, scheduler: &Scheduler) {
        if scheduler.worker_counts().frame == 0 {
            t3dd_journal::journal!(
                info,
                "engine",
                "the costs of the propagation are not measured: no worker of the frame"
            );
            return;
        }
        if self.shared.in_flight.swap(true, Ordering::SeqCst) {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let posted = scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_context| measure_body(&shared)),
        );
        if let Err(refused) = posted {
            self.shared.in_flight.store(false, Ordering::SeqCst);
            t3dd_journal::journal!(
                warn,
                "engine",
                "the measure of the costs of the propagation was not posted: {}",
                refused.to_string()
            );
        }
    }
}

/// Lowers the flight of the measure at whatever end of its task — its end, or a panic that
/// unwinds —, then asks the lot that hands a measure, or posts one due meanwhile.
struct InFlight<'a>(&'a MeasureShared);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.in_flight.store(false, Ordering::SeqCst);
        self.0.board.raise(ModuleDemand::WORK);
    }
}

/// The task of the measure: both forms timed on a world of their own, the costs kept by the
/// process and put in the passage to the conductor. A measure refused is said; the worlds keep
/// the series until the next one.
fn measure_body(shared: &MeasureShared) {
    let _flight = InFlight(shared);
    let _zone = t3dd_profiling::cpu_zone!("engine measure of the propagation");
    let inputs = &shared.inputs;
    // The frame workers and the wake are the conductor's to complete: it reads them when it takes
    // the measure.
    match t3dd_ecs::spatial::calibrate_propagation(
        &inputs.types,
        &inputs.rules,
        &inputs.spatial,
        0,
        0.0,
    ) {
        Ok(costs) => {
            #[cfg(test)]
            MEASURES.fetch_add(1, Ordering::SeqCst);
            *MEASURED.lock().unwrap_or_else(PoisonError::into_inner) = Some(costs);
            super::put_last(&shared.out, costs);
        }
        Err(refused) => t3dd_journal::journal!(
            warn,
            "engine",
            "the costs of the propagation were not measured: {}",
            refused.to_string()
        ),
    }
}

/// For the tests: the process forgets its measure, as a process that never measured.
#[cfg(test)]
pub(crate) fn forget_measure() {
    *MEASURED.lock().unwrap_or_else(PoisonError::into_inner) = None;
}
