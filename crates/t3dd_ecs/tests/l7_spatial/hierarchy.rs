//! The table of the hierarchy and its keeper: the links of a tree written in the order of the
//! attachment, a link taken off, a parent destroyed, a parent refused before anything changes,
//! a link to a stale parent refused by the keeper, a parent changed; the hierarchy read as the
//! link `spatial.parent`.

use t3dd_ecs::spatial::{
    ChildPlace, GlobalPlacement, HierarchyDepth, HierarchyLinks, PARENT_LINK_NAME, PROPAGATE,
    ParentLink, ParentRefusal,
};
use t3dd_ecs::{EcsError, EntityHandle, World};

use crate::support::{
    DIRTY_TREES, Outcome, exact, global, links, place, placement, read, spawn, world,
};

/// The depth of `entity` in its tree, if it is in one.
fn depth(world: &mut World, entity: EntityHandle) -> Result<Option<u16>, EcsError> {
    Ok(read::<HierarchyDepth>(world, entity)?.map(|depth| depth.value()))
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
    assert_eq!(depth(&mut world, root)?, Some(0));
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
    // Each node has a number of its own in the table.
    assert_ne!(b_links.node(), root_links.node());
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

/// A tree `root → a → grand` and the hierarchy it keeps, the parent and the children of `root`.
fn three_of_a_line(world: &mut World) -> Result<[EntityHandle; 3], EcsError> {
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let root = spawn(world, here, None)?;
    let a = spawn(world, here, Some(root))?;
    let grand = spawn(world, here, Some(a))?;
    Ok([root, a, grand])
}

/// `a` of `three_of_a_line` keeps its parent and its place, and no link was refused.
fn kept_as_it_was(world: &mut World, line: [EntityHandle; 3]) -> Outcome {
    let [root, a, grand] = line;
    assert_eq!(world.parent_of(a)?, Some(root));
    assert_eq!(children(world, root)?, [a]);
    assert_eq!(children(world, a)?, [grand]);
    assert_eq!(world.hierarchy_status()?.links_refused, 0);
    Ok(())
}

/// A parent refused because it is the entity itself: the call says so, and the entity keeps
/// its old parent; nothing changed, nothing was counted.
#[test]
fn a_refused_parent_keeps_the_old_one() -> Outcome {
    let mut world = world()?;
    let line = three_of_a_line(&mut world)?;
    let a = line[1];
    assert_eq!(
        world.set_parent_now(a, Some(a), ChildPlace::Last),
        Err(EcsError::ParentRefused(ParentRefusal::Itself))
    );
    kept_as_it_was(&mut world, line)
}

/// A parent among the descendants of the entity, a cycle: refused, the old parent kept.
#[test]
fn set_parent_to_a_descendant_is_refused_and_keeps_the_old_parent() -> Outcome {
    let mut world = world()?;
    let line = three_of_a_line(&mut world)?;
    let [root, a, grand] = line;
    assert_eq!(
        world.set_parent_now(a, Some(grand), ChildPlace::Last),
        Err(EcsError::ParentRefused(ParentRefusal::Descendant))
    );
    assert_eq!(
        world.set_parent_now(root, Some(grand), ChildPlace::First),
        Err(EcsError::ParentRefused(ParentRefusal::Descendant))
    );
    kept_as_it_was(&mut world, line)
}

/// A parent that is not live: refused, the old parent kept.
#[test]
fn set_parent_to_a_dead_parent_is_refused() -> Outcome {
    let mut world = world()?;
    let line = three_of_a_line(&mut world)?;
    let gone = spawn(&mut world, placement([0.0; 3], 0.0, [1.0; 3]), None)?;
    world.destroy_now(gone)?;
    assert_eq!(
        world.set_parent_now(line[1], Some(gone), ChildPlace::Last),
        Err(EcsError::ParentRefused(ParentRefusal::NotLive))
    );
    kept_as_it_was(&mut world, line)
}

/// A place beside a sibling that is no longer live: `NoSuchRow`, nothing changed.
#[test]
fn set_parent_beside_a_dead_sibling_is_no_such_row() -> Outcome {
    let mut world = world()?;
    let line = three_of_a_line(&mut world)?;
    let [root, a, _] = line;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let sibling = spawn(&mut world, here, Some(root))?;
    world.destroy_now(sibling)?;
    assert_eq!(
        world.set_parent_now(a, Some(root), ChildPlace::After(sibling)),
        Err(EcsError::NoSuchRow)
    );
    kept_as_it_was(&mut world, line)
}

/// A link to a parent destroyed before it was given, written as a component: the keeper takes
/// it off, counts it and says it in the journal.
#[test]
fn a_link_to_a_stale_parent_is_refused_by_the_keeper() -> Outcome {
    let mut world = world()?;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let gone = spawn(&mut world, here, None)?;
    world.destroy_now(gone)?;
    let orphan = spawn(&mut world, here, Some(gone))?;
    assert_eq!(world.parent_of(orphan)?, None);
    assert_eq!(world.hierarchy_status()?.links_refused, 1);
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

/// A child set again under its parent, at the place it holds: first, last, before its next
/// sibling, after its previous one. Nothing changes: no version of the types of the hierarchy
/// moves, the keeper applies nothing and writes nothing, the order of the siblings is kept.
#[test]
fn a_child_set_at_its_own_place_changes_nothing() -> Outcome {
    let mut world = world()?;
    let here = placement([0.0; 3], 0.0, [1.0; 3]);
    let root = spawn(&mut world, here, None)?;
    let a = spawn(&mut world, here, Some(root))?;
    let b = spawn(&mut world, here, Some(root))?;
    let c = spawn(&mut world, here, Some(root))?;
    // A step played, so that a change made now is marked past the versions of the tree.
    let next = crate::track::next(&world);
    crate::track::track_step(&mut world, next)?;
    let types = world.types();
    let keys = [
        types.key_of::<ParentLink>().ok_or("parent link")?,
        types.key_of::<HierarchyLinks>().ok_or("links")?,
        types.key_of::<HierarchyDepth>().ok_or("depth")?,
        types.key_of::<GlobalPlacement>().ok_or("global")?,
    ];
    let versions = |world: &World| {
        keys.iter()
            .map(|&key| world.type_version(key))
            .collect::<Result<Vec<_>, _>>()
    };
    let versions_before = versions(&world)?;
    let status_before = world.hierarchy_status()?;
    world.set_parent_now(a, Some(root), ChildPlace::First)?;
    world.set_parent_now(c, Some(root), ChildPlace::Last)?;
    world.set_parent_now(b, Some(root), ChildPlace::Before(c))?;
    world.set_parent_now(b, Some(root), ChildPlace::After(a))?;
    assert_eq!(versions(&world)?, versions_before);
    assert_eq!(world.hierarchy_status()?, status_before);
    assert_eq!(children(&world, root)?, [a, b, c]);
    Ok(())
}

/// What the keeper writes for each edit of a root of ten children, row by row: a leaf set after
/// the fourth writes its links, its depth and the links of its two new siblings; the sixth
/// child detached writes the links of its two siblings, takes its own links and depth off and
/// writes its own global placement; the eighth destroyed writes the links of its two siblings.
/// Never a row of another child.
#[test]
fn edits_rewrite_only_the_touched_links() -> Outcome {
    let mut world = world()?;
    let root = spawn(&mut world, placement([5.0, 0.0, 0.0], 0.3, [1.0; 3]), None)?;
    let mut children = Vec::new();
    for at in 0..10 {
        let here = placement([f64::from(at), 1.0, 0.0], 0.2, [1.0; 3]);
        children.push(spawn(&mut world, here, Some(root))?);
    }
    let leaf = spawn(&mut world, placement([0.0; 3], 0.0, [1.0; 3]), None)?;
    let written = |world: &World| {
        world
            .hierarchy_status()
            .map(|status| status.keeper_rows_written)
    };
    let mut before = written(&world)?;
    world.set_parent_now(leaf, Some(root), ChildPlace::After(children[3]))?;
    assert_eq!(written(&world)? - before, 4);
    before = written(&world)?;
    world.set_parent_now(children[5], None, ChildPlace::Last)?;
    assert_eq!(written(&world)? - before, 5);
    before = written(&world)?;
    world.destroy_now(children[7])?;
    assert_eq!(written(&world)? - before, 2);
    let mut expected = children.clone();
    expected.insert(4, leaf);
    expected.retain(|&child| child != children[5] && child != children[7]);
    assert_eq!(self::children(&world, root)?, expected);
    Ok(())
}

/// A node whose row moves while the keeper writes nothing of it: the last row of its archetype
/// and of its depth, taken into the place of a row of another tree destroyed; its slot holds
/// its old place. The propagation finds the row moved all the same, and stays exact.
#[test]
fn a_moved_row_of_a_tree_is_found() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(DIRTY_TREES)?;
    let here = placement([1.0; 3], 0.0, [1.0; 3]);
    let first = spawn(&mut world, here, None)?;
    let second = spawn(&mut world, here, None)?;
    // `doomed` before `kept`: `kept` is the last row of their archetype and depth.
    let doomed = spawn(&mut world, placement([2.0; 3], 0.0, [1.0; 3]), Some(second))?;
    let kept = spawn(&mut world, placement([3.0; 3], 0.0, [1.0; 3]), Some(first))?;
    world.run(&PROPAGATE)?;
    let built = world.hierarchy_status()?.applications;
    world.destroy_now(doomed)?;
    assert_eq!(world.hierarchy_status()?.applications, built + 1);
    place(&mut world, first, placement([5.0; 3], 0.1, [1.0; 3]))?;
    world.run(&PROPAGATE)?;
    exact(&mut world, kept)?;
    Ok(())
}
