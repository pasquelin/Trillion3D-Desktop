//! What only the crate sees of the table of the hierarchy and of its keeper (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
//! precision 29): the slots moved and the pages looked at, the lookups and the walks of the
//! keeper, its allocations, its writes left after a fault, what the table gives back at the
//! trim. Each table is checked whole (`HierarchyTable::check`) after the changes it follows; the
//! counts are counts, never a duration.

use core::sync::atomic::Ordering;
use t3dd_base::test_support::{Draws, Outcome, allocations_of};

use t3dd_alloc::{TrimReport, TrimScope};

use t3dd_reflect::Reflect;

use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::query::{Query, SameBits};
use crate::registry::decl::ComponentSet;
use crate::registry::error::EcsError;
use crate::spatial::ChildPlace;
use crate::spatial::calibrate::make_tree;
use crate::spatial::placement::{GlobalPlacement, Placement};
use crate::spatial::propagate::PropagationState;
use crate::spatial::table::HierarchyTable;
use crate::spatial::tests::shared::{DIRTY_TREES, LEVELS, is_exact, page_rules, read, spawn};
use crate::spatial::tests::{forest, keys, local, play, share_of, world};
use crate::{DeferredWriter, TestWorld};

/// One step of the propagation of `world`, nothing moved in it.
fn propagate(world: &mut World) -> Outcome {
    let share = share_of(world)?;
    let mut passes = [PropagationState::for_world(world)?];
    play(world, &share, &mut passes, &[], 0, true)?;
    Ok(())
}

/// The table of `world`, checked whole.
fn checked(world: &World) -> Outcome {
    world.resource::<HierarchyTable>()?.check()?;
    Ok(())
}

/// The slots a page of the table of `world` holds.
fn room(world: &World) -> Result<u64, EcsError> {
    Ok(u64::try_from(world.resource::<HierarchyTable>()?.room()).unwrap_or(0))
}

/// The lookups of entities and the walks of the archetypes the keeper of `world` made.
fn probes(world: &World) -> Result<(u64, u64), EcsError> {
    let table = world.resource::<HierarchyTable>()?;
    let work = table.work.try_borrow().map_err(|_| EcsError::Busy)?;
    Ok((work.probes.entity_lookups, work.probes.archetype_walks))
}

/// A tree made in one application: `nodes` nodes, each parent with `children` children; its
/// root.
fn tree(world: &mut World, nodes: u32, children: u32) -> Result<EntityHandle, EcsError> {
    let types = world.types().clone();
    let keys = keys(world)?;
    let before = world.resource::<HierarchyTable>()?.node_count();
    make_tree(world, &types, keys, (nodes, children), false)?;
    let table = world.resource::<HierarchyTable>()?;
    // The new tree goes at the end of the order: its root is the first slot past the others.
    table
        .slots_from(0)
        .nth(before)
        .map(|(_, slot)| slot.entity)
        .ok_or(EcsError::NoSuchRow)
}

/// A root with `pages` pages of children, made in one application; its root.
fn wide_tree(world: &mut World, pages: u32) -> Outcome<EntityHandle> {
    let children = pages * u32::try_from(room(world)?)?;
    Ok(tree(world, children + 1, children)?)
}

/// The entities of the slots of `world` in the order of the walk.
fn walk(world: &World) -> Result<Vec<EntityHandle>, EcsError> {
    Ok(world
        .resource::<HierarchyTable>()?
        .walk_order()
        .into_iter()
        .map(|(entity, _, _)| entity)
        .collect())
}

/// A root of 10⁵ children made in one application; one leaf added under it: no more slots
/// moved than a page holds, no more rows of the world written than six past those of the leaf
/// (its links and its depth), a few entities looked up, and one node computed at the next
/// step.
#[test]
fn a_leaf_added_under_a_wide_root_moves_one_page() -> Outcome {
    let mut world = world()?;
    let root = tree(&mut world, 100_001, 100_000)?;
    propagate(&mut world)?;
    let before = world.hierarchy_status()?;
    let (lookups, _) = probes(&world)?;
    spawn(&mut world, local(1.0, 0.2), Some(root))?;
    let after = world.hierarchy_status()?;
    let looked = probes(&world)?.0 - lookups;
    assert!(looked <= 5, "{looked}");
    let moved = after.slots_moved - before.slots_moved;
    assert!(moved <= room(&world)?, "{moved}");
    let written = after.keeper_rows_written - before.keeper_rows_written;
    assert!(written <= 6 + 2, "{written}");
    propagate(&mut world)?;
    assert_eq!(
        world.hierarchy_status()?.nodes_computed - after.nodes_computed,
        1
    );
    checked(&world)
}

/// A leaf of the middle of a root of 10⁵ children destroyed: no more slots moved than a page
/// holds, the links of its two siblings written and they alone looked up, nothing computed at
/// the next step.
#[test]
fn a_leaf_removed_under_a_wide_root_moves_one_page() -> Outcome {
    let mut world = world()?;
    tree(&mut world, 100_001, 100_000)?;
    propagate(&mut world)?;
    let middle = *walk(&world)?.get(50_000).ok_or("a leaf")?;
    let before = world.hierarchy_status()?;
    let (lookups, _) = probes(&world)?;
    world.destroy_now(middle)?;
    let after = world.hierarchy_status()?;
    let looked = probes(&world)?.0 - lookups;
    assert!(looked <= 2, "{looked}");
    let moved = after.slots_moved - before.slots_moved;
    assert!(moved <= room(&world)?, "{moved}");
    assert!(after.keeper_rows_written - before.keeper_rows_written <= 6);
    propagate(&mut world)?;
    assert_eq!(
        world.hierarchy_status()?.nodes_computed,
        after.nodes_computed
    );
    checked(&world)
}

