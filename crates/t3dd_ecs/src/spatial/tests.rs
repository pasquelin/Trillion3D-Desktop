//! What only the crate sees of the module `spatial`: the plan and the tasks of the propagation
//! called one by one, so that their allocations and their faults are read exactly; the
//! calibration and what its tree and its runs were; the blocks of the table. The helpers both
//! sides of the tests share are written once, in `tests/l7_spatial/shared.rs`; the machine of
//! the tests, in `tests/common/machine.rs`.

use t3dd_tasks::NodeRank;

use crate::change::step::one_version;
use crate::change::{NodeSet, VersionRange, WorldVersion};
use crate::entity::EntityHandle;
use crate::entity::ReflectedValues;
use crate::entity::world::{StorageShare, World};
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::registry::frozen::TypeRegistry;
use crate::registry::rules::EcsRules;
use crate::settings::SpatialRules;
use crate::spatial::calibrate::{Calibration, calibrate};
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{GlobalPlacement, HierarchyDepth, Placement};
use crate::spatial::propagate::{Propagation, PropagationState};
use crate::spatial::rows::write_row;
use crate::spatial::table::{HierarchyTable, PropagationCosts, TreeNode};
use crate::spatial::{SPATIAL_RESOURCES, SPATIAL_TYPES};
use crate::stage::{NeedPlan, SystemNeed};

#[path = "../../tests/common/machine.rs"]
mod machine;

#[path = "../../tests/l7_spatial/shared.rs"]
mod shared;

use shared::{DIRTY_TREES, LEVELS, is_exact, placement, spawn};

/// The rules of the worlds of the tests: chunks of a page, the least a world takes, so that a
/// forest fills several.
fn rules() -> EcsRules {
    machine::rules_with_chunk(0, 1)
}

/// A world of the module `spatial` keeping its hierarchy, of the rules `rules()`.
fn world() -> Result<World, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&SPATIAL_TYPES);
    registry.declare_resources(&SPATIAL_RESOURCES);
    let types = registry.freeze()?;
    let mut world = World::new(&types, &rules())?;
    world.keep_hierarchy()?;
    Ok(world)
}

/// A placement turned by `turn` at `x`.
fn local(x: f64, turn: f32) -> Placement {
    placement([x, 1.0, -2.0], turn, [1.0, 2.0, 0.5])
}

