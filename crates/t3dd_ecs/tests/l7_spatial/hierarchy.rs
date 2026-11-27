//! The table of the hierarchy and its keeper: the links of a tree written in the order of the
//! attachment, a link taken off, a parent destroyed, a cycle and a stale parent refused, a
//! parent changed; the hierarchy read as the link `spatial.parent`.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::spatial::{
    ChildPlace, HierarchyDepth, HierarchyLinks, PARENT_LINK_NAME, PROPAGATE, ParentLink,
};
use t3dd_ecs::{EcsError, EntityHandle, World};

use crate::support::{Outcome, global, placement, spawn, world};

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

/// The depth of `entity` in its tree, if it is in one.
fn depth(world: &mut World, entity: EntityHandle) -> Result<Option<u16>, EcsError> {
    let key = world
        .types()
        .key_of::<HierarchyDepth>()
        .ok_or(EcsError::UnknownType)?;
    if !world.has(entity, key)? {
        return Ok(None);
    }
    let mut state = QueryState::<&HierarchyDepth>::new(world.types())?;
    Ok(Some(
        world
            .query(&mut state, WorldVersion(0))?
            .get(entity)?
            .value(),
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
    assert_eq!(root_links.first_child(), Some(a));
    assert_eq!((root_links.rank(), depth(&mut world, root)?), (0, Some(0)));
    let b_links = links(&mut world, b)?.ok_or("b links")?;
    assert_eq!(
        (
            b_links.previous_sibling(),
            b_links.next_sibling(),
            b_links.first_child(),
            depth(&mut world, b)?
        ),
        (Some(a), Some(c), Some(grand), Some(1))
    );
    // The walk: root, a, b, grand, c.
    assert_eq!(b_links.rank(), 2);
    assert_eq!(b_links.tree(), root_links.tree());
    assert_eq!(depth(&mut world, grand)?, Some(2));
    assert_eq!(links(&mut world, alone)?, None);
    assert_eq!(depth(&mut world, alone)?, None);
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
    world.set_parent_now(b, None, ChildPlace::Last)?;
    assert_eq!(children(&world, root)?, [a]);
    assert_eq!(world.hierarchy_status()?.trees, 2);
    assert_eq!(depth(&mut world, b)?, Some(0));
    assert_eq!(depth(&mut world, grand)?, Some(1));
    world.set_parent_now(a, None, ChildPlace::Last)?;
    assert_eq!(links(&mut world, a)?, None);
    assert_eq!(links(&mut world, root)?, None);
    assert_eq!(depth(&mut world, a)?, None);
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
    world.set_parent_now(root, Some(grand), ChildPlace::Last)?;
    assert_eq!(world.parent_of(root)?, None);
    assert_eq!(world.hierarchy_status()?.links_refused, 1);
    world.set_parent_now(a, Some(a), ChildPlace::Last)?;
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
    world.set_parent_now(moved, Some(second), ChildPlace::Last)?;
    assert_eq!(children(&world, second)?, [sibling, moved]);
    assert_eq!(children(&world, first)?, []);
    world.run(&PROPAGATE)?;
    assert_eq!(
        global(&mut world, below)?.position.to_array(),
        [1.0, 100.0, 1.0]
    );
    Ok(())
}

/// A child set at a place among its siblings: first, before and after a sibling, last; a
/// sibling that is not a child of the parent is refused before anything changes.
#[test]
fn a_child_set_at_a_place_among_its_siblings() -> Outcome {
    let mut world = world()?;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let root = spawn(&mut world, here, None)?;
    let a = spawn(&mut world, here, Some(root))?;
    let b = spawn(&mut world, here, Some(root))?;
    let c = spawn(&mut world, here, None)?;
    let d = spawn(&mut world, here, None)?;
    let e = spawn(&mut world, here, None)?;
    world.set_parent_now(c, Some(root), ChildPlace::First)?;
    assert_eq!(children(&world, root)?, [c, a, b]);
    world.set_parent_now(d, Some(root), ChildPlace::Before(b))?;
    assert_eq!(children(&world, root)?, [c, a, d, b]);
    world.set_parent_now(e, Some(root), ChildPlace::After(c))?;
    assert_eq!(children(&world, root)?, [c, e, a, d, b]);
    world.set_parent_now(c, Some(root), ChildPlace::Last)?;
    assert_eq!(children(&world, root)?, [e, a, d, b, c]);
    let stranger = spawn(&mut world, here, None)?;
    assert_eq!(
        world.set_parent_now(a, Some(root), ChildPlace::After(stranger)),
        Err(EcsError::NoSuchRow)
    );
    assert_eq!(children(&world, root)?, [e, a, d, b, c]);
    Ok(())
}

/// A node whose row moves without its tree being built again (a component given to it, the
/// last row of its archetype taken into the place of a row destroyed): the propagation finds it
/// all the same, and stays exact.
#[test]
fn a_moved_row_of_a_tree_is_found() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(crate::support::DIRTY_TREES)?;
    let root = spawn(&mut world, placement([1.0; 3], 0.0, [1.0; 3]), None)?;
    let doomed = spawn(&mut world, placement([2.0; 3], 0.0, [1.0; 3]), Some(root))?;
    let kept = spawn(&mut world, placement([3.0; 3], 0.0, [1.0; 3]), Some(root))?;
    let other = spawn(&mut world, placement([4.0; 3], 0.0, [1.0; 3]), None)?;
    world.run(&PROPAGATE)?;
    let built = world.hierarchy_status()?.applications;
    // A row of another entity of the archetype of `kept` leaves: `kept` takes its place.
    world.set_parent_now(doomed, None, ChildPlace::Last)?;
    world.destroy_now(doomed)?;
    // An unrelated component moves `other`, no tree is built for it.
    world.insert_now(other, t3dd_ecs::ReplicationGroup(1))?;
    world.insert_now(kept, t3dd_ecs::ReplicationGroup(2))?;
    assert_eq!(world.hierarchy_status()?.applications, built + 1);
    crate::support::place(&mut world, root, placement([5.0; 3], 0.1, [1.0; 3]))?;
    world.run(&PROPAGATE)?;
    let held = global(&mut world, kept)?;
    assert!(crate::support::same_bits(
        &held,
        &crate::support::recursive(&mut world, kept)?
    ));
    Ok(())
}