/// A subtree of 300 nodes, among a thousand siblings, made a root, then moved under another
/// root of a thousand children: each application moves no more slots than the subtree and the
/// pages of its two ends, writes no more rows than its nodes (their depths) and six links; the
/// next step computes the subtree.
#[test]
fn a_moved_subtree_costs_its_size() -> Outcome {
    let mut world = world()?;
    let first = spawn(&mut world, local(1.0, 0.1), None)?;
    for at in 0..1000_u32 {
        spawn(&mut world, local(f64::from(at), 0.2), Some(first))?;
    }
    let moved = spawn(&mut world, local(2.0, 0.3), Some(first))?;
    let mut subtree = vec![moved];
    for at in 0..299_u32 {
        subtree.push(spawn(&mut world, local(f64::from(at), 0.4), Some(moved))?);
    }
    let second = spawn(&mut world, local(3.0, 0.5), None)?;
    for at in 0..1000_u32 {
        spawn(&mut world, local(f64::from(at), 0.6), Some(second))?;
    }
    propagate(&mut world)?;
    let size = u64::try_from(subtree.len())?;
    let bound = size + 2 * room(&world)?;
    let mut before = world.hierarchy_status()?;
    for parent in [None, Some(second)] {
        world.set_parent_now(moved, parent, ChildPlace::Last)?;
        let after = world.hierarchy_status()?;
        let slots = after.slots_moved - before.slots_moved;
        assert!(slots <= bound, "{slots} against {bound}");
        let rows = after.keeper_rows_written - before.keeper_rows_written;
        assert!(rows <= size + 6, "{rows}");
        checked(&world)?;
        before = after;
    }
    propagate(&mut world)?;
    assert_eq!(
        world.hierarchy_status()?.nodes_computed - before.nodes_computed,
        size
    );
    assert!(is_exact(&mut world, &subtree)?);
    Ok(())
}

/// A chain of 10⁴ made in one application, recorded from the root down and from the leaf up:
/// the slots moved, the rows written, the entities looked up and the parents walked up for a
/// cycle grow with the chain, a few per node, never with its square (a node without a child
/// closes no cycle); and every node is placed as its parent says.
#[test]
fn a_chain_made_in_one_application_is_linear() -> Outcome {
    let nodes = 10_000_u32;
    for upwards in [false, true] {
        let mut world = world()?;
        let (lookups, _) = probes(&world)?;
        let (types, keys) = (world.types().clone(), keys(&world)?);
        make_tree(&mut world, &types, keys, (nodes, 1), upwards)?;
        let chain = walk(&world)?;
        let status = world.hierarchy_status()?;
        let (after, _) = probes(&world)?;
        let count = u64::from(nodes);
        assert_eq!((status.nodes, status.depth), (nodes, 9_999));
        assert!(status.slots_moved <= 2 * count, "{}", status.slots_moved);
        // Its links, its depth, and its global placement composed at its birth (`007-placement-hierarchie-replication-et-reflexion.md` precision 29 point 4):
        // three rows per node.
        assert!(
            status.keeper_rows_written <= 3 * count,
            "{}",
            status.keeper_rows_written
        );
        assert!(after - lookups <= 5 * count, "{}", after - lookups);
        let walked = {
            let table = world.resource::<HierarchyTable>()?;
            let work = table.work.try_borrow().map_err(|_| EcsError::Busy)?;
            work.probes.parents_walked
        };
        assert!(walked <= count, "{walked}");
        checked(&world)?;
        // Exact down the chain, computed node after node.
        propagate(&mut world)?;
        let mut above: Option<GlobalPlacement> = None;
        for &entity in &chain {
            let own = read::<Placement>(&mut world, entity)?.unwrap_or_default();
            let expected = match above {
                Some(parent) => parent.then_local(&own),
                None => GlobalPlacement::of_root(&own),
            };
            let held = read::<GlobalPlacement>(&mut world, entity)?.ok_or("a global")?;
            assert!(SameBits::same_bits(&held, &expected));
            above = Some(expected);
        }
    }
    Ok(())
}

/// One edit of the seeded sequence of `pages_split_and_merge_agree_with_the_recursive_placement`
/// and `the_walk_order_is_the_same_on_two_runs`, drawn from `state`: a node made under another,
/// an entity destroyed, a parent given (a refusal taken as it comes), a link taken off.
fn edit(world: &mut World, made: &mut Vec<EntityHandle>, draws: &mut Draws) -> Outcome {
    let draw = draws.number();
    let len = u64::try_from(made.len())?;
    let pick = |shift: u32| usize::try_from((draw >> shift) % len).unwrap_or(0);
    let (one, other) = (pick(3), pick(17));
    match draw % 4 {
        0 => {
            let parent = made.get(other).copied();
            let x = f64::from(u32::try_from(draw % 97).unwrap_or(0));
            made.push(spawn(world, local(x, 0.3), parent)?);
        }
        1 if made.len() > 100 => {
            world.destroy_now(made.swap_remove(one))?;
        }
        2 => {
            let (child, parent) = (made[one], made[other]);
            match world.set_parent_now(child, Some(parent), ChildPlace::First) {
                Ok(()) | Err(EcsError::ParentRefused(_)) => {}
                Err(error) => return Err(error.into()),
            }
        }
        _ => world.set_parent_now(made[one], None, ChildPlace::Last)?,
    }
    Ok(())
}

