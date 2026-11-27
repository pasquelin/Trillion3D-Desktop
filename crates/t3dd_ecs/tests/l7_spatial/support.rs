//! What the tests of the lot L7 share: a world that keeps its hierarchy, entities placed under
//! a parent or not, the global placement read back, and the recursive computation the
//! propagation is compared with.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::spatial::{
    GlobalPlacement, HierarchyLinks, ParentLink, Placement, PropagationCosts, SPATIAL_RESOURCES,
    SPATIAL_TYPES,
};
use t3dd_ecs::{Component, ComponentSet, SameBits};
use t3dd_ecs::{EcsError, EntityHandle, ReflectedValues, TestWorld, World};
use t3dd_math::{Quat, Vec3, WorldPosition};

use crate::machine;

/// The outcome of a test.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A test world of the types of `components` (those of the module `spatial` among them) and of
/// the resources of `spatial`, that keeps its hierarchy; small chunks put a tree across many.
pub fn world_of(components: &[&'static ComponentSet]) -> Result<TestWorld, EcsError> {
    let mut world = TestWorld::new(
        components,
        &[&SPATIAL_RESOURCES],
        &machine::rules_with_chunk(1024, 1),
    )?;
    world.keep_hierarchy()?;
    Ok(world)
}

/// A test world of the module `spatial` alone (`world_of`).
pub fn world() -> Result<TestWorld, EcsError> {
    world_of(&[&SPATIAL_TYPES])
}

/// The costs that make the propagation go by dirty trees whatever moves.
pub const DIRTY_TREES: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 1.0,
    levels_ns: 1.0e12,
    workers: 1,
    wake_ns: 0.0,
};

/// The costs that make the propagation go by levels whatever moves.
pub const LEVELS: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 1.0e12,
    levels_ns: 1.0,
    workers: 1,
    wake_ns: 0.0,
};

/// The costs of one worker where a node is four times cheaper by levels than in series.
pub const CHEAPER_BY_LEVELS: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 4.0,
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

/// A tree of a root and `leaves` leaves under it, each a step further on the first axis. The
/// root, then the leaves in the order they were made.
pub fn fan(world: &mut World, leaves: u32) -> Result<Vec<EntityHandle>, EcsError> {
    let root = spawn(world, placement([1.0; 3], 0.1, [1.0; 3]), None)?;
    let mut tree = vec![root];
    for at in 0..leaves {
        let leaf = placement([f64::from(at), 0.0, 0.0], 0.2, [1.0; 3]);
        tree.push(spawn(world, leaf, Some(root))?);
    }
    Ok(tree)
}

/// Places `entity` at `local`: its row written, so marked.
pub fn place(world: &mut World, entity: EntityHandle, local: Placement) -> Result<(), EcsError> {
    world.insert_now(entity, local)
}

/// The global placement of `entity`, as the world holds it.
pub fn global(world: &mut World, entity: EntityHandle) -> Result<GlobalPlacement, EcsError> {
    let mut state = QueryState::<&GlobalPlacement>::new(world.types())?;
    Ok(*world.query(&mut state, WorldVersion(0))?.get(entity)?)
}

/// The links of the hierarchy of `entity`, if it has them.
pub fn links(world: &mut World, entity: EntityHandle) -> Result<Option<HierarchyLinks>, EcsError> {
    let key = world
        .types()
        .key_of::<HierarchyLinks>()
        .ok_or(EcsError::UnknownType)?;
    if !world.has(entity, key)? {
        return Ok(None);
    }
    let mut state = QueryState::<&HierarchyLinks>::new(world.types())?;
    Ok(Some(
        *world.query(&mut state, WorldVersion(0))?.get(entity)?,
    ))
}

/// The placement of `entity`.
pub fn local(world: &mut World, entity: EntityHandle) -> Result<Placement, EcsError> {
    let mut state = QueryState::<&Placement>::new(world.types())?;
    Ok(*world.query(&mut state, WorldVersion(0))?.get(entity)?)
}

/// The global placement of `entity` computed recursively from the root, parent before child,
/// by the one composition.
pub fn recursive(world: &mut World, entity: EntityHandle) -> Result<GlobalPlacement, EcsError> {
    let own = local(world, entity)?;
    match world.parent_of(entity)? {
        None => Ok(GlobalPlacement::of_root(&own)),
        Some(parent) => Ok(recursive(world, parent)?.then_local(&own)),
    }
}

/// The global placement of `entity`, checked to have the bits of the recursive computation.
pub fn exact(world: &mut World, entity: EntityHandle) -> Result<GlobalPlacement, EcsError> {
    let held = global(world, entity)?;
    assert!(held.same_bits(&recursive(world, entity)?), "{entity:?}");
    Ok(held)
}

/// Every global placement of `entities` is the one of the recursive computation, to the bit.
pub fn all_exact(world: &mut World, entities: &[EntityHandle]) -> Result<(), EcsError> {
    for &entity in entities {
        exact(world, entity)?;
    }
    Ok(())
}

/// A forest drawn from `seed`: `roots` roots, then `nodes` nodes each under a node drawn among
/// those made before it (or under none for one in eight), their placements turned and scaled
/// unevenly. The entities, in the order they were made.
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
        let parent = if next() % 8 == 0 {
            None
        } else {
            let at = (next() as usize) % made.len();
            Some(made[at])
        };
        made.push(spawn(world, local, parent)?);
    }
    Ok(made)
}
