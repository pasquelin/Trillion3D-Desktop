//! The propagation: the two forms against each other and against the recursive computation,
//! to the bit; only what changed; the shear; the exactness at 2⁴² units from the origin; a
//! world whose authority is elsewhere; any count of workers.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::spatial::{
    ChildPlace, GlobalPlacement, HierarchyStatus, PROPAGATE, Placement, PropagationCosts,
    PropagationForm,
};
use t3dd_ecs::test_support::placement_from_root;
use t3dd_ecs::{AuthorityCheck, EcsError, EntityHandle, SameBits, SystemSetup, TestWorld, World};
use t3dd_math::{Mat3, Quat, Vec3, WorldPosition};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner};
use crate::support::{
    CHEAPER_BY_LEVELS, DIRTY_TREES, LEVELS, all_exact, chain, exact, fan, forest, global,
    move_leaves, place, placement, reacting, read, same_everywhere, spawn, spawn_group, world,
};

/// Builds the same forest in two worlds, one propagated by dirty trees, the other by levels;
/// then, steps after steps, attaches, detaches and destroys the same entities in both, and
/// moves others; at each, every global placement of the two worlds and of the recursive
/// computation have the same bits. The same with the changes made by a system during a step:
/// `deferred_changes_in_a_step_keep_the_hierarchy`.
#[test]
fn propagation_forms_agree() -> Outcome {
    let mut by_dirty = world()?;
    let mut by_levels = world()?;
    by_dirty.set_propagation_costs(DIRTY_TREES)?;
    by_levels.set_propagation_costs(LEVELS)?;
    let mut entities = forest(&mut by_dirty, 7, 20, 600)?;
    let twins = forest(&mut by_levels, 7, 20, 600)?;
    assert_eq!(entities, twins);
    let mut moves = 11_u64;
    for step in 0..6_u32 {
        by_dirty.run(&PROPAGATE)?;
        by_levels.run(&PROPAGATE)?;
        let dirty = by_dirty.hierarchy_status()?;
        let levels = by_levels.hierarchy_status()?;
        assert_eq!(dirty.level_runs, 0);
        assert_eq!(levels.dirty_tree_runs, 0);
        assert!(levels.level_runs > u64::from(step));
        for &entity in &entities {
            let a = global(&mut by_dirty, entity)?;
            let b = global(&mut by_levels, entity)?;
            let r = placement_from_root(&by_dirty, entity)?;
            assert!(a.same_bits(&b), "{entity:?}: {a:?} against {b:?}");
            assert!(a.same_bits(&r), "{entity:?}: {a:?} against {r:?}");
        }
        // The structure changes the same way in both worlds: one entity detached, one attached
        // under another entity (a cycle is refused in both alike, and changes nothing), one
        // destroyed.
        let at = usize::try_from(step).unwrap_or(0).saturating_mul(37) % entities.len();
        for world in [&mut by_dirty, &mut by_levels] {
            world.set_parent_now(entities[at], None, ChildPlace::Last)?;
            let child = entities[(at + 101) % entities.len()];
            let parent = entities[(at + 17) % entities.len()];
            match world.set_parent_now(child, Some(parent), ChildPlace::First) {
                Ok(()) | Err(EcsError::ParentRefused(_)) => {}
                Err(error) => return Err(error.into()),
            }
            world.destroy_now(entities[(at + 53) % entities.len()])?;
        }
        entities.remove((at + 53) % entities.len());
        // A few entities move in both worlds, roots and children alike.
        for _ in 0..25 {
            moves = moves
                .wrapping_mul(2_862_933_555_777_941_757)
                .wrapping_add(3);
            let at = (moves >> 40) as usize % entities.len();
            let turn = (moves % 628) as f32 / 100.0;
            let moved = placement([turn as f64 * 3.0, 1.0, -2.0], turn, [1.0, 2.0, 0.5]);
            place(&mut by_dirty, entities[at], moved)?;
            place(&mut by_levels, entities[at], moved)?;
        }
    }
    Ok(())
}

/// A world where nothing moved runs nothing: the plan reads the versions and gives no block,
/// and the counts of the propagation do not move.
#[test]
fn an_immobile_world_propagates_nothing() -> Outcome {
    let mut world = world()?;
    forest(&mut world, 3, 10, 200)?;
    assert!(world.run_alone_at(&PROPAGATE, NodeRank(0))?.blocks > 0);
    let before = world.hierarchy_status()?;
    for _ in 0..5 {
        let report = world.run_alone_at(&PROPAGATE, NodeRank(0))?;
        assert_eq!(report.blocks, 0);
    }
    assert_eq!(world.hierarchy_status()?, before);
    Ok(())
}