/// The same seeded edits in a world propagated in series and in one propagated by depths, over
/// pages that split and merge: at each round both tables whole, every global placement the same
/// to the bit in both and as computed recursively.
#[test]
fn pages_split_and_merge_agree_with_the_recursive_placement() -> Outcome {
    let mut in_series = world()?;
    in_series.set_propagation_costs(DIRTY_TREES)?;
    let mut by_depths = world()?;
    by_depths.set_propagation_costs(LEVELS)?;
    let mut made = forest(&mut in_series)?;
    let mut twins = forest(&mut by_depths)?;
    let (mut state, mut twin_state) = (Draws::new(13), Draws::new(13));
    let mut pages = Vec::new();
    for _ in 0..30 {
        for _ in 0..60 {
            edit(&mut in_series, &mut made, &mut state)?;
            edit(&mut by_depths, &mut twins, &mut twin_state)?;
        }
        assert_eq!(made, twins);
        propagate(&mut in_series)?;
        propagate(&mut by_depths)?;
        checked(&in_series)?;
        checked(&by_depths)?;
        for (&entity, &twin) in made.iter().zip(&twins) {
            let a = read::<GlobalPlacement>(&mut in_series, entity)?.ok_or("a global")?;
            let b = read::<GlobalPlacement>(&mut by_depths, twin)?.ok_or("a global")?;
            assert!(SameBits::same_bits(&a, &b));
        }
        assert!(is_exact(&mut in_series, &made)?);
        pages.push(in_series.hierarchy_status()?.pages);
    }
    // The pages split and merged along the way.
    assert!(pages.iter().max() > pages.iter().min(), "{pages:?}");
    assert!(in_series.hierarchy_status()?.slots_moved > 0);
    Ok(())
}

/// The same seeded edits played twice, with trees of seven made each in one application among
/// them: the same slots in the same order.
#[test]
fn the_walk_order_is_the_same_on_two_runs() -> Outcome {
    let mut orders = Vec::new();
    for _ in 0..2 {
        let mut world = world()?;
        let mut made = forest(&mut world)?;
        let mut state = Draws::new(29);
        for round in 0..600 {
            edit(&mut world, &mut made, &mut state)?;
            if round % 50 == 0 {
                made.push(tree(&mut world, 7, 3)?);
            }
        }
        checked(&world)?;
        orders.push(world.resource::<HierarchyTable>()?.walk_order());
    }
    assert!(!orders[0].is_empty());
    assert_eq!(orders[0], orders[1]);
    Ok(())
}

/// The table grows by pages, never copied whole: the first page stays where it is in memory as
/// leaves are added past it, a page more each time the last fills, and the room of the work of
/// the propagation follows.
#[test]
fn the_table_grows_by_pages() -> Outcome {
    let mut world = world()?;
    let room = usize::try_from(room(&world)?)?;
    let root = spawn(&mut world, local(0.0, 0.0), None)?;
    spawn(&mut world, local(1.0, 0.0), Some(root))?;
    let first = world.resource::<HierarchyTable>()?.first_page_slots();
    assert_eq!(world.hierarchy_status()?.pages, 1);
    // Small trees after it, each one at the end of the order.
    for at in 0..room * 3 {
        let other = spawn(&mut world, local(0.0, 0.0), None)?;
        let x = f64::from(u32::try_from(at).unwrap_or(0));
        spawn(&mut world, local(x, 0.0), Some(other))?;
    }
    let table = world.resource::<HierarchyTable>()?;
    let pages = table.live_pages();
    assert!((6..=7).contains(&pages), "{pages}");
    assert_eq!(table.first_page_slots(), first);
    let dirty = table
        .step
        .try_borrow()
        .map(|step| step.dirty_room())
        .unwrap_or(0);
    assert!(dirty >= pages * room, "{dirty}");
    drop(table);
    checked(&world)
}

/// Steps where a leaf is made under a node of a forest and destroyed, once the room of the work
/// of the keeper is made: the two applications allocate nothing in the keeper.
#[test]
fn an_application_in_steady_state_allocates_nothing() -> Outcome {
    let mut world = world()?;
    let made = forest(&mut world)?;
    propagate(&mut world)?;
    let parent = made[300];
    let here = local(1.0, 0.5);
    for _ in 0..5 {
        let leaf = spawn(&mut world, here, Some(parent))?;
        world.destroy_now(leaf)?;
    }
    let before = world.hierarchy_status()?;
    let mut outcome: Result<(), EcsError> = Ok(());
    let allocations = allocations_of!(|| {
        outcome = spawn(&mut world, here, Some(parent)).and_then(|leaf| world.destroy_now(leaf));
    });
    outcome?;
    let after = world.hierarchy_status()?;
    assert_eq!(after.applications - before.applications, 2);
    assert_eq!(allocations, 0);
    checked(&world)
}

