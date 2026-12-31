//! What only the crate sees of the module `spatial`: the plan and the tasks of the propagation
//! called one by one, so that their allocations and their faults are read exactly; the
//! calibration and what its tree and its runs were. The table and its keeper are seen in
//! `table_tests.rs`, with the helpers here. The helpers both sides of the tests share are
//! written once, in `tests/l7_spatial/shared.rs`; the machine of the tests, in
//! `tests/common/machine.rs`.

use t3dd_base::MonotonicClock;
use t3dd_base::test_support::allocations_of;

use crate::change::step::next_test_time;
use crate::change::{VersionRange, WorldVersion};
use crate::entity::EntityHandle;
use crate::entity::ReflectedValues;
use crate::entity::world::{StorageShare, World};
use crate::query::SameBits;
use crate::registry::decl::{Component, ComponentSet};
use crate::registry::error::EcsError;
use crate::registry::frozen::TypeRegistry;
use crate::settings::EcsSpatialSettings;
use crate::spatial::calibrate::{Calibration, calibrate, calibrate_on_machine};
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{GlobalPlacement, HierarchyDepth, Placement};
use crate::spatial::propagate::{Propagation, PropagationState};
use crate::spatial::rows::write_row;
use crate::spatial::table::{HierarchyTable, PropagationCosts};
use crate::stage::TestWorld;
use crate::stage::{NeedPlan, SystemNeed};
use crate::test_support::close_step;

#[path = "../../tests/common/machine.rs"]
mod machine;

#[path = "../../tests/common/page_rules.rs"]
mod page_rules;

#[path = "../../tests/l7_spatial/shared.rs"]
pub(super) mod shared;

use shared::{DIRTY_TREES, LEVELS, is_exact, page_rules, placement, spawn};

/// A world of no module of its own, of the rules `page_rules()`: the module `spatial` is of the
/// socle, and every world keeps its hierarchy.
pub(super) fn world() -> Result<World, EcsError> {
    World::new(&TypeRegistry::new().freeze()?, &page_rules())
}

/// The keys of the module `spatial` in `world`.
pub(super) fn keys(world: &World) -> Result<SpatialKeys, EcsError> {
    SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)
}

/// A placement turned by `turn` at `x`.
pub(super) fn local(x: f64, turn: f32) -> Placement {
    placement([x, 1.0, -2.0], turn, [1.0, 2.0, 0.5])
}

/// The entities of `made` moved at each step of the propagation: one in seventeen.
fn moved_of(made: &[EntityHandle]) -> Vec<EntityHandle> {
    made.iter().step_by(17).copied().collect()
}

/// A forest of 900 entities drawn from one seed: twenty roots and the nodes under them, one in
/// eight of them alone.
pub(super) fn forest(world: &mut World) -> Result<Vec<EntityHandle>, EcsError> {
    shared::forest(world, 5, 20, 880)
}

/// Steps after steps on a forest and entities alone, entities moved in each step out of the
/// measure, by each form in turn: the plan of the propagation and each of its tasks, one block
/// at a time, allocate nothing once the keeper made the room of the work. The node around them
/// is the one of every system, measured by `system_node_allocates_nothing`.
#[test]
fn propagation_allocates_nothing() -> Result<(), EcsError> {
    let mut rig = PropagationRig::new()?;
    let mut state = [PropagationState::for_world(&rig.world)?];
    for _ in 0..3 {
        rig.frame(&mut state, DIRTY_TREES)?;
        rig.frame(&mut state, LEVELS)?;
    }
    let before = rig.world.hierarchy_status()?;
    for _ in 0..5 {
        let (in_series, blocks) = rig.frame(&mut state, DIRTY_TREES)?;
        assert_eq!(in_series, 0);
        // Chunks of entities alone, and the trees: several tasks.
        assert!(blocks > 2, "{blocks}");
        assert_eq!(rig.frame(&mut state, LEVELS)?.0, 0);
    }
    let after = rig.world.hierarchy_status()?;
    // Both forms ran, and computed, and the entities alone: an allocation-free run that
    // computes nothing proves nothing.
    assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 5);
    assert_eq!(after.level_runs - before.level_runs, 5);
    assert!(after.lone_computed > before.lone_computed);
    assert!(after.rows_marked > before.rows_marked);
    assert!(after.rows_written > before.rows_written);
    Ok(())
}

/// The same steps, the propagation compiled in eight passes as its setting gives it by default:
/// the plans of the passes and their tasks, pass after pass, allocate nothing once the keeper
/// made the room of the work, the passes by depths sharing the depths of the trees
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point 1).
#[test]
fn propagation_in_passes_allocates_nothing() -> Result<(), EcsError> {
    let mut rig = PropagationRig::new()?;
    let compiled = crate::settings::EcsSpatialSettings::default().depth_passes;
    let mut passes = passes_of(&rig.world, compiled)?;
    for _ in 0..3 {
        rig.frame(&mut passes, DIRTY_TREES)?;
        rig.frame(&mut passes, LEVELS)?;
    }
    let before = rig.world.hierarchy_status()?;
    for _ in 0..5 {
        assert_eq!(rig.frame(&mut passes, DIRTY_TREES)?.0, 0);
        let (by_depths, blocks) = rig.frame(&mut passes, LEVELS)?;
        assert_eq!(by_depths, 0);
        assert!(blocks > 2, "{blocks}");
    }
    let after = rig.world.hierarchy_status()?;
    assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 5);
    assert_eq!(after.level_runs - before.level_runs, 5);
    // Several passes by depths at each run by depths: the passes did share the work.
    assert!(after.depth_passes - before.depth_passes > 5);
    assert!(is_exact(&mut rig.world, &rig.made)?);
    Ok(())
}

/// A world of the forest of `forest`, the share of its storage kept from one step to the next
/// as a node keeps it, the entities moved at each step (one in seventeen), and the turn of the
/// last step: the rig of the tests that step the propagation of a forest.
struct PropagationRig {
    world: World,
    made: Vec<EntityHandle>,
    share: StorageShare,
    moved: Vec<EntityHandle>,
    turn: u16,
}

impl PropagationRig {
    /// The forest made, no step played yet.
    fn new() -> Result<Self, EcsError> {
        let mut world = world()?;
        let made = forest(&mut world)?;
        let share = share_of(&world)?;
        let moved = moved_of(&made);
        Ok(Self {
            world,
            made,
            share,
            moved,
            turn: 0,
        })
    }

    /// The next step, under `costs`: what `step` gives.
    fn frame(
        &mut self,
        passes: &mut [PropagationState],
        costs: PropagationCosts,
    ) -> Result<(u64, u32), EcsError> {
        self.world.set_propagation_costs(costs)?;
        self.step(passes)
    }

    /// The next step: the moves out of the measure, then the propagation of `passes` measured,
    /// as `measured_step` gives it.
    fn step(&mut self, passes: &mut [PropagationState]) -> Result<(u64, u32), EcsError> {
        self.turn = self.turn.wrapping_add(1);
        measured_step(&mut self.world, &self.share, passes, &self.moved, self.turn)
    }
}

