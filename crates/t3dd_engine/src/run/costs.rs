//! The measure of the costs of the propagation of the placement on this machine
//! (`docs/design/core.md` amendment 25 point 15, `frame.md` amendment 12 point 71): a task on the
//! workers of the frame, off every step, once per process and again at each change of the
//! topology the scheduler runs on (`task.topology.changed`); kept by the process, so that a
//! second host on the same machine takes it without measuring, and handed to the conductor at
//! the return of a lot of service of the main track, which completes it with the frame workers
//! and the calibrated wake of the scheduler and gives it to each world. The measure times both
//! forms on a world of its own (`t3dd_ecs::spatial::calibrate_propagation`), shaped by
//! `ecs.spatial.calibration_*`.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::EngineError;
use t3dd_collections::BoundedQueue;
use t3dd_ecs::settings::{EcsSpatialSettings, SpatialRules};
use t3dd_ecs::spatial::{PropagationCosts, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{EcsRules, FrozenTypes, TypeRegistry, foundation_systems};
use t3dd_module::{ModuleBoard, ModuleDemand};
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::{Band, Scheduler, TaskError, TaskTraits};
use t3dd_topology::CpuTopology;

use crate::boot::error;
use crate::settings::resolved;

/// The measure the process keeps, with the topology and the rules it was made on: taken by every
/// host of the process on the same machine (`CpuTopology::same_machine`) whose world lays its
/// rows the same way and whose tree is shaped the same, replaced at a change of the topology.
/// Read at the start of a host and written by the task of the measure, never on the path of an
/// image.
static MEASURED: Mutex<Option<Measured>> = Mutex::new(None);

/// A measure the process keeps, and what it was made on.
struct Measured {
    topology: CpuTopology,
    chunks: ChunkShape,
    spatial: SpatialRules,
    costs: PropagationCosts,
}

/// What the measure reads of the rules of the world: the shape of its chunks, which lays the
/// rows a propagation walks. The other rules (entities, the log, the events) leave the costs of
/// one node as they are.
#[derive(Clone, Copy, PartialEq, Debug)]
struct ChunkShape {
    target_bytes: u32,
    min_rows: u32,
    max_rows: u32,
}

impl ChunkShape {
    fn of(rules: &EcsRules) -> Self {
        Self {
            target_bytes: rules.chunk_target(),
            min_rows: rules.chunk_min_rows,
            max_rows: rules.chunk_max_rows,
        }
    }
}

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
    /// The topology changed since the last measure was posted, a post was refused, or none could
    /// be posted without a worker of the frame: one is due.
    due: AtomicBool,
    /// That the measure waits for two workers of the frame and a cost of a wake was said: once,
    /// until it is given.
    wait_said: AtomicBool,
    /// The topology the scheduler runs on, as the start and the job of `task.*` told it: the one
    /// a measure is made on. Taken by them and by the task of the measure, never by an image.
    topology: Mutex<CpuTopology>,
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
    /// The scheduler took `topology`, which changed what the process may use
    /// (`task.topology.changed`): a measure is due, posted at the return of the next lot of the
    /// main track, which the work raised asks; a measure in flight on the topology before is
    /// dropped at its end.
    pub(crate) fn topology_changed(&self, topology: CpuTopology) {
        *self
            .shared
            .topology
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = topology;
        // The measure the process kept was made on the topology before: replaced, never given
        // again.
        *MEASURED.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.shared.due.store(true, Ordering::SeqCst);
        self.shared.board.raise(ModuleDemand::WORK);
    }

    /// The scheduler took new values of `task.*`, its topology kept: a measure still due — none
    /// could be posted without a worker of the frame — is asked again, since workers of the
    /// frame may have come. One atomic load when none is due.
    pub(crate) fn applied(&self) {
        if self.shared.due.load(Ordering::SeqCst) {
            self.shared.board.raise(ModuleDemand::WORK);
        }
    }
}

/// For the tests: a host measures even when its main world holds no placement, so that the
/// measure and its way to the conductor are seen before every world holds the module `spatial`.
#[cfg(test)]
pub(crate) static MEASURE_ANY_WORLD: AtomicBool = AtomicBool::new(false);

impl PropagationMeasure {
    /// Whether a host whose main world has the types `types` measures: only when that world
    /// propagates the placement (`core.md` amendment 38 point 6 (b)); otherwise no world would
    /// take the costs, and handing them would cost lots of service for nothing.
    pub(crate) fn wanted(types: &FrozenTypes) -> bool {
        #[cfg(test)]
        if MEASURE_ANY_WORLD.load(Ordering::SeqCst) {
            return true;
        }
        !foundation_systems(types).is_empty()
    }