/// Trees of seven nodes (a number prime to the room of a page) made one by one, each in one
/// application, until they fill several pages: each looks at two pages at most, the last and
/// the one it takes.
#[test]
fn a_new_tree_looks_at_one_page() -> Outcome {
    let mut world = world()?;
    let trees = 3 * usize::try_from(room(&world)?)? / 7;
    for _ in 0..trees {
        let before = world.resource::<HierarchyTable>()?.probes.pages_looked;
        tree(&mut world, 7, 3)?;
        let looked = world.resource::<HierarchyTable>()?.probes.pages_looked - before;
        assert!((1..=2).contains(&looked), "{looked}");
    }
    assert!(world.hierarchy_status()?.pages >= 3);
    checked(&world)
}

/// Trees of a thousand nodes, four children each, made in one application each: the keeper
/// places the group of the roots alone, every new node going in its one run, never a group of
/// a new node that holds new nodes only. A new chain of six under the deepest depth lowered to
/// three still queues the group of its node at depth 3, which refuses its child: refused,
/// counted, a root with the rest of the chain (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 13 (a)).
#[test]
fn a_new_tree_queues_no_group_for_nothing() -> Outcome {
    let mut world = world()?;
    let groups = |world: &World| -> Result<u64, EcsError> {
        let table = world.resource::<HierarchyTable>()?;
        let work = table.work.try_borrow().map_err(|_| EcsError::Busy)?;
        Ok(work.probes.groups_placed)
    };
    for _ in 0..3 {
        let before = groups(&world)?;
        tree(&mut world, 1000, 4)?;
        assert_eq!(groups(&world)? - before, 1);
    }
    checked(&world)?;
    world.resource_mut::<HierarchyTable>()?.set_deepest(3);
    let before = world.hierarchy_status()?;
    tree(&mut world, 6, 1)?;
    let status = world.hierarchy_status()?;
    assert_eq!(status.links_refused, before.links_refused + 1);
    assert_eq!(
        (status.nodes, status.trees),
        (before.nodes + 6, before.trees + 2)
    );
    checked(&world)?;
    propagate(&mut world)?;
    let all = walk(&world)?;
    assert!(is_exact(&mut world, &all)?);
    Ok(())
}

/// Fans of seven nodes (a number that does not divide the room of a page), one by one, each in
/// one application, then a chain grown by one node per application under the last node of the
/// order: each goes past the last slot of the order, through a full page, which moves no slot,
/// and the pages stay full: no more than one past the pages their slots need.
#[test]
fn appending_past_a_full_page_moves_no_slot() -> Outcome {
    let mut world = world()?;
    let room = room(&world)?;
    for _ in 0..3 * room / 7 {
        let before = world.hierarchy_status()?.slots_moved;
        tree(&mut world, 7, 6)?;
        assert_eq!(world.hierarchy_status()?.slots_moved, before);
    }
    let root = spawn(&mut world, local(0.0, 0.1), None)?;
    let mut last = spawn(&mut world, local(1.0, 0.1), Some(root))?;
    for at in 0..2 * room {
        let before = world.hierarchy_status()?.slots_moved;
        last = spawn(
            &mut world,
            local(f64::from(u32::try_from(at)?), 0.1),
            Some(last),
        )?;
        assert_eq!(world.hierarchy_status()?.slots_moved, before);
    }
    let status = world.hierarchy_status()?;
    let needed = u64::from(status.nodes).div_ceil(room);
    assert!(
        u64::from(status.pages) <= needed + 1,
        "{} pages",
        status.pages
    );
    checked(&world)
}

/// A root of three pages of children, its pages full: half the children of its third page
/// destroyed one by one, the page staying past the fill of a merge; then all but one of its
/// second page.
/// The second page, whose page before is full, gives its slot to the front of the third, which
/// has the room: a page less, the order of the walk kept, the placements exact.
#[test]
fn a_page_merges_with_the_next_one() -> Outcome {
    let mut world = world()?;
    let room = room(&world)?;
    let root = wide_tree(&mut world, 3)?;
    let order = walk(&world)?;
    let page = usize::try_from(room)?;
    // The slots of the pages: the root and the first children on the first, then a page each,
    // the last child alone on a fourth.
    let third: Vec<EntityHandle> = order.iter().skip(2 * page).take(page).copied().collect();
    let second: Vec<EntityHandle> = order.iter().skip(page).take(page).copied().collect();
    // Half of the third page kept, past the fill of a merge; one child of the second.
    let keep = page / 2;
    let fill = world.resource::<HierarchyTable>()?.rules.page_merge_fill;
    assert!(t3dd_base::noise::real(room / 2) >= fill * t3dd_base::noise::real(room));
    for &child in third.iter().skip(keep) {
        world.destroy_now(child)?;
    }
    let pages = world.hierarchy_status()?.pages;
    for &child in second.iter().skip(1) {
        world.destroy_now(child)?;
    }
    assert_eq!(world.hierarchy_status()?.pages, pages - 1);
    checked(&world)?;
    propagate(&mut world)?;
    let left = walk(&world)?;
    let mut expected: Vec<EntityHandle> = order.iter().take(page + 1).copied().collect();
    expected.extend(third.iter().take(keep));
    expected.extend(order.iter().skip(3 * page));
    assert_eq!(left, expected);
    assert_eq!(left.first(), Some(&root));
    assert!(is_exact(&mut world, &left)?);
    Ok(())
}

