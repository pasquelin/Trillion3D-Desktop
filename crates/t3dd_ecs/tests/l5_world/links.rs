//! The links applied by the node of plan (docs/design/ecs.md §3.18, §3.22.4): the cleanup of
//! a target destroyed under its three rules, in the order of the names of the types, a cascade
//! that destroys each entity once, and the siblings of an ordered link kept in the order of
//! their key.

use std::sync::{Arc, RwLock};
use t3dd_base::test_support::Outcome;

use t3dd_ecs::{
    AppliedFrom, EcsError, EntityHandle, StructureKind, StructureObserver, StructureRecord, World,
    WriterId,
};

use crate::apply::deferred_world;
use crate::script::Census;
use crate::support::{
    Bundle, CHUNK_SIZES, ChildOf, Holds, MOODY, Mood, PartOf, Remembers, WARM_ROUNDS,
    steady_allocations, type_key,
};

/// The records an observer saw, in their order: the kind and the entity of each.
#[derive(Clone, Default)]
struct Journal {
    seen: Arc<RwLock<Vec<(StructureKind, EntityHandle)>>>,
}

impl Journal {
    /// The records seen since the last call, taken.
    fn take(&self) -> Vec<(StructureKind, EntityHandle)> {
        self.seen
            .write()
            .map(|mut seen| core::mem::take(&mut *seen))
            .unwrap_or_default()
    }
}

impl StructureObserver for Journal {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        if let Ok(mut seen) = self.seen.write() {
            seen.extend(
                records
                    .iter()
                    .map(|record| (record.kind(), record.entity())),
            );
        }
    }
}

/// The targets of `source` by the link `L`, in the order of its links.
fn targets_of<L: t3dd_ecs::Component>(
    world: &World,
    source: EntityHandle,
) -> Result<Vec<EntityHandle>, EcsError> {
    let mut targets = Vec::new();
    world.for_each_target(type_key::<L>(world)?, source, &mut |target, _| {
        targets.push(target)
    })?;
    Ok(targets)
}

/// The sources of `target` by the link `L`, in the order of its ring.
fn sources_of<L: t3dd_ecs::Component>(
    world: &World,
    target: EntityHandle,
) -> Result<Vec<EntityHandle>, EcsError> {
    let mut sources = Vec::new();
    world.for_each_source(type_key::<L>(world)?, target, &mut |source, _| {
        sources.push(source)
    })?;
    Ok(sources)
}

/// The two records of a pair unlinked from `source` to `target`.
fn unlinked(source: EntityHandle, target: EntityHandle) -> [(StructureKind, EntityHandle); 2] {
    [
        (StructureKind::Unrelate, source),
        (StructureKind::LinkTarget, target),
    ]
}

/// Records `f` in one block of `writer`, then applies it.
fn deferred(
    world: &mut World,
    writer: WriterId,
    f: &mut dyn FnMut(&mut t3dd_ecs::DeferredWriter<'_>),
) -> Result<t3dd_ecs::ApplyReport, EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, f)?;
    world.write_queued_now()
}

/// `count` entities created at once.
fn entities(world: &mut World, count: u16) -> Result<Vec<EntityHandle>, EcsError> {
    (0..count)
        .map(|at| world.create_now(&mut Bundle::at(f32::from(at))))
        .collect()
}

#[test]
fn relation_cascade_destroys_once() -> Outcome {
    let (mut world, census, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let journal = Journal::default();
    world.add_structure_observer(Box::new(journal.clone()));
    let made = entities(&mut world, 5)?;
    let (a, b, c, d, keep) = (made[0], made[1], made[2], made[3], made[4]);
    // A is a part of B, B a part of A: a cycle. C and D are parts of A; D is also a child of C.
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.relate(a, b, PartOf);
        deferred.relate(b, a, PartOf);
        deferred.relate(c, a, PartOf);
        deferred.relate(d, c, ChildOf { order: 0 });
        deferred.relate(keep, d, Holds);
    })?;
    // B destroyed: A with it, then C, then D, each once; the link of the kept entity removed.
    let report = deferred(&mut world, writers[0], &mut |deferred| {
        deferred.destroy(b);
        // Twice in the same block: the second finds it gone.
        deferred.destroy(b);
        deferred.destroy(a);
    })?;
    assert_eq!(report.destroyed, 4);
    let seen: Vec<EntityHandle> = journal
        .take()
        .into_iter()
        .filter(|(kind, _)| *kind == StructureKind::Destroy)
        .map(|(_, entity)| entity)
        .collect();
    assert_eq!(seen.len(), 4);
    for entity in [a, b, c, d] {
        assert_eq!(seen.iter().filter(|seen| **seen == entity).count(), 1);
        assert!(!world.contains(entity));
    }
    assert_eq!(census.live(), [keep]);
    assert!(targets_of::<Holds>(&world, keep)?.is_empty());
    assert_eq!(world.status()?.links, 0);
    Ok(())
}

