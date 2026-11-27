//! What the tests of integration of the placement share past the helpers of both sides
//! (`shared.rs`): a test world that keeps its hierarchy, the shapes of trees the tests build,
//! the global placement read back and checked, and the play of steps on a scheduler.

use t3dd_ecs::spatial::{
    GlobalPlacement, HierarchyLinks, PROPAGATE, ParentLink, Placement, PropagationCosts,
    SPATIAL_RESOURCES, SPATIAL_TYPES,
};
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EntityHandle, ReflectedValues, SameBits, SystemDecl,
    TestWorld, World,
};

pub use crate::shared::{DIRTY_TREES, LEVELS, forest, is_exact, placement, read, recursive, spawn};

use crate::machine;
use crate::runner::Shape;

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

/// The costs of one worker where a node is four times cheaper by levels than in series.
pub const CHEAPER_BY_LEVELS: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 4.0,
    levels_ns: 1.0,
    workers: 1,
    wake_ns: 0.0,
};

/// An entity without `Placement` (a group), with its global placement, under `parent` if any.
pub fn spawn_group(
    world: &mut World,
    parent: Option<EntityHandle>,
) -> Result<EntityHandle, EcsError> {
    let global = GlobalPlacement::default();
    match parent {
        Some(parent) => world.create_now(&mut ReflectedValues(&[
            (GlobalPlacement::DECL, &global),
            (ParentLink::DECL, &ParentLink { parent }),
        ])),
        None => world.create_now(&mut ReflectedValues(&[(GlobalPlacement::DECL, &global)])),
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

/// A chain of `links` entities, each under the one before, turned and stretched a little at
/// each link. The root first.
pub fn chain(world: &mut World, links: u32) -> Result<Vec<EntityHandle>, EcsError> {
    let root = spawn(world, placement([1.0; 3], 0.1, [1.0; 3]), None)?;
    let mut chain = vec![root];
    for at in 1..links {
        let parent = chain.last().copied();
        let link = placement([f64::from(at), 1.0, 0.0], 0.2, [1.0, 1.5, 1.0]);
        chain.push(spawn(world, link, parent)?);
    }
    Ok(chain)
}

/// Places `entity` at `local`: its row written, so marked.
pub fn place(world: &mut World, entity: EntityHandle, local: Placement) -> Result<(), EcsError> {
    world.insert_now(entity, local)
}

/// Places the leaves of `tree` (all but its root), the first `count`, anew at the height `y`.
pub fn move_leaves(world: &mut World, tree: &[EntityHandle], count: usize, y: f64) -> Outcome {
    for (at, &leaf) in tree.iter().skip(1).take(count).enumerate() {
        place(world, leaf, placement([at as f64, y, 0.0], 0.3, [1.0; 3]))?;
    }
    Ok(())
}

/// The global placement of `entity`, as the world holds it.
pub fn global(world: &mut World, entity: EntityHandle) -> Result<GlobalPlacement, EcsError> {
    read::<GlobalPlacement>(world, entity)?.ok_or(EcsError::NoComponent)
}

/// The links of the hierarchy of `entity`, if it has them.
pub fn links(world: &mut World, entity: EntityHandle) -> Result<Option<HierarchyLinks>, EcsError> {
    read::<HierarchyLinks>(world, entity)
}

/// The global placement of `entity`, checked to have the bits of the recursive computation.
pub fn exact(world: &mut World, entity: EntityHandle) -> Result<GlobalPlacement, EcsError> {
    assert!(is_exact(world, &[entity])?, "{entity:?}");
    global(world, entity)
}

/// Every global placement of `entities` is the one of the recursive computation, to the bit.
pub fn all_exact(world: &mut World, entities: &[EntityHandle]) -> Result<(), EcsError> {
    assert!(is_exact(world, entities)?);
    Ok(())
}

/// The systems of the phase that reacts in the graphs of the tests: the propagation.
static REACT: [&SystemDecl; 1] = [&PROPAGATE];

/// The shape of a graph of a step: the systems of `simulate` in one pass, then the
/// propagation, in the phase that reacts.
pub fn reacting(simulate: &'static [&'static SystemDecl]) -> Shape<'static> {
    Shape {
        simulate,
        passes: 1,
        react: &REACT,
        resim: false,
    }
}

/// Whether the placements `seen` under every configuration have the same bits as under the
/// first, entity by entity, the same count of them too.
pub fn same_everywhere(seen: &[Vec<GlobalPlacement>]) {
    let Some((first, others)) = seen.split_first() else {
        return;
    };
    for other in others {
        assert_eq!(other.len(), first.len());
        for (a, b) in first.iter().zip(other) {
            assert!(a.same_bits(b));
        }
    }
}