/// A root of five pages of children destroyed: every child alone, every page in the reserve;
/// `World::trim` gives back those past `ecs.spatial.spare_pages`, and the account of the
/// hierarchy goes down with them.
#[test]
fn trim_gives_back_the_empty_pages() -> Outcome {
    let mut world = world()?;
    let root = wide_tree(&mut world, 5)?;
    world.destroy_now(root)?;
    let (spare, counted) = {
        let table = world.resource::<HierarchyTable>()?;
        (
            table.spare_with_room(),
            table.counted.load(Ordering::Relaxed),
        )
    };
    assert!(spare >= 5, "{spare}");
    assert_eq!(world.hierarchy_status()?.pages, 0);
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    let table = world.resource::<HierarchyTable>()?;
    let keep = usize::try_from(table.rules.spare_pages)?;
    assert_eq!(table.spare_with_room(), keep);
    let now = table.counted.load(Ordering::Relaxed);
    assert!(now < counted, "{now} against {counted}");
    let given = report
        .given_back()
        .iter()
        .find(|(name, _)| *name == crate::spatial::HIERARCHY_ACCOUNT)
        .map_or(0, |(_, bytes)| *bytes);
    assert_eq!(given, u64::try_from(counted - now)?);
    drop(table);
    checked(&world)
}

/// The trim gives the table its scope (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 15 (f)): the
/// empty pages go back in the scope of the blocks, never in the scope of the buffers alone.
#[test]
fn the_empty_pages_go_back_in_the_scope_of_the_blocks() -> Outcome {
    let mut world = world()?;
    let root = wide_tree(&mut world, 5)?;
    world.destroy_now(root)?;
    let spare = world.resource::<HierarchyTable>()?.spare_with_room();
    assert!(spare >= 5, "{spare}");
    world.trim(TrimScope::Buffers, &mut TrimReport::new())?;
    assert_eq!(world.resource::<HierarchyTable>()?.spare_with_room(), spare);
    world.trim(TrimScope::Pools, &mut TrimReport::new())?;
    let table = world.resource::<HierarchyTable>()?;
    assert_eq!(
        table.spare_with_room(),
        usize::try_from(table.rules.spare_pages)?
    );
    drop(table);
    checked(&world)
}

/// For two values of `ecs.spatial.spare_pages`, a trim in two steps: a small fan kept and a
/// tree of five pages destroyed, a trim; then the root of the fan destroyed, its leaves alone,
/// the table empty, a second trim. Each keeps that many pages of the reserve that hold their
/// room, wherever the first trim left them, and no more pages than that once the table is
/// empty.
#[test]
fn spare_pages_rules_what_a_trim_keeps() -> Outcome {
    for keep in [1_u32, 3] {
        let mut world = world()?;
        world.resource_mut::<HierarchyTable>()?.rules.spare_pages = keep;
        let small = tree(&mut world, 10, 9)?;
        let large = wide_tree(&mut world, 5)?;
        let keep = usize::try_from(keep)?;
        world.destroy_now(large)?;
        world.trim(TrimScope::All, &mut TrimReport::new())?;
        assert_eq!(world.resource::<HierarchyTable>()?.spare_with_room(), keep);
        checked(&world)?;
        world.destroy_now(small)?;
        world.trim(TrimScope::All, &mut TrimReport::new())?;
        let table = world.resource::<HierarchyTable>()?;
        assert_eq!(table.spare_with_room(), keep);
        assert_eq!(table.pages.len(), keep);
        drop(table);
        checked(&world)?;
    }
    Ok(())
}

/// An application that made a tree of ten thousand nodes: the account of the hierarchy holds
/// the lists of the keeper; at the trim they are given back, and the account goes down by them.
#[test]
fn the_hierarchy_account_counts_the_keeper_work() -> Outcome {
    let mut world = world()?;
    tree(&mut world, 10_000, 9_999)?;
    let (work, counted) = {
        let table = world.resource::<HierarchyTable>()?;
        let work = table
            .work
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .room_bytes();
        (work, table.counted.load(Ordering::Relaxed))
    };
    assert!(work > 10_000, "{work}");
    assert!(counted > work, "{counted} against {work}");
    world.trim(TrimScope::All, &mut TrimReport::new())?;
    let table = world.resource::<HierarchyTable>()?;
    let left = table
        .work
        .try_borrow()
        .map_err(|_| EcsError::Busy)?
        .room_bytes();
    let now = table.counted.load(Ordering::Relaxed);
    assert!(left < work / 100, "{left}");
    assert!(counted - now >= work - left, "{counted} {now}");
    Ok(())
}

/// A chain of 300 beside a forest, then destroyed and the world trimmed: the parents and the
/// chunks kept per depth come back down to the depth of the forest.
#[test]
fn the_work_room_follows_the_depth_down() -> Outcome {
    let mut world = world()?;
    forest(&mut world)?;
    let chain = {
        let mut chain = vec![spawn(&mut world, local(0.0, 0.1), None)?];
        for at in 0..299_u32 {
            let parent = chain.last().copied();
            chain.push(spawn(&mut world, local(f64::from(at), 0.1), parent)?);
        }
        chain
    };
    propagate(&mut world)?;
    let rooms = |world: &World| -> Result<(usize, usize), EcsError> {
        let table = world.resource::<HierarchyTable>()?;
        let frames = table
            .frames
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .capacity();
        let held = table
            .held
            .0
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .capacity();
        Ok((frames, held))
    };
    let (frames, held) = rooms(&world)?;
    assert!(frames >= 300 && held >= 300, "{frames} {held}");
    for &entity in chain.iter().rev() {
        world.destroy_now(entity)?;
    }
    world.trim(TrimScope::All, &mut TrimReport::new())?;
    let depth = usize::from(world.hierarchy_status()?.depth) + 1;
    let (frames, held) = rooms(&world)?;
    assert!(
        frames <= depth && held <= depth,
        "{frames} {held} for {depth}"
    );
    propagate(&mut world)?;
    checked(&world)
}

