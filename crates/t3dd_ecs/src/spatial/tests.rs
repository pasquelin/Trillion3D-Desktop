//! What only the crate sees of the module `spatial`: the plan and the tasks of the propagation
//! called one by one, so that their allocations and their faults are read exactly; the
//! calibration and what its tree and its runs were. The table and its keeper are seen in
//! `table_tests.rs`, with the helpers here. The helpers both sides of the tests share are
//! written once, in `tests/l7_spatial/shared.rs`; the machine of the tests, in
//! `tests/common/machine.rs`.

use t3dd_base::MonotonicClock;

use crate::change::step::{next_test_time, one_version};
use crate::change::{VersionRange, WorldVersion};
use crate::entity::EntityHandle;
use crate::entity::ReflectedValues;
use crate::entity::world::{StorageShare, World};
use crate::query::SameBits;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::registry::frozen::TypeRegistry;
use crate::settings::SpatialRules;
use crate::spatial::calibrate::{Calibration, calibrate, calibrate_on_machine};
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{GlobalPlacement, HierarchyDepth, Placement};
use crate::spatial::propagate::{Propagation, PropagationState};
use crate::spatial::rows::write_row;
use crate::spatial::table::{HierarchyTable, PropagationCosts};
use crate::spatial::{SPATIAL_RESOURCES, SPATIAL_TYPES};
use crate::stage::{NeedPlan, SystemNeed};
use crate::test_support::close_step;

#[path = "../../tests/common/machine.rs"]
mod machine;

#[path = "../../tests/common/page_rules.rs"]
mod page_rules;

#[path = "../../tests/l7_spatial/shared.rs"]
pub(super) mod shared;

use shared::{DIRTY_TREES, LEVELS, is_exact, page_rules, placement, spawn};

/// A world of the module `spatial` keeping its hierarchy, of the rules `page_rules()`.
pub(super) fn world() -> Result<World, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&SPATIAL_TYPES);
    registry.declare_resources(&SPATIAL_RESOURCES);
    let types = registry.freeze()?;
    let mut world = World::new(&types, &page_rules())?;
    world.keep_hierarchy()?;
    Ok(world)
}

/// The keys of the module `spatial` in `world`.
pub(super) fn keys(world: &World) -> Result<SpatialKeys, EcsError> {
    SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)
}

/// A placement turned by `turn` at `x`.
pub(super) fn local(x: f64, turn: f32) -> Placement {
    placement([x, 1.0, -2.0], turn, [1.0, 2.0, 0.5])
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
    let mut world = world()?;
    let made = forest(&mut world)?;
    let mut state = PropagationState::for_world(&world)?;
    let share = share_of(&world)?;
    let moved: Vec<EntityHandle> = made.iter().step_by(17).copied().collect();
    let mut turn = 0_u16;
    let mut frame = |world: &mut World, costs| -> Result<(u64, u32), EcsError> {
        world.set_propagation_costs(costs)?;
        turn = turn.wrapping_add(1);
        measured_step(world, &share, &mut state, &moved, turn)
    };
    for _ in 0..3 {
        frame(&mut world, DIRTY_TREES)?;
        frame(&mut world, LEVELS)?;
    }
    let before = world.hierarchy_status()?;
    for _ in 0..5 {
        let (in_series, blocks) = frame(&mut world, DIRTY_TREES)?;
        assert_eq!(in_series, 0);
        // Chunks of entities alone, and the trees: several tasks.
        assert!(blocks > 2, "{blocks}");
        assert_eq!(frame(&mut world, LEVELS)?.0, 0);
    }
    let after = world.hierarchy_status()?;
    // Both forms ran, and computed, and the entities alone: an allocation-free run that
    // computes nothing proves nothing.
    assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 5);
    assert_eq!(after.level_runs - before.level_runs, 5);
    assert!(after.lone_computed > before.lone_computed);
    assert!(after.rows_marked > before.rows_marked);
    assert!(after.rows_written > before.rows_written);
    Ok(())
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
fn shape(nodes: u32, children: u32, rounds: u32, ticks: u32) -> SpatialRules {
    SpatialRules {
        calibration_nodes: nodes,
        calibration_children: children,
        calibration_rounds: rounds,
        calibration_min_ticks: ticks,
        ..SpatialRules::default()
    }
}

/// The calibration of `world` of the shape `rules` on the clock of the machine, for the
/// scheduler `scheduler` (workers, wake).
fn calibrated(
    world: &World,
    rules: &SpatialRules,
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
/// kept, whatever its rounds (docs/design/ecs.md amendment 31 point 13 (e)).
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
    let keys = keys(world)?;
    let step = one_version(world.version().0.saturating_add(1));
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
    let mut plan = NeedPlan {
        share,
        version,
        work: None,
    };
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

/// One step where `moved` are placed anew, out of the measure, then the plan of the
/// propagation and its tasks, one block each, measured: their allocations, and their blocks.
fn measured_step(
    world: &mut World,
    share: &StorageShare,
    state: &mut PropagationState,
    moved: &[EntityHandle],
    turn: u16,
) -> Result<(u64, u32), EcsError> {
    let step = open_moved_step(world, moved, turn)?;
    let table = share.resource_read::<HierarchyTable>()?;
    let mut outcome: Result<u32, EcsError> = Ok(0);
    let allocations = allocation_counter::measure(|| {
        outcome = plan_and_run(state, share, step.start, Some(&*table));
    })
    .count_total;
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
    let mut state = PropagationState::for_world(&world)?;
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
    let mut state = PropagationState::for_world(&world)?;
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
    let mut world = world()?;
    let made = forest(&mut world)?;
    let mut state = PropagationState::for_world(&world)?;
    let share = share_of(&world)?;
    let moved: Vec<EntityHandle> = made.iter().step_by(17).copied().collect();
    world.set_propagation_costs(LEVELS)?;
    let before = world.hierarchy_status()?;
    measured_step(&mut world, &share, &mut state, &moved, 1)?;
    let given = world.hierarchy_status()?;
    assert_eq!(
        given.level_runs - before.level_runs,
        1,
        "by depths, the costs given"
    );
    world.clear_propagation_costs()?;
    assert_eq!(world.resource::<HierarchyTable>()?.costs, None);
    measured_step(&mut world, &share, &mut state, &moved, 2)?;
    let cleared = world.hierarchy_status()?;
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
    let step_version = world.version().0.saturating_add(1);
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