/// The rows of one depth share no chunk with the rows of another: each chunk of an archetype of
/// nodes holds one depth only.
#[test]
fn depth_rows_share_no_chunk() -> Result<(), EcsError> {
    let mut world = world()?;
    forest(&mut world)?;
    let keys = keys(&world)?;
    let stores = &world.cells.stores;
    let depths = stores.borrow_store(keys.depth)?;
    let layouts = stores.read_layouts()?;
    let archetypes = world.cells.archetypes()?;
    let mut chunks = 0_u32;
    for (id, archetype) in archetypes.iter() {
        if !archetype.has(keys.depth) {
            continue;
        }
        let mut failure = Ok(());
        layouts.chunks_in_order(id, &mut |block, rows| {
            if rows == 0 || failure.is_err() {
                return;
            }
            match depths.chunk::<HierarchyDepth>(id, block) {
                Ok(chunk) => {
                    chunks += 1;
                    let first = chunk.rows().first().copied();
                    assert!(chunk.rows().iter().all(|depth| Some(*depth) == first));
                }
                Err(error) => failure = Err(error),
            }
        })?;
        failure?;
    }
    // The forest has depths 0 to 5 at least: several chunks.
    assert!(chunks > 5, "{chunks}");
    Ok(())
}

/// The rules of a calibration of `nodes` nodes, `children` children per parent, `rounds`
/// rounds and runs that cover `ticks` ticks of the clock.
fn shape(nodes: u32, children: u32, rounds: u32, ticks: u32) -> EcsSpatialSettings {
    EcsSpatialSettings {
        calibration_nodes: nodes,
        calibration_children: children,
        calibration_rounds: rounds,
        calibration_min_ticks: ticks,
        ..EcsSpatialSettings::default()
    }
}

/// The calibration of `world` of the shape `rules` on the clock of the machine, for the
/// scheduler `scheduler` (workers, wake).
fn calibrated(
    world: &World,
    rules: &EcsSpatialSettings,
    scheduler: (u32, f64),
) -> Result<Calibration, EcsError> {
    calibrate_on_machine(world.types(), world.rules(), rules, scheduler)
}

/// The tick of the clock of trial: a millisecond, in nanoseconds.
const COARSE_TICK_NS: u64 = 1_000_000;

/// A clock of a tick of a millisecond: the clock of the machine, rounded down.
fn coarse_clock(clock: &MonotonicClock) -> u64 {
    clock.now().0 / COARSE_TICK_NS * COARSE_TICK_NS
}

/// The calibration makes its tree in one application of changes of structure, whatever its
/// size.
#[test]
fn the_calibration_makes_its_tree_in_one_application() -> Result<(), EcsError> {
    let world = world()?;
    for nodes in [64_u32, 1024] {
        let found = calibrated(&world, &shape(nodes, 4, 1, 1), (1, 0.0))?;
        assert_eq!(found.applications, 1);
        assert_eq!(found.nodes, nodes);
    }
    Ok(())
}

/// Each timed run of the calibration computes and writes every node of its tree, in each
/// form: the root moved before it.
#[test]
fn the_calibration_times_rows_written() -> Result<(), EcsError> {
    let world = world()?;
    let found = calibrated(&world, &shape(256, 4, 2, 1), (4, 100.0))?;
    for ran in [found.in_series, found.by_depths] {
        assert_eq!(ran.nodes, 256);
        assert_eq!(ran.written, 256);
    }
    Ok(())
}

/// The shape of the tree of the calibration follows its settings: its nodes, its children per
/// parent (a depth of 2 for 21 nodes of 4 children, of 20 for a chain), its rounds, and the
/// ticks each run covers (more repetitions on a coarse clock for more ticks).
#[test]
fn calibration_settings_shape_the_tree() -> Result<(), EcsError> {
    let world = world()?;
    let bushy = calibrated(&world, &shape(21, 4, 1, 1), (1, 0.0))?;
    assert_eq!((bushy.nodes, bushy.depth), (21, 2));
    let chain = calibrated(&world, &shape(21, 1, 1, 1), (1, 0.0))?;
    assert_eq!((chain.nodes, chain.depth), (21, 20));
    let three = calibrated(&world, &shape(21, 4, 3, 1), (1, 0.0))?;
    assert_eq!(bushy.rounds, 2);
    assert_eq!(three.rounds, 2 * 3);
    let machine = MonotonicClock::start();
    let clock = || coarse_clock(&machine);
    let (types, rules) = (world.types(), world.rules());
    let few = calibrate(types, rules, &shape(21, 4, 1, 1), (1, 0.0), &clock)?;
    let many = calibrate(types, rules, &shape(21, 4, 1, 50), (1, 0.0), &clock)?;
    assert!(
        many.repetitions > few.repetitions,
        "{} {}",
        many.repetitions,
        few.repetitions
    );
    Ok(())
}

/// On a clock of a tick of a millisecond, far coarser than a run over a tree of 64 nodes, the
/// calibration reads the tick, a whole number of the ticks of that clock whatever the load,
/// and repeats its runs, each computing the whole tree: two costs finite and strictly positive,
/// which the world takes.
#[test]
fn a_coarse_clock_never_gives_a_zero_cost() -> Result<(), EcsError> {
    let mut world = world()?;
    let machine = MonotonicClock::start();
    let clock = || coarse_clock(&machine);
    let (types, rules) = (world.types(), world.rules());
    let found = calibrate(types, rules, &shape(64, 4, 1, 2), (1, 0.0), &clock)?;
    assert!(found.tick_ns > 0 && found.tick_ns % COARSE_TICK_NS == 0);
    assert_eq!(found.in_series.nodes, 64);
    assert_eq!(found.by_depths.nodes, 64);
    for cost in [found.costs.dirty_trees_ns, found.costs.levels_ns] {
        assert!(cost.is_finite() && cost > 0.0, "{cost}");
    }
    world.set_propagation_costs(found.costs)?;
    Ok(())
}

/// On a clock of trial that moves by a nanosecond at each reading, past a pause of a
/// microsecond in its first gap, a calibration of one round still reads a tick of one
/// nanosecond: it reads the tick in `ecs.spatial.calibration_tick_reads` gaps, the smallest
/// kept, whatever its rounds (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 13 (e)).
#[test]
fn the_tick_is_read_in_its_own_gaps() -> Result<(), EcsError> {
    let world = world()?;
    let readings = core::cell::Cell::new(0_u64);
    let clock = || {
        let at = readings.get();
        readings.set(at + 1);
        // The second change of the clock comes after a pause.
        if at < 2 { at } else { at + 999 }
    };
    let rules = shape(64, 4, 1, 2);
    assert!(rules.calibration_tick_reads > 1);
    let found = calibrate(world.types(), world.rules(), &rules, (1, 0.0), &clock)?;
    assert_eq!(found.tick_ns, 1);
    Ok(())
}

/// Opens the step after the version of `world`, and places `moved` anew in it at `turn`, each
/// turned by its rank among them too. The step.
fn open_moved_step(
    world: &mut World,
    moved: &[EntityHandle],
    turn: u16,
) -> Result<VersionRange, EcsError> {
    open_moved_step_of(world, moved, turn, VersionRange::after(world.version(), 1))
}