/// A write of the world forced to fail, the second of an attachment: the table holds its new
/// state, the write left waits, and the propagation plans no tree; the next application makes
/// it first, and the trees are exact.
#[test]
fn keeper_writes_resume_after_a_failure() -> Outcome {
    let mut world = world()?;
    world.set_propagation_costs(DIRTY_TREES)?;
    let root = spawn(&mut world, local(5.0, 0.3), None)?;
    let mut tree = vec![root];
    for at in 0..10_u32 {
        tree.push(spawn(&mut world, local(f64::from(at), 0.2), Some(root))?);
    }
    propagate(&mut world)?;
    {
        let table = world.resource::<HierarchyTable>()?;
        table
            .work
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?
            .probes
            .fail_write_at = Some(1);
    }
    tree.push(spawn(&mut world, local(9.0, 0.7), Some(root))?);
    let postponed = |world: &World| -> Result<usize, EcsError> {
        Ok(world
            .resource::<HierarchyTable>()?
            .postponed
            .load(Ordering::Acquire))
    };
    assert_eq!(postponed(&world)?, 1);
    checked(&world)?;
    let before = world.hierarchy_status()?;
    propagate(&mut world)?;
    assert_eq!(
        world.hierarchy_status()?.nodes_computed,
        before.nodes_computed
    );
    // Any application makes the write left first: an entity alone made.
    spawn(&mut world, local(0.0, 0.0), None)?;
    assert_eq!(postponed(&world)?, 0);
    propagate(&mut world)?;
    assert!(is_exact(&mut world, &tree)?);
    let mut children = Vec::new();
    world.for_each_child(root, &mut |child, _| children.push(child))?;
    assert_eq!(children.as_slice(), tree.get(1..).unwrap_or_default());
    checked(&world)
}

/// Ten thousand entities alone made in chunks already open (made once, then destroyed), in a
/// world without a parent: the keeper finds no entity and walks no archetype.
#[test]
fn a_world_without_parents_pays_nothing_at_application() -> Outcome {
    let mut world = world()?;
    let make = |world: &mut World, count: u32| -> Result<Vec<EntityHandle>, EcsError> {
        (0..count)
            .map(|at| spawn(world, local(f64::from(at), 0.1), None))
            .collect()
    };
    for entity in make(&mut world, 10_000)? {
        world.destroy_now(entity)?;
    }
    let before = probes(&world)?;
    make(&mut world, 10_000)?;
    assert_eq!(probes(&world)?, before);
    Ok(())
}

/// Entities alone made one by one: the keeper walks the archetypes once per chunk the world
/// made, never for a row in a chunk already open.
#[test]
fn a_new_chunk_makes_the_plan_room_once() -> Outcome {
    let mut world = world()?;
    spawn(&mut world, local(0.0, 0.1), None)?;
    let (_, walks) = probes(&world)?;
    let chunks = world.cells.stores.chunks_made();
    for at in 0..2_000_u32 {
        spawn(&mut world, local(f64::from(at), 0.1), None)?;
    }
    let made = world.cells.stores.chunks_made() - chunks;
    let (_, now) = probes(&world)?;
    assert!(made >= 2, "{made}");
    assert_eq!(now - walks, made);
    Ok(())
}

/// A leaf attached under a root of ten children: the keeper looks up its two entities and
/// little more, and walks no archetype (the rows it writes are counted by the tests of
/// integration, `edits_rewrite_only_the_touched_links`).
#[test]
fn an_attachment_looks_up_only_its_entities() -> Outcome {
    let mut world = world()?;
    let root = spawn(&mut world, local(5.0, 0.3), None)?;
    for at in 0..10_u32 {
        spawn(&mut world, local(f64::from(at), 0.2), Some(root))?;
    }
    let (lookups, walks) = probes(&world)?;
    spawn(&mut world, local(9.0, 0.7), Some(root))?;
    let (now, walked) = probes(&world)?;
    // The leaf and its parent read once each, the leaf written and found again past its new
    // components, its sibling written.
    assert!(now - lookups <= 5, "{}", now - lookups);
    assert_eq!(walked, walks);
    checked(&world)
}

