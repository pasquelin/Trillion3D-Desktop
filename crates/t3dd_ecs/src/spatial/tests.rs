//! What only the crate sees of the module `spatial`: the plan and the tasks of the propagation
//! called one by one, so that their allocations are read exactly; the calibration and what its
//! tree and its runs were; the blocks of the table.

use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_tasks::NodeRank;

use crate::change::NodeSet;
use crate::change::step::one_version;
use crate::entity::world::{StorageShare, World};
use crate::entity::{EntityHandle, ReflectedValues};
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::registry::frozen::TypeRegistry;
use crate::registry::rules::{EcsFacts, EcsRules};
use crate::settings::SpatialRules;
use crate::spatial::calibrate::calibrate;
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{GlobalPlacement, HierarchyLinks, ParentLink, Placement};
use crate::spatial::propagate::{Propagation, PropagationState};
use crate::spatial::rows::{read_row, write_row};
use crate::spatial::table::{HierarchyTable, PropagationCosts, TreeNode};
use crate::spatial::{SPATIAL_RESOURCES, SPATIAL_TYPES};
use crate::stage::{NeedPlan, SystemNeed};

/// The facts of a machine of the tests.
fn facts() -> EcsFacts {
    EcsFacts {
        l1d_bytes: Some(32 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 1 << 30,
        returns_to_system: true,
        memory_budget_bytes: 1 << 29,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    }
}

/// The rules of a world of chunks of `chunk_bytes` bytes.
fn rules(chunk_bytes: u32) -> EcsRules {
    let mut rules = EcsRules::with_rules(facts());
    rules.chunk_target_bytes = Some(chunk_bytes);
    rules.chunk_min_rows = 1;
    rules
}

/// A world of the module `spatial` keeping its hierarchy, of chunks of `chunk_bytes` bytes.
fn world(chunk_bytes: u32) -> Result<World, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&SPATIAL_TYPES);
    registry.declare_resources(&SPATIAL_RESOURCES);
    let types = registry.freeze()?;
    let mut world = World::new(&types, &rules(chunk_bytes))?;
    world.keep_hierarchy()?;
    Ok(world)
}

/// A placement turned by `turn` at `x`.
fn local(x: f64, turn: f32) -> Placement {
    Placement {
        position: WorldPosition::from_array([x, 1.0, -2.0]),
        rotation: Quat::from_axis_angle(Vec3::Y, turn),
        scale: Vec3::new(1.0, 2.0, 0.5),
    }
}

/// An entity at `placement`, under `parent` if any.
fn spawn(
    world: &mut World,
    placement: Placement,
    parent: Option<EntityHandle>,
) -> Result<EntityHandle, EcsError> {
    let global = GlobalPlacement::default();
    match parent {
        Some(parent) => world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placement),
            (GlobalPlacement::DECL, &global),
            (ParentLink::DECL, &ParentLink { parent }),
        ])),
        None => world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placement),
            (GlobalPlacement::DECL, &global),
        ])),
    }
}

/// A forest of 600 entities, one root in twenty, the others under an entity made before; and
/// 300 entities alone.
fn forest(world: &mut World) -> Result<Vec<EntityHandle>, EcsError> {
    let mut made: Vec<EntityHandle> = Vec::new();
    for at in 0..600_u32 {
        let parent = if at % 20 == 0 {
            None
        } else {
            made.get(usize::try_from(at / 3).unwrap_or(0)).copied()
        };
        made.push(spawn(world, local(f64::from(at), 0.1), parent)?);
    }
    for at in 0..300_u32 {
        made.push(spawn(world, local(f64::from(at), 0.2), None)?);
    }
    Ok(made)
}

/// The costs that send the trees in series, or by depths.
const IN_SERIES: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 1.0,
    levels_ns: 1.0e12,
    workers: 1,
    wake_ns: 0.0,
};
const BY_DEPTHS: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 1.0e12,
    levels_ns: 1.0,
    workers: 1,
    wake_ns: 0.0,
};

