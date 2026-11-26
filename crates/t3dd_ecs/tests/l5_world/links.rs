//! The links applied by the node of plan (docs/design/ecs.md §3.18, §3.22.4): the cleanup of
//! a target destroyed under its three rules, a cascade that destroys each entity once, and the
//! siblings of an ordered link kept in the order of their key.

use std::sync::{Arc, RwLock};

use t3dd_ecs::{
    AppliedFrom, EcsError, EntityHandle, StructureKind, StructureObserver, StructureRecord, World,
    WriterId,
};

use crate::apply::deferred_world;
use crate::support::{Bundle, CHUNK_SIZES, ChildOf, Holds, Outcome, PartOf, Remembers, key};

/// The destructions an observer saw, entity by entity.
#[derive(Clone, Default)]
struct Deaths {
    seen: Arc<RwLock<Vec<EntityHandle>>>,
}

impl StructureObserver for Deaths {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        if let Ok(mut seen) = self.seen.write() {
            seen.extend(
                records
                    .iter()
                    .filter(|record| record.kind() == StructureKind::Destroy)
                    .map(StructureRecord::entity),
            );
        }
    }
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
    let deaths = Deaths::default();
    world.add_structure_observer(Box::new(deaths.clone()));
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
    let seen = deaths
        .seen
        .read()
        .map(|seen| seen.clone())
        .unwrap_or_default();
    assert_eq!(seen.len(), 4);
    for entity in [a, b, c, d] {
        assert_eq!(seen.iter().filter(|seen| **seen == entity).count(), 1);
        assert!(!world.contains(entity));
    }
    assert_eq!(census.live(), [keep]);
    let holds = key::<Holds>(&world)?;
    let mut targets = 0;
    world.for_each_target(holds, keep, &mut |_, _| targets += 1)?;
    assert_eq!(targets, 0);
    assert_eq!(world.status()?.links, 0);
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
    let mut held = Vec::new();
    world.for_each_target(key::<Holds>(&world)?, holder, &mut |target, _| {
        held.push(target)
    })?;
    assert!(held.is_empty());
    let mut remembered = Vec::new();
    world.for_each_target(key::<Remembers>(&world)?, rememberer, &mut |target, _| {
        remembered.push(target)
    })?;
    assert_eq!(remembered.len(), 1);
    assert!(!world.contains(remembered[0]));
    Ok(())
}

#[test]
fn ordered_relation_keeps_sibling_order() -> Outcome {
    let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 2)?;
    let parent = world.create_now(&mut Bundle::at(0.0))?;
    let child_of = key::<ChildOf>(&world)?;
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
    world.for_each_target(key::<Holds>(&world)?, holder, &mut |target, _| {
        held.push(target)
    })?;
    assert_eq!(held, [live[1]]);
    let mut holders = Vec::new();
    world.for_each_source(key::<Holds>(&world)?, holder, &mut |source, _| {
        holders.push(source)
    })?;
    assert_eq!(holders, [live[2]]);
    deferred(&mut world, writers[0], &mut |deferred| {
        deferred.unrelate::<Holds>(holder, live[1]);
    })?;
    held.clear();
    world.for_each_target(key::<Holds>(&world)?, holder, &mut |target, _| {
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
            .with_relation(t3dd_ecs::RelationDecl {
                targets: t3dd_ecs::RelationTargets::Many,
                on_target_destroyed: t3dd_ecs::OnTargetDestroyed::Remove,
                ordered: false,
            });
}

/// The module `unsaid`.
static UNSAID_TYPES: t3dd_ecs::ComponentSet = t3dd_ecs::ComponentSet {
    module: "unsaid",
    components: &[<Unsaid as t3dd_ecs::Component>::DECL],
};

/// The type and the reason of the refusal of the types of `set` at the freeze, checked to
/// carry the declared code of a refused declaration.
fn refused_at_the_freeze(
    set: &'static t3dd_ecs::ComponentSet,
) -> Result<(&'static str, &'static str), Box<dyn std::error::Error>> {
    let refused = crate::support::types_of(&[set]).err();
    let Some(EcsError::DeclarationRefused { ty, reason }) = refused else {
        return Err(format!("not refused: {refused:?}").into());
    };
    assert_eq!(
        t3dd_base::HasErrorCode::code(&EcsError::DeclarationRefused { ty, reason }),
        t3dd_ecs::codes::DECLARATION_REFUSED
    );
    Ok((ty, reason))
}

#[test]
fn an_ordered_link_without_a_key_of_order_is_refused_at_the_freeze() -> Outcome {
    let (ty, reason) = refused_at_the_freeze(&RANK_TYPES)?;
    assert_eq!(ty, "rank.ranked");
    assert!(reason.contains("with_ordered_relation"), "{reason}");
    Ok(())
}

#[test]
fn a_key_of_order_of_another_type_is_refused_at_the_freeze() -> Outcome {
    let (ty, reason) = refused_at_the_freeze(&BORROW_TYPES)?;
    assert_eq!(ty, "borrow.borrowed");
    assert!(
        reason.contains("the type of the component itself"),
        "{reason}"
    );
    Ok(())
}

#[test]
fn a_key_of_order_on_a_link_not_said_ordered_is_refused_at_the_freeze() -> Outcome {
    let (ty, reason) = refused_at_the_freeze(&UNSAID_TYPES)?;
    assert_eq!(ty, "unsaid.unsaid");
    assert!(reason.contains("its declaration must say so"), "{reason}");
    Ok(())
}