/// `open_moved_step`, the step of the versions `step`: one per node.
fn open_moved_step_of(
    world: &mut World,
    moved: &[EntityHandle],
    turn: u16,
    step: VersionRange,
) -> Result<VersionRange, EcsError> {
    let keys = keys(world)?;
    world.open_step(step, next_test_time(world))?;
    for (at, entity) in moved.iter().enumerate() {
        let shift = u16::try_from(at % 50).unwrap_or(0);
        let placement = local(
            f64::from(turn),
            f32::from(turn.wrapping_add(shift) % 200) / 100.0,
        );
        write_row(
            &world.cells,
            keys.placement,
            *entity,
            placement,
            step.start.0,
        )?;
    }
    world
        .cells
        .stores
        .raise_type_version(keys.placement, step.start.0);
    Ok(step)
}

/// The plan of the pass `state` at `version`, then, over `table` when given, its tasks, one
/// block each, as the node calls them. The blocks of the pass.
fn plan_and_run(
    state: &mut PropagationState,
    share: &StorageShare,
    version: WorldVersion,
    table: Option<&HierarchyTable>,
) -> Result<u32, EcsError> {
    let mut plan = NeedPlan::new(share, version, None);
    Propagation::plan(state, &mut plan)?;
    let blocks = plan.work.map_or(0, |work| work.blocks);
    if let Some(table) = table {
        for block in 0..blocks {
            Propagation::for_blocks(state, share, version, block..block + 1).run(table)?;
        }
    }
    Ok(blocks)
}

/// One step: `moved` placed anew, then the plans of the passes `passes` one after the other,
/// each followed by its tasks, one block each, when `tasks`; the step closed when its tasks
/// ran, abandoned otherwise or on an error. The blocks of each pass.
pub(super) fn play(
    world: &mut World,
    share: &StorageShare,
    passes: &mut [PropagationState],
    moved: &[EntityHandle],
    turn: u16,
    tasks: bool,
) -> Result<Vec<u32>, EcsError> {
    let step = open_moved_step(world, moved, turn)?;
    let played = (|| {
        let table = if tasks {
            Some(share.resource_read::<HierarchyTable>()?)
        } else {
            None
        };
        let mut blocks_of_passes = Vec::new();
        for state in passes.iter_mut() {
            blocks_of_passes.push(plan_and_run(state, share, step.start, table.as_deref())?);
        }
        Ok(blocks_of_passes)
    })();
    if tasks && played.is_ok() {
        close_step(world, step);
    } else {
        world.abandon_step();
    }
    played
}

/// The share of the storage of `world`.
pub(super) fn share_of(world: &World) -> Result<StorageShare, EcsError> {
    let mut binding = world.storage_binding()?;
    Ok(binding.share())
}

/// A step whose propagation is planned, then abandoned before its tasks, then a step where
/// nothing moves: the rows moved in the abandoned step are computed all the same, in each
/// form.
#[test]
fn an_abandoned_step_loses_no_row() -> Result<(), EcsError> {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let made = forest(&mut world)?;
        let share = share_of(&world)?;
        let mut passes = [PropagationState::for_world(&world)?];
        play(&mut world, &share, &mut passes, &[], 0, true)?;
        assert!(is_exact(&mut world, &made)?);
        let moved: Vec<EntityHandle> = made.iter().step_by(7).copied().collect();
        play(&mut world, &share, &mut passes, &moved, 1, false)?;
        assert!(!is_exact(&mut world, &made)?);
        play(&mut world, &share, &mut passes, &[], 2, true)?;
        assert!(is_exact(&mut world, &made)?);
    }
    Ok(())
}

/// A system compiled in four passes: the plan of the first takes the decision, by depths, and
/// gives the chunks of depth 0 with the entities alone; the second and the third, the chunks of
/// their depth, one block each; the last, one block for the deeper depths. Played one after
/// the other, steps after steps: the decision is taken once per step, and every global
/// placement has the bits of a world propagated in series in one pass.
#[test]
fn the_plans_of_the_passes_share_one_decision() -> Result<(), EcsError> {
    let mut in_passes = world()?;
    in_passes.set_propagation_costs(LEVELS)?;
    let mut in_series = world()?;
    in_series.set_propagation_costs(DIRTY_TREES)?;
    let made = forest(&mut in_passes)?;
    let twins = forest(&mut in_series)?;
    let passes_share = share_of(&in_passes)?;
    let series_share = share_of(&in_series)?;
    let mut four: Vec<PropagationState> = (0..4)
        .map(|pass| PropagationState::for_pass(&in_passes, pass, 4))
        .collect::<Result<_, _>>()?;
    let mut one = [PropagationState::for_world(&in_series)?];
    let before = in_passes.hierarchy_status()?;
    for turn in 0..6_u16 {
        let step = usize::from(turn).saturating_add(3);
        let moved: Vec<EntityHandle> = made.iter().step_by(step).copied().collect();
        let twins_moved: Vec<EntityHandle> = twins.iter().step_by(step).copied().collect();
        let blocks = play(&mut in_passes, &passes_share, &mut four, &moved, turn, true)?;
        play(
            &mut in_series,
            &series_share,
            &mut one,
            &twins_moved,
            turn,
            true,
        )?;
        // The chunks of depths 1 and 2, then the deeper depths in one block.
        assert!(
            blocks.get(1).is_some_and(|&blocks| blocks > 1),
            "{blocks:?}"
        );
        assert!(
            blocks.get(2).is_some_and(|&blocks| blocks > 0),
            "{blocks:?}"
        );
        assert_eq!(blocks.get(3), Some(&1), "{blocks:?}");
        for (&entity, &twin) in made.iter().zip(&twins) {
            let held = shared::read::<GlobalPlacement>(&mut in_passes, entity)?;
            let twin_held = shared::read::<GlobalPlacement>(&mut in_series, twin)?;
            let (Some(held), Some(twin_held)) = (held, twin_held) else {
                return Err(EcsError::NoComponent);
            };
            assert!(held.same_bits(&twin_held));
        }
        assert!(is_exact(&mut in_passes, &made)?);
    }
    let after = in_passes.hierarchy_status()?;
    // One decision per step, by depths, in four passes each.
    assert_eq!(after.level_runs - before.level_runs, 6);
    assert_eq!(after.depth_passes - before.depth_passes, 6 * 4);
    Ok(())
}

/// One step where `moved` are placed anew, out of the measure, then the plan of each pass of
/// `passes` and its tasks, one block each, pass after pass, measured: their allocations, and
/// the blocks of all the passes.
fn measured_step(
    world: &mut World,
    share: &StorageShare,
    passes: &mut [PropagationState],
    moved: &[EntityHandle],
    turn: u16,
) -> Result<(u64, u32), EcsError> {
    let step = open_moved_step(world, moved, turn)?;
    let table = share.resource_read::<HierarchyTable>()?;
    let mut outcome: Result<u32, EcsError> = Ok(0);
    let allocations = allocations_of!(|| {
        outcome = passes.iter_mut().try_fold(0_u32, |blocks, state| {
            let more = plan_and_run(state, share, step.start, Some(&*table))?;
            Ok(blocks.saturating_add(more))
        });
    });
    let blocks = outcome?;
    drop(table);
    close_step(world, step);
    Ok((allocations, blocks))
}

