//! The commands `entity.*`: lists and searches by filter, on the world and on a share alike;
//! destruction of a tree or of one entity whose children keep their place; a parent given at a
//! place among the children and given back; the links made, replaced, undone and listed, the
//! hierarchy among them.

use t3dd_base::StableId;
use t3dd_base::test_support::Outcome;
use t3dd_collections::intern;
use t3dd_ecs::commands::{
    EntityDestroyResult, EntityListResult, EntitySearchResult, RelationListResult, RelationResult,
    SetParentResult,
};
use t3dd_ecs::spatial::{GlobalPlacement, PARENT_LINK_NAME, Placement};
use t3dd_ecs::test_support::reflected;
use t3dd_ecs::{Component, Name, ReflectedValues, StableIdentity};
use t3dd_math::{Quat, Vec3, WorldPosition};

use crate::support::{Bench, Health, Visible, text};
use t3dd_ecs::commands::{
    EntityDestroyCommand, EntityListCommand, EntityRelationAddCommand, EntityRelationListCommand,
    EntityRelationRemoveCommand, EntitySearchCommand, EntitySetParentCommand,
};

/// A placement at `x` on the first axis, turned by `turn` around the second, scaled by
/// `scale`.
fn at(x: f64, turn: f32, scale: f32) -> Placement {
    Placement {
        position: WorldPosition::from_array([x, 0.0, 0.0]),
        rotation: Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), turn),
        scale: Vec3::new(scale, scale, scale),
    }
}

/// Asserts that `after` keeps the position of `before`, each coordinate within 1e-5.
#[track_caller]
fn assert_same_position(after: &GlobalPlacement, before: &GlobalPlacement) {
    let [x, y, z] = after.position.to_array();
    let [x0, y0, z0] = before.position.to_array();
    assert!((x - x0).abs() < 1e-5 && (y - y0).abs() < 1e-5 && (z - z0).abs() < 1e-5);
}

#[test]
fn entity_list_pages_by_filter_on_world_and_share() -> Outcome {
    let mut bench = Bench::new()?;
    for at in 0..5_u32 {
        bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))?;
    }
    for at in 0..3_u32 {
        bench.world.create_now(&mut ReflectedValues(&[
            (Health::DECL, &Health(at)),
            (Visible::DECL, &Visible),
        ]))?;
    }
    let first: EntityListResult = bench.call(
        EntityListCommand::NAME,
        r#"{"with":["game.health"],"limit":3}"#,
    )?;
    assert_eq!(
        (first.entities.len(), first.total, first.next),
        (3, 8, Some(3))
    );
    let second: EntityListResult = bench.call(
        EntityListCommand::NAME,
        r#"{"with":["game.health"],"limit":3,"cursor":"3"}"#,
    )?;
    assert_eq!((second.entities.len(), second.next), (3, Some(6)));
    let last: EntityListResult = bench.call(
        EntityListCommand::NAME,
        r#"{"with":["game.health"],"limit":3,"cursor":"6"}"#,
    )?;
    assert_eq!((last.entities.len(), last.next), (2, None));
    let mut every: Vec<String> = first.entities.clone();
    every.extend(second.entities);
    every.extend(last.entities);
    every.sort();
    every.dedup();
    assert_eq!(every.len(), 8, "no entity twice, none left out");
    let without: EntityListResult = bench.call(
        EntityListCommand::NAME,
        r#"{"with":["game.health"],"without":["game.visible"],"limit":100}"#,
    )?;
    assert_eq!(without.total, 5);
    // The same answer read on a share of the storage, as node 2 of a step reads.
    let shared: EntityListResult = bench.call_on_share(
        EntityListCommand::NAME,
        r#"{"with":["game.health"],"limit":3}"#,
    )?;
    assert_eq!(shared, first);
    Ok(())
}

