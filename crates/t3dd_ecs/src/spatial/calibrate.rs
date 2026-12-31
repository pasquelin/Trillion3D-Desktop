//! The calibration of the propagation (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.12): on the machine where the
//! world runs, out of a frame, the cost of one node by each form, timed on a tree of trial, so
//! that the choice between them at each step follows this machine and no threshold written for
//! another. The tree is made in one creation batch (its keeper builds it once: a cost linear
//! in its nodes), and each timed run moves its root first, so that every row is computed and
//! written.
//!
//! It supposes no fineness of the clock nor a machine at rest: it reads the tick of the clock
//! first, the smallest of `ecs.spatial.calibration_tick_reads` gaps between successive changes
//! of its reading (one gap may hold a pause of the thread); then, from a change of the clock, it
//! repeats each timed computation until it covers `ecs.spatial.calibration_min_ticks` ticks,
//! and divides by the repetitions. Only the computation is timed, with the move of the root
//! that comes before each one (a row written, the same for both forms, so that every row is
//! computed): the plan of the tree is made once per round, before the clock starts. The cost of
//! a form is the fastest of `ecs.spatial.calibration_rounds` rounds, none of them a warm-up.
//! In all it lasts at least 2 forms × rounds × ticks. It runs off the frame, and its caller gives
//! the costs to the frame conductor (`FrameConductor::set_propagation_costs`), which hands them
//! to each world at the lots of service of its track (`World::set_propagation_costs`); the world
//! refuses a cost that is not finite and strictly positive.

use t3dd_base::MonotonicClock;
use t3dd_base::noise::real;
use t3dd_math::{AXES, Quat, Vec3, WorldPosition};
use t3dd_tasks::NodeRank;

use crate::change::NodeSet;
use crate::deferred::CreationBatch;
use crate::entity::EntityHandle;
use crate::entity::observer::BatchOrigin;
use crate::entity::world::World;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::rules::EcsRules;
use crate::settings::EcsSpatialSettings;
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{GlobalPlacement, ParentLink, Placement};
use crate::spatial::propagate::{PropagationForm, Ran, Run, plan_trees, run_blocks};
use crate::spatial::rows::write_row;
use crate::spatial::table::{HierarchyTable, PropagationCosts};

/// What a calibration found: the costs, and what its tree and its runs were.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Calibration {
    /// The costs.
    pub(crate) costs: PropagationCosts,
    /// The applications of changes of structure its keeper built trees for.
    pub(crate) applications: u64,
    /// The nodes and the depth of its tree.
    pub(crate) nodes: u32,
    pub(crate) depth: u16,
    /// The rounds of both forms.
    pub(crate) rounds: u32,
    /// The timed runs of both forms, their repetitions all counted.
    pub(crate) repetitions: u32,
    /// The tick of the clock it read, in nanoseconds.
    pub(crate) tick_ns: u64,
    /// What the last timed run of each form did.
    pub(crate) in_series: Ran,
    pub(crate) by_depths: Ran,
}

/// The costs of one node by each form of the propagation on this machine, timed on a world of
/// the types `types` made with `rules`, its tree shaped
/// by `spatial` (`ecs.spatial.calibration_*`), with the frame workers `workers` and the cost of
/// a wake `wake_ns` the scheduler gives. Out of a frame: it makes a world of its own, then
/// drops it.
///
/// # Errors
///
/// The world, its tree of trial or one of its steps could not be made (the error of the world,
/// of the creation batch, `Busy`, `NoSuchRow`).
pub fn calibrate_propagation(
    types: &FrozenTypes,
    rules: &EcsRules,
    spatial: &EcsSpatialSettings,
    workers: u32,
    wake_ns: f64,
) -> Result<PropagationCosts, EcsError> {
    calibrate_on_machine(types, rules, spatial, (workers, wake_ns)).map(|found| found.costs)
}

/// `calibrate` on the monotonic clock of the machine.
pub(crate) fn calibrate_on_machine(
    types: &FrozenTypes,
    rules: &EcsRules,
    spatial: &EcsSpatialSettings,
    scheduler: (u32, f64),
) -> Result<Calibration, EcsError> {
    let clock = MonotonicClock::start();
    calibrate(types, rules, spatial, scheduler, &|| clock.now().0)
}

/// What the timed runs of a calibration counted, both forms together.
#[derive(Default)]
struct Tally {
    /// The moves of the root: one before the plan of each round, and one before each run.
    moves: u32,
    /// The timed runs, their repetitions all counted.
    repetitions: u32,
    /// The rounds.
    rounds: u32,
}