/// The chunks holding rows and the archetypes of each path of the plan in `world`: those of
/// the entities alone (`Placement` and `GlobalPlacement`, no `HierarchyLinks`), then those of
/// the nodes of trees (`GlobalPlacement`, `HierarchyLinks` and `HierarchyDepth`).
fn chunks_by_path(world: &World) -> Result<[(u32, u32); 2], EcsError> {
    let keys = keys(world)?;
    let layouts = world.cells.stores.read_layouts()?;
    let archetypes = world.cells.archetypes()?;
    let mut paths = [(0_u32, 0_u32); 2];
    for (id, archetype) in archetypes.iter() {
        let global = archetype.has(keys.global);
        let links = archetype.has(keys.links);
        let path = if global && links && archetype.has(keys.depth) {
            1
        } else if global && !links && archetype.has(keys.placement) {
            0
        } else {
            continue;
        };
        let Some((chunks, kinds)) = paths.get_mut(path) else {
            return Err(EcsError::NoComponent);
        };
        *kinds += 1;
        layouts.chunks_in_order(id, &mut |_, rows| *chunks += u32::from(rows > 0))?;
    }
    Ok(paths)
}

/// The plan looks up each column of an archetype once, never once per chunk: in a forest four
/// times larger, every row moved, the chunks of entities alone compared and the dirty nodes
/// marked look up as many columns, though the chunks are more, on each of the two paths.
#[test]
fn the_plan_looks_up_its_columns_once_per_archetype() -> Result<(), EcsError> {
    let mut seen = Vec::new();
    let mut paths = Vec::new();
    for nodes in [880, 4 * 880] {
        let mut world = world()?;
        world.set_propagation_costs(DIRTY_TREES)?;
        let made = shared::forest(&mut world, 5, 20, nodes)?;
        let share = share_of(&world)?;
        let mut passes = [PropagationState::for_world(&world)?];
        // The first run compares nothing: the second compares every column.
        play(&mut world, &share, &mut passes, &[], 0, true)?;
        let step = open_moved_step(&mut world, &made, 1)?;
        crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        let planned = plan_and_run(&mut passes[0], &share, step.start, None);
        let looked_up = crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        world.abandon_step();
        seen.push((planned?, looked_up));
        paths.push(chunks_by_path(&world)?);
    }
    let [(small_blocks, small), (large_blocks, large)] = seen[..] else {
        return Err(EcsError::NoComponent);
    };
    assert!(large_blocks > small_blocks, "{seen:?}");
    let [small_paths, large_paths] = paths[..] else {
        return Err(EcsError::NoComponent);
    };
    // Each path, the entities alone and the trees, walks more chunks per archetype in the larger
    // forest: a lookup per chunk on either one would raise its count.
    for (&(small_chunks, small_kinds), &(large_chunks, large_kinds)) in
        small_paths.iter().zip(&large_paths)
    {
        assert!(small_kinds > 0, "chunks, then archetypes: {paths:?}");
        assert!(
            u64::from(large_chunks) * u64::from(small_kinds)
                > u64::from(small_chunks) * u64::from(large_kinds),
            "chunks, then archetypes: {paths:?}"
        );
    }
    assert_eq!(
        large, small,
        "chunks of entities alone, then lookups: {seen:?}"
    );
    Ok(())
}

/// A world that grows between two steps: entities alone made by hundreds, some of them in an
/// archetype the plan never saw, and trees, each a depth deeper than the last; then all
/// moved, in series and by depths in turn. The keeper made the room of the lists of the plan
/// at the application that made them: the plan and the tasks allocate nothing.
#[test]
fn a_growing_world_allocates_nothing_at_the_plan() -> Result<(), EcsError> {
    let mut world = world()?;
    let mut made = forest(&mut world)?;
    let share = share_of(&world)?;
    let mut state = [PropagationState::for_world(&world)?];
    for costs in [DIRTY_TREES, LEVELS] {
        world.set_propagation_costs(costs)?;
        for turn in 0..3 {
            measured_step(&mut world, &share, &mut state, &made, turn)?;
        }
    }
    for round in 0..4_u16 {
        let costs = if round % 2 == 0 { DIRTY_TREES } else { LEVELS };
        world.set_propagation_costs(costs)?;
        let before = world.hierarchy_status()?;
        for at in 0..400_u32 {
            made.push(spawn(&mut world, local(f64::from(at), 0.5), None)?);
        }
        // Entities alone of an archetype not seen yet: a depth without links.
        for at in 0..50_u32 {
            let depth = HierarchyDepth::new(round);
            made.push(world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &local(f64::from(at), 0.7)),
                (GlobalPlacement::DECL, &GlobalPlacement::default()),
                (HierarchyDepth::DECL, &depth),
            ]))?);
        }
        // Trees of new chunks, a chain deeper than the trees before it.
        for tree in 0..40_u32 {
            let mut parent = spawn(&mut world, local(f64::from(tree), 0.3), None)?;
            made.push(parent);
            for depth in 0..u32::from(round).saturating_add(8) {
                parent = spawn(&mut world, local(f64::from(depth), 0.4), Some(parent))?;
                made.push(parent);
            }
        }
        let (allocations, blocks) = measured_step(
            &mut world,
            &share,
            &mut state,
            &made,
            round.saturating_add(10),
        )?;
        assert_eq!(allocations, 0, "round {round}");
        // Every chunk of entities alone moved, and the trees.
        assert!(blocks > 10, "{blocks}");
        let after = world.hierarchy_status()?;
        assert!(after.lone_computed - before.lone_computed >= 450);
        assert!(after.nodes_computed - before.nodes_computed >= 360);
        assert!(is_exact(&mut world, &made)?);
    }
    Ok(())
}

/// A root of a thousand leaves destroyed: the keeper writes the leaves as entities alone,
/// which moves them into chunks of the archetype of the entities alone that the world had not
/// made, after the keeper looked. It looks again after its writes: the plan of the next step,
/// which computes those chunks, allocates nothing.
#[test]
fn a_block_opened_by_the_keeper_allocates_nothing_at_the_next_plan() -> Result<(), EcsError> {
    let mut world = world()?;
    let made = forest(&mut world)?;
    let root = spawn(&mut world, local(0.0, 0.2), None)?;
    let mut leaves = Vec::new();
    for at in 0..1000_u32 {
        leaves.push(spawn(&mut world, local(f64::from(at), 0.3), Some(root))?);
    }
    let share = share_of(&world)?;
    let mut state = [PropagationState::for_world(&world)?];
    let moved: Vec<EntityHandle> = made.iter().chain(&leaves).copied().collect();
    for costs in [DIRTY_TREES, LEVELS] {
        world.set_propagation_costs(costs)?;
        for turn in 0..3 {
            measured_step(&mut world, &share, &mut state, &moved, turn)?;
        }
    }
    let chunks = world.cells.stores.chunks_made();
    world.destroy_now(root)?;
    assert!(world.cells.stores.chunks_made() > chunks);
    let (allocations, _) = measured_step(&mut world, &share, &mut state, &moved, 9)?;
    assert_eq!(allocations, 0);
    assert!(is_exact(&mut world, &moved)?);
    Ok(())
}