#[test]
fn entity_list_reads_switches_and_changes() -> Outcome {
    let mut bench = Bench::new()?;
    let seen = bench.world.create_now(&mut ReflectedValues(&[
        (Health::DECL, &Health(1)),
        (Visible::DECL, &Visible),
    ]))?;
    let hidden = bench.world.create_now(&mut ReflectedValues(&[
        (Health::DECL, &Health(2)),
        (Visible::DECL, &Visible),
    ]))?;
    let visible = bench.world.types().key_of::<Visible>().ok_or("declared")?;
    bench.world.set_enabled_now(seen, visible, true)?;
    bench.world.set_enabled_now(hidden, visible, false)?;
    let on: EntityListResult = bench.call(
        EntityListCommand::NAME,
        r#"{"with":["game.health"],"enabled":"game.visible","limit":10}"#,
    )?;
    assert_eq!(on.entities, vec![text(seen)]);
    // A step played moves the version of the boundary on: a change made at it comes after
    // the version before.
    let since = bench.world.version().0;
    let step = crate::track::next(&bench.world);
    crate::track::track_step(&mut bench.world, step)?;
    bench.world.insert_now(hidden, Health(9))?;
    let changed: EntityListResult = bench.call(
        EntityListCommand::NAME,
        &format!(r#"{{"with":["game.health"],"changed_since":"{since}","limit":10}}"#),
    )?;
    assert_eq!(changed.entities, vec![text(hidden)]);
    assert_eq!(
        bench.refusal(
            EntityListCommand::NAME,
            r#"{"changed_since":"0","limit":10}"#
        )?,
        "command.invalid_arguments"
    );
    assert_eq!(
        bench.refusal(
            EntityListCommand::NAME,
            r#"{"with":["game.follows"],"limit":10}"#
        )?,
        "ecs.query_refused",
        "a link lives outside the archetypes"
    );
    assert_eq!(
        bench.refusal(
            EntityListCommand::NAME,
            r#"{"enabled":"game.health","limit":10}"#
        )?,
        "ecs.not_toggle"
    );
    Ok(())
}

#[test]
fn entity_search_finds_by_identity_and_name() -> Outcome {
    let mut bench = Bench::new()?;
    let door = intern("Door")?;
    let id = StableId::from_bits(0x2a);
    let first = bench.world.create_now(&mut ReflectedValues(&[
        (StableIdentity::DECL, &StableIdentity(id)),
        (Name::DECL, &Name(door)),
    ]))?;
    let second = bench
        .world
        .create_now(&mut ReflectedValues(&[(Name::DECL, &Name(door))]))?;
    let by_id: EntitySearchResult = bench.call(
        EntitySearchCommand::NAME,
        &format!(r#"{{"stable_id":"{id}","limit":10}}"#),
    )?;
    assert_eq!(by_id.entities, vec![text(first)]);
    let by_name: EntitySearchResult =
        bench.call(EntitySearchCommand::NAME, r#"{"name":"Door","limit":1}"#)?;
    assert_eq!((by_name.entities.len(), by_name.more), (1, true));
    let both: EntitySearchResult =
        bench.call_on_share(EntitySearchCommand::NAME, r#"{"name":"Door","limit":10}"#)?;
    assert_eq!(both.entities, vec![text(first), text(second)]);
    let none: EntitySearchResult = bench.call(
        EntitySearchCommand::NAME,
        r#"{"name":"Never given","limit":10}"#,
    )?;
    assert!(none.entities.is_empty());
    // An entity is named by its stable identity too.
    let by_identity: SetParentResult = bench.call(
        EntitySetParentCommand::NAME,
        &format!(r#"{{"entity":"{id}"}}"#),
    )?;
    assert_eq!(by_identity.parent, None);
    Ok(())
}

#[test]
fn entity_destroy_detaches_children_keeping_their_place() -> Outcome {
    let mut bench = Bench::new()?;
    let root = bench.spawn(at(10.0, 0.5, 2.0), None)?;
    let child = bench.spawn(at(1.0, 0.25, 1.0), Some(root))?;
    let grandchild = bench.spawn(at(1.0, 0.0, 1.0), Some(child))?;
    let place = reflected::<GlobalPlacement>(&bench.world, child)?;
    let plan = bench.plan(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}"]}}"#, text(root)),
    )?;
    assert_eq!(plan.changes.len(), 2, "{plan:?}");
    assert!(bench.world.contains(root), "a dry run changes nothing");
    let done: EntityDestroyResult = bench.call(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}"]}}"#, text(root)),
    )?;
    assert_eq!(done.destroyed, vec![text(root)]);
    assert_eq!(done.detached, vec![text(child)]);
    assert!(!bench.world.contains(root));
    assert_eq!(bench.world.parent_of(child)?, None);
    assert_eq!(bench.world.parent_of(grandchild)?, Some(child));
    // Its placement is now its place in the world.
    let kept = reflected::<Placement>(&bench.world, child)?;
    assert_eq!(kept.position, place.position);
    let gone = bench.refusal(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}"]}}"#, text(root)),
    )?;
    assert_eq!(gone, "command.stale_reference");
    Ok(())
}

#[test]
fn entity_destroy_recursive_takes_the_tree() -> Outcome {
    let mut bench = Bench::new()?;
    let root = bench.spawn(at(0.0, 0.0, 1.0), None)?;
    let child = bench.spawn(at(1.0, 0.0, 1.0), Some(root))?;
    let grandchild = bench.spawn(at(1.0, 0.0, 1.0), Some(child))?;
    let other = bench.spawn(at(5.0, 0.0, 1.0), None)?;
    let done: EntityDestroyResult = bench.call(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}"],"recursive":true}}"#, text(root)),
    )?;
    assert_eq!(
        done.destroyed,
        vec![text(grandchild), text(child), text(root)],
        "leaves first"
    );
    assert_eq!((done.destroyed_count, done.more), (3, false));
    assert!(done.detached.is_empty());
    assert!(bench.world.contains(other));
    Ok(())
}

#[test]
fn set_parent_at_a_place_and_back() -> Outcome {
    let mut bench = Bench::new()?;
    let parent = bench.spawn(at(0.0, 0.0, 1.0), None)?;
    let children = (0..3)
        .map(|at_x| bench.spawn(at(f64::from(at_x), 0.0, 1.0), Some(parent)))
        .collect::<Outcome<Vec<_>>>()?;
    let other = bench.spawn(at(9.0, 0.0, 1.0), None)?;
    let moved = children[2];
    let set: SetParentResult = bench.call(
        EntitySetParentCommand::NAME,
        &format!(
            r#"{{"entity":"{}","parent":"{}","position":0}}"#,
            text(moved),
            text(parent)
        ),
    )?;
    assert_eq!(
        (set.position, set.position_before, set.changed),
        (0, 2, true)
    );
    let order: RelationListResult = bench.call(
        EntityRelationListCommand::NAME,
        &format!(
            r#"{{"entity":"{}","side":"target","limit":10}}"#,
            text(parent)
        ),
    )?;
    let others: Vec<String> = order.pairs.iter().map(|pair| pair.other.clone()).collect();
    assert_eq!(
        others,
        vec![text(moved), text(children[0]), text(children[1])]
    );
    assert!(
        order
            .pairs
            .iter()
            .all(|pair| pair.r#type == PARENT_LINK_NAME)
    );
    // Given back by the parent and the rank before.
    let back: SetParentResult = bench.call(
        EntitySetParentCommand::NAME,
        &format!(
            r#"{{"entity":"{}","parent":"{}","position":{}}}"#,
            text(moved),
            set.parent_before.as_deref().ok_or("a parent before")?,
            set.position_before
        ),
    )?;
    assert_eq!(back.position, 2);
    // Moved under another parent, keeping its place in the world.
    let before = reflected::<GlobalPlacement>(&bench.world, children[0])?;
    let kept: SetParentResult = bench.call(
        EntitySetParentCommand::NAME,
        &format!(
            r#"{{"entity":"{}","parent":"{}","keep_global":true}}"#,
            text(children[0]),
            text(other)
        ),
    )?;
    assert!(!kept.sheared);
    let local = reflected::<Placement>(&bench.world, children[0])?;
    let after = reflected::<GlobalPlacement>(&bench.world, other)?.then_local(&local);
    assert_same_position(&after, &before);
    assert_eq!(
        bench.refusal(
            EntitySetParentCommand::NAME,
            &format!(
                r#"{{"entity":"{}","parent":"{}"}}"#,
                text(parent),
                text(moved)
            ),
        )?,
        "ecs.parent_refused",
        "a parent under its own child"
    );
    Ok(())
}

#[test]
fn relations_made_replaced_undone_and_listed() -> Outcome {
    let mut bench = Bench::new()?;
    let [source, first, second] = [0_u32, 1, 2].map(|at| {
        bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))
    });
    let (source, first, second) = (source?, first?, second?);
    let args = |target| {
        format!(
            r#"{{"type":"game.follows","source":"{}","target":"{}"}}"#,
            text(source),
            text(target)
        )
    };
    let made: RelationResult = bench.call(EntityRelationAddCommand::NAME, &args(first))?;
    assert_eq!((made.changed, made.replaced_target), (true, None));
    let replaced: RelationResult = bench.call(EntityRelationAddCommand::NAME, &args(second))?;
    assert_eq!(replaced.replaced_target, Some(text(first)));
    let again: RelationResult = bench.call(EntityRelationAddCommand::NAME, &args(second))?;
    assert!(!again.changed, "a pair made already changes nothing");
    let listed: RelationListResult = bench.call_on_share(
        EntityRelationListCommand::NAME,
        &format!(
            r#"{{"entity":"{}","side":"source","limit":10}}"#,
            text(source)
        ),
    )?;
    assert_eq!(listed.pairs.len(), 1);
    assert_eq!(
        (
            listed.pairs[0].r#type.as_str(),
            listed.pairs[0].other.clone()
        ),
        ("game.follows", text(second))
    );
    let sources: RelationListResult = bench.call(
        EntityRelationListCommand::NAME,
        &format!(
            r#"{{"entity":"{}","side":"target","type":"game.follows","limit":10}}"#,
            text(second)
        ),
    )?;
    assert_eq!(sources.pairs[0].other, text(source));
    let undone: RelationResult = bench.call(EntityRelationRemoveCommand::NAME, &args(second))?;
    assert!(undone.changed);
    let twice: RelationResult = bench.call(EntityRelationRemoveCommand::NAME, &args(second))?;
    assert!(!twice.changed);
    assert_eq!(
        bench.refusal(
            EntityRelationAddCommand::NAME,
            &format!(
                r#"{{"type":"game.health","source":"{}","target":"{}"}}"#,
                text(source),
                text(first)
            ),
        )?,
        "ecs.not_relation"
    );
    Ok(())
}