/// What a step pays: an entity alone moved computes one row; a leaf of a tree moved computes
/// its own subtree, in series; a root moved, its tree; a move to the same value writes
/// nothing.
#[test]
fn a_step_computes_only_what_moved() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(DIRTY_TREES)?;
    let alone = spawn(&mut world, placement([1.0, 2.0, 3.0], 0.5, [1.0; 3]), None)?;
    let root = spawn(&mut world, placement([0.0; 3], 0.1, [2.0, 1.0, 1.0]), None)?;
    let mut leaves = Vec::new();
    for at in 0..9 {
        let leaf = spawn(
            &mut world,
            placement([f64::from(at), 0.0, 0.0], 0.2, [1.0; 3]),
            Some(root),
        )?;
        leaves.push(leaf);
    }
    let other = spawn(&mut world, placement([5.0; 3], 0.0, [1.0; 3]), None)?;
    spawn(&mut world, placement([1.0; 3], 0.0, [1.0; 3]), Some(other))?;
    world.run(&PROPAGATE)?;
    let start = world.hierarchy_status()?;
    assert_eq!(start.trees, 2);
    assert_eq!(start.nodes, 12);

    place(&mut world, alone, placement([4.0, 2.0, 3.0], 0.5, [1.0; 3]))?;
    world.run(&PROPAGATE)?;
    let one = world.hierarchy_status()?;
    assert_eq!(one.lone_computed - start.lone_computed, 1);
    assert_eq!(one.nodes_computed, start.nodes_computed);
    assert_eq!(one.rows_written - start.rows_written, 1);
    // From here on, no entity alone moves: none is computed again.

    place(
        &mut world,
        leaves[3],
        placement([7.0, 0.0, 0.0], 0.2, [1.0; 3]),
    )?;
    world.run(&PROPAGATE)?;
    let leaf = world.hierarchy_status()?;
    assert_eq!(leaf.nodes_computed - one.nodes_computed, 1);
    assert_eq!(leaf.rows_written - one.rows_written, 1);
    assert_eq!(leaf.lone_computed, one.lone_computed);

    place(
        &mut world,
        root,
        placement([0.0, 1.0, 0.0], 0.1, [2.0, 1.0, 1.0]),
    )?;
    world.run(&PROPAGATE)?;
    let tree = world.hierarchy_status()?;
    assert_eq!(tree.nodes_computed - leaf.nodes_computed, 10);
    assert_eq!(tree.rows_written - leaf.rows_written, 10);
    assert_eq!(tree.lone_computed, one.lone_computed);

    let same = read::<Placement>(&mut world, root)?.ok_or(EcsError::NoComponent)?;
    place(&mut world, root, same)?;
    world.run(&PROPAGATE)?;
    let unchanged = world.hierarchy_status()?;
    assert_eq!(unchanged.rows_written, tree.rows_written);
    Ok(())
}

/// A child turned by 45° under a parent scaled (2, 1, 1): its linear part is the product of the
/// matrices, sheared; a child turned under a parent scaled evenly is not.
#[test]
fn a_child_turned_under_a_stretched_parent_is_sheared() -> Outcome {
    let mut world = world()?;
    let quarter = core::f32::consts::FRAC_PI_4;
    let stretched = Placement {
        position: WorldPosition::ORIGIN,
        rotation: Quat::IDENTITY,
        scale: Vec3::new(2.0, 1.0, 1.0),
    };
    let turned = Placement {
        position: WorldPosition::from_array([1.0, 0.0, 0.0]),
        rotation: Quat::from_axis_angle(Vec3::Z, quarter),
        scale: Vec3::ONE,
    };
    let parent = spawn(&mut world, stretched, None)?;
    let child = spawn(&mut world, turned, Some(parent))?;
    let even = spawn(
        &mut world,
        Placement {
            scale: Vec3::splat(3.0),
            ..stretched
        },
        None,
    )?;
    let straight = spawn(&mut world, turned, Some(even))?;
    world.run(&PROPAGATE)?;
    let sheared = global(&mut world, child)?;
    let product = Mat3::from_scale_rotation(stretched.scale, stretched.rotation)
        .mul_mat3(Mat3::from_scale_rotation(turned.scale, turned.rotation));
    assert_eq!(sheared.linear, product);
    assert_eq!(sheared.position.to_array(), [2.0, 0.0, 0.0]);
    let tolerance = world.spatial_rules()?.shear_tolerance;
    assert!(sheared.is_sheared(tolerance));
    assert!(!global(&mut world, straight)?.is_sheared(tolerance));
    Ok(())
}

