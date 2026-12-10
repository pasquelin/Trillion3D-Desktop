//! The propagation of the placement compiled by the template in the passes of its setting
//! (`docs/design/ecs.md` amendment 27 points 1 and 2, amendment 46 point 1): in a real graph of
//! a step, played by a conductor on 1 then 8 workers of the frame, the form by depths shares its
//! passes among the workers, and every global placement has the bits of the recursive
//! computation.

use t3dd_base::{Nanos, Rate};
use t3dd_ecs::settings::EcsSpatialSettings;
use t3dd_ecs::spatial::{GlobalPlacement, PROPAGATE, ParentLink, Placement, PropagationCosts};
use t3dd_ecs::{
    Component, EcsError, EntityHandle, ReflectedValues, SameBits, TypeRegistry, World, system,
};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{FrameSettings, TrackGraphs};
use t3dd_frame::step::{StepSettings, StepTarget, StepTemplate};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_reflect::value_as;

use super::STEP_RESOURCES;
use super::trial::{core, idle, node_names, play};
use crate::l2_common::facts::{registry_of, test_rules};
use crate::l2_common::{Rig, spec, within, world_of};

/// Keeps the track awake: a step that writes nothing would put it to sleep.
#[system(module = "trees", always)]
fn keep_awake() {}

/// Fixed (test): the trees of the forest.
const TREES: u32 = 24;

/// Fixed (test): the depth of each tree, past the passes of the setting, so that the last pass
/// does the deeper depths one after the other.
const DEPTH: u32 = 12;

/// Fixed (test): the steps played, each after a move of a part of the forest.
const STEPS: u64 = 6;

/// Costs that make the form by depths the cheaper at every step.
const LEVELS: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 1_000_000.0,
    levels_ns: 1.0,
    workers: 8,
    wake_ns: 1.0,
};

/// A placement at `x` on the first axis, turned by `turn` radians.
fn at(x: f64, turn: f32) -> Placement {
    Placement {
        position: WorldPosition::from_array([x, 1.0, -2.0]),
        rotation: Quat::from_axis_angle(Vec3::new(0.3, 0.8, 0.5).normalize(), turn),
        scale: Vec3::new(1.0, 1.25, 0.75),
    }
}

/// The component `T` of `entity`, read by its reflection.
fn read<T: Component + Copy>(world: &World, entity: EntityHandle) -> Result<T, EcsError> {
    let key = world.types().key_of::<T>().ok_or(EcsError::UnknownType)?;
    let value = world.read_reflected(entity, key)?;
    value_as::<T>(&*value).copied().ok_or(EcsError::WrongType)
}

/// The global placement of `entity` computed from its root, parent before child.
fn recursive(world: &World, entity: EntityHandle) -> Result<GlobalPlacement, EcsError> {
    let own = read::<Placement>(world, entity)?;
    match world.parent_of(entity)? {
        None => Ok(GlobalPlacement::of_root(&own)),
        Some(parent) => Ok(recursive(world, parent)?.then_local(&own)),
    }
}

/// A forest of `TREES` chains of `DEPTH` nodes.
fn forest(world: &mut World) -> Result<Vec<EntityHandle>, EcsError> {
    let mut made = Vec::new();
    for tree in 0..TREES {
        let mut parent = world.create_now(&mut ReflectedValues(&[(
            Placement::DECL,
            &at(f64::from(tree), 0.1),
        )]))?;
        made.push(parent);
        for depth in 0..DEPTH {
            parent = world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &at(f64::from(depth), 0.2)),
                (ParentLink::DECL, &ParentLink { parent }),
            ]))?;
            made.push(parent);
        }
    }
    Ok(made)
}

/// The global placements of `entities` after `STEPS` steps on `workers` workers of the frame,
/// the propagation compiled in the passes of `ecs.spatial.depth_passes`, each checked against
/// the recursive computation to the bit.
fn played_on(workers: u32) -> Vec<GlobalPlacement> {
    let mut rig = Rig::new(workers, &FrameSettings::default());
    let mut types = TypeRegistry::new();
    types.declare_resources(&STEP_RESOURCES);
    let mut world = world_of(&types, &test_rules());
    if let Err(error) = world.set_propagation_costs(LEVELS) {
        panic!("the costs: {error}");
    }
    let made = forest(&mut world).unwrap_or_else(|error| panic!("the forest: {error}"));
    // The graph compiled with the settings of a build that holds `ecs.spatial.*`.
    let registry = registry_of(&[("ecs", EcsSpatialSettings::DECL)]);
    let count = |key| registry.common_count(key);
    let settings = StepSettings {
        index: registry.decl_index(),
        count: &count,
    };
    let target = StepTarget::of(&world).with_settings(settings);
    let graph = StepTemplate::ordinary()
        .assemble(&target, &[core(&KEEP_AWAKE)])
        .unwrap_or_else(|error| panic!("the step is assembled: {error}"));
    let passes = EcsSpatialSettings::default().depth_passes;
    let nodes = node_names(&graph);
    assert_eq!(
        nodes.iter().filter(|name| **name == PROPAGATE.name).count(),
        usize::try_from(passes).unwrap_or(usize::MAX),
        "{nodes:?}"
    );
    let compiled = graph
        .compile(&rig.scheduler, None)
        .unwrap_or_else(|error| panic!("the step compiles: {error}"));
    let step = compiled
        .bind(&mut world)
        .unwrap_or_else(|refused| panic!("the step is bound: {}", refused.error));
    let graphs = TrackGraphs {
        step,
        service: idle(&rig),
        more: Vec::new(),
    };
    let spec = spec(
        "l3b.propagation_passes",
        Rate::whole(120),
        StepMode::Fixed,
        false,
    );
    let track = rig
        .conductor
        .add_track(&rig.scheduler, spec, world, graphs)
        .unwrap_or_else(|error| panic!("the track: {error}"));
    let start = rig.conductor.time().0;
    let before = rig
        .home_lot(track)
        .world
        .hierarchy_status()
        .unwrap_or_else(|error| panic!("{error}"));
    for turn in 0..STEPS {
        // A part of the forest moved at home, between two steps.
        let world = &mut rig.home_lot(track).world;
        for &entity in made
            .iter()
            .skip(usize::try_from(turn).unwrap_or(0))
            .step_by(5)
        {
            let shift = f64::from(u32::try_from(turn).unwrap_or(0));
            if let Err(error) = world.insert_now(entity, at(shift, 0.3)) {
                panic!("the move: {error}");
            }
        }
        play(&mut rig, Nanos(start), turn..turn + 1);
    }
    let world = &rig.home_lot(track).world;
    let after = world
        .hierarchy_status()
        .unwrap_or_else(|error| panic!("{error}"));
    // The form by depths ran, in several passes of work each time.
    let runs = after.level_runs - before.level_runs;
    assert!(runs >= STEPS, "{after:?}");
    assert!(after.depth_passes - before.depth_passes > runs, "{after:?}");
    made.iter()
        .map(|&entity| {
            let held =
                read::<GlobalPlacement>(world, entity).unwrap_or_else(|error| panic!("{error}"));
            let computed = recursive(world, entity).unwrap_or_else(|error| panic!("{error}"));
            assert!(held.same_bits(&computed), "{entity:?} on {workers} workers");
            held
        })
        .collect()
}

#[test]
fn propagation_in_passes_same_on_any_count_of_workers() {
    within(|| {
        let alone = played_on(1);
        let shared = played_on(8);
        assert_eq!(alone.len(), shared.len());
        assert!(alone.iter().zip(&shared).all(|(a, b)| a.same_bits(b)));
    });
}
