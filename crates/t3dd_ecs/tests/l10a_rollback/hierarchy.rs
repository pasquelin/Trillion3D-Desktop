//! The tests of the lot ecs-L10a of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md` for the hierarchy (`020-decoupage-en-lots.md` precision 75 points
//! 10 and 21): a going back gives `ParentLink` back and the keeper builds its table again from
//! the records; the order of the siblings is not a simulated state — neither the placements of
//! the world nor the fingerprints depend on it —; and only a type rebuilt from others leaves the
//! fingerprints.

use t3dd_base::TickIndex;
use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_collections::ContentHash;
use t3dd_ecs::rollback::RollbackScope;
use t3dd_ecs::spatial::{
    ChildPlace, GlobalPlacement, HierarchyDepth, HierarchyLinks, PROPAGATE, ParentLink, Placement,
    SPATIAL_TYPES,
};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentFilter, ComponentSet, EcsError, EntityHandle,
    FingerprintForm, IdentityKeys, ReflectedValues, Role, TestWorld, TypeRegistry, World, codes,
};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_reflect::Reflect;

use crate::support::{REWIND, Tag, open_window, read, step};

/// A placement at `position`, turned by `turn` and scaled by `scale`.
fn placement(position: [f64; 3], turn: f32, scale: [f32; 3]) -> Placement {
    Placement {
        position: WorldPosition::from_array(position),
        rotation: Quat::from_axis_angle(Vec3::new(0.3, 0.8, 0.5).normalize(), turn),
        scale: Vec3::from_array(scale),
    }
}