/// At 2⁴² units from the origin, a child placed under its parent is exact to the step of the
/// format there (2⁻¹⁰), and its position relative to a camera beside it keeps it.
#[test]
fn positions_at_two_to_the_42_are_exact() -> Outcome {
    let mut world = world()?;
    let far = f64::from(1_u32 << 21) * f64::from(1_u32 << 21);
    let parent_at = [far + 0.5, -far, far - 1024.0];
    let offset = [0.25, 0.0009765625, -0.125];
    let parent = spawn(
        &mut world,
        Placement {
            position: WorldPosition::from_array(parent_at),
            ..Placement::default()
        },
        None,
    )?;
    let child = spawn(
        &mut world,
        Placement {
            position: WorldPosition::from_array(offset),
            ..Placement::default()
        },
        Some(parent),
    )?;
    world.run(&PROPAGATE)?;
    let placed = global(&mut world, child)?.position.to_array();
    for axis in 0..3 {
        assert_eq!(placed[axis], parent_at[axis] + offset[axis]);
        assert_ne!(placed[axis], parent_at[axis]);
    }
    let camera = WorldPosition::from_array(parent_at);
    let seen = WorldPosition::from_array(placed).relative_to(camera);
    assert_eq!(seen.to_array(), [0.25, 0.0009765625, -0.125]);
    Ok(())
}

/// The system is `derived`: in a world whose authority is elsewhere, it is not filtered by
/// the switch `Predicted`, and the global placement of an entity the world receives (not
/// predicted) follows its parent.
#[test]
fn derived_system_ignores_entity_filter() -> Outcome {
    let mut world = world()?;
    let parent = spawn(&mut world, placement([1.0; 3], 0.0, [1.0; 3]), None)?;
    let received = spawn(
        &mut world,
        placement([0.0, 2.0, 0.0], 0.0, [1.0; 3]),
        Some(parent),
    )?;
    world.run(&PROPAGATE)?;
    // Built for the resimulation of a track in the scope `marked` and for a world whose
    // authority is elsewhere: predicted, derived, kept in the graph.
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(1))
        .with_resim(true)
        .with_authority(AuthorityCheck::Remote);
    let built = PROPAGATE.build_for(&setup)?;
    assert!(built.classes.predicted && built.classes.derived);
    assert!(!built.left_out());
    world.set_authority_check(AuthorityCheck::Remote)?;
    assert_eq!(world.left_out().count(), 0);
    // The state received: the parent moves.
    place(
        &mut world,
        parent,
        placement([5.0, 1.0, 1.0], 0.0, [1.0; 3]),
    )?;
    world.run(&PROPAGATE)?;
    assert_eq!(
        global(&mut world, received)?.position.to_array(),
        [5.0, 3.0, 1.0]
    );
    Ok(())
}

/// The choice of the form follows the costs: by depths when every node shared among the
/// workers, plus a wake per pass, costs less than the dirty nodes in series, times the margin;
/// in series otherwise, and while no cost is calibrated.
#[test]
fn the_form_follows_the_calibrated_costs() {
    let costs = |workers, wake_ns| {
        Some(PropagationCosts {
            dirty_trees_ns: 4.0,
            levels_ns: 1.0,
            workers,
            wake_ns,
        })
    };
    let choose = PropagationForm::choose;
    assert_eq!(
        choose(1000, 1000, None, 7, 1.0),
        PropagationForm::DirtyTrees
    );
    // One worker: 1000 against 4 × 300, then 4 × 200; a margin of 2 doubles the series.
    assert_eq!(
        choose(1000, 300, costs(1, 0.0), 7, 1.0),
        PropagationForm::Levels
    );
    assert_eq!(
        choose(1000, 200, costs(1, 0.0), 7, 1.0),
        PropagationForm::DirtyTrees
    );
    assert_eq!(
        choose(1000, 200, costs(1, 0.0), 7, 2.0),
        PropagationForm::Levels
    );
    // Many cores, few dirty nodes: 1000 / 64 + 7 × 10 against 4 × 30.
    assert_eq!(
        choose(1000, 30, costs(64, 10.0), 7, 1.0),
        PropagationForm::Levels
    );
    // The same, but the wakes of the passes cost more than the series.
    assert_eq!(
        choose(1000, 30, costs(64, 100.0), 7, 1.0),
        PropagationForm::DirtyTrees
    );
}