/// The same children taken off the second and the third pages of a root of three pages of
/// children, in two worlds whose `ecs.spatial.page_merge_fill` are 0 and 0.45: the pages
/// differ, the placements do not.
#[test]
fn page_merge_fill_shapes_the_table() -> Outcome {
    let mut seen = Vec::new();
    for fill in [0.0, 0.45] {
        let mut world = world()?;
        world
            .resource_mut::<HierarchyTable>()?
            .rules
            .page_merge_fill = fill;
        let room = u32::try_from(room(&world)?)?;
        let root = tree(&mut world, 3 * room + 1, 3 * room)?;
        // The pages are full after the batch: six in ten children of the second page, then of
        // the third, taken off; the third, under the fill, has a neighbour with the room.
        let order = walk(&world)?;
        let (page, taken) = (usize::try_from(room)?, usize::try_from(room * 6 / 10)?);
        for first in [page, 2 * page] {
            for &leaf in order.iter().skip(first).take(taken) {
                world.destroy_now(leaf)?;
            }
        }
        propagate(&mut world)?;
        checked(&world)?;
        let left: Vec<EntityHandle> = walk(&world)?;
        assert!(is_exact(&mut world, &left)?);
        let globals: Vec<GlobalPlacement> = left
            .iter()
            .map(|&entity| read::<GlobalPlacement>(&mut world, entity))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect();
        seen.push((world.hierarchy_status()?.pages, left, globals, root));
    }
    let (merged, kept) = (&seen[1], &seen[0]);
    assert!(merged.0 < kept.0, "{} against {}", merged.0, kept.0);
    let mut a: Vec<_> = kept.1.iter().zip(&kept.2).collect();
    let mut b: Vec<_> = merged.1.iter().zip(&merged.2).collect();
    a.sort_by_key(|(entity, _)| **entity);
    b.sort_by_key(|(entity, _)| **entity);
    assert_eq!(a.len(), b.len());
    for ((_, x), (_, y)) in a.iter().zip(&b) {
        assert!(SameBits::same_bits(*x, *y));
    }
    Ok(())
}

/// The rank at which the system `destroy_ranked` destroys an entity: the tests give it in the
/// order of the ranks, so that the order of the rows is that of the ranks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, crate::Component)]
#[reflect(name = "doomed.rank")]
struct Doomed {
    rank: u32,
}

/// The types of the ranks of destruction.
static DOOMED: ComponentSet = crate::component_set!(doomed: Doomed);

/// Destroys every entity that has a rank, by deferred changes, in the order of its rows, which
/// the tests make the order of the ranks: all in one application. Each row the view gives says
/// itself (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 1): the order of the records is that of the
/// rows, whatever the size of the blocks.
#[crate::system(module = "doomed", always)]
fn destroy_ranked(
    mut doomed: Query<'_, &Doomed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    doomed.for_each_chunk(|view| {
        for (_, entity) in view.rows() {
            deferred.destroy(entity);
        }
    })
}

/// A world of the ranks of destruction, which keeps its hierarchy as every world.
fn doomed_world() -> Result<TestWorld, EcsError> {
    TestWorld::new(&[&DOOMED], &[], &page_rules())
}

/// The slots of the run of the node of `root`, in the order of the walk: its entity and depth.
fn run_of(world: &World, root: EntityHandle) -> Result<Vec<(EntityHandle, u16)>, EcsError> {
    let table = world.resource::<HierarchyTable>()?;
    let bit = table
        .number_of(root, &[])
        .and_then(|node| table.bit_of(node))
        .ok_or(EcsError::NoSuchRow)?;
    let mut walk = table.slots_from(bit);
    let top = walk
        .next()
        .map(|(_, slot)| slot.depth)
        .ok_or(EcsError::NoSuchRow)?;
    let mut run = vec![(root, top)];
    run.extend(
        walk.map(|(_, slot)| (slot.entity, slot.depth))
            .take_while(|&(_, depth)| depth > top),
    );
    Ok(run)
}

/// A tree of a thousand nodes, between two others, destroyed in one application from its
/// leaves up: no more slots moved than the tree and the pages of its two ends, and no slot read
/// twice by the removals — the root, highest, takes the run of all its removed descendants.
#[test]
fn a_tree_destroyed_leaves_first_moves_no_more_than_its_size() -> Outcome {
    let mut world = doomed_world()?;
    tree(&mut world, 300, 3)?;
    let root = tree(&mut world, 1000, 4)?;
    tree(&mut world, 300, 3)?;
    let run = run_of(&world, root)?;
    let deepest = run
        .iter()
        .map(|&(_, depth)| u32::from(depth))
        .max()
        .unwrap_or(0);
    let size = u32::try_from(run.len())?;
    let mut ranked = Vec::with_capacity(run.len());
    for (at, &(entity, depth)) in run.iter().enumerate() {
        ranked.push((
            (deepest - u32::from(depth)) * size + u32::try_from(at)?,
            entity,
        ));
    }
    // Given in the order of the ranks: the rows of the ranked entities follow it.
    ranked.sort_unstable();
    for (rank, entity) in ranked {
        world.insert_now(entity, Doomed { rank })?;
    }
    let before = world.hierarchy_status()?;
    let read = world
        .resource::<HierarchyTable>()?
        .probes
        .slots_removed_read;
    world.run(&DESTROY_RANKED)?;
    let after = world.hierarchy_status()?;
    assert_eq!(before.nodes - after.nodes, size);
    let moved = after.slots_moved - before.slots_moved;
    assert!(moved <= u64::from(size) + 2 * room(&world)?, "{moved}");
    let read = world
        .resource::<HierarchyTable>()?
        .probes
        .slots_removed_read
        - read;
    assert_eq!(read, u64::from(size));
    checked(&world)
}

/// Every other leaf of a root of three pages of children destroyed in one application: each
/// page touched is closed once, so the slots moved are no more than the pages hold, and the
/// leaves left are exact.
#[test]
fn leaves_destroyed_together_close_each_page_once() -> Outcome {
    let mut world = doomed_world()?;
    let room = room(&world)?;
    let root = wide_tree(&mut world, 3)?;
    let run = run_of(&world, root)?;
    for (at, &(leaf, _)) in run.iter().enumerate().skip(1).step_by(2) {
        world.insert_now(
            leaf,
            Doomed {
                rank: u32::try_from(at)?,
            },
        )?;
    }
    let before = world.hierarchy_status()?;
    world.run(&DESTROY_RANKED)?;
    let after = world.hierarchy_status()?;
    let moved = after.slots_moved - before.slots_moved;
    assert!(moved <= (u64::from(before.pages) + 1) * room, "{moved}");
    propagate(&mut world)?;
    let left = walk(&world)?;
    assert!(is_exact(&mut world, &left)?);
    checked(&world)
}