/// Steps after steps on a forest and entities alone, entities moved in each step out of the
/// measure, by each form in turn: the plan of the propagation and each of its tasks, one block
/// at a time, allocate nothing once the keeper made the room of the work. The node around them
/// is the one of every system, measured by `system_node_allocates_nothing`.
#[test]
fn propagation_allocates_nothing() -> Result<(), EcsError> {
    let mut world = world(1024)?;
    let made = forest(&mut world)?;
    let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
    let mut state = PropagationState::for_keys(keys);
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    drop(binding);
    let mut turn = 0_u16;
    let mut frame = |world: &mut World, costs| -> Result<(u64, u32), EcsError> {
        world.set_propagation_costs(costs)?;
        let step = one_version(world.version().0.saturating_add(1));
        world.open_step(step)?;
        for entity in made.iter().step_by(17) {
            turn = turn.wrapping_add(1);
            let moved = local(f64::from(turn), f32::from(turn % 200) / 100.0);
            write_row(&world.cells, keys.placement, *entity, moved, step.start.0)?;
        }
        world
            .cells
            .stores
            .raise_type_version(keys.placement, step.start.0);
        let table = share.resource_read::<HierarchyTable>()?;
        let mut outcome: Result<u32, EcsError> = Ok(0);
        let allocations = allocation_counter::measure(|| {
            outcome = (|| {
                let mut plan = NeedPlan {
                    share: &share,
                    version: step.start,
                    work: None,
                };
                Propagation::plan(&mut state, &mut plan)?;
                let blocks = plan.work.map_or(0, |work| work.blocks);
                for block in 0..blocks {
                    Propagation::for_blocks(&state, &share, step.start, block..block + 1)
                        .run(&table)?;
                }
                Ok(blocks)
            })();
        })
        .count_total;
        let blocks = outcome?;
        drop(table);
        let mut ran = NodeSet::with_capacity(1);
        ran.insert(NodeRank(0));
        world.written_in(step, &ran);
        Ok((allocations, blocks))
    };
    for _ in 0..3 {
        frame(&mut world, IN_SERIES)?;
        frame(&mut world, BY_DEPTHS)?;
    }
    let before = world.hierarchy_status()?;
    for _ in 0..5 {
        let (in_series, blocks) = frame(&mut world, IN_SERIES)?;
        assert_eq!(in_series, 0);
        // Chunks of entities alone, and the trees: several tasks.
        assert!(blocks > 2, "{blocks}");
        assert_eq!(frame(&mut world, BY_DEPTHS)?.0, 0);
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
    let mut world = world(1024)?;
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
            match depths.chunk::<crate::spatial::placement::HierarchyDepth>(id, block) {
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
    let mut world = world(1024)?;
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

/// `HierarchyLinks` holds three optional handles and two ranks in 32 bytes.
#[test]
fn hierarchy_links_size_is_32() {
    assert_eq!(size_of::<HierarchyLinks>(), 32);
    assert_eq!(size_of::<Placement>(), 56);
    assert_eq!(size_of::<GlobalPlacement>(), 64);
    assert_eq!(size_of::<ParentLink>(), 8);
}

/// The rules of a calibration of `nodes` nodes, `children` children per parent.
fn shape(nodes: u32, children: u32, rounds: u32) -> SpatialRules {
    SpatialRules {
        calibration_nodes: nodes,
        calibration_children: children,
        calibration_rounds: rounds,
        ..SpatialRules::default()
    }
}

/// The calibration makes its tree in one application of changes of structure, whatever its
/// size: a cost linear in its nodes.
#[test]
fn the_calibration_is_linear_in_its_nodes() -> Result<(), EcsError> {
    let world = world(1024)?;
    for nodes in [64_u32, 1024] {
        let found = calibrate(world.types(), &rules(1024), &shape(nodes, 4, 1), 1, 0.0)?;
        assert_eq!(found.applications, 1);
        assert_eq!(found.nodes, nodes);
    }
    Ok(())
}

/// Each timed run of the calibration computes and writes every node of its tree, in each
/// form: the root moved before it.
#[test]
fn the_calibration_times_rows_written() -> Result<(), EcsError> {
    let world = world(1024)?;
    let found = calibrate(world.types(), &rules(1024), &shape(256, 4, 2), 4, 100.0)?;
    for ran in [found.in_series, found.by_depths] {
        assert_eq!(ran.nodes, 256);
        assert_eq!(ran.written, 256);
    }
    Ok(())
}

/// The shape of the tree of the calibration follows its settings: its nodes, its children per
/// parent (a depth of 2 for 21 nodes of 4 children, of 20 for a chain), and its rounds.
#[test]
fn calibration_settings_shape_the_tree() -> Result<(), EcsError> {
    let world = world(1024)?;
    let bushy = calibrate(world.types(), &rules(1024), &shape(21, 4, 1), 1, 0.0)?;
    assert_eq!((bushy.nodes, bushy.depth), (21, 2));
    let chain = calibrate(world.types(), &rules(1024), &shape(21, 1, 1), 1, 0.0)?;
    assert_eq!((chain.nodes, chain.depth), (21, 20));
    let one = calibrate(world.types(), &rules(1024), &shape(21, 4, 1), 1, 0.0)?;
    let three = calibrate(world.types(), &rules(1024), &shape(21, 4, 3), 1, 0.0)?;
    // One untimed run, then the rounds: the runs of each form.
    assert_eq!(one.runs, 2 * 2);
    assert_eq!(three.runs, 2 * 4);
    Ok(())
}

/// The global placement of `entity` computed from its root, by the one composition.
fn recursive(
    world: &World,
    keys: SpatialKeys,
    entity: EntityHandle,
) -> Result<GlobalPlacement, EcsError> {
    let own = read_row::<Placement>(&world.cells, keys.placement, entity)?
        .ok_or(EcsError::NoComponent)?;
    match world.parent_of(entity)? {
        None => Ok(GlobalPlacement::of_root(&own)),
        Some(parent) => Ok(recursive(world, keys, parent)?.then_local(&own)),
    }
}

/// Whether every entity of `entities` holds the global placement of the recursive
/// computation, to the bit.
fn all_exact(
    world: &World,
    keys: SpatialKeys,
    entities: &[EntityHandle],
) -> Result<bool, EcsError> {
    for &entity in entities {
        let held = read_row::<GlobalPlacement>(&world.cells, keys.global, entity)?
            .ok_or(EcsError::NoComponent)?;
        if !crate::query::SameBits::same_bits(&held, &recursive(world, keys, entity)?) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// One step: `moved` placed anew, then the plans of the passes `passes` one after the other,
/// each followed by its tasks, one block each, when `tasks`; the step closed when its tasks
/// ran, abandoned otherwise. The blocks of each pass.
fn play(
    world: &mut World,
    share: &StorageShare,
    passes: &mut [PropagationState],
    moved: &[EntityHandle],
    turn: u16,
    tasks: bool,
) -> Result<Vec<u32>, EcsError> {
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
    let mut blocks_of_passes = Vec::new();
    for state in passes.iter_mut() {
        let mut plan = NeedPlan {
            share,
            version: step.start,
            work: None,
        };
        Propagation::plan(state, &mut plan)?;
        let blocks = plan.work.map_or(0, |work| work.blocks);
        blocks_of_passes.push(blocks);
        if tasks {
            let table = share.resource_read::<HierarchyTable>()?;
            for block in 0..blocks {
                Propagation::for_blocks(state, share, step.start, block..block + 1).run(&table)?;
            }
        }
    }
    if tasks {
        let mut ran = NodeSet::with_capacity(1);
        ran.insert(NodeRank(0));
        world.written_in(step, &ran);
    } else {
        world.abandon_step();
    }
    Ok(blocks_of_passes)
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
    for costs in [IN_SERIES, BY_DEPTHS] {
        let mut world = world(1024)?;
        world.set_propagation_costs(costs)?;
        let made = forest(&mut world)?;
        let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
        let share = share_of(&world)?;
        let mut passes = [PropagationState::for_keys(keys)];
        play(&mut world, &share, &mut passes, &[], 0, true)?;
        assert!(all_exact(&world, keys, &made)?);
        let moved: Vec<EntityHandle> = made.iter().step_by(7).copied().collect();
        play(&mut world, &share, &mut passes, &moved, 1, false)?;
        assert!(!all_exact(&world, keys, &made)?);
        play(&mut world, &share, &mut passes, &[], 2, true)?;
        assert!(all_exact(&world, keys, &made)?);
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
    let mut in_passes = world(1024)?;
    in_passes.set_propagation_costs(BY_DEPTHS)?;
    let mut in_series = world(1024)?;
    in_series.set_propagation_costs(IN_SERIES)?;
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
            let held = read_row::<GlobalPlacement>(&in_passes.cells, keys.global, entity)?;
            let twin_held = read_row::<GlobalPlacement>(&in_series.cells, keys.global, twin)?;
            let (Some(held), Some(twin_held)) = (held, twin_held) else {
                return Err(EcsError::NoComponent);
            };
            assert!(crate::query::SameBits::same_bits(&held, &twin_held));
        }
        assert!(all_exact(&in_passes, keys, &made)?);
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
    let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
    let step = one_version(world.version().0.saturating_add(1));
    world.open_step(step)?;
    for entity in moved {
        let placement = local(f64::from(turn), f32::from(turn % 200) / 100.0);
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
    let table = share.resource_read::<HierarchyTable>()?;
    let mut outcome: Result<u32, EcsError> = Ok(0);
    let allocations = allocation_counter::measure(|| {
        outcome = (|| {
            let mut plan = NeedPlan {
                share,
                version: step.start,
                work: None,
            };
            Propagation::plan(state, &mut plan)?;
            let blocks = plan.work.map_or(0, |work| work.blocks);
            for block in 0..blocks {
                Propagation::for_blocks(state, share, step.start, block..block + 1).run(&table)?;
            }
            Ok(blocks)
        })();
    })
    .count_total;
    let blocks = outcome?;
    drop(table);
    let mut ran = NodeSet::with_capacity(1);
    ran.insert(NodeRank(0));
    world.written_in(step, &ran);
    Ok((allocations, blocks))
}

/// A world that grows between two steps: entities alone made by hundreds, some of them in an
/// archetype the plan never saw, then all moved. The keeper made the room of the lists of the
/// plan at the application that made them: the plan and the tasks allocate nothing.
#[test]
fn a_growing_world_allocates_nothing_at_the_plan() -> Result<(), EcsError> {
    let mut world = world(1024)?;
    world.set_propagation_costs(IN_SERIES)?;
    let mut made = forest(&mut world)?;
    let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
    let share = share_of(&world)?;
    let mut state = PropagationState::for_keys(keys);
    for turn in 0..3 {
        measured_step(&mut world, &share, &mut state, &made, turn)?;
    }
    for round in 0..3_u16 {
        let before = world.hierarchy_status()?;
        for at in 0..400_u32 {
            made.push(spawn(&mut world, local(f64::from(at), 0.5), None)?);
        }
        // Entities alone of an archetype not seen yet: a depth without links.
        for at in 0..50_u32 {
            let depth = crate::spatial::placement::HierarchyDepth::new(round);
            made.push(world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &local(f64::from(at), 0.7)),
                (GlobalPlacement::DECL, &GlobalPlacement::default()),
                (crate::spatial::placement::HierarchyDepth::DECL, &depth),
            ]))?);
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
        assert!(after.lone_computed - before.lone_computed >= 750);
        assert!(all_exact(&world, keys, &made)?);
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

/// Costs for no worker are refused: the form by depths runs on one at least.
#[test]
fn costs_for_no_worker_are_refused() -> Result<(), EcsError> {
    let mut world = world(1024)?;
    let none = PropagationCosts {
        workers: 0,
        ..IN_SERIES
    };
    assert_eq!(
        world.set_propagation_costs(none),
        Err(EcsError::Reflect(t3dd_reflect::ReflectError::OutOfRange))
    );
    assert_eq!(world.resource::<HierarchyTable>()?.costs, None);
    world.set_propagation_costs(IN_SERIES)?;
    Ok(())
}