/// The calibration times both forms on a tree of its own: two costs, positive and finite.
#[test]
fn the_calibration_gives_two_costs() -> Outcome {
    let world = world()?;
    let mut rules = world.spatial_rules()?;
    rules.calibration_nodes = 256;
    let costs =
        t3dd_ecs::spatial::calibrate_propagation(world.types(), world.rules(), &rules, 8, 2000.0)?;
    assert!(costs.dirty_trees_ns.is_finite() && costs.dirty_trees_ns > 0.0);
    assert!(costs.levels_ns.is_finite() && costs.levels_ns > 0.0);
    assert_eq!((costs.workers, costs.wake_ns), (8, 2000.0));
    Ok(())
}

/// The same forest moved the same way, played in steps of a graph by a scheduler of 1 and of
/// 8 workers, in series and by depths, the propagation in the phase `react`: the same global
/// placements, to the bit, as alone. It proves the propagation in a step of the runner of these
/// tests, which compiles it in one node, so the trees are one task here; compiled by the template
/// of the step in the passes of `ecs.spatial.depth_passes`, the work cut among the participants
/// is proven in a step of a conductor on 1 and 8 workers (`t3dd_frame`,
/// `tests/l3b_cases/propagation_passes.rs`) and on the passes themselves (`src/spatial/tests.rs`).
#[test]
fn propagation_same_on_any_count_of_workers() -> Outcome {
    let mut seen: Vec<Vec<GlobalPlacement>> = Vec::new();
    for (costs, workers) in [
        (DIRTY_TREES, 1_u32),
        (LEVELS, 1),
        (DIRTY_TREES, 8),
        (LEVELS, 8),
    ] {
        let mut runner = Runner::start(workers)?;
        let mut world: World = world()?.into_world();
        world.set_propagation_costs(costs)?;
        let entities = forest(&mut world, 5, 10, 300)?;
        let mut machine = Machine::with_shape(&mut runner, world, reacting(&[]))?;
        machine.play(2)?;
        for (at, &entity) in entities.iter().enumerate().step_by(7) {
            let moved = placement([at as f64, 0.5, 0.25], 0.3, [1.0, 1.5, 2.0]);
            place(machine.world()?, entity, moved)?;
        }
        machine.play(3)?;
        let world = machine.world()?;
        let mut globals = Vec::new();
        for &entity in &entities {
            globals.push(exact(world, entity)?);
        }
        seen.push(globals);
        machine.release()?;
    }
    same_everywhere(&seen);
    Ok(())
}

/// A tree of ten — a root and nine leaves — one leaf moved: one node computed, one row written,
/// in series and by depths.
#[test]
fn a_moved_leaf_computes_its_subtree_only() -> Outcome {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let tree = fan(&mut world, 9)?;
        world.run(&PROPAGATE)?;
        let before = world.hierarchy_status()?;
        place(&mut world, tree[4], placement([9.0; 3], 0.4, [1.0; 3]))?;
        world.run(&PROPAGATE)?;
        let after = world.hierarchy_status()?;
        assert_eq!(after.nodes_computed - before.nodes_computed, 1);
        assert_eq!(after.rows_written - before.rows_written, 1);
        all_exact(&mut world, &tree)?;
    }
    Ok(())
}

/// A root and one of its descendants moved in the same step, in series: the subtree of the
/// descendant is in the one of the root, computed once.
#[test]
fn nested_dirty_subtrees_computed_once() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(DIRTY_TREES)?;
    let here = placement([1.0; 3], 0.1, [1.0; 3]);
    let root = spawn(&mut world, here, None)?;
    let first = spawn(&mut world, here, Some(root))?;
    let second = spawn(&mut world, here, Some(root))?;
    let below = spawn(&mut world, here, Some(first))?;
    let deeper = spawn(&mut world, here, Some(below))?;
    let tree = [root, first, second, below, deeper];
    world.run(&PROPAGATE)?;
    let before = world.hierarchy_status()?;
    place(&mut world, below, placement([2.0; 3], 0.3, [1.0; 3]))?;
    place(&mut world, root, placement([3.0; 3], 0.2, [1.0; 3]))?;
    world.run(&PROPAGATE)?;
    let after = world.hierarchy_status()?;
    assert_eq!(after.nodes_computed - before.nodes_computed, 5);
    all_exact(&mut world, &tree)?;
    Ok(())
}

