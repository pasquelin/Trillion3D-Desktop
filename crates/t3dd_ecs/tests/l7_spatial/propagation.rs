//! The propagation: the two forms against each other and against the recursive computation,
//! to the bit; only what changed; the shear; the exactness at 2⁴² units from the origin; a
//! world whose authority is elsewhere; any count of workers.

use t3dd_ecs::spatial::{GlobalPlacement, PROPAGATE, Placement, PropagationCosts, PropagationForm};
use t3dd_ecs::{AuthorityCheck, SystemSetup, World};
use t3dd_math::{Mat3, Quat, Vec3, WorldPosition};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner, Shape};
use crate::support::{
    DIRTY_TREES, LEVELS, Outcome, forest, global, place, placement, recursive, same_bits, spawn,
    world,
};

/// Builds the same forest in two worlds, one propagated by dirty trees, the other by levels;
/// then moves the same entities in both, steps after steps; at each, every global placement
/// of the two worlds and of the recursive computation have the same bits.
#[test]
fn propagation_forms_agree() -> Outcome {
    let mut by_dirty = world()?;
    let mut by_levels = world()?;
    by_dirty.set_propagation_costs(DIRTY_TREES)?;
    by_levels.set_propagation_costs(LEVELS)?;
    let entities = forest(&mut by_dirty, 7, 20, 600)?;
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
            let r = recursive(&mut by_dirty, entity)?;
            assert!(same_bits(&a, &b), "{entity:?}: {a:?} against {b:?}");
            assert!(same_bits(&a, &r), "{entity:?}: {a:?} against {r:?}");
        }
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
/// its tree, by dirty trees; a root moved, its tree; a move to the same value writes nothing.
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

    place(
        &mut world,
        leaves[3],
        placement([7.0, 0.0, 0.0], 0.2, [1.0; 3]),
    )?;
    world.run(&PROPAGATE)?;
    let leaf = world.hierarchy_status()?;
    assert_eq!(leaf.nodes_computed - one.nodes_computed, 10);
    assert_eq!(leaf.rows_written - one.rows_written, 1);

    place(
        &mut world,
        root,
        placement([0.0, 1.0, 0.0], 0.1, [2.0, 1.0, 1.0]),
    )?;
    world.run(&PROPAGATE)?;
    let tree = world.hierarchy_status()?;
    assert_eq!(tree.nodes_computed - leaf.nodes_computed, 10);
    assert_eq!(tree.rows_written - leaf.rows_written, 10);

    let same = crate::support::local(&mut world, root)?;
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
    world.set_authority_check(AuthorityCheck::Remote);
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

/// The choice of the form follows the costs: by levels when the attached nodes cost less by
/// levels than the dirty ones by dirty trees, times the margin; by dirty trees otherwise, and
/// while no cost is calibrated.
#[test]
fn the_form_follows_the_calibrated_costs() {
    let costs = Some(PropagationCosts {
        dirty_trees_ns: 4.0,
        levels_ns: 1.0,
    });
    assert_eq!(
        PropagationForm::choose(1000, 1000, None, 1.0),
        PropagationForm::DirtyTrees
    );
    assert_eq!(
        PropagationForm::choose(1000, 300, costs, 1.0),
        PropagationForm::Levels
    );
    assert_eq!(
        PropagationForm::choose(1000, 200, costs, 1.0),
        PropagationForm::DirtyTrees
    );
    assert_eq!(
        PropagationForm::choose(1000, 200, costs, 2.0),
        PropagationForm::Levels
    );
}

/// The calibration times both forms on a hierarchy of its own: two costs, positive and
/// finite.
#[test]
fn the_calibration_gives_two_costs() -> Outcome {
    let world = world()?;
    let costs = t3dd_ecs::spatial::calibrate_propagation(
        world.types(),
        world.rules(),
        t3dd_ecs::spatial::CalibrationShape {
            nodes: 64,
            children: 4,
            rounds: 2,
        },
    )?;
    assert!(costs.dirty_trees_ns.is_finite() && costs.dirty_trees_ns >= 0.0);
    assert!(costs.levels_ns.is_finite() && costs.levels_ns >= 0.0);
    Ok(())
}

/// The same forest moved the same way, played in steps of a graph by a scheduler of 1 and of
/// 8 workers, the propagation in the phase `react`: the same global placements, to the bit,
/// as alone.
#[test]
fn propagation_same_on_any_count_of_workers() -> Outcome {
    let mut seen: Vec<Vec<GlobalPlacement>> = Vec::new();
    for workers in [1_u32, 8] {
        let mut runner = Runner::start(workers)?;
        let mut world: World = world()?.into_world();
        let entities = forest(&mut world, 5, 10, 300)?;
        let mut machine = Machine::with_shape(
            &mut runner,
            world,
            Shape {
                simulate: &[],
                passes: 1,
                react: &[&PROPAGATE],
                resim: false,
            },
        )?;
        machine.play(2)?;
        for (at, &entity) in entities.iter().enumerate().step_by(7) {
            let moved = placement([at as f64, 0.5, 0.25], 0.3, [1.0, 1.5, 2.0]);
            place(machine.world()?, entity, moved)?;
        }
        machine.play(3)?;
        let world = machine.world()?;
        let mut globals = Vec::new();
        for &entity in &entities {
            let held = global(world, entity)?;
            assert!(same_bits(&held, &recursive(world, entity)?));
            globals.push(held);
        }
        seen.push(globals);
        machine.release()?;
    }
    for (a, b) in seen[0].iter().zip(&seen[1]) {
        assert!(same_bits(a, b));
    }
    Ok(())
}