/// The set of the dirty nodes reads only the words it set: two bits at the two ends of a room of
/// ten thousand, then of a million, read two words of bits each; the order of the bits, the
/// clear, and a set used again after it.
#[test]
fn the_dirty_set_reads_only_set_words() {
    use core::sync::atomic::Ordering;
    for room in [10_000_usize, 1_000_000] {
        let mut dirty = crate::spatial::propagate::DirtyNodes::with_capacity(room);
        let last = room - 1;
        assert!(dirty.insert(last));
        assert!(dirty.insert(3));
        assert!(!dirty.insert(3));
        let before = dirty.words_read.load(Ordering::Relaxed);
        assert_eq!(dirty.iter().collect::<Vec<_>>(), [3, last]);
        assert_eq!(dirty.words_read.load(Ordering::Relaxed) - before, 2);
        dirty.clear();
        assert_eq!(dirty.iter().count(), 0);
        assert!(dirty.insert(70));
        assert!(dirty.insert(5));
        assert_eq!(dirty.iter().collect::<Vec<_>>(), [5, 70]);
    }
}

/// Costs refused, the costs before kept: for no worker, a cost of a node that is not finite
/// and strictly positive, a wake that is not finite or below zero.
#[test]
fn costs_not_finite_or_not_positive_are_refused() -> Result<(), EcsError> {
    let mut world = world()?;
    let refused = Err(EcsError::Reflect(t3dd_reflect::ReflectError::OutOfRange));
    let with = |change: &dyn Fn(&mut PropagationCosts)| {
        let mut costs = DIRTY_TREES;
        change(&mut costs);
        costs
    };
    let wrong = [
        with(&|costs| costs.workers = 0),
        with(&|costs| costs.dirty_trees_ns = 0.0),
        with(&|costs| costs.levels_ns = -1.0),
        with(&|costs| costs.levels_ns = f64::INFINITY),
        with(&|costs| costs.dirty_trees_ns = f64::NAN),
        with(&|costs| costs.wake_ns = -1.0),
        with(&|costs| costs.wake_ns = f64::NAN),
    ];
    for costs in wrong {
        assert_eq!(world.set_propagation_costs(costs), refused, "{costs:?}");
        assert_eq!(world.resource::<HierarchyTable>()?.costs, None);
    }
    world.set_propagation_costs(DIRTY_TREES)?;
    assert_eq!(
        world.set_propagation_costs(with(&|costs| costs.levels_ns = 0.0)),
        refused
    );
    assert_eq!(world.resource::<HierarchyTable>()?.costs, Some(DIRTY_TREES));
    Ok(())
}

/// Costs taken back put the world as before any measure: no costs, and the next step of its
/// propagation runs in series where the costs given made it run by depths.
#[test]
fn costs_cleared_go_back_to_the_series() -> Result<(), EcsError> {
    let mut rig = PropagationRig::new()?;
    let mut state = [PropagationState::for_world(&rig.world)?];
    let before = rig.world.hierarchy_status()?;
    rig.frame(&mut state, LEVELS)?;
    let given = rig.world.hierarchy_status()?;
    assert_eq!(
        given.level_runs - before.level_runs,
        1,
        "by depths, the costs given"
    );
    rig.world.clear_propagation_costs()?;
    assert_eq!(rig.world.resource::<HierarchyTable>()?.costs, None);
    rig.step(&mut state)?;
    let cleared = rig.world.hierarchy_status()?;
    assert_eq!(cleared.level_runs, given.level_runs, "no longer by depths");
    assert_eq!(
        cleared.dirty_tree_runs - given.dirty_tree_runs,
        1,
        "in series, the costs taken back"
    );
    Ok(())
}

/// A plan forced to fail at its end, at the first step, then a step where nothing moves: no
/// decision is left to move the comparison on, the second plan still computes every row, and
/// all is exact, in each form.
#[test]
fn a_failed_plan_loses_no_row() -> Result<(), EcsError> {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let made = forest(&mut world)?;
        let share = share_of(&world)?;
        let mut passes = [PropagationState::for_world(&world)?];
        world
            .resource::<HierarchyTable>()?
            .step
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?
            .fail_plan = true;
        assert_eq!(
            play(&mut world, &share, &mut passes, &[], 0, true),
            Err(EcsError::Busy)
        );
        assert!(!is_exact(&mut world, &made)?);
        play(&mut world, &share, &mut passes, &[], 1, true)?;
        assert!(is_exact(&mut world, &made)?);
    }
    Ok(())
}

/// A task forced to fail after its blocks wrote: the version of `GlobalPlacement` is raised and
/// its counters added before the error; its blocks do not count as finished, so the next step
/// computes them again.
#[test]
fn a_failed_task_raises_the_type_version() -> Result<(), EcsError> {
    let mut world = world()?;
    world.set_propagation_costs(DIRTY_TREES)?;
    let made = forest(&mut world)?;
    let keys = keys(&world)?;
    let share = share_of(&world)?;
    let mut passes = [PropagationState::for_world(&world)?];
    play(&mut world, &share, &mut passes, &[], 0, true)?;
    let before = world.hierarchy_status()?;
    world
        .resource::<HierarchyTable>()?
        .step
        .try_borrow()
        .map_err(|_| EcsError::Busy)?
        .fail_task
        .store(true, core::sync::atomic::Ordering::Relaxed);
    let moved: Vec<EntityHandle> = made.iter().step_by(5).copied().collect();
    let step_version = world.version().next().0;
    let failed = play(&mut world, &share, &mut passes, &moved, 1, true);
    assert_eq!(failed, Err(EcsError::Busy));
    assert_eq!(world.cells.stores.type_version(keys.global)?, step_version);
    let after = world.hierarchy_status()?;
    assert!(after.rows_written > before.rows_written);
    play(&mut world, &share, &mut passes, &[], 2, true)?;
    assert!(is_exact(&mut world, &made)?);
    let again = world.hierarchy_status()?;
    assert!(
        again.lone_computed > after.lone_computed || again.nodes_computed > after.nodes_computed
    );
    Ok(())
}

/// The states of a system compiled in `passes` passes, for `world`.
fn passes_of(world: &World, passes: u32) -> Result<Vec<PropagationState>, EcsError> {
    (0..passes)
        .map(|pass| PropagationState::for_pass(world, pass, passes))
        .collect()
}

/// A world that computes by levels, the entities `make` creates in it, its share and the
/// states of a system compiled in `passes` passes.
fn levels_world(
    make: impl FnOnce(&mut World) -> Result<Vec<EntityHandle>, EcsError>,
    passes: u32,
) -> Result<
    (
        World,
        Vec<EntityHandle>,
        StorageShare,
        Vec<PropagationState>,
    ),
    EcsError,