#[test]
fn a_source_of_many_targets_loses_each_destroyed_target() -> Outcome {
    many_targets_destroyed(&mut destroy_deferred)
}

#[test]
fn a_source_of_many_targets_loses_each_target_destroyed_at_once() -> Outcome {
    many_targets_destroyed(&mut destroy_at_once)
}

/// What destroys a list of entities of a world, with its writer.
type Destroyer<'a> = dyn FnMut(&mut World, WriterId, &[EntityHandle]) -> Result<(), EcsError> + 'a;

/// Destroys `doomed` by records of `writer`, applied.
fn destroy_deferred(
    world: &mut World,
    writer: WriterId,
    doomed: &[EntityHandle],
) -> Result<(), EcsError> {
    deferred(world, writer, &mut |deferred| {
        for &entity in doomed {
            deferred.destroy(entity);
        }
    })
    .map(drop)
}

/// Destroys `doomed` at once, one by one.
fn destroy_at_once(
    world: &mut World,
    _: WriterId,
    doomed: &[EntityHandle],
) -> Result<(), EcsError> {
    doomed
        .iter()
        .try_for_each(|&entity| world.destroy_now(entity))
}

/// A source holds and remembers five targets, two others hold or remember the middle one
/// and one more each; `destroy` destroys the middle one, then one of its sources, then the
/// four other targets: only their pairs go, in the order of their sources, those held
/// removed, those remembered left dangling; the pairs left dangling hurt none of the others,
/// nor a link made after them.
fn many_targets_destroyed(destroy: &mut Destroyer<'_>) -> Outcome {
    let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let journal = Journal::default();
    world.add_structure_observer(Box::new(journal.clone()));
    let made = entities(&mut world, 9)?;
    let (holder, other, third, fresh, targets) = (made[0], made[1], made[2], made[3], &made[4..]);
    let middle = targets[2];
    // The holder holds and remembers five targets; the other holds and remembers the middle
    // one, and remembers the first; the third remembers the middle one and the last.
    deferred(&mut world, writers[0], &mut |deferred| {
        for &target in targets {
            deferred.relate(holder, target, Holds);
            deferred.relate(holder, target, Remembers);
        }
        deferred.relate(other, middle, Holds);
        deferred.relate(other, middle, Remembers);
        deferred.relate(other, targets[0], Remembers);
        deferred.relate(third, middle, Remembers);
        deferred.relate(third, targets[4], Remembers);
    })?;
    journal.take();
    // The middle one destroyed: only its pairs go, the others keep their order; `remove` takes
    // its pairs in the order of its sources, then `keep_dangling` leaves its own.
    destroy(&mut world, writers[0], &[middle])?;
    let mut expected = vec![(StructureKind::Destroy, middle)];
    for source in [holder, other, holder, other, third] {
        expected.extend(unlinked(source, middle));
    }
    assert_eq!(journal.take(), expected);
    let kept = [targets[0], targets[1], targets[3], targets[4]];
    assert_eq!(targets_of::<Holds>(&world, holder)?, kept);
    assert!(targets_of::<Holds>(&world, other)?.is_empty());
    let dangling = EntityHandle::DANGLING;
    let remembered = [targets[0], targets[1], dangling, targets[3], targets[4]];
    assert_eq!(targets_of::<Remembers>(&world, holder)?, remembered);
    assert_eq!(
        targets_of::<Remembers>(&world, other)?,
        [dangling, targets[0]]
    );
    assert_eq!(
        targets_of::<Remembers>(&world, third)?,
        [dangling, targets[4]]
    );
    // One of its sources destroyed, then another linked to a new target: the pairs of the
    // other targets and of the other sources stay as they were.
    destroy(&mut world, writers[0], &[other])?;
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.relate(third, fresh, Remembers);
    })?;
    assert_eq!(targets_of::<Remembers>(&world, holder)?, remembered);
    assert_eq!(
        targets_of::<Remembers>(&world, third)?,
        [dangling, targets[4], fresh]
    );
    assert_eq!(sources_of::<Remembers>(&world, targets[0])?, [holder]);
    assert_eq!(
        sources_of::<Remembers>(&world, targets[4])?,
        [holder, third]
    );
    assert_eq!(sources_of::<Remembers>(&world, fresh)?, [third]);
    for &target in &kept {
        assert_eq!(sources_of::<Holds>(&world, target)?, [holder]);
    }
    // Every other target destroyed: no pair held is left, every pair remembered dangles.
    destroy(&mut world, writers[0], &kept)?;
    assert!(targets_of::<Holds>(&world, holder)?.is_empty());
    assert_eq!(targets_of::<Remembers>(&world, holder)?, [dangling; 5]);
    assert_eq!(
        targets_of::<Remembers>(&world, third)?,
        [dangling, dangling, fresh]
    );
    assert_eq!(world.status()?.links, 8);
    Ok(())
}