/// `calibrate_propagation` on the clock `clock`, read in nanoseconds: with what its tree and
/// its runs were.
pub(crate) fn calibrate(
    types: &FrozenTypes,
    rules: &EcsRules,
    spatial: &EcsSpatialSettings,
    scheduler: (u32, f64),
    clock: &dyn Fn() -> u64,
) -> Result<Calibration, EcsError> {
    let (workers, wake_ns) = scheduler;
    // Every registry holds the module `spatial` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 6): the
    // keys are always there; `UnknownType` only says a registry made some other way.
    let keys = SpatialKeys::of(types).ok_or(EcsError::UnknownType)?;
    let nodes = spatial.calibration_nodes;
    let mut world = World::new(types, rules)?;
    make_tree(
        &mut world,
        types,
        keys,
        (nodes, spatial.calibration_children),
        false,
    )?;
    let tick_ns = tick_of(clock, spatial.calibration_tick_reads);
    let span = tick_ns.saturating_mul(u64::from(spatial.calibration_min_ticks));
    let mut tally = Tally::default();
    let mut timed = |world: &mut World, form| {
        time(
            world,
            keys,
            form,
            spatial.calibration_rounds,
            (clock, span),
            &mut tally,
        )
    };
    let (in_series_ns, in_series) = timed(&mut world, PropagationForm::DirtyTrees)?;
    let (by_depths_ns, by_depths) = timed(&mut world, PropagationForm::Levels)?;
    let status = world.hierarchy_status()?;
    let per_node = |nanos: f64| nanos / f64::from(nodes);
    Ok(Calibration {
        costs: PropagationCosts {
            dirty_trees_ns: per_node(in_series_ns),
            levels_ns: per_node(by_depths_ns),
            workers,
            wake_ns,
        },
        applications: status.applications,
        nodes: status.nodes,
        depth: status.depth,
        rounds: tally.rounds,
        repetitions: tally.repetitions,
        tick_ns,
        in_series,
        by_depths,
    })
}

/// The first reading of `clock` that is not `before`.
pub(crate) fn changed_from(clock: &dyn Fn() -> u64, before: u64) -> u64 {
    loop {
        let now = clock();
        if now != before {
            return now;
        }
        core::hint::spin_loop();
    }
}

/// The tick of `clock`: the smallest of `gaps` gaps between successive changes of its reading,
/// read from a first change, so that each gap is whole ticks, and one that held a pause of the
/// thread is not the one kept.
pub(crate) fn tick_of(clock: &dyn Fn() -> u64, gaps: u32) -> u64 {
    let mut last = changed_from(clock, clock());
    let mut gap = || {
        let next = changed_from(clock, last);
        let width = next.saturating_sub(last);
        last = next;
        width
    };
    let mut tick = gap();
    for _ in 1..gaps {
        tick = tick.min(gap());
    }
    tick
}