#[test]
fn destroy_counts_and_pages_a_big_tree() -> Outcome {
    let mut bench = Bench::new()?;
    let root = bench.spawn(at(0.0, 0.0, 1.0), None)?;
    for leaf in 0..150 {
        bench.spawn(at(f64::from(leaf), 0.0, 1.0), Some(root))?;
    }
    let done: EntityDestroyResult = bench.call(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}"],"recursive":true}}"#, text(root)),
    )?;
    assert_eq!(done.destroyed_count, 151);
    assert!(
        done.destroyed.len() < 151 && done.more,
        "a page of the default size"
    );
    Ok(())
}

#[test]
fn entity_list_without_limit_takes_the_default_page() -> Outcome {
    let mut bench = Bench::new()?;
    for at in 0..150_u32 {
        bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))?;
    }
    let page: EntityListResult =
        bench.call(EntityListCommand::NAME, r#"{"with":["game.health"]}"#)?;
    assert_eq!(page.total, 150);
    assert!(
        page.entities.len() < 150,
        "the default page, `command.list_limit`"
    );
    assert_eq!(page.next, Some(u64::try_from(page.entities.len())?));
    Ok(())
}

#[test]
fn set_parent_at_its_own_place_writes_nothing() -> Outcome {
    let mut bench = Bench::new()?;
    let parent = bench.spawn(at(0.0, 0.0, 1.0), None)?;
    let first = bench.spawn(at(1.0, 0.0, 1.0), Some(parent))?;
    bench.spawn(at(2.0, 0.0, 1.0), Some(parent))?;
    let version = bench.world.version();
    let mut records = 0_u64;
    bench
        .world
        .log_since(t3dd_ecs::change::WorldVersion(0), &mut |_, _| records += 1)?;
    let fingerprint = bench.world.fingerprint(t3dd_ecs::FingerprintForm::Layout)?;
    let plan = bench.plan(
        EntitySetParentCommand::NAME,
        &format!(
            r#"{{"entity":"{}","parent":"{}","position":0,"keep_global":true}}"#,
            text(first),
            text(parent)
        ),
    )?;
    assert!(plan.summary.contains("nothing would change"), "{plan:?}");
    let same: SetParentResult = bench.call(
        EntitySetParentCommand::NAME,
        &format!(
            r#"{{"entity":"{}","parent":"{}","position":0,"keep_global":true}}"#,
            text(first),
            text(parent)
        ),
    )?;
    assert!(!same.changed);
    assert_eq!((same.position, same.position_before), (0, 0));
    let mut after = 0_u64;
    bench
        .world
        .log_since(t3dd_ecs::change::WorldVersion(0), &mut |_, _| after += 1)?;
    assert_eq!(after, records, "no change of structure");
    assert_eq!(bench.world.version(), version);
    assert_eq!(
        bench.world.fingerprint(t3dd_ecs::FingerprintForm::Layout)?,
        fingerprint
    );
    // A parent refused by the plan as by the write.
    let refused = bench.plan_refusal(
        EntitySetParentCommand::NAME,
        &format!(
            r#"{{"entity":"{}","parent":"{}"}}"#,
            text(parent),
            text(first)
        ),
    )?;
    assert_eq!(refused, "ecs.parent_refused");
    Ok(())
}