    /// The measure of a host whose main world is made with `rules`, its scheduler started on
    /// `topology`, the registry resolved: the one the process keeps for the same machine, handed
    /// at the first return of a lot of the main track; none kept, a task posted on the workers
    /// of the frame, which the start does not wait for.
    ///
    /// # Errors
    ///
    /// The types of the module `spatial` refused at their freeze.
    pub(crate) fn start(
        registry: &SettingsRegistry,
        (rules, topology): (EcsRules, &CpuTopology),
        board: Arc<ModuleBoard>,
        scheduler: &Scheduler,
    ) -> Result<Self, EngineError> {
        let types = spatial_types().map_err(|refused| {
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
                wait_said: AtomicBool::new(false),
                topology: Mutex::new(topology.clone()),
                board,
            }),
        };
        if measure.post(scheduler) {
            // The measure kept, handed at the return of the lot of the main track the work asks.
            measure.shared.board.raise(ModuleDemand::WORK);
        }
        Ok(measure)
    }

    /// The measure the process keeps for this machine, these chunks and this placement, if any.
    fn kept(&self) -> Option<PropagationCosts> {
        let inputs = &self.shared.inputs;
        let topology = self
            .shared
            .topology
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        MEASURED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|kept| {
                kept.topology.same_machine(&topology)
                    && kept.chunks == ChunkShape::of(&inputs.rules)
                    && kept.spatial == inputs.spatial
            })
            .map(|kept| kept.costs)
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
            let _handed = self.post(scheduler);
        }
    }

    /// The measure not yet handed to the conductor, once: one atomic load when none waits.
    pub(crate) fn take(&self) -> Option<PropagationCosts> {
        self.shared.out.pop()
    }

    /// Gives the conductor a measure, once the workers of the frame are two or more
    /// (`Scheduler::frame_shares_work`) and the wake, calibrated at the start, is known
    /// (`wake_cost`): the one the process keeps for this machine, put in the passage at once —
    /// whether it was, which a lot then hands —, or one posted on the workers of the frame. With
    /// fewer workers, none is made, by choice (the conductor's decision, DEC-090): one worker has
    /// no other to share the propagation with, which stays in series. Without a cost of a wake (a
    /// start that could not calibrate it), the conductor would never complete a measure. In
    /// both cases, said once, the measure stays due, given at a later return of a lot of the main
    /// track, which the job of `task.*` asks when the workers of the frame come. A post refused
    /// for a full shelf is said and due again.
    fn post(&self, scheduler: &Scheduler) -> bool {
        if !scheduler.frame_shares_work() || scheduler.wake_cost().is_none() {
            self.shared.due.store(true, Ordering::SeqCst);
            if !self.shared.wait_said.swap(true, Ordering::SeqCst) {
                t3dd_journal::journal!(
                    info,
                    "engine",
                    "the costs of the propagation are not measured: fewer than two workers of the frame, or no cost of a wake"
                );
            }
            return false;
        }
        if let Some(costs) = self.kept() {
            self.shared.wait_said.store(false, Ordering::SeqCst);
            super::put_last(&self.shared.out, costs);
            return true;
        }
        self.shared.wait_said.store(false, Ordering::SeqCst);
        if self.shared.in_flight.swap(true, Ordering::SeqCst) {
            return false;
        }
        let shared = Arc::clone(&self.shared);
        let posted = scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_context| measure_body(&shared)),
        );
        if let Err(refused) = posted {
            self.shared.in_flight.store(false, Ordering::SeqCst);
            if matches!(refused, TaskError::QueueFull | TaskError::PoolFull) {
                self.shared.due.store(true, Ordering::SeqCst);
            }
            t3dd_journal::journal!(
                warn,
                "engine",
                "the measure of the costs of the propagation was not posted: {}",
                refused.to_string()
            );
        }
        false
    }
}

/// Lowers the flight of the measure at whatever end of its task — its end, or a panic that
/// unwinds —, then asks a lot of the main track only when it has something to do: hand the
/// measure put in the passage, or post one due meanwhile.
struct InFlight<'a> {
    shared: &'a MeasureShared,
    handed: bool,
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.shared.in_flight.store(false, Ordering::SeqCst);
        if self.handed || self.shared.due.load(Ordering::SeqCst) {
            self.shared.board.raise(ModuleDemand::WORK);
        }
    }
}

/// The types of a world of the module `spatial`: those every world holds once they hold it, or
/// those of the foundation with it.
fn spatial_types() -> Result<FrozenTypes, t3dd_ecs::EcsError> {
    let every_world = TypeRegistry::new().freeze()?;
    if !foundation_systems(&every_world).is_empty() {
        return Ok(every_world);
    }
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.freeze()
}

/// The task of the measure: both forms timed on a world of their own, the costs kept by the
/// process with the topology they were made on and put in the passage to the conductor; a
/// measure ended after the topology changed again is dropped, the next one being due. A measure
/// refused is said; the worlds keep the series until the next one.
fn measure_body(shared: &MeasureShared) {
    let mut flight = InFlight {
        shared,
        handed: false,
    };
    let _zone = t3dd_profiling::cpu_zone!("engine measure of the propagation");
    let topology = shared
        .topology
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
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
        Ok(_) if shared.due.load(Ordering::SeqCst) => {}
        Ok(costs) => {
            #[cfg(test)]
            MEASURES.fetch_add(1, Ordering::SeqCst);
            *MEASURED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Measured {
                topology,
                chunks: ChunkShape::of(&inputs.rules),
                spatial: inputs.spatial,
                costs,
            });
            super::put_last(&shared.out, costs);
            flight.handed = true;
        }
        Err(refused) => t3dd_journal::journal!(
            warn,
            "engine",
            "the costs of the propagation were not measured: {}",
            refused.to_string()
        ),
    }
}

#[cfg(test)]
impl PropagationMeasure {
    /// For the tests: the topology the next measure is made on.
    pub(crate) fn topology(&self) -> CpuTopology {
        self.shared
            .topology
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// For the tests: the process forgets its measure, as a process that never measured.
#[cfg(test)]
pub(crate) fn forget_measure() {
    *MEASURED.lock().unwrap_or_else(PoisonError::into_inner) = None;
}