#[test]
fn a_destruction_cleans_its_links_in_the_order_of_their_names_and_its_keyed_values() -> Outcome {
    let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let journal = Journal::default();
    world.add_structure_observer(Box::new(journal.clone()));
    let moody = |world: &mut World| {
        world.create_now(&mut Bundle {
            mood: Some(Mood { level: 1.0 }),
            ..Bundle::at(0.0)
        })
    };
    let (doomed, held) = (moody(&mut world)?, moody(&mut world)?);
    let made = entities(&mut world, 4)?;
    let (remembered, holder, rememberer, child) = (made[0], made[1], made[2], made[3]);
    // Linked out of the order of the names of their types.
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.relate(rememberer, doomed, Remembers);
        deferred.relate(holder, doomed, Holds);
        deferred.relate(doomed, remembered, Remembers);
        deferred.relate(doomed, held, Holds);
        deferred.relate(child, doomed, ChildOf { order: 0 });
    })?;
    journal.take();
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.destroy(doomed)
    })?;
    // First the pairs it is the source of, then those that target it, each type in the order
    // of its name: `child_of`, `holds`, `remembers`; then the child of the cascade.
    let mut expected = vec![(StructureKind::Destroy, doomed)];
    expected.extend(unlinked(doomed, held));
    expected.extend(unlinked(doomed, remembered));
    expected.extend(unlinked(child, doomed));
    expected.extend(unlinked(holder, doomed));
    expected.extend(unlinked(rememberer, doomed));
    expected.push((StructureKind::Destroy, child));
    assert_eq!(journal.take(), expected);
    assert_eq!(world.status()?.links, 1);
    // Its keyed value went with it; the other stays.
    assert_eq!(world.status()?.keyed_values, 1);
    assert!(world.has(held, type_key::<Mood>(&world)?)?);
    Ok(())
}