#[test]
fn keep_global_reads_the_chain_before_any_propagation() -> Outcome {
    let mut bench = Bench::new()?;
    // A parent made with its placement alone: its global placement not computed yet.
    let parent = bench.world.create_now(&mut ReflectedValues(&[(
        Placement::DECL,
        &at(5.0, 0.7, 2.0),
    )]))?;
    let child = bench.spawn(at(1.0, 0.0, 1.0), None)?;
    let before = reflected::<GlobalPlacement>(&bench.world, child)?;
    let kept: SetParentResult = bench.call(
        EntitySetParentCommand::NAME,
        &format!(
            r#"{{"entity":"{}","parent":"{}","keep_global":true}}"#,
            text(child),
            text(parent)
        ),
    )?;
    assert!(kept.changed && !kept.sheared);
    let local = reflected::<Placement>(&bench.world, child)?;
    let parent_place =
        t3dd_ecs::spatial::GlobalPlacement::of_root(&reflected::<Placement>(&bench.world, parent)?);
    let after = parent_place.then_local(&local);
    assert_same_position(&after, &before);
    Ok(())
}

#[test]
fn the_hierarchy_is_changed_by_set_parent_only() -> Outcome {
    let mut bench = Bench::new()?;
    let parent = bench.spawn(at(0.0, 0.0, 1.0), None)?;
    let child = bench.spawn(at(1.0, 0.0, 1.0), None)?;
    assert_eq!(
        bench.refusal(
            EntityRelationAddCommand::NAME,
            &format!(
                r#"{{"type":"spatial.parent","source":"{}","target":"{}"}}"#,
                text(child),
                text(parent)
            ),
        )?,
        "ecs.not_relation"
    );
    Ok(())
}