/// A chain of twenty propagated, then every node of it moved and propagated again: the chain,
/// and the status of the hierarchy before and after the second propagation.
fn chain_all_moved(
    world: &mut TestWorld,
) -> Outcome<(Vec<EntityHandle>, HierarchyStatus, HierarchyStatus)> {
    let chain = chain(world, 20)?;
    world.run(&PROPAGATE)?;
    let before = world.hierarchy_status()?;
    move_leaves(world, &chain, 19, 4.0)?;
    place(world, chain[0], placement([2.0; 3], 0.6, [1.0; 3]))?;
    world.run(&PROPAGATE)?;
    let after = world.hierarchy_status()?;
    Ok((chain, before, after))
}

/// A chain of twenty whose every node moves, as the bones of a skeleton: the subtrees of the
/// nodes are nested, and their union, the chain, is counted once (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 5).
/// With a node by depths costing the margin times a node in series, the rule
/// stands at its equality, so the series is kept: every row found, every node computed once,
/// exact. Counting each subtree apart would give 210 nodes, and the form by depths.
#[test]
fn nested_dirty_subtrees_counted_once() -> Outcome {
    let mut world = world()?;
    let margin = world.spatial_rules()?.level_pass_margin;
    world.set_propagation_costs(PropagationCosts {
        dirty_trees_ns: 1.0,
        levels_ns: margin,
        workers: 1,
        wake_ns: 0.0,
    })?;
    let (chain, before, after) = chain_all_moved(&mut world)?;
    assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 1);
    assert_eq!(after.level_runs, before.level_runs);
    assert_eq!(after.rows_marked - before.rows_marked, 20);
    assert_eq!(after.nodes_computed - before.nodes_computed, 20);
    all_exact(&mut world, &chain)?;
    Ok(())
}

/// The same chain of twenty, every node moved, a node four times cheaper by depths: the series
/// loses past 20 / 4 nodes, and the marking stops on the sixth distinct node marked, a bound
/// below the union, then goes by depths; counting each subtree apart would stop on the first.
#[test]
fn the_plan_stops_on_distinct_marked_nodes() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(CHEAPER_BY_LEVELS)?;
    let (chain, before, after) = chain_all_moved(&mut world)?;
    assert_eq!(after.rows_marked - before.rows_marked, 6);
    assert_eq!(after.level_runs - before.level_runs, 1);
    assert_eq!(after.nodes_computed - before.nodes_computed, 20);
    all_exact(&mut world, &chain)?;
    Ok(())
}

/// By depths, a node whose placement, links and parent did not change is not computed: a
/// child moved computes itself and its own subtree, never its siblings nor its parent.
#[test]
fn a_parent_unchanged_wakes_no_child() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(LEVELS)?;
    let here = placement([1.0; 3], 0.1, [1.0; 3]);
    let root = spawn(&mut world, here, None)?;
    let a = spawn(&mut world, here, Some(root))?;
    let b = spawn(&mut world, here, Some(a))?;
    let c = spawn(&mut world, here, Some(a))?;
    let d = spawn(&mut world, here, Some(b))?;
    let tree = [root, a, b, c, d];
    world.run(&PROPAGATE)?;
    let before = world.hierarchy_status()?;
    place(&mut world, b, placement([2.0; 3], 0.3, [1.0; 3]))?;
    world.run(&PROPAGATE)?;
    let after = world.hierarchy_status()?;
    assert_eq!(after.level_runs - before.level_runs, 1);
    // `b`, then `d` whose parent changed; not the root, `a` nor `c`.
    assert_eq!(after.nodes_computed - before.nodes_computed, 2);
    all_exact(&mut world, &tree)?;
    Ok(())
}

/// A chain of twenty, deeper than the passes by default, moved at its root by depths: the last
/// pass does the deeper depths in turn, and every node is exact.
#[test]
fn a_tree_deeper_than_the_passes_is_exact() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(LEVELS)?;
    let passes = world.spatial_rules()?.depth_passes;
    let chain = chain(&mut world, 20)?;
    let root = chain[0];
    assert!(chain.len() > passes as usize);
    world.run(&PROPAGATE)?;
    let before = world.hierarchy_status()?;
    assert_eq!(before.depth, 19);
    place(&mut world, root, placement([4.0; 3], 0.5, [1.0; 3]))?;
    world.run(&PROPAGATE)?;
    let after = world.hierarchy_status()?;
    assert_eq!(after.nodes_computed - before.nodes_computed, 20);
    assert_eq!(after.depth_passes - before.depth_passes, u64::from(passes));
    all_exact(&mut world, &chain)?;
    Ok(())
}