/// A world whose stores of links and of moods are empty, with three entities made at once, its
/// census and its writer: a first destruction finds the stores so, before one is filled.
fn three_plain() -> Result<(World, Census, WriterId, [EntityHandle; 3]), EcsError> {
    let (mut world, census, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let made = entities(&mut world, 3)?;
    Ok((world, census, writers[0], [made[0], made[1], made[2]]))
}

#[test]
fn a_link_the_plan_makes_after_a_destruction_is_cleaned_by_the_next() -> Outcome {
    let (mut world, census, writer, [first, target, part]) = three_plain()?;
    deferred(&mut world, writer, &mut |deferred| {
        deferred.destroy(first);
        deferred.relate(part, target, PartOf);
        deferred.destroy(target);
    })?;
    // The cascade reaches the source of the link made between the two.
    assert!(census.live().is_empty());
    Ok(())
}

#[test]
fn a_keyed_value_the_plan_gives_after_a_destruction_goes_with_its_entity() -> Outcome {
    let (mut world, _, writer, [first, target, _]) = three_plain()?;
    deferred(&mut world, writer, &mut |deferred| {
        deferred.destroy(first);
        deferred.insert(target, Mood { level: 1.0 });
        deferred.destroy(target);
    })?;
    assert_eq!(world.status()?.keyed_values, 0);
    Ok(())
}

#[test]
fn a_keyed_value_created_after_a_destruction_goes_with_its_entity() -> Outcome {
    let (mut world, census, writer, [first, ..]) = three_plain()?;
    deferred(&mut world, writer, &mut |deferred| {
        deferred.destroy(first);
        deferred.create(&mut Bundle {
            mood: Some(Mood { level: 1.0 }),
            ..Bundle::at(2.0)
        });
        deferred.destroy_matching(&MOODY);
    })?;
    assert_eq!(census.live().len(), 2);
    assert_eq!(world.status()?.keyed_values, 0);
    Ok(())
}

#[test]
fn a_link_made_at_once_between_two_applications_is_cleaned_by_the_next() -> Outcome {
    let (mut world, census, writer, [first, target, part]) = three_plain()?;
    deferred(&mut world, writer, &mut |deferred| deferred.destroy(first))?;
    world.relate_now(type_key::<PartOf>(&world)?, part, target, &PartOf)?;
    deferred(&mut world, writer, &mut |deferred| deferred.destroy(target))?;
    assert!(census.live().is_empty());
    Ok(())
}

#[test]
fn a_destroyed_target_follows_the_rule_of_its_link() -> Outcome {
    let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let made = entities(&mut world, 4)?;
    let (target, holder, rememberer, part) = (made[0], made[1], made[2], made[3]);
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.relate(holder, target, Holds);
        deferred.relate(rememberer, target, Remembers);
        deferred.relate(part, target, PartOf);
    })?;
    let report = deferred(&mut world, writers[0], &mut |deferred| {
        deferred.destroy(target)
    })?;
    // `remove`: the link goes; `keep_dangling`: it stays, dangling; `destroy_source`: the
    // source goes.
    assert_eq!(report.destroyed, 2);
    assert!(world.contains(holder) && world.contains(rememberer) && !world.contains(part));
    assert!(targets_of::<Holds>(&world, holder)?.is_empty());
    let remembered = targets_of::<Remembers>(&world, rememberer)?;
    assert_eq!(remembered.len(), 1);
    assert!(!world.contains(remembered[0]));
    Ok(())
}

#[test]
fn a_cascade_under_the_three_rules_allocates_nothing() -> Outcome {
    cascade_allocates_nothing(&mut destroy_deferred)
}

#[test]
fn a_cascade_destroyed_at_once_under_the_three_rules_allocates_nothing() -> Outcome {
    cascade_allocates_nothing(&mut destroy_at_once)
}