> {
    let mut world = world()?;
    world.set_propagation_costs(LEVELS)?;
    let made = make(&mut world)?;
    let share = share_of(&world)?;
    let states = passes_of(&world, passes)?;
    Ok((world, made, share, states))
}

/// A pass after the first plans only on a decision its own step took (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
/// precision 31 point 12): played before the first pass of its step, it plans nothing; after
/// it, it gives the chunks of its depth. The step abandoned, the next one computes all.
#[test]
fn a_pass_plans_only_on_the_decision_of_its_step() -> Result<(), EcsError> {
    let (mut world, made, share, mut four) = levels_world(forest, 4)?;
    play(&mut world, &share, &mut four, &[], 0, true)?;
    let moved: Vec<EntityHandle> = made.iter().step_by(3).copied().collect();
    let step = open_moved_step(&mut world, &moved, 1)?;
    let [first, second, ..] = four.as_mut_slice() else {
        return Err(EcsError::NoComponent);
    };
    let planned = (|| {
        let before = plan_and_run(second, &share, step.start, None)?;
        plan_and_run(first, &share, step.start, None)?;
        let after = plan_and_run(second, &share, step.start, None)?;
        Ok::<_, EcsError>((before, after))
    })();
    world.abandon_step();
    let (before, after) = planned?;
    assert_eq!(before, 0, "no decision of this step yet");
    assert!(after > 0, "the chunks of depth 1");
    play(&mut world, &share, &mut four, &[], 2, true)?;
    assert!(is_exact(&mut world, &made)?);
    Ok(())
}

/// Ten trees of three depths, a root, a child and a grandchild each.
fn shallow_trees(world: &mut World) -> Result<Vec<EntityHandle>, EcsError> {
    let mut made = Vec::new();
    for tree in 0..10_u32 {
        let root = spawn(world, local(f64::from(tree), 0.1), None)?;
        let child = spawn(world, local(1.0, 0.2), Some(root))?;
        let grandchild = spawn(world, local(2.0, 0.3), Some(child))?;
        made.extend([root, child, grandchild]);
    }
    Ok(made)
}

/// The comparison moves on once every pass with work planned and every block finished
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 12): in eight passes over trees of three depths, the
/// five passes past them plan nothing and are not waited for — a step after a move computes
/// nothing more —; a step whose last pass with work never planned is computed again at the
/// next one.
#[test]
fn the_comparison_counts_the_passes_with_work() -> Result<(), EcsError> {
    let (mut world, made, share, mut eight) = levels_world(shallow_trees, 8)?;
    let blocks = play(&mut world, &share, &mut eight, &[], 0, true)?;
    assert!(
        blocks
            .get(3..)
            .is_some_and(|idle| idle.iter().all(|&blocks| blocks == 0)),
        "{blocks:?}"
    );
    let roots: Vec<EntityHandle> = made.iter().step_by(3).copied().collect();
    play(&mut world, &share, &mut eight, &roots, 1, true)?;
    assert!(is_exact(&mut world, &made)?);
    let moved = world.hierarchy_status()?;
    play(&mut world, &share, &mut eight, &[], 2, true)?;
    assert_eq!(
        world.hierarchy_status()?.nodes_computed,
        moved.nodes_computed
    );
    // The last pass with work, the deeper depths, left out of a step: its grandchildren are
    // not computed, and the comparison waits.
    let played = play(&mut world, &share, &mut eight[..2], &roots, 3, true)?;
    assert_eq!(played.len(), 2);
    assert!(!is_exact(&mut world, &made)?);
    play(&mut world, &share, &mut eight, &[], 4, true)?;
    assert!(is_exact(&mut world, &made)?);
    Ok(())
}

/// One tree of `nodes` nodes drawn from `seed`: each node under one drawn among those made
/// before it, so that the tree is deep and wide.
fn one_tree(world: &mut World, seed: u64, nodes: u32) -> Result<Vec<EntityHandle>, EcsError> {
    let mut draws = t3dd_base::test_support::Draws::new(seed);
    let mut made = vec![spawn(world, local(0.0, 0.1), None)?];
    for at in 1..nodes {
        let parent = made
            .get(usize::try_from(draws.number()).unwrap_or(0) % made.len())
            .copied();
        made.push(spawn(world, local(f64::from(at), 0.2), parent)?);
    }
    Ok(made)
}

/// One step: `moved` placed anew, then each pass of `passes` planned and its blocks shared
/// among `workers` threads, a block each in turn, as the participants of a node take them.
fn play_shared(
    world: &mut World,
    share: &StorageShare,
    passes: &mut [PropagationState],
    moved: &[EntityHandle],
    turn: u16,
    workers: u32,
) -> Result<(), EcsError> {
    let step = open_moved_step(world, moved, turn)?;
    let played = (|| {
        let table = share.resource_read::<HierarchyTable>()?;
        let table: &HierarchyTable = &table;
        for state in passes.iter_mut() {
            let blocks = plan_and_run(state, share, step.start, None)?;
            let state: &PropagationState = state;
            std::thread::scope(|scope| {
                let tasks: Vec<_> = (0..workers)
                    .map(|worker| {
                        scope.spawn(move || -> Result<(), EcsError> {
                            let mut block = worker;
                            while block < blocks {
                                Propagation::for_blocks(
                                    state,
                                    share,
                                    step.start,
                                    block..block.saturating_add(1),
                                )
                                .run(table)?;
                                block = block.saturating_add(workers);
                            }
                            Ok(())
                        })
                    })
                    .collect();
                tasks
                    .into_iter()
                    .try_for_each(|task| task.join().map_err(|_| EcsError::Busy)?)
            })?;
        }
        Ok(())
    })();
    if played.is_ok() {
        close_step(world, step);
    } else {
        world.abandon_step();
    }
    played
}

/// The form by depths forced, in passes, on 1, 2, 3, 8 and 64 participants that share the
/// blocks of each pass: one large tree deeper than the passes, and a crowd of small trees and
/// entities alone; each node moved in turn. Every global placement has the bits of the
/// recursive computation, whatever the count of participants (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27
/// point 1 (f)).
#[test]
fn propagation_same_on_any_count_of_workers() -> Result<(), EcsError> {
    for scene in 0..2 {
        for workers in [1_u32, 2, 3, 8, 64] {
            let (mut world, made, share, mut passes) = levels_world(
                |world| {
                    if scene == 0 {
                        one_tree(world, 11, 3000)
                    } else {
                        shared::forest(world, 13, 200, 2000)
                    }
                },
                8,
            )?;
            play_shared(&mut world, &share, &mut passes, &[], 0, workers)?;
            assert!(is_exact(&mut world, &made)?, "{scene} {workers}");
            for turn in 1..4_u16 {
                let moved: Vec<EntityHandle> = made
                    .iter()
                    .skip(usize::from(turn))
                    .step_by(7)
                    .copied()
                    .collect();
                play_shared(&mut world, &share, &mut passes, &moved, turn, workers)?;
                assert!(is_exact(&mut world, &made)?, "{scene} {workers} {turn}");
            }
            let status = world.hierarchy_status()?;
            assert!(status.level_runs >= 4, "{status:?}");
        }
    }
    Ok(())
}

