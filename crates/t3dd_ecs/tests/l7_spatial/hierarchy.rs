//! The table of the hierarchy and its keeper: the links of a tree written in the order of the
//! attachment, a link taken off, a parent destroyed, a cycle and a stale parent refused, a
//! parent changed; the hierarchy read as the link `spatial.parent`.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::spatial::{HierarchyLinks, PARENT_LINK_NAME, PROPAGATE, ParentLink};
use t3dd_ecs::{Component, ComponentSet, EcsError, EntityHandle, World, component_set};
use t3dd_reflect::Reflect;

use crate::support::{Outcome, global, placement, spawn, world};

/// A type of another module, declared before the module `spatial`: its keys move.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "other.mark")]
struct Mark(u32);

/// The types of the other module.
static OTHER: ComponentSet = component_set!(other: Mark);

/// The links of the hierarchy of `entity`, if it has them.
fn links(world: &mut World, entity: EntityHandle) -> Result<Option<HierarchyLinks>, EcsError> {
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

/// The children of `parent`, in order.
fn children(world: &World, parent: EntityHandle) -> Result<Vec<EntityHandle>, EcsError> {
    let mut seen = Vec::new();
    world.for_each_child(parent, &mut |child, link| {
        assert_eq!(link.type_desc().stable_name, PARENT_LINK_NAME);
        seen.push(child);
    })?;
    Ok(seen)
}

/// A root with three children and a grandchild: the links in the order of the attachment, the
/// depths, the parents, the table.
#[test]
fn a_tree_is_linked_in_the_order_of_attachment() -> Outcome {
    let mut world = world()?;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let root = spawn(&mut world, here, None)?;
    let a = spawn(&mut world, here, Some(root))?;
    let b = spawn(&mut world, here, Some(root))?;
    let c = spawn(&mut world, here, Some(root))?;
    let grand = spawn(&mut world, here, Some(b))?;
    let alone = spawn(&mut world, here, None)?;
    assert_eq!(children(&world, root)?, [a, b, c]);
    assert_eq!(children(&world, b)?, [grand]);
    assert_eq!(world.parent_of(grand)?, Some(b));
    assert_eq!(world.parent_of(root)?, None);
    let root_links = links(&mut world, root)?.ok_or("root links")?;
    assert_eq!(root_links.first_child, Some(a));
    assert_eq!(root_links.depth, 0);
    let b_links = links(&mut world, b)?.ok_or("b links")?;
    assert_eq!(
        (
            b_links.previous_sibling,
            b_links.next_sibling,
            b_links.first_child,
            b_links.depth
        ),
        (Some(a), Some(c), Some(grand), 1)
    );
    assert_eq!(links(&mut world, grand)?.ok_or("grand links")?.depth, 2);
    assert_eq!(links(&mut world, alone)?, None);
    let status = world.hierarchy_status()?;
    assert_eq!((status.trees, status.nodes), (1, 5));
    Ok(())
}

/// A link taken off detaches the entity and its subtree, which becomes a tree of its own; a
/// leaf taken off is alone again, and its global placement its own at once.
#[test]
fn a_link_taken_off_detaches() -> Outcome {
    let mut world = world()?;
    let root = spawn(&mut world, placement([10.0, 0.0, 0.0], 0.0, [1.0; 3]), None)?;
    let a = spawn(
        &mut world,
        placement([1.0, 0.0, 0.0], 0.0, [1.0; 3]),
        Some(root),
    )?;
    let b = spawn(&mut world, placement([0.0; 3], 0.0, [1.0; 3]), Some(root))?;
    let grand = spawn(&mut world, placement([0.0; 3], 0.0, [1.0; 3]), Some(b))?;
    world.run(&PROPAGATE)?;
    assert_eq!(global(&mut world, a)?.position.to_array(), [11.0, 0.0, 0.0]);
    world.set_parent_now(b, None)?;
    assert_eq!(children(&world, root)?, [a]);
    assert_eq!(world.hierarchy_status()?.trees, 2);
    assert_eq!(links(&mut world, b)?.ok_or("b links")?.depth, 0);
    assert_eq!(links(&mut world, grand)?.ok_or("grand links")?.depth, 1);
    world.set_parent_now(a, None)?;
    assert_eq!(links(&mut world, a)?, None);
    assert_eq!(links(&mut world, root)?, None);
    assert_eq!(global(&mut world, a)?.position.to_array(), [1.0, 0.0, 0.0]);
    let status = world.hierarchy_status()?;
    assert_eq!((status.trees, status.nodes), (1, 2));
    Ok(())
}

/// A parent destroyed: its children detached, their links taken off, each the root of its
/// subtree; their placement unchanged.
#[test]
fn a_parent_destroyed_detaches_its_children() -> Outcome {
    let mut world = world()?;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let root = spawn(&mut world, here, None)?;
    let a = spawn(&mut world, here, Some(root))?;
    let b = spawn(&mut world, here, Some(root))?;
    let grand = spawn(&mut world, here, Some(b))?;
    world.destroy_now(root)?;
    let parent = world.types().key_of::<ParentLink>().ok_or("parent link")?;
    assert!(!world.has(a, parent)?);
    assert!(!world.has(b, parent)?);
    assert_eq!(world.parent_of(grand)?, Some(b));
    assert_eq!(links(&mut world, a)?, None);
    assert_eq!(children(&world, b)?, [grand]);
    let status = world.hierarchy_status()?;
    assert_eq!((status.trees, status.nodes), (1, 2));
    Ok(())
}

/// A link that would close a cycle, one to the entity itself and one to a stale parent are
/// refused: taken off and counted; the hierarchy stays as it was.
#[test]
fn a_cycle_and_a_stale_parent_are_refused() -> Outcome {
    let mut world = world()?;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let root = spawn(&mut world, here, None)?;
    let a = spawn(&mut world, here, Some(root))?;
    let grand = spawn(&mut world, here, Some(a))?;
    world.set_parent_now(root, Some(grand))?;
    assert_eq!(world.parent_of(root)?, None);
    assert_eq!(world.hierarchy_status()?.links_refused, 1);
    world.set_parent_now(a, Some(a))?;
    assert_eq!(world.parent_of(a)?, None);
    let gone = spawn(&mut world, here, None)?;
    world.destroy_now(gone)?;
    let orphan = spawn(&mut world, here, Some(gone))?;
    assert_eq!(world.parent_of(orphan)?, None);
    let status = world.hierarchy_status()?;
    assert_eq!(status.links_refused, 3);
    // The self link detached `a`: two trees of two, `root` alone now.
    assert_eq!(children(&world, a)?, [grand]);
    assert_eq!(children(&world, root)?, []);
    Ok(())
}

/// A parent changed: the child, with its subtree, leaves one tree for the other, last among
/// the children of its new parent; the global placement follows at the next run.
#[test]
fn a_parent_changed_moves_the_subtree() -> Outcome {
    let mut world = world()?;
    let first = spawn(
        &mut world,
        placement([100.0, 0.0, 0.0], 0.0, [1.0; 3]),
        None,
    )?;
    let second = spawn(
        &mut world,
        placement([0.0, 100.0, 0.0], 0.0, [1.0; 3]),
        None,
    )?;
    let sibling = spawn(&mut world, placement([0.0; 3], 0.0, [1.0; 3]), Some(second))?;
    let moved = spawn(
        &mut world,
        placement([1.0, 0.0, 0.0], 0.0, [1.0; 3]),
        Some(first),
    )?;
    let below = spawn(
        &mut world,
        placement([0.0, 0.0, 1.0], 0.0, [1.0; 3]),
        Some(moved),
    )?;
    world.run(&PROPAGATE)?;
    assert_eq!(
        global(&mut world, below)?.position.to_array(),
        [101.0, 0.0, 1.0]
    );
    world.set_parent_now(moved, Some(second))?;
    assert_eq!(children(&world, second)?, [sibling, moved]);
    assert_eq!(children(&world, first)?, []);
    world.run(&PROPAGATE)?;
    assert_eq!(
        global(&mut world, below)?.position.to_array(),
        [1.0, 100.0, 1.0]
    );
    Ok(())
}

/// A link written in place, without a change of structure, is counted: the table keeps the
/// parent it knows.
#[test]
fn a_link_written_in_place_is_counted() -> Outcome {
    let mut world = world()?;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let first = spawn(&mut world, here, None)?;
    let second = spawn(&mut world, here, None)?;
    let child = spawn(&mut world, here, Some(first))?;
    world.run(&PROPAGATE)?;
    world.insert_now(child, ParentLink { parent: second })?;
    world.run(&PROPAGATE)?;
    assert_eq!(world.hierarchy_status()?.links_written_in_place, 1);
    assert_eq!(children(&world, first)?, [child]);
    Ok(())
}

/// The keeper reads the keys of the world it keeps at each application: a world whose types
/// have other keys (a module declared before) keeps its hierarchy the same.
#[test]
fn the_keeper_reads_the_keys_of_its_world() -> Outcome {
    let mut registry = t3dd_ecs::TypeRegistry::new();
    registry.declare(&OTHER);
    registry.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    registry.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    let types = registry.freeze()?;
    let mut world = World::new(&types, &crate::machine::rules())?;
    world.keep_hierarchy()?;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let root = spawn(&mut world, here, None)?;
    let child = spawn(&mut world, here, Some(root))?;
    assert_eq!(children(&world, root)?, [child]);
    assert!(
        world.types().key_of::<ParentLink>()
            != crate::support::world()?.types().key_of::<ParentLink>()
    );
    Ok(())
}