/// The plan stops marking the dirty nodes once the series cannot win: a tree of a root and a
/// hundred leaves, sixty leaves moved, a node four times cheaper by depths. The series loses
/// past 101 / 4 nodes: the plan finds 26 rows changed, then goes by depths; with the costs that
/// keep the series, it finds the sixty.
#[test]
fn the_plan_stops_marking_past_the_threshold() -> Outcome {
    for (costs, read, by_depths) in [(CHEAPER_BY_LEVELS, 26, true), (DIRTY_TREES, 60, false)] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let tree = fan(&mut world, 100)?;
        world.run(&PROPAGATE)?;
        let before = world.hierarchy_status()?;
        move_leaves(&mut world, &tree, 60, 5.0)?;
        world.run(&PROPAGATE)?;
        let after = world.hierarchy_status()?;
        assert_eq!(after.rows_marked - before.rows_marked, read);
        assert_eq!(after.level_runs - before.level_runs, u64::from(by_depths));
        assert_eq!(after.nodes_computed - before.nodes_computed, 60);
        all_exact(&mut world, &tree)?;
    }
    Ok(())
}

/// A leaf attached in the middle of a tree — a root, under it A with five leaves, then B with
/// five leaves; the leaf made under A, last among its children, so that B and its leaves come
/// after it in the walk — computes the leaf alone, never the sibling before it whose links
/// changed (links are no input of a row), nor what follows; in both forms. A tree of three
/// then attached under that leaf, in the tree of fourteen, computes its three nodes, never its
/// host.
#[test]
fn a_leaf_attached_mid_tree_recomputes_one_node() -> Outcome {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let mut tree = fan(&mut world, 0)?;
        let root = tree[0];
        for branch in 0..2 {
            let here = placement([f64::from(branch), 1.0, 0.0], 0.2, [1.0; 3]);
            let node = spawn(&mut world, here, Some(root))?;
            tree.push(node);
            for at in 0..5 {
                let leaf = placement([f64::from(at), 0.0, 1.0], 0.3, [1.0, 2.0, 1.0]);
                tree.push(spawn(&mut world, leaf, Some(node))?);
            }
        }
        world.run(&PROPAGATE)?;
        let before = world.hierarchy_status()?;
        let leaf = placement([9.0, 1.0, 0.0], 0.4, [1.0; 3]);
        tree.push(spawn(&mut world, leaf, Some(tree[1]))?);
        world.run(&PROPAGATE)?;
        let after = world.hierarchy_status()?;
        assert_eq!(after.nodes_computed - before.nodes_computed, 1);
        all_exact(&mut world, &tree)?;
        // A tree of three under the leaf just made under A.
        let guest = chain(&mut world, 3)?;
        world.run(&PROPAGATE)?;
        let host = *tree.last().ok_or("a leaf")?;
        let before = world.hierarchy_status()?;
        world.set_parent_now(guest[0], Some(host), ChildPlace::Last)?;
        world.run(&PROPAGATE)?;
        let after = world.hierarchy_status()?;
        assert_eq!(after.nodes_computed - before.nodes_computed, 3);
        all_exact(&mut world, &tree)?;
        all_exact(&mut world, &guest)?;
    }
    Ok(())
}

/// A system compiled in one pass plays the form by depths in one task: the choice counts one
/// worker and no wake, whatever the costs say of the workers. A tree of two hundred, ten
/// leaves moved: with 64 workers and a wake of 1 ns, by depths would cost 200 / 64 + 2; on one
/// worker it costs 200, more than 4 × 10 in series.
#[test]
fn the_form_counts_one_worker_until_the_passes() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(PropagationCosts {
        dirty_trees_ns: 4.0,
        levels_ns: 1.0,
        workers: 64,
        wake_ns: 1.0,
    })?;
    let tree = fan(&mut world, 199)?;
    world.run(&PROPAGATE)?;
    let before = world.hierarchy_status()?;
    move_leaves(&mut world, &tree, 10, 3.0)?;
    world.run(&PROPAGATE)?;
    let after = world.hierarchy_status()?;
    assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 1);
    assert_eq!(after.level_runs, before.level_runs);
    all_exact(&mut world, &tree)?;
    Ok(())
}