/// Rounds in which `destroy` destroys a target with a mood, held twice, remembered, and the
/// root of a cascade of parts two deep, then the one that remembers it and one holder: once
/// warm, a round allocates nothing.
fn cascade_allocates_nothing(destroy: &mut Destroyer<'_>) -> Outcome {
    let (mut world, census, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let writer = writers[0];
    let keep = world.create_now(&mut Bundle::at(0.0))?;
    let mut destroyed = 0;
    let mut round = |world: &mut World| -> Result<(), EcsError> {
        let target = world.create_now(&mut Bundle {
            mood: Some(Mood { level: 1.0 }),
            ..Bundle::at(1.0)
        })?;
        let mut made = [EntityHandle::DANGLING; 4];
        for slot in &mut made {
            *slot = world.create_now(&mut Bundle::at(2.0))?;
        }
        let [holder, rememberer, part, sub] = made;
        deferred(world, writer, &mut |deferred| {
            deferred.relate(holder, target, Holds);
            deferred.relate(keep, target, Holds);
            deferred.relate(rememberer, target, Remembers);
            deferred.relate(part, target, PartOf);
            deferred.relate(sub, part, PartOf);
        })?;
        destroy(world, writer, &[target])?;
        // The pair left dangling goes with its source.
        destroy(world, writer, &[rememberer, holder])?;
        destroyed += made
            .iter()
            .chain([&target])
            .filter(|&&entity| !world.contains(entity))
            .count();
        Ok(())
    };
    assert_eq!(steady_allocations(&mut world, &mut round)?, 0);
    // Each round destroys its five: the target, its two parts, and the two sources.
    assert_eq!(destroyed, usize::try_from(5 * (WARM_ROUNDS + 1))?);
    assert_eq!(census.live(), [keep]);
    assert_eq!(world.status()?.links, 0);
    assert_eq!(world.status()?.keyed_values, 0);
    Ok(())
}

#[test]
fn ordered_relation_keeps_sibling_order() -> Outcome {
    let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 2)?;
    let parent = world.create_now(&mut Bundle::at(0.0))?;
    let child_of = type_key::<ChildOf>(&world)?;
    // Children created and linked in two blocks, their keys of order out of the order of
    // their creation.
    let orders = [[50, 10, 40], [30, 20, 60]];
    world.begin_writes(writers[0], 2)?;
    for (block, keys) in (0_u32..).zip(orders) {
        world.write_deferred(writers[0], block, block, &mut |deferred| {
            for order in keys {
                let child = deferred.create(&mut Bundle::at(order as f32));
                deferred.relate(child, parent, ChildOf { order });
            }
        })?;
    }
    world.write_queued_now()?;
    // A child added later, between two others.
    let late = world.create_now(&mut Bundle::at(35.0))?;
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.relate(late, parent, ChildOf { order: 35 });
    })?;
    let mut seen = Vec::new();
    world.for_each_source(child_of, parent, &mut |_, payload| {
        if let Some(link) = t3dd_reflect::value_as::<ChildOf>(payload) {
            seen.push(link.order);
        }
    })?;
    assert_eq!(seen, [10, 20, 30, 35, 40, 50, 60]);
    // The order of a child changed: it moves among its siblings.
    let first = {
        let mut first = EntityHandle::DANGLING;
        world.for_each_source(child_of, parent, &mut |child, _| {
            if first == EntityHandle::DANGLING {
                first = child;
            }
        })?;
        first
    };
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.relate(first, parent, ChildOf { order: 55 });
    })?;
    seen.clear();
    world.for_each_source(child_of, parent, &mut |_, payload| {
        if let Some(link) = t3dd_reflect::value_as::<ChildOf>(payload) {
            seen.push(link.order);
        }
    })?;
    assert_eq!(seen, [20, 30, 35, 40, 50, 55, 60]);
    Ok(())
}

#[test]
fn a_link_to_a_pending_entity_is_made_once_it_exists() -> Outcome {
    let (mut world, census, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let holder = world.create_now(&mut Bundle::at(0.0))?;
    deferred(&mut world, writers[0], &mut |deferred| {
        let made = deferred.create(&mut Bundle::at(1.0));
        deferred.relate(holder, made, Holds);
        // And a pending entity as the source of a link.
        let other = deferred.create(&mut Bundle::at(2.0));
        deferred.relate(other, holder, Holds);
    })?;
    let live = census.live();
    let mut held = Vec::new();
    world.for_each_target(type_key::<Holds>(&world)?, holder, &mut |target, _| {
        held.push(target)
    })?;
    assert_eq!(held, [live[1]]);
    let mut holders = Vec::new();
    world.for_each_source(type_key::<Holds>(&world)?, holder, &mut |source, _| {
        holders.push(source)
    })?;
    assert_eq!(holders, [live[2]]);
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.unrelate::<Holds>(holder, live[1]);
    })?;
    held.clear();
    world.for_each_target(type_key::<Holds>(&world)?, holder, &mut |target, _| {
        held.push(target)
    })?;
    assert!(held.is_empty());
    Ok(())
}

/// A link said ordered by hand: no key of order is given with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "rank.ranked")]
pub struct Ranked;