/// A forest of 900 entities drawn from one seed: twenty roots and the nodes under them, one in
/// eight of them alone.
fn forest(world: &mut World) -> Result<Vec<EntityHandle>, EcsError> {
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
    let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
    let mut state = PropagationState::for_keys(keys);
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
    let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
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

/// The table grows by blocks, never copied whole: the blocks made stay where they are as trees
/// are added, a tree bigger than a block has its own, and the room of the work is made with it.
#[test]
fn the_table_grows_by_blocks() -> Result<(), EcsError> {
    // Blocks of the target size of a chunk (a page at least) over the bytes of a node.
    let mut world = world()?;
    let block_bytes = usize::try_from(world.rules().chunk_target()).unwrap_or(0);
    let per_block = block_bytes / size_of::<TreeNode>();
    let root = spawn(&mut world, local(0.0, 0.0), None)?;
    spawn(&mut world, local(1.0, 0.0), Some(root))?;
    let first_block = {
        let table = world.resource::<HierarchyTable>()?;
        assert_eq!(table.blocks.len(), 1);
        assert_eq!(
            table.blocks.first().map(|block| block.room()),
            Some(per_block)
        );
        table.blocks.first().map(|block| block.nodes.as_ptr())
    };
    // Small trees of two nodes: in the first block while it has the room, then in a second.
    let mut children = Vec::new();
    for at in 0..per_block / 2 {
        let root = spawn(
            &mut world,
            local(f64::from(u32::try_from(at).unwrap_or(0)), 0.0),
            None,
        )?;
        children.push(spawn(&mut world, local(1.0, 0.0), Some(root))?);
    }
    {
        let table = world.resource::<HierarchyTable>()?;
        assert_eq!(table.blocks.len(), 2);
        // The first block never moved.
        assert_eq!(
            table.blocks.first().map(|block| block.nodes.as_ptr()),
            first_block
        );
        assert_eq!(world.hierarchy_status()?.blocks, 2);
    }
    // The small trees taken apart, then twice as many made again: the two blocks compacted
    // take them, the first one too (beside the first tree, still in it); no block is added.
    for &child in &children {
        world.set_parent_now(child, None, crate::spatial::ChildPlace::Last)?;
    }
    for at in 0..per_block - 1 {
        let root = spawn(
            &mut world,
            local(f64::from(u32::try_from(at).unwrap_or(0)), 0.0),
            None,
        )?;
        spawn(&mut world, local(1.0, 0.0), Some(root))?;
    }
    assert_eq!(world.hierarchy_status()?.blocks, 2);
    // A tree bigger than a block: a block of its own, of its size.
    let big = spawn(&mut world, local(0.0, 0.0), None)?;
    for _ in 0..per_block * 2 {
        spawn(&mut world, local(1.0, 0.0), Some(big))?;
    }
    let table = world.resource::<HierarchyTable>()?;
    let biggest = table
        .blocks
        .iter()
        .map(|block| block.room())
        .max()
        .unwrap_or(0);
    assert!(biggest > per_block * 2, "{biggest}");
    // Grown node by node, it took a new block only when it doubled.
    assert!(table.blocks.len() <= 5, "{}", table.blocks.len());
    assert_eq!(
        table.blocks.first().map(|block| block.nodes.as_ptr()),
        first_block
    );
    // The room of the work follows the table.
    let rooms: usize = table.blocks.iter().map(|block| block.room()).sum();
    assert!(
        table
            .step
            .try_borrow()
            .map(|step| step.dirty_room())
            .unwrap_or(0)
            >= rooms
    );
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
    let clock = t3dd_base::MonotonicClock::start();
    calibrate(world.types(), world.rules(), rules, scheduler, &|| {
        clock.now().0
    })
}

/// The tick of the clock of trial: a millisecond, in nanoseconds.
const COARSE_TICK_NS: u64 = 1_000_000;

/// A clock of a tick of a millisecond: the clock of the machine, rounded down.
fn coarse_clock(clock: &t3dd_base::MonotonicClock) -> u64 {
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
    let machine = t3dd_base::MonotonicClock::start();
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
/// calibration reads the tick and repeats its runs: two costs finite and strictly positive,
/// which the world takes.
#[test]
fn a_coarse_clock_never_gives_a_zero_cost() -> Result<(), EcsError> {
    let mut world = world()?;
    let machine = t3dd_base::MonotonicClock::start();
    let clock = || coarse_clock(&machine);
    let (types, rules) = (world.types(), world.rules());
    let found = calibrate(types, rules, &shape(64, 4, 1, 2), (1, 0.0), &clock)?;
    assert_eq!(found.tick_ns, COARSE_TICK_NS);
    for cost in [found.costs.dirty_trees_ns, found.costs.levels_ns] {
        assert!(cost.is_finite() && cost > 0.0, "{cost}");
    }
    world.set_propagation_costs(found.costs)?;
    Ok(())
}

/// Opens the step after the version of `world`, and places `moved` anew in it at `turn`, each
/// turned by its rank among them too. The step.
fn open_moved_step(
    world: &mut World,
    moved: &[EntityHandle],
    turn: u16,
) -> Result<VersionRange, EcsError> {
    let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
    let step = one_version(world.version().0.saturating_add(1));
    world.open_step(step)?;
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

/// Closes `step`, its one node run.
fn close_step(world: &mut World, step: VersionRange) {
    let mut ran = NodeSet::with_capacity(1);
    ran.insert(NodeRank(0));
    world.written_in(step, &ran);
}

/// One step: `moved` placed anew, then the plans of the passes `passes` one after the other,
/// each followed by its tasks, one block each, when `tasks`; the step closed when its tasks
/// ran, abandoned otherwise or on an error. The blocks of each pass.
fn play(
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
fn share_of(world: &World) -> Result<StorageShare, EcsError> {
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
        let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
        let share = share_of(&world)?;
        let mut passes = [PropagationState::for_keys(keys)];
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
    let keys = SpatialKeys::of(in_passes.types()).ok_or(EcsError::UnknownType)?;
    let passes_share = share_of(&in_passes)?;
    let series_share = share_of(&in_series)?;
    let mut four: Vec<PropagationState> = (0..4)
        .map(|pass| PropagationState::for_pass(keys, pass, 4))
        .collect();
    let mut one = [PropagationState::for_keys(keys)];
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
            assert!(crate::query::SameBits::same_bits(&held, &twin_held));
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

/// A world that grows between two steps: entities alone made by hundreds, some of them in an
/// archetype the plan never saw, and trees, each a depth deeper than the last; then all
/// moved, in series and by depths in turn. The keeper made the room of the lists of the plan
/// at the application that made them: the plan and the tasks allocate nothing.
#[test]
fn a_growing_world_allocates_nothing_at_the_plan() -> Result<(), EcsError> {
    let mut world = world()?;
    let mut made = forest(&mut world)?;
    let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
    let share = share_of(&world)?;
    let mut state = PropagationState::for_keys(keys);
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

/// The set of the dirty nodes clears and walks only the words between the first and the last
/// it set: two bits far apart in a room of a hundred thousand, then one bit after a clear.
#[test]
fn the_dirty_set_touches_only_its_words() {
    let mut dirty = crate::spatial::propagate::DirtyNodes::with_capacity(100_000);
    assert!(dirty.insert(70));
    assert!(dirty.insert(200));
    assert!(!dirty.insert(70));
    assert_eq!(dirty.iter().collect::<Vec<_>>(), [70, 200]);
    assert_eq!(dirty.words_in_use(), 3);
    dirty.clear();
    assert_eq!(dirty.iter().count(), 0);
    assert_eq!(dirty.words_in_use(), 0);
    assert!(dirty.insert(5));
    assert!(!dirty.insert(5));
    assert_eq!(dirty.iter().collect::<Vec<_>>(), [5]);
    assert_eq!(dirty.words_in_use(), 1);
    dirty.clear();
    // The bits of the words cleared are gone; a bit below the first set widens the words.
    assert!(dirty.insert(200));
    assert_eq!(dirty.iter().collect::<Vec<_>>(), [200]);
    assert!(dirty.insert(70));
    assert_eq!(dirty.iter().collect::<Vec<_>>(), [70, 200]);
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

/// A plan forced to fail at its end, at the first step, then a step where nothing moves: no
/// decision is left to move the comparison on, the second plan still computes every row, and
/// all is exact, in each form.
#[test]
fn a_failed_plan_loses_no_row() -> Result<(), EcsError> {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let made = forest(&mut world)?;
        let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
        let share = share_of(&world)?;
        let mut passes = [PropagationState::for_keys(keys)];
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
    let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
    let share = share_of(&world)?;
    let mut passes = [PropagationState::for_keys(keys)];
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