/// A parent without `Placement` (a group) under a root: the origin of its children, by the same
/// composition. Two steps, then its child and an entity alone moved at the third: every step
/// plans and computes, in both forms.
#[test]
fn a_parent_without_placement_is_the_origin_of_its_children() -> Outcome {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let root = spawn(&mut world, placement([10.0, 0.0, 0.0], 0.3, [2.0; 3]), None)?;
        let group = spawn_group(&mut world, Some(root))?;
        let child = spawn(
            &mut world,
            placement([1.0, 2.0, 3.0], 0.2, [1.0; 3]),
            Some(group),
        )?;
        let alone = spawn(&mut world, placement([5.0; 3], 0.1, [1.0; 3]), None)?;
        world.run(&PROPAGATE)?;
        world.run(&PROPAGATE)?;
        let before = world.hierarchy_status()?;
        place(&mut world, child, placement([4.0, 0.0, 0.0], 0.5, [1.0; 3]))?;
        place(&mut world, alone, placement([6.0; 3], 0.1, [1.0; 3]))?;
        world.run(&PROPAGATE)?;
        let after = world.hierarchy_status()?;
        assert_eq!(after.lone_computed - before.lone_computed, 1);
        assert_eq!(after.nodes_computed - before.nodes_computed, 1);
        all_exact(&mut world, &[root, group, child, alone])?;
        // The group is at the place of its parent.
        assert!(global(&mut world, group)?.same_bits(&global(&mut world, root)?));
    }
    Ok(())
}

/// A child without `Placement` under a parent that moves: it takes the place of its parent, in
/// both forms.
#[test]
fn a_child_without_placement_takes_its_parent_place() -> Outcome {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let root = spawn(&mut world, placement([1.0; 3], 0.3, [1.0, 2.0, 1.0]), None)?;
        let child = spawn_group(&mut world, Some(root))?;
        world.run(&PROPAGATE)?;
        place(&mut world, root, placement([3.0; 3], 0.7, [1.0; 3]))?;
        world.run(&PROPAGATE)?;
        all_exact(&mut world, &[root, child])?;
        assert!(global(&mut world, child)?.same_bits(&global(&mut world, root)?));
    }
    Ok(())
}

/// A node without `Placement` that leaves its tree, by its link taken off or by its parent
/// destroyed: at the origin of the world at once, without a step.
#[test]
fn a_node_without_placement_leaving_its_tree_goes_to_the_origin() -> Outcome {
    let origin = GlobalPlacement::of_root(&Placement::default());
    for destroyed in [false, true] {
        let mut world = world()?;
        let root = spawn(&mut world, placement([10.0, 0.0, 0.0], 0.3, [1.0; 3]), None)?;
        let group = spawn_group(&mut world, Some(root))?;
        world.run(&PROPAGATE)?;
        assert!(!global(&mut world, group)?.same_bits(&origin));
        if destroyed {
            world.destroy_now(root)?;
        } else {
            world.set_parent_now(group, None, ChildPlace::Last)?;
        }
        assert!(global(&mut world, group)?.same_bits(&origin));
    }
    Ok(())
}

/// A node born without `GlobalPlacement`, under a parent: the keeper gives it one, and the
/// propagation computes it.
#[test]
fn a_node_born_without_global_placement_is_computed() -> Outcome {
    let mut world = world()?;
    let root = spawn(&mut world, placement([10.0, 0.0, 0.0], 0.3, [1.0; 3]), None)?;
    world.run(&PROPAGATE)?;
    let local = placement([1.0, 2.0, 3.0], 0.2, [1.0; 3]);
    let child = world.create_now(&mut t3dd_ecs::ReflectedValues(&[
        (<Placement as t3dd_ecs::Component>::DECL, &local),
        (
            <t3dd_ecs::spatial::ParentLink as t3dd_ecs::Component>::DECL,
            &t3dd_ecs::spatial::ParentLink { parent: root },
        ),
    ]))?;
    world.run(&PROPAGATE)?;
    exact(&mut world, child)?;
    Ok(())
}

/// A `GlobalPlacement` taken from a node by a game comes back with its value: its parent
/// composed with its own placement, exact at once and after a step.
#[test]
fn a_removed_global_placement_comes_back_exact() -> Outcome {
    let mut world = world()?;
    let tree = fan(&mut world, 3)?;
    world.run(&PROPAGATE)?;
    let key = world
        .types()
        .key_of::<GlobalPlacement>()
        .ok_or(EcsError::UnknownType)?;
    world.remove_now(tree[2], key)?;
    exact(&mut world, tree[2])?;
    world.run(&PROPAGATE)?;
    all_exact(&mut world, &tree)?;
    Ok(())
}