impl t3dd_ecs::Component for Ranked {
    const DECL: &'static t3dd_ecs::ComponentDecl =
        &t3dd_ecs::ComponentDecl::of_cloneable::<Ranked>().with_relation(t3dd_ecs::RelationDecl {
            targets: t3dd_ecs::RelationTargets::Many,
            on_target_destroyed: t3dd_ecs::OnTargetDestroyed::Remove,
            ordered: true,
            setting_key: None,
        });
}

/// The module `rank`.
static RANK_TYPES: t3dd_ecs::ComponentSet = t3dd_ecs::ComponentSet {
    module: "rank",
    components: &[<Ranked as t3dd_ecs::Component>::DECL],
};

/// A link whose key of order is read in a value of another type: the key would never be
/// found in its payload.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "borrow.borrowed")]
pub struct Borrowed;

impl t3dd_ecs::Component for Borrowed {
    const DECL: &'static t3dd_ecs::ComponentDecl =
        &t3dd_ecs::ComponentDecl::of_cloneable::<Borrowed>().with_ordered_relation::<ChildOf>(
            t3dd_ecs::RelationTargets::One,
            t3dd_ecs::OnTargetDestroyed::Remove,
        );
}

/// The module `borrow`.
static BORROW_TYPES: t3dd_ecs::ComponentSet = t3dd_ecs::ComponentSet {
    module: "borrow",
    components: &[<Borrowed as t3dd_ecs::Component>::DECL],
};

/// A link given a key of order, then said not ordered by hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "unsaid.unsaid")]
pub struct Unsaid {
    /// The key of order.
    pub order: u32,
}

impl t3dd_ecs::RelationOrder for Unsaid {
    fn order_key(&self) -> u32 {
        self.order
    }
}

impl t3dd_ecs::Component for Unsaid {
    const DECL: &'static t3dd_ecs::ComponentDecl =
        &t3dd_ecs::ComponentDecl::of_cloneable::<Unsaid>()
            .with_ordered_relation::<Unsaid>(
                t3dd_ecs::RelationTargets::Many,
                t3dd_ecs::OnTargetDestroyed::Remove,
            )
            .with_relation(t3dd_ecs::RelationDecl::unordered(
                t3dd_ecs::RelationTargets::Many,
                t3dd_ecs::OnTargetDestroyed::Remove,
            ));
}

/// The module `unsaid`.
static UNSAID_TYPES: t3dd_ecs::ComponentSet = t3dd_ecs::ComponentSet {
    module: "unsaid",
    components: &[<Unsaid as t3dd_ecs::Component>::DECL],
};

/// Checks that the types of `set` are refused at the freeze: for the type `ty`, by a reason
/// that holds `because`, with the declared code of a refused declaration.
fn refused_at_the_freeze(set: &'static t3dd_ecs::ComponentSet, ty: &str, because: &str) -> Outcome {
    let refused = crate::support::types_of(&[set]).err();
    let Some(EcsError::DeclarationRefused { ty: named, reason }) = refused else {
        return Err(format!("not refused: {refused:?}").into());
    };
    assert_eq!(named, ty);
    assert!(reason.contains(because), "{reason}");
    assert_eq!(
        t3dd_base::HasErrorCode::code(&EcsError::DeclarationRefused { ty: named, reason }),
        t3dd_ecs::codes::DECLARATION_REFUSED
    );
    Ok(())
}

#[test]
fn an_ordered_link_without_a_key_of_order_is_refused_at_the_freeze() -> Outcome {
    refused_at_the_freeze(&RANK_TYPES, "rank.ranked", "with_ordered_relation")
}

#[test]
fn a_key_of_order_of_another_type_is_refused_at_the_freeze() -> Outcome {
    refused_at_the_freeze(
        &BORROW_TYPES,
        "borrow.borrowed",
        "the type of the component itself",
    )
}

#[test]
fn a_key_of_order_on_a_link_not_said_ordered_is_refused_at_the_freeze() -> Outcome {
    refused_at_the_freeze(
        &UNSAID_TYPES,
        "unsaid.unsaid",
        "its declaration must say so",
    )
}