/// The tree of trial: `nodes` nodes, each parent with `children` children, in one creation
/// batch of one group, applied whole; its nodes below the root recorded from the root down, or
/// from the last up when `upwards` (the tests alone).
pub(crate) fn make_tree(
    world: &mut World,
    types: &FrozenTypes,
    keys: SpatialKeys,
    shape: (u32, u32),
    upwards: bool,
) -> Result<Vec<EntityHandle>, EcsError> {
    let (nodes, children) = shape;
    let mut handles = vec![EntityHandle::DANGLING; usize::try_from(nodes).unwrap_or(0)];
    world.reserve_entities(&mut handles)?;
    let mut batch = CreationBatch::new(types);
    let root = batch.section(&[keys.placement, keys.global])?;
    let below = batch.section(&[keys.placement, keys.global, keys.parent])?;
    let global = GlobalPlacement::default();
    for rank in 0..nodes {
        let node = if upwards && rank > 0 {
            nodes - rank
        } else {
            rank
        };
        let placement = Placement {
            position: WorldPosition::from_array([f64::from(node); AXES]),
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        let section = if node == 0 { root } else { below };
        batch
            .column(section, keys.placement)?
            .push_reflected(&placement)?;
        batch
            .column(section, keys.global)?
            .push_reflected(&global)?;
        if let Some(parent) = node
            .checked_sub(1)
            .and_then(|before| before.checked_div(children))
            .and_then(|parent| handles.get(usize::try_from(parent).ok()?))
        {
            batch
                .column(below, keys.parent)?
                .push_reflected(&ParentLink { parent: *parent })?;
        }
    }
    batch.use_reserved(root, handles.get(..1).unwrap_or_default())?;
    let rest = handles.get_mut(1..).unwrap_or_default();
    if upwards {
        rest.reverse();
    }
    batch.use_reserved(below, rest)?;
    let rest_rows = t3dd_base::saturated_u32(rest.len());
    batch.group(&[(root, 0, 1), (below, 0, rest_rows)])?;
    loop {
        let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
        if progress.groups_left == 0 {
            return Ok(handles);
        }
    }
}

/// The fastest of `rounds` rounds of the trees in `form`, each in a step of its own: the plan
/// made once, then, from a change of the clock, the computation repeated until the clock
/// covers `span` nanoseconds, each repetition moving the root first so that every row is
/// computed and written, that move timed with it; the time of one computation, and what the
/// last did.
fn time(
    world: &mut World,
    keys: SpatialKeys,
    form: PropagationForm,
    rounds: u32,
    clock: (&dyn Fn() -> u64, u64),
    tally: &mut Tally,
) -> Result<(f64, Ran), EcsError> {
    let (clock, span) = clock;
    let mut best = f64::INFINITY;
    let mut last = Ran::default();
    let root = world
        .resource::<HierarchyTable>()?
        .first_root()
        .map(|slot| slot.entity)
        .ok_or(EcsError::NoSuchRow)?;
    for _ in 0..rounds {
        tally.rounds = tally.rounds.saturating_add(1);
        let step = crate::change::VersionRange::after(world.version(), 1);
        world.open_step_untimed(step)?;
        let outcome = (|| {
            let table = world.resource::<HierarchyTable>()?;
            let mut work = table.step.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            let run = Run {
                cells: &world.cells,
                keys,
                version: step.start.0,
                table: &table,
            };
            let mut repetitions = 0_u32;
            let move_root = |tally: &mut Tally| {
                tally.moves = tally.moves.wrapping_add(1);
                let moved = Placement {
                    position: WorldPosition::from_array([f64::from(tally.moves); AXES]),
                    ..Placement::default()
                };
                write_row(&world.cells, keys.placement, root, moved, step.start.0)
            };
            // The plan sees the root moved in this step, and does not change from one
            // repetition to the next: the computation leaves it as it is.
            move_root(tally)?;
            plan_trees(&run, &mut work, form, step.start.0.saturating_sub(1))?;
            let start = changed_from(clock, clock());
            loop {
                move_root(tally)?;
                last = Ran::default();
                run_blocks(&run, &work, 0..1, &mut last)?;
                repetitions = repetitions.saturating_add(1);
                tally.repetitions = tally.repetitions.saturating_add(1);
                let took = clock().saturating_sub(start);
                if took >= span {
                    return Ok::<f64, EcsError>(real(took) / f64::from(repetitions));
                }
            }
        })();
        let mut executed = NodeSet::with_capacity(1);
        executed.insert(NodeRank(0));
        world.written_in(step, &executed);
        best = best.min(outcome?);
    }
    Ok((best, last))
}

impl World {
    /// Gives the world the costs of the propagation calibrated on this machine
    /// (`calibrate_propagation`): the choice of its form reads them from its next run. Refused
    /// (`OutOfRange`), the costs before stay: costs for no worker, a cost of a node that is
    /// not finite and strictly positive, a wake that is not finite or below zero; without costs
    /// the propagation goes in series.
    pub fn set_propagation_costs(&mut self, costs: PropagationCosts) -> Result<(), EcsError> {
        let positive = |cost: f64| cost.is_finite() && cost > 0.0;
        if costs.workers == 0
            || !positive(costs.dirty_trees_ns)
            || !positive(costs.levels_ns)
            || !(costs.wake_ns.is_finite() && costs.wake_ns >= 0.0)
        {
            return Err(EcsError::Reflect(t3dd_reflect::ReflectError::OutOfRange));
        }
        self.resource_mut::<HierarchyTable>()?.costs = Some(costs);
        Ok(())
    }

    /// Takes back the costs of the propagation the world was given: as before any measure, its
    /// propagation goes in series. What a host does when its frame workers no longer share the
    /// work.
    ///
    /// # Errors
    ///
    /// The table of the hierarchy borrowed elsewhere (`Busy`), never in a world out of a step.
    pub fn clear_propagation_costs(&mut self) -> Result<(), EcsError> {
        self.resource_mut::<HierarchyTable>()?.costs = None;
        Ok(())
    }
}