/// The deepest depth lowered to eight: a chain from depth 0 to 7 with a leaf at depth 8, and a
/// placed tree of two nodes, a root between two other roots. The tree attached under the node
/// at depth 7 by `insert_now(ParentLink)` would reach depth 9: the keeper refuses it, counts
/// it, leaves it a root with its child; then `set_parent_now` refuses it before any change. The
/// roots beside it gain no link, the leaf keeps its own, the table and the placements are exact.
/// The tree refused is then attached elsewhere, under the root before it, where it fits
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 points 9 and 13 (f)).
#[test]
fn a_subtree_too_deep_is_refused_by_both_ways() -> Outcome {
    let mut world = world()?;
    world.resource_mut::<HierarchyTable>()?.set_deepest(8);
    let mut chain = vec![spawn(&mut world, local(0.0, 0.1), None)?];
    for at in 1..8_u32 {
        let above = chain.last().copied();
        chain.push(spawn(&mut world, local(f64::from(at), 0.1), above)?);
    }
    let deep = *chain.last().ok_or(EcsError::NoSuchRow)?;
    let leaf = spawn(&mut world, local(9.0, 0.1), Some(deep))?;
    let before = spawn(&mut world, local(11.0, 0.2), None)?;
    let moved = spawn(&mut world, local(12.0, 0.2), None)?;
    let below = spawn(&mut world, local(13.0, 0.2), Some(moved))?;
    let after = spawn(&mut world, local(14.0, 0.2), None)?;
    spawn(&mut world, local(15.0, 0.2), Some(after))?;
    propagate(&mut world)?;
    let refused = world.hierarchy_status()?.links_refused;
    world.insert_now(moved, crate::spatial::ParentLink { parent: deep })?;
    assert_eq!(world.hierarchy_status()?.links_refused, refused + 1);
    assert_eq!(world.parent_of(moved)?, None);
    assert_eq!(world.parent_of(below)?, Some(moved));
    assert_eq!(world.parent_of(before)?, None);
    assert_eq!(world.parent_of(after)?, None);
    assert_eq!(world.parent_of(leaf)?, Some(deep));
    checked(&world)?;
    let refusal = world.set_parent_now(moved, Some(deep), ChildPlace::Last);
    assert!(matches!(
        refusal,
        Err(EcsError::ParentRefused(
            crate::spatial::ParentRefusal::TooDeep
        ))
    ));
    assert_eq!(world.parent_of(moved)?, None);
    assert_eq!(world.parent_of(below)?, Some(moved));
    propagate(&mut world)?;
    let all: Vec<EntityHandle> = chain
        .iter()
        .copied()
        .chain([leaf, before, moved, below, after])
        .collect();
    assert!(is_exact(&mut world, &all)?);
    checked(&world)?;
    world.set_parent_now(moved, Some(before), ChildPlace::Last)?;
    assert_eq!(world.parent_of(moved)?, Some(before));
    assert_eq!(world.parent_of(below)?, Some(moved));
    checked(&world)?;
    propagate(&mut world)?;
    assert!(is_exact(&mut world, &all)?);
    Ok(())
}

/// New archetypes that hold a link, each in an application that asks nothing else of the
/// keeper, the room of the plan made large beforehand so that it does not grow: a rank given to
/// each child of a root, every other one after its `Placement` is taken off. The account of the
/// table follows the room of the list of the archetypes that hold a link, which grows in the
/// test: a recount after each application finds it as it was (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31
/// point 13 (c)).
#[test]
fn a_new_linked_archetype_is_counted() -> Outcome {
    let mut world = doomed_world()?;
    let root = tree(&mut world, 5, 4)?;
    let children: Vec<EntityHandle> = run_of(&world, root)?
        .iter()
        .skip(1)
        .map(|&(entity, _)| entity)
        .collect();
    let keys = keys(&world)?;
    let room = usize::try_from(room(&world)?)?;
    {
        let table = world.resource::<HierarchyTable>()?;
        table.reserve_plan(room, room, room);
        table.recount();
    }
    let linked_room = |world: &World| -> Result<usize, EcsError> {
        let table = world.resource::<HierarchyTable>()?;
        let work = table.work.try_borrow().map_err(|_| EcsError::Busy)?;
        Ok(work.linked.capacity())
    };
    let first_room = linked_room(&world)?;
    let still = |world: &World| -> Outcome {
        let table = world.resource::<HierarchyTable>()?;
        let counted = table.counted.load(Ordering::Relaxed);
        table.recount();
        assert_eq!(table.counted.load(Ordering::Relaxed), counted);
        Ok(())
    };
    for (at, &child) in children.iter().enumerate() {
        if at % 2 == 1 {
            world.remove_now(child, keys.placement)?;
        }
        still(&world)?;
        world.insert_now(child, Doomed { rank: 0 })?;
        still(&world)?;
    }
    // The room of the list did change in the test: the account had something to follow.
    assert_ne!(linked_room(&world)?, first_room);
    Ok(())
}