/// A tag the tests give a node, so that its row moves to another archetype.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect, crate::Component)]
#[reflect(name = "tagged.tag")]
struct Tag(u8);

/// The types of the tag.
static TAGS: ComponentSet = crate::component_set!(tagged: Tag);

/// A row of the archetype of the nodes destroyed, so that the last row is swapped into its
/// place, then a tag given to a node, so that its row moves to another archetype: the slots of
/// the table hold the places the rows have now, and the propagation in series reads them there,
/// never in the table of the entities (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 12).
#[test]
fn a_swapped_row_keeps_its_place_in_the_table() -> Result<(), EcsError> {
    let mut world = TestWorld::new(&[&TAGS], &[], &page_rules())?;
    world.set_propagation_costs(DIRTY_TREES)?;
    let root = spawn(&mut world, local(0.0, 0.1), None)?;
    let mut children = Vec::new();
    for at in 0..6_u32 {
        children.push(spawn(&mut world, local(f64::from(at), 0.2), Some(root))?);
    }
    let share = share_of(&world)?;
    let mut passes = [PropagationState::for_world(&world)?];
    play(&mut world, &share, &mut passes, &[], 0, true)?;
    // The second child destroyed: the last one takes its row.
    let gone = children.remove(1);
    world.destroy_now(gone)?;
    let tagged = children.first().copied().ok_or(EcsError::NoComponent)?;
    world.insert_now(tagged, Tag(1))?;
    {
        let table = world.resource::<HierarchyTable>()?;
        let entities = world.cells.entities()?;
        for (_, slot) in table.slots_from(0) {
            let location = entities.locate(slot.entity)?;
            assert_eq!(
                (slot.archetype, slot.row),
                (location.archetype, location.row)
            );
        }
    }
    let lookups = |world: &World| -> Result<u64, EcsError> {
        Ok(world
            .resource::<HierarchyTable>()?
            .counters
            .entity_lookups
            .load(core::sync::atomic::Ordering::Relaxed))
    };
    let before = lookups(&world)?;
    play(&mut world, &share, &mut passes, &[root], 1, true)?;
    assert_eq!(lookups(&world)?, before);
    let mut all = vec![root];
    all.extend(&children);
    assert!(is_exact(&mut world, &all)?);
    Ok(())
}

/// A jump without a move, of a node and of an entity alone, marks their global placement once,
/// its value unchanged, in each form; a placement written again with its own value, without a
/// jump, marks nothing (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/015-plan-de-tests-et-de-mesures.md precision 31 point 43).
#[test]
fn a_jump_in_place_marks_the_global_placement() -> Result<(), EcsError> {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let root = spawn(&mut world, local(0.0, 0.1), None)?;
        let child = spawn(&mut world, local(1.0, 0.2), Some(root))?;
        let alone = spawn(&mut world, local(2.0, 0.3), None)?;
        let share = share_of(&world)?;
        let mut passes = [PropagationState::for_world(&world)?];
        play(&mut world, &share, &mut passes, &[], 0, true)?;
        let global = keys(&world)?.global;
        let held = |world: &mut World| -> Result<Vec<GlobalPlacement>, EcsError> {
            [root, child, alone]
                .iter()
                .map(|&entity| {
                    shared::read::<GlobalPlacement>(world, entity)?.ok_or(EcsError::NoComponent)
                })
                .collect()
        };
        let marked = |world: &World, since: WorldVersion| -> Result<Vec<EntityHandle>, EcsError> {
            let mut found = Vec::new();
            world
                .changed_rows(global, since)
                .for_each(&mut |entity, _| found.push(entity))?;
            Ok(found)
        };
        let before = held(&mut world)?;
        assert!(world.mark_jump_now(child)?);
        assert!(world.mark_jump_now(alone)?);
        let since = world.version();
        play(&mut world, &share, &mut passes, &[], 1, true)?;
        let mut found = marked(&world, since)?;
        found.sort_unstable();
        let mut jumped = vec![child, alone];
        jumped.sort_unstable();
        assert_eq!(found, jumped, "{costs:?}");
        let after = held(&mut world)?;
        assert!(before.iter().zip(&after).all(|(a, b)| a.same_bits(b)));
        // The jump cleared, a placement written again with its own bits: computed again,
        // nothing marked.
        assert!(world.clear_jump_now(child)?);
        assert!(world.clear_jump_now(alone)?);
        let own = shared::read::<Placement>(&mut world, root)?.ok_or(EcsError::NoComponent)?;
        world.insert_now(root, own)?;
        let since = world.version();
        let computed = world.hierarchy_status()?;
        play(&mut world, &share, &mut passes, &[], 2, true)?;
        assert!(world.hierarchy_status()?.nodes_computed > computed.nodes_computed);
        assert!(marked(&world, since)?.is_empty(), "{costs:?}");
    }
    Ok(())
}

/// A system that does nothing, at each step: what a node of a test world costs by itself.
#[crate::system(module = "tagged", always)]
fn idle() {}

/// The allocations of one run of `system` in `world`, played as a graph plays its node.
fn run_allocations(
    world: &mut TestWorld,
    system: &'static crate::stage::SystemDecl,
) -> Result<u64, EcsError> {
    let mut outcome = Ok(());
    let allocations = allocations_of!(|| {
        outcome = world.run(system).map(|_| ());
    });
    outcome?;
    Ok(allocations)
}

/// The node of the propagation, kept by a test world and played as a graph plays it — bound,
/// its plan, then its blocks, its step opened and closed —, allocates no more than a node that
/// does nothing, once the keeper made the room of the work, in each form; the moves made at
/// the boundary, out of the measure (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 20, the node bound
/// as for `system_node_allocates_nothing`).
#[test]
fn the_node_of_the_propagation_allocates_nothing() -> Result<(), EcsError> {
    let mut world = TestWorld::new(&[&TAGS], &[], &page_rules())?;
    let made = forest(&mut world)?;
    let moved = moved_of(&made);
    let frame = |world: &mut TestWorld, costs, turn: u16| -> Result<u64, EcsError> {
        world.set_propagation_costs(costs)?;
        for (at, &entity) in moved.iter().enumerate() {
            let shift = f32::from(u16::try_from(at % 50).unwrap_or(0));
            world.insert_now(entity, local(f64::from(turn), shift / 100.0))?;
        }
        run_allocations(world, &crate::spatial::PROPAGATE)
    };
    for turn in 0..3 {
        frame(&mut world, DIRTY_TREES, turn)?;
        frame(&mut world, LEVELS, turn.saturating_add(3))?;
        run_allocations(&mut world, &IDLE)?;
    }
    let before = world.hierarchy_status()?;
    for turn in 6..11 {
        let in_series = frame(&mut world, DIRTY_TREES, turn)?;
        assert_eq!(in_series, run_allocations(&mut world, &IDLE)?);
        let by_depths = frame(&mut world, LEVELS, turn.saturating_add(5))?;
        assert_eq!(by_depths, run_allocations(&mut world, &IDLE)?);
    }
    let after = world.hierarchy_status()?;
    assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 5);
    assert_eq!(after.level_runs - before.level_runs, 5);
    assert!(is_exact(&mut world, &made)?);
    Ok(())
}