/// An entity placed `local`, under `parent` if any.
fn spawn(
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

/// A test world of the module `spatial` and of the types of the tests.
fn tree_world() -> Result<TestWorld, EcsError> {
    TestWorld::new(
        &[&SPATIAL_TYPES, &REWIND],
        &[],
        &t3dd_ecs::test_support::test_rules(),
    )
}

/// Plays the step `tick`: `play`, then the propagation, then the photo.
fn tick(
    world: &mut TestWorld,
    tick: u64,
    play: impl FnOnce(&mut World) -> Result<(), EcsError>,
) -> Outcome {
    step(world, tick, play)?;
    world.run(&PROPAGATE)?;
    world.capture_now()?;
    Ok(())
}

/// The children of `parent`, in the order the table gives them.
fn children(world: &World, parent: EntityHandle) -> Outcome<Vec<EntityHandle>> {
    let mut out = Vec::new();
    world.for_each_child(parent, &mut |child, _| out.push(child))?;
    Ok(out)
}

/// The global placement of each of `entities`, by its bits.
fn globals(world: &World, entities: &[EntityHandle]) -> Outcome<Vec<Option<GlobalPlacement>>> {
    entities
        .iter()
        .map(|entity| read::<GlobalPlacement>(world, *entity))
        .collect()
}

/// A parent, eight children attached in the order `order` gives, and two grandchildren under
/// each child; the parent, then the children in the order of their making, then the
/// grandchildren.
fn family(world: &mut World, order: &[usize; 8]) -> Outcome<Vec<EntityHandle>> {
    let parent = spawn(
        world,
        placement([1.0, 2.0, 3.0], 0.3, [1.0, 2.0, 1.0]),
        None,
    )?;
    let mut kids = Vec::new();
    for at in 0..8_u32 {
        let local = placement(
            [f64::from(at), 1.0, 0.5],
            0.1 * f32::from(u16::try_from(at)?),
            [1.0; 3],
        );
        kids.push(spawn(world, local, None)?);
    }
    for &at in order {
        let kid = *kids.get(at).ok_or("a child")?;
        world.set_parent_now(kid, Some(parent), ChildPlace::Last)?;
    }
    let mut all = vec![parent];
    all.extend(&kids);
    for kid in kids {
        for at in 0..2_u32 {
            let local = placement([0.5, f64::from(at), 0.0], 0.4, [1.0, 1.0, 3.0]);
            all.push(spawn(world, local, Some(kid))?);
        }
    }
    // A stable identity each, by its rank: what the complete fingerprint of the content reads.
    for (rank, entity) in all.iter().enumerate() {
        let bits = u128::try_from(rank)? + 1;
        world.insert_now(
            *entity,
            t3dd_ecs::StableIdentity(t3dd_base::StableId::from_bits(bits)),
        )?;
    }
    Ok(all)
}

/// A going back longer than all those before it takes no memory in a world of placements, and every
/// entity it moved jumps. Fault caught: a list of the entities moved that grows with the steps
/// undone.
#[test]
fn a_longer_rollback_of_placements_allocates_nothing() -> Outcome {
    let mut world = tree_world()?;
    let mut made = Vec::new();
    for at in 0..70_u32 {
        let local = placement([f64::from(at), 0.0, 0.0], 0.0, [1.0; 3]);
        made.push(spawn(&mut world, local, None)?);
    }
    open_window(&mut world, 16, RollbackScope::All)?;
    for steps in [1_u32, 2, 12] {
        for at in 1..=steps {
            step(&mut world, u64::from(at), |world| {
                for entity in &made {
                    let local = placement([0.0, f64::from(at), 0.0], 0.0, [1.0; 3]);
                    world.insert_now(*entity, local)?;
                }
                Ok(())
            })?;
        }
        let mut gone_back = Ok(());
        let count = allocations_of!(|| {
            gone_back = world
                .rollback_to(TickIndex(0))
                .and_then(|_| world.mark_rollback_jumps());
        });
        gone_back?;
        // The first ones take the other places they need.
        assert!(steps < 12 || count == 0, "{count}");
        for entity in &made {
            assert!(world.jumped(*entity)?);
            world.clear_jump_now(*entity)?;
        }
    }
    Ok(())
}

#[test]
fn rollback_restores_the_hierarchy_table() -> Outcome {
    let mut world = tree_world()?;
    let root = spawn(&mut world, placement([0.0; 3], 0.0, [1.0; 3]), None)?;
    let other = spawn(&mut world, placement([5.0; 3], 0.2, [1.0; 3]), None)?;
    let first = spawn(&mut world, placement([1.0; 3], 0.1, [1.0; 3]), Some(root))?;
    let second = spawn(&mut world, placement([2.0; 3], 0.1, [1.0; 3]), Some(root))?;
    world.run(&PROPAGATE)?;
    open_window(&mut world, 16, RollbackScope::All)?;
    let before = globals(&world, &[root, other, first, second])?;
    // A parent replaced, a parent taken off.
    tick(&mut world, 1, |world| {
        world.set_parent_now(first, Some(other), ChildPlace::Last)
    })?;
    tick(&mut world, 2, |world| {
        world.set_parent_now(second, None, ChildPlace::Last)
    })?;
    assert_eq!(world.parent_of(first)?, Some(other));
    assert_eq!(world.parent_of(second)?, None);
    world.rollback_to(TickIndex(0))?;
    // The links given back, and the table built again from them.
    assert_eq!(world.parent_of(first)?, Some(root));
    assert_eq!(world.parent_of(second)?, Some(root));
    let mut back = children(&world, root)?;
    back.sort();
    let mut expected = vec![first, second];
    expected.sort();
    assert_eq!(back, expected);
    assert!(children(&world, other)?.is_empty());
    world.run(&PROPAGATE)?;
    assert_eq!(globals(&world, &[root, other, first, second])?, before);
    Ok(())
}

#[test]
fn rollback_brings_back_a_destroyed_part_of_a_tree() -> Outcome {
    let mut world = tree_world()?;
    let all = family(&mut world, &[0, 1, 2, 3, 4, 5, 6, 7])?;
    world.run(&PROPAGATE)?;
    open_window(&mut world, 16, RollbackScope::All)?;
    tick(&mut world, 1, |_| Ok(()))?;
    let before = globals(&world, &all)?;
    let parent = *all.first().ok_or("the parent")?;
    let (kid, grandchild) = (*all.get(2).ok_or("a child")?, *all.get(12).ok_or("a leaf")?);
    // A leaf destroyed, then a child whose children the keeper detaches.
    tick(&mut world, 2, |world| world.destroy_now(grandchild))?;
    tick(&mut world, 3, |world| world.destroy_now(kid))?;
    world.rollback_to(TickIndex(1))?;
    assert!(world.contains(kid) && world.contains(grandchild));
    assert_eq!(world.parent_of(kid)?, Some(parent));
    for (rank, entity) in all.iter().enumerate().skip(9) {
        let child = *all.get(1 + (rank - 9) / 2).ok_or("its parent")?;
        assert_eq!(world.parent_of(*entity)?, Some(child), "{rank}");
    }
    let mut back = children(&world, parent)?;
    back.sort();
    let mut kids = all.get(1..9).ok_or("the children")?.to_vec();
    kids.sort();
    assert_eq!(back, kids);
    world.run(&PROPAGATE)?;
    assert_eq!(globals(&world, &all)?, before);
    Ok(())
}

#[test]
fn rollback_same_world_placement_whatever_sibling_order() -> Outcome {
    let orders = [[0, 1, 2, 3, 4, 5, 6, 7], [7, 3, 5, 1, 0, 6, 2, 4]];
    let mut seen = Vec::new();
    for order in &orders {
        let mut world = tree_world()?;
        let all = family(&mut world, order)?;
        world.run(&PROPAGATE)?;
        open_window(&mut world, 16, RollbackScope::All)?;
        tick(&mut world, 1, |_| Ok(()))?;
        let at_one = globals(&world, &all)?;
        let first_parent = *all.first().ok_or("the parent")?;
        let order_at_one = children(&world, first_parent)?;
        for at in 2..6_u64 {
            tick(&mut world, at, |world| {
                for (rank, entity) in all.iter().enumerate().step_by(3) {
                    let shift = f64::from(u32::try_from(rank).unwrap_or(0))
                        + f64::from(u32::try_from(at).unwrap_or(0));
                    world.insert_now(*entity, placement([shift, 0.0, 1.0], 0.2, [1.0; 3]))?;
                }
                Ok(())
            })?;
        }
        // In the window, the parents change: children detached and attached again in another
        // order, one under another parent, a subtree destroyed.
        let kids = all.get(1..9).ok_or("the children")?.to_vec();
        tick(&mut world, 6, |world| {
            for kid in kids.iter().rev() {
                world.set_parent_now(*kid, None, ChildPlace::Last)?;
            }
            for kid in kids.iter().rev() {
                world.set_parent_now(*kid, Some(first_parent), ChildPlace::Last)?;
            }
            world.set_parent_now(kids[1], Some(kids[0]), ChildPlace::First)
        })?;
        tick(&mut world, 7, |world| world.destroy_now(kids[2]))?;
        world.rollback_to(TickIndex(1))?;
        world.run(&PROPAGATE)?;
        let after = globals(&world, &all)?;
        assert_eq!(after, at_one);
        seen.push((after, order_at_one));
    }
    let [(first, first_order), (second, second_order)] = &seen[..] else {
        return Err("two worlds".into());
    };
    // The same world placement, bit for bit, though the order of the siblings the two worlds
    // started from differs.
    assert_eq!(first, second);
    assert_ne!(first_order, second_order);
    Ok(())
}

/// The fingerprints of `world`: the complete one of its content, and the one of each
/// component. The form `layout` of the complete fingerprint reads the rank of each row in its
/// archetype, which the order of the arrivals in the group of a depth moves: it is not the one
/// compared here (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft).
fn prints(world: &World) -> Outcome<(ContentHash, Vec<(&'static str, ContentHash)>)> {
    let mut out = [("", ContentHash::of(b"")); 64];
    let written =
        world.fingerprint_components(&ComponentFilter::All, IdentityKeys::Identity, &mut out)?;
    assert_eq!(written.written, written.total);
    Ok((
        world.fingerprint(FingerprintForm::Content)?,
        out.get(..written.written)
            .map(<[_]>::to_vec)
            .unwrap_or_default(),
    ))
}

#[test]
fn fingerprint_ignores_sibling_order_and_node_number() -> Outcome {
    let mut plain = tree_world()?;
    family(&mut plain, &[0, 1, 2, 3, 4, 5, 6, 7])?;
    plain.run(&PROPAGATE)?;
    // The siblings attached in another order.
    let mut shuffled = tree_world()?;
    family(&mut shuffled, &[7, 3, 5, 1, 0, 6, 2, 4])?;
    shuffled.run(&PROPAGATE)?;
    assert_eq!(prints(&plain)?, prints(&shuffled)?);
    // The tree undone and made again: other node numbers, the same fingerprints.
    let mut remade = tree_world()?;
    let all = family(&mut remade, &[0, 1, 2, 3, 4, 5, 6, 7])?;
    let parent = *all.first().ok_or("the parent")?;
    for kid in all.get(1..9).ok_or("the children")? {
        remade.set_parent_now(*kid, None, ChildPlace::Last)?;
    }
    for kid in all.get(1..9).ok_or("the children")? {
        remade.set_parent_now(*kid, Some(parent), ChildPlace::Last)?;
    }
    remade.run(&PROPAGATE)?;
    assert_eq!(prints(&plain)?, prints(&remade)?);
    // A child under another parent: another world, other fingerprints.
    let mut moved = tree_world()?;
    let all = family(&mut moved, &[0, 1, 2, 3, 4, 5, 6, 7])?;
    let (kid, other) = (*all.get(1).ok_or("a child")?, *all.get(2).ok_or("a child")?);
    moved.set_parent_now(kid, Some(other), ChildPlace::Last)?;
    moved.run(&PROPAGATE)?;
    let (moved_content, moved_parts) = prints(&moved)?;
    let (plain_content, plain_parts) = prints(&plain)?;
    assert_ne!(plain_content, moved_content);
    assert_ne!(plain_parts, moved_parts);
    Ok(())
}

/// A type of the tests written by hand, to declare out of the fingerprints.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "prints.cache")]
struct Cache(u32);

/// The freeze of the module `set`.
fn freeze_of(set: &'static ComponentSet) -> Result<(), EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(set);
    types.freeze().map(|_| ())
}

static RUNTIME: ComponentDecl = ComponentDecl::of::<Cache>().out_of_fingerprints();
static RUNTIME_SET: ComponentSet = ComponentSet {
    module: "prints",
    components: &[&RUNTIME],
};
static PREDICTED: ComponentDecl = ComponentDecl::of::<Cache>()
    .with_role(Role::Derived)
    .predicted::<Cache>()
    .out_of_fingerprints();
static PREDICTED_SET: ComponentSet = ComponentSet {
    module: "prints",
    components: &[&PREDICTED],
};
static REPLICATED: ComponentDecl = ComponentDecl::of::<Cache>()
    .with_role(Role::Derived)
    .replicated()
    .out_of_fingerprints();
static REPLICATED_SET: ComponentSet = ComponentSet {
    module: "prints",
    components: &[&REPLICATED],
};
static REBUILT: ComponentDecl = ComponentDecl::of::<Cache>()
    .with_role(Role::Derived)
    .out_of_fingerprints();
static REBUILT_SET: ComponentSet = ComponentSet {
    module: "prints",
    components: &[&REBUILT],
};

#[test]
fn out_of_fingerprints_refused_on_kept_or_compared_state() -> Outcome {
    for set in [&RUNTIME_SET, &PREDICTED_SET, &REPLICATED_SET] {
        let refused = freeze_of(set).err().ok_or("refused")?;
        assert_eq!(
            t3dd_base::HasErrorCode::code(&refused),
            codes::DECLARATION_REFUSED
        );
    }
    freeze_of(&REBUILT_SET)?;
    // The links of the hierarchy: out of the fingerprints, accepted.
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.freeze()?;
    assert!(!t3dd_ecs::spatial::HierarchyLinks::DECL.fingerprinted);
    Ok(())
}

/// The values the graveyard of the type of `decl` keeps under the step 2.
fn kept_at_two(world: &World, decl: &ComponentDecl) -> Outcome<u32> {
    let key = world.types().key_of_decl(decl).ok_or("a type")?;
    Ok(t3dd_ecs::test_support::grave_values(world, key, 2))
}

#[test]
fn an_unfollowed_parent_destroyed_with_a_child_leaves_nothing() -> Outcome {
    let mut world = tree_world()?;
    // The scope `marked`, no switch on: nothing is followed.
    open_window(&mut world, 16, RollbackScope::Marked)?;
    let child = spawn(&mut world, placement([1.0, 0.0, 0.0], 0.0, [1.0; 3]), None)?;
    tick(&mut world, 1, |_| Ok(()))?;
    // A parent born in the step, the child attached under it, the parent destroyed: its
    // keeper detaches the child while the destruction is told (a change inside the change),
    // which notes the death; the change is judged once, at its end.
    tick(&mut world, 2, |world| {
        let parent = world.create_now(&mut ReflectedValues(&[(Tag::DECL, &Tag(5))]))?;
        world.set_parent_now(child, Some(parent), ChildPlace::Last)?;
        world.destroy_now(parent)
    })?;
    for decl in [
        Tag::DECL,
        ParentLink::DECL,
        HierarchyLinks::DECL,
        HierarchyDepth::DECL,
    ] {
        assert_eq!(kept_at_two(&world, decl)?, 0, "{decl:?}");
    }
    Ok(())
}

#[test]
fn lost_links_of_the_hierarchy_leave_the_graveyard() -> Outcome {
    let mut world = tree_world()?;
    open_window(&mut world, 16, RollbackScope::All)?;
    let parent = spawn(&mut world, placement([0.0, 1.0, 0.0], 0.0, [1.0; 3]), None)?;
    let child = spawn(
        &mut world,
        placement([1.0, 0.0, 0.0], 0.0, [1.0; 3]),
        Some(parent),
    )?;
    tick(&mut world, 1, |_| Ok(()))?;
    // Both followed; the child detached: the links and the depth the keeper rebuilds leave
    // the graveyard (never given back), the link the child lost stays.
    tick(&mut world, 2, |world| {
        world.set_parent_now(child, None, ChildPlace::Last)
    })?;
    assert_eq!(kept_at_two(&world, HierarchyLinks::DECL)?, 0);
    assert_eq!(kept_at_two(&world, HierarchyDepth::DECL)?, 0);
    assert_eq!(kept_at_two(&world, ParentLink::DECL)?, 1);
    // The going back is exact all the same.
    world.rollback_to(TickIndex(1))?;
    assert_eq!(world.parent_of(child)?, Some(parent));
    Ok(())
}