/// By depths, a run of siblings reads its parent once: a tree of a root and fifty leaves, over
/// several chunks, moved at its root finds the root in the table of the entities once, and
/// every leaf is exact.
#[test]
fn siblings_read_their_parent_once() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(LEVELS)?;
    let tree = fan(&mut world, 50)?;
    world.run(&PROPAGATE)?;
    let before = world.hierarchy_status()?;
    place(&mut world, tree[0], placement([2.0; 3], 0.4, [1.0; 3]))?;
    world.run(&PROPAGATE)?;
    let after = world.hierarchy_status()?;
    assert_eq!(after.nodes_computed - before.nodes_computed, 51);
    // The leaves lie in several chunks of their depth: the parent is kept from one to the next.
    assert_eq!(after.parents_located - before.parents_located, 1);
    all_exact(&mut world, &tree)?;
    Ok(())
}

/// A node and its child under a root, two steps, then the `Placement` of the node taken off:
/// at the next step the node and its child are those of the recursive computation, which puts
/// the node at the place of its parent, in both forms (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31
/// point 1).
#[test]
fn a_placement_removed_from_a_node_is_seen() -> Outcome {
    for costs in [DIRTY_TREES, LEVELS] {
        let mut world = world()?;
        world.set_propagation_costs(costs)?;
        let root = spawn(&mut world, placement([10.0, 0.0, 0.0], 0.3, [2.0; 3]), None)?;
        let node = spawn(
            &mut world,
            placement([1.0, 2.0, 3.0], 0.5, [1.0; 3]),
            Some(root),
        )?;
        let child = spawn(
            &mut world,
            placement([0.0, 1.0, 0.0], 0.2, [1.0; 3]),
            Some(node),
        )?;
        world.run(&PROPAGATE)?;
        world.run(&PROPAGATE)?;
        let key = world
            .types()
            .key_of::<Placement>()
            .ok_or(EcsError::UnknownType)?;
        world.remove_now(node, key)?;
        world.run(&PROPAGATE)?;
        all_exact(&mut world, &[root, node, child])?;
    }
    Ok(())
}

/// In series, a hundred leaves of a root that does not move, all moved: each leaf is the root
/// of a dirty subtree of its own, and the root, their parent, is read and widened once
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 4).
#[test]
fn moving_siblings_read_their_parent_once_in_series() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(DIRTY_TREES)?;
    let tree = fan(&mut world, 100)?;
    world.run(&PROPAGATE)?;
    let before = world.hierarchy_status()?;
    move_leaves(&mut world, &tree, 100, 6.0)?;
    world.run(&PROPAGATE)?;
    let after = world.hierarchy_status()?;
    assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 1);
    assert_eq!(after.nodes_computed - before.nodes_computed, 100);
    assert_eq!(after.parents_located - before.parents_located, 1);
    all_exact(&mut world, &tree)?;
    Ok(())
}

/// In series, under a root that does not move, fifty children that move alternate in the walk
/// with fifty children that stay, each with a child that moves: the dirty roots alternate
/// between the root and the fifty children that stay. Each frame of the stack says whose it is:
/// the root is read once in the step, and each child that stays once, for its child
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 13 (d)).
#[test]
fn alternating_dirty_roots_read_their_parent_once() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(DIRTY_TREES)?;
    let root = spawn(&mut world, placement([1.0; 3], 0.1, [1.0; 3]), None)?;
    let mut tree = vec![root];
    let mut moving = Vec::new();
    for at in 0..50_u32 {
        let x = f64::from(at);
        let moves = spawn(
            &mut world,
            placement([x, 0.0, 0.0], 0.2, [1.0; 3]),
            Some(root),
        )?;
        let stays = spawn(
            &mut world,
            placement([x, 1.0, 0.0], 0.2, [1.0; 3]),
            Some(root),
        )?;
        let below = spawn(
            &mut world,
            placement([x, 2.0, 0.0], 0.3, [1.0; 3]),
            Some(stays),
        )?;
        tree.extend([moves, stays, below]);
        moving.extend([moves, below]);
    }
    world.run(&PROPAGATE)?;
    let before = world.hierarchy_status()?;
    for (at, &entity) in moving.iter().enumerate() {
        let x = f64::from(u32::try_from(at)?);
        place(&mut world, entity, placement([x, 5.0, 0.0], 0.4, [1.0; 3]))?;
    }
    world.run(&PROPAGATE)?;
    let after = world.hierarchy_status()?;
    assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 1);
    assert_eq!(after.nodes_computed - before.nodes_computed, 100);
    assert_eq!(after.parents_located - before.parents_located, 1 + 50);
    all_exact(&mut world, &tree)?;
    Ok(())
}