/// A step of one version per node, as a graph gives it: each pass of a system compiled in four
/// passes planned and run at the version of its own node. The passes after the first plan on
/// the decision of the first, which names the step, not its node: the deeper depths are
/// computed, every placement exact (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 12).
#[test]
fn every_pass_plans_at_the_version_of_its_node() -> Result<(), EcsError> {
    let (mut world, made, share, mut four) = levels_world(forest, 4)?;
    for turn in 0..3_u16 {
        let moved: Vec<EntityHandle> = made
            .iter()
            .skip(usize::from(turn))
            .step_by(5)
            .copied()
            .collect();
        let range = VersionRange::after(world.version(), 4);
        let step = open_moved_step_of(&mut world, &moved, turn, range)?;
        let played = (|| {
            let table = share.resource_read::<HierarchyTable>()?;
            let mut blocks = Vec::new();
            for (node, state) in (0_u64..).zip(four.iter_mut()) {
                let version = WorldVersion(step.start.0.saturating_add(node));
                blocks.push(plan_and_run(state, &share, version, Some(&table))?);
            }
            Ok::<_, EcsError>(blocks)
        })();
        let blocks = match played {
            Ok(blocks) => {
                close_step(&mut world, step);
                blocks
            }
            Err(error) => {
                world.abandon_step();
                return Err(error);
            }
        };
        assert!(
            blocks
                .get(1..)
                .is_some_and(|later| later.iter().all(|&b| b > 0)),
            "{blocks:?}"
        );
        assert!(is_exact(&mut world, &made)?, "{turn}");
    }
    Ok(())
}

/// Every slot of the table holds the place its entity has now: what the propagation reads in
/// series.
fn slots_follow_their_rows(world: &World) -> Result<(), EcsError> {
    let table = world.resource::<HierarchyTable>()?;
    let entities = world.cells.entities()?;
    for (_, slot) in table.slots_from(0) {
        let location = entities.locate(slot.entity)?;
        assert_eq!(
            (slot.archetype, slot.row),
            (location.archetype, location.row),
            "{:?}",
            slot.entity
        );
    }
    Ok(())
}

/// A world without a tree, its entities alone moving from archetype to archetype: the keeper
/// asks for no list of the entities that changed place, so no handle is written and the list
/// never takes a byte; once a tree lives, the list is written (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27
/// point 12, DEC-080).
#[test]
fn a_world_without_a_tree_writes_no_move() -> Result<(), EcsError> {
    let mut world = TestWorld::new(&[&TAGS], &[], &page_rules())?;
    let tag = world.types().key_of::<Tag>().ok_or(EcsError::UnknownType)?;
    let alone = (0..64_u32)
        .map(|at| spawn(&mut world, local(f64::from(at), 0.1), None))
        .collect::<Result<Vec<_>, _>>()?;
    let toggle = |world: &mut World| -> Result<(), EcsError> {
        for &entity in &alone {
            world.insert_now(entity, Tag(1))?;
            world.remove_now(entity, tag)?;
        }
        Ok(())
    };
    toggle(&mut world)?;
    // Not a handle written, so not a byte of the list ever allocated: its room is none.
    assert_eq!(world.apply.moved.room(), 0, "no entity written");
    let root = spawn(&mut world, local(0.0, 0.1), None)?;
    spawn(&mut world, local(1.0, 0.2), Some(root))?;
    toggle(&mut world)?;
    assert!(
        world.apply.moved.room() > 0,
        "the moves written while a tree lives"
    );
    Ok(())
}

/// An order to the system `reshape`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_reflect::Reflect, crate::Component)]
#[reflect(name = "reshaping.order", default)]
struct Reshape {
    /// 0: destroy the entity; 1: give it a tag; 2: attach it under `other`.
    kind: u8,
    /// The parent of an attachment.
    other: EntityHandle,
}

impl Default for Reshape {
    fn default() -> Self {
        Self {
            kind: 0,
            other: EntityHandle::DANGLING,
        }
    }
}

/// The types of the orders of reshaping.
static RESHAPES: ComponentSet = crate::component_set!(reshaping: Reshape);

/// Carries out the orders by the deferred writer, all applied at one point of application.
#[crate::system(module = "reshaping", always)]
fn reshape(
    mut orders: crate::Query<'_, &Reshape>,
    deferred: &mut crate::DeferredWriter<'_>,
) -> Result<(), EcsError> {
    orders.for_each_chunk(|view| {
        for ((_, entity), order) in view.rows().zip(view.split()) {
            match order.kind {
                0 => deferred.destroy(entity),
                1 => deferred.insert(entity, Tag(1)),
                _ => deferred.insert(
                    entity,
                    crate::spatial::ParentLink {
                        parent: order.other,
                    },
                ),
            }
        }
    })
}

/// In one application by the deferred writer: a node destroyed, so that the last row of its
/// archetype takes its row; another given a tag, so that its row moves to another archetype; a
/// subtree attached two depths deeper, so that its rows move to other groups at once. Every
/// slot follows its row, and the propagation is exact in both forms (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
/// precision 27 point 12).
#[test]
fn the_moves_of_one_application_by_the_writer_are_followed() -> Result<(), EcsError> {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = TestWorld::new(&[&TAGS, &RESHAPES], &[], &page_rules())?;
        world.set_propagation_costs(costs)?;
        let first = spawn(&mut world, local(1.0, 0.1), None)?;
        let children = (0..10_u32)
            .map(|at| spawn(&mut world, local(f64::from(at), 0.2), Some(first)))
            .collect::<Result<Vec<_>, _>>()?;
        let moved = *children.get(5).ok_or(EcsError::NoSuchRow)?;
        let mut below = vec![moved];
        for at in 0..3_u32 {
            let parent = below.last().copied();
            below.push(spawn(&mut world, local(f64::from(at), 0.3), parent)?);
        }
        let second = spawn(&mut world, local(-4.0, 0.4), None)?;
        let deep = spawn(&mut world, local(2.0, 0.5), Some(second))?;
        let deeper = spawn(&mut world, local(3.0, 0.6), Some(deep))?;
        world.run(&crate::spatial::PROPAGATE)?;
        let gone = *children.get(2).ok_or(EcsError::NoSuchRow)?;
        let tagged = *children.get(7).ok_or(EcsError::NoSuchRow)?;
        for (entity, kind, other) in [
            (gone, 0, EntityHandle::DANGLING),
            (tagged, 1, EntityHandle::DANGLING),
            (moved, 2, deeper),
        ] {
            world.insert_now(entity, Reshape { kind, other })?;
        }
        world.run(&RESHAPE)?;
        assert_eq!(world.parent_of(moved)?, Some(deeper));
        slots_follow_their_rows(&world)?;
        world.run(&crate::spatial::PROPAGATE)?;
        let mut all: Vec<EntityHandle> = vec![first, second, deep, deeper];
        all.extend(children.iter().filter(|&&child| child != gone));
        all.extend(below.iter().skip(1));
        assert!(is_exact(&mut world, &all)?, "{costs:?}");
    }
    Ok(())
}
