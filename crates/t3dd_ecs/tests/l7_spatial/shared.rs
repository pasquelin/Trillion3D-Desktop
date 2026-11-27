//! The helpers the tests of the placement share, inside the crate and out, written once: the
//! tests of the crate (`src/spatial/tests.rs`) and the tests of integration
//! (`tests/l7_spatial.rs`) both include this file by its path. Only the public interface of
//! the crate is read here, by its name, which the crate gives itself too.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::spatial::{GlobalPlacement, ParentLink, Placement, PropagationCosts};
use t3dd_ecs::{Component, EcsError, EcsRules, EntityHandle, ReflectedValues, SameBits, World};
use t3dd_math::{Quat, Vec3, WorldPosition};

/// The rules of the worlds of the tests of the placement, on the machine of the tests
/// (`machine.rs`, which every includer of this file declares beside it): chunks of a page, the
/// least a world takes, so that a forest fills several.
pub fn rules() -> EcsRules {
    super::machine::rules_with_chunk(0, 1)
}

/// The outcome of a test.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The costs that make the propagation go in series whatever moves.
pub const DIRTY_TREES: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 1.0,
    levels_ns: 1.0e12,
    workers: 1,
    wake_ns: 0.0,
};

/// The costs that make the propagation go by depths whatever moves.
pub const LEVELS: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 1.0e12,
    levels_ns: 1.0,
    workers: 1,
    wake_ns: 0.0,
};

/// A placement of the test: at `position`, turned by `turn` radians around an axis, scaled.
pub fn placement(position: [f64; 3], turn: f32, scale: [f32; 3]) -> Placement {
    Placement {
        position: WorldPosition::from_array(position),
        rotation: Quat::from_axis_angle(Vec3::new(0.3, 0.8, 0.5).normalize(), turn),
        scale: Vec3::from_array(scale),
    }
}

/// An entity placed `local`, under `parent` if any, with its global placement.
pub fn spawn(
    world: &mut World,
    local: Placement,
    parent: Option<EntityHandle>,
) -> Result<EntityHandle, EcsError> {
    let global = GlobalPlacement::default();
    match parent {
        Some(parent) => world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &local),
            (GlobalPlacement::DECL, &global),
            (ParentLink::DECL, &ParentLink { parent }),
        ])),
        None => world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &local),
            (GlobalPlacement::DECL, &global),
        ])),
    }
}

/// A forest drawn from `seed`: `roots` roots, then `nodes` nodes each under a node drawn among
/// those made before it (or under none for one in eight, and while none is made), their
/// placements turned and scaled unevenly. The entities, in the order they were made.
pub fn forest(
    world: &mut World,
    seed: u64,
    roots: u32,
    nodes: u32,
) -> Result<Vec<EntityHandle>, EcsError> {
    let mut made = Vec::new();
    let mut state = seed;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        state >> 33
    };
    let drawn_placement = |next: &mut dyn FnMut() -> u64| {
        let f = |value: u64| (value % 1000) as f32 / 100.0;
        placement(
            [
                (next() % 10_000) as f64 - 5000.0,
                (next() % 10_000) as f64 / 7.0,
                -((next() % 10_000) as f64),
            ],
            f(next()),
            [
                0.5 + f(next()) / 10.0,
                1.0 + f(next()) / 20.0,
                2.0 - f(next()) / 10.0,
            ],
        )
    };
    for _ in 0..roots {
        let local = drawn_placement(&mut next);
        made.push(spawn(world, local, None)?);
    }
    for _ in 0..nodes {
        let local = drawn_placement(&mut next);
        let parent = if next() % 8 == 0 || made.is_empty() {
            None
        } else {
            let at = (next() as usize) % made.len();
            Some(made[at])
        };
        made.push(spawn(world, local, parent)?);
    }
    Ok(made)
}

/// The component `T` of `entity`, if it has one.
pub fn read<T: Component + Copy>(
    world: &mut World,
    entity: EntityHandle,
) -> Result<Option<T>, EcsError> {
    let key = world.types().key_of::<T>().ok_or(EcsError::UnknownType)?;
    if !world.has(entity, key)? {
        return Ok(None);
    }
    let mut state = QueryState::<&T>::new(world.types())?;
    Ok(Some(
        *world.query(&mut state, WorldVersion(0))?.get(entity)?,
    ))
}

/// The global placement of `entity` computed recursively from the root, parent before child,
/// by the one composition; a node without `Placement` has the neutral one.
pub fn recursive(world: &mut World, entity: EntityHandle) -> Result<GlobalPlacement, EcsError> {
    let own = read::<Placement>(world, entity)?.unwrap_or_default();
    match world.parent_of(entity)? {
        None => Ok(GlobalPlacement::of_root(&own)),
        Some(parent) => Ok(recursive(world, parent)?.then_local(&own)),
    }
}

/// Whether every entity of `entities` holds the global placement of the recursive
/// computation, to the bit.
pub fn is_exact(world: &mut World, entities: &[EntityHandle]) -> Result<bool, EcsError> {
    Ok(first_inexact(world, entities)?.is_none())
}

/// The first of `entities` whose global placement is not the one of the recursive
/// computation, to the bit; none when all are.
pub fn first_inexact(
    world: &mut World,
    entities: &[EntityHandle],
) -> Result<Option<EntityHandle>, EcsError> {
    for &entity in entities {
        let held = read::<GlobalPlacement>(world, entity)?.ok_or(EcsError::NoComponent)?;
        if !held.same_bits(&recursive(world, entity)?) {
            return Ok(Some(entity));
        }
    }
    Ok(None)
}