#[test]
fn destroy_goes_deepest_first_and_counts_a_cascade() -> Outcome {
    let mut bench = Bench::new()?;
    let root = bench.spawn(at(0.0, 0.0, 1.0), None)?;
    let child = bench.spawn(at(1.0, 0.0, 1.0), Some(root))?;
    let leaf = bench.spawn(at(1.0, 0.0, 1.0), Some(child))?;
    // Named the root first: the leaf, deeper, goes first.
    let plan = bench.plan(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}","{}"]}}"#, text(root), text(leaf)),
    )?;
    assert_eq!(plan.changes[0], format!("destroy {}", text(leaf)));
    let done: EntityDestroyResult = bench.call(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}","{}"]}}"#, text(root), text(leaf)),
    )?;
    assert_eq!(done.destroyed, vec![text(leaf), text(root)]);
    assert_eq!(done.detached, vec![text(child)]);
    // A source tethered to a target goes with it, and is counted.
    let target = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
    let source = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(2))]))?;
    let tethered = bench
        .world
        .types()
        .key_of::<crate::support::Tethered>()
        .ok_or("declared")?;
    bench
        .world
        .relate_now(tethered, source, target, &crate::support::Tethered)?;
    let cascade: EntityDestroyResult = bench.call(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}"]}}"#, text(target)),
    )?;
    assert_eq!(cascade.destroyed_count, 2);
    assert!(!bench.world.contains(source));
    assert!(
        cascade.more,
        "the source the cascade took is counted, not listed"
    );
    Ok(())
}

#[test]
fn a_plan_of_destroy_refuses_no_other_read() -> Outcome {
    let mut bench = Bench::new()?;
    let root = bench.spawn(at(0.0, 0.0, 1.0), None)?;
    bench.spawn(at(1.0, 0.0, 1.0), Some(root))?;
    let entity = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(4))]))?;
    // Another read of the boundary holds the store of a type of the entities destroyed.
    let share = bench.world.storage_binding()?.share();
    let health = bench.world.types().key_of::<Health>().ok_or("declared")?;
    let held = share.read_store(health)?;
    let plan = bench.plan(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{}","{}"]}}"#, text(root), text(entity)),
    )?;
    assert!(plan.summary.starts_with("2 entities"), "{plan:?}");
    assert!(
        !plan.summary.contains("more if links"),
        "no link here destroys its sources"
    );
    drop(held);
    drop(share);
    Ok(())
}
