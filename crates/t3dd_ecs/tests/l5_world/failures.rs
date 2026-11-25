//! An application that fails on its way never leaves the world half changed (docs/design/
//! ecs.md amendment 23 point 1): a reserve refused at the bound of the entities, a store busy
//! at its replay, a value that does not copy.

use t3dd_ecs::{
    BundleValue, BundleVisitor, Component, ComponentBundle, ComponentDecl, ComponentSet, EcsError,
    World,
};
use t3dd_reflect::Reflect;

use crate::apply::deferred_world;
use crate::script::Census;
use crate::support::{Bundle, Outcome, Position, Velocity, key, layout, read};

/// Every live entity of `census` reads its position: the layouts and the columns agree.
fn whole(world: &World, census: &Census) -> Result<(), EcsError> {
    for entity in census.live() {
        read::<Position>(world, entity)?;
    }
    layout(world).map(drop)
}

#[test]
fn a_plan_past_the_entity_bound_leaves_the_world_whole() -> Outcome {
    let mut rules = crate::support::rules(4096);
    rules.entity_max = 1024;
    let (mut world, census, writers) =
        crate::apply::deferred_world_with(&crate::support::types()?, &rules, 2, 1)?;
    for at in 0..1000_u16 {
        world.create_now(&mut Bundle::at(f32::from(at)))?;
    }
    let known = census.live();
    // Each system moves rows and creates 20 entities: the second passes the bound.
    for &writer in &writers {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            for at in 0..20_u32 {
                deferred.at_row(at);
                deferred.insert(known[at as usize], Velocity { x: 1.0 });
                deferred.create(&mut Bundle::at(at as f32));
            }
        })?;
    }
    let report = world.write_queued_now()?;
    assert_eq!(report.created, 24);
    assert_eq!(report.refused, 16);
    assert_eq!(world.status()?.entities, 1024);
    whole(&world, &census)?;
    Ok(())
}

#[test]
fn a_store_busy_at_its_replay_is_replayed_by_the_next_call() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 1, 1)?;
    for at in 0..100_u16 {
        world.create_now(&mut Bundle::at(f32::from(at)))?;
    }
    // The archetype the insertion moves a row to exists already: the plan holds no store,
    // only the replay needs the store of positions.
    world.create_now(&mut Bundle {
        velocity: Some(Velocity { x: 0.0 }),
        ..Bundle::at(200.0)
    })?;
    let known = census.live();
    let share = world.storage_binding()?.share();
    let position = key::<Position>(&world)?;
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.destroy(known[0]);
        deferred.insert(known[1], Velocity { x: 1.0 });
        deferred.create(&mut Bundle::at(5.0));
    })?;
    // The store of positions is read elsewhere while it should be replayed: the call fails.
    {
        let _reading = share.read_store(position)?;
        assert_eq!(world.write_queued_now().err(), Some(EcsError::Busy));
    }
    // The next call ends the application left, then applies what waits: the world is whole,
    // and the report says what the application left did.
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.destroyed), (1, 1));
    assert_eq!(world.status()?.entities, 101);
    whole(&world, &census)?;
    assert_eq!(read::<Velocity>(&world, known[1])?, Velocity { x: 1.0 });
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(6.0));
    })?;
    assert_eq!(world.write_queued_now()?.created, 1);
    whole(&world, &census)?;
    Ok(())
}

/// A value that does not copy: declared by `ComponentDecl::of`, the default.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.unique")]
pub struct Unique(pub u32);

impl Component for Unique {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Unique>();
}

/// The module `game`, a value that does not copy beside a position.
static SOLO_TYPES: ComponentSet = ComponentSet {
    module: "game",
    components: &[Position::DECL, Unique::DECL],
};

/// A position and a value that does not copy.
struct Pair(Option<Position>, Option<Unique>);

impl ComponentBundle for Pair {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        visitor.component(Position::DECL, BundleValue::Moved(&mut self.0));
        visitor.component(Unique::DECL, BundleValue::Moved(&mut self.1));
    }
}

#[test]
fn create_many_of_a_value_that_does_not_copy_is_refused() -> Outcome {
    let (mut world, census, writers) = crate::apply::deferred_world_with(
        &crate::support::types_of(&[&SOLO_TYPES])?,
        &crate::support::rules(4096),
        1,
        1,
    )?;
    let writer = writers[0];
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create_n(&mut Pair(Some(Position::default()), Some(Unique(1))), 5);
        deferred.create(&mut Pair(Some(Position::default()), Some(Unique(2))));
    })?;
    let report = world.write_queued_now()?;
    // The five copies refused, counted; the single creation made; the world whole.
    assert_eq!(report.created, 1);
    assert_eq!(report.refused, 5);
    whole(&world, &census)?;
    // And the world applies again.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut Pair(Some(Position::default()), Some(Unique(3))));
    })?;
    assert_eq!(world.write_queued_now()?.created, 1);
    whole(&world, &census)?;
    Ok(())
}

#[test]
fn an_identity_held_already_is_refused_and_counted() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 1, 1)?;
    let held = t3dd_ecs::StableIdentity(t3dd_base::StableId::from_parts(3, 3));
    world.create_now(&mut Bundle {
        identity: Some(held),
        ..Bundle::default()
    })?;
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle {
            identity: Some(held),
            ..Bundle::at(1.0)
        });
    })?;
    let report = world.write_queued_now()?;
    // Born without the identity; the identity refused, counted in the report too.
    assert_eq!((report.created, report.refused), (1, 1));
    assert_eq!(world.status()?.identities_refused, 1);
    let born = *census.live().last().ok_or("born")?;
    assert_eq!(world.stable_id_of(born)?, None);
    Ok(())
}

#[test]
fn a_plan_stopped_inside_a_block_gives_back_the_handles_it_reserved() -> Outcome {
    let mut rules = crate::support::rules(4096);
    rules.entity_max = 1024;
    let (mut world, _, writers) =
        crate::apply::deferred_world_with(&crate::support::types()?, &rules, 1, 1)?;
    let reader = world.add_event_reader::<crate::support::Ping>("test.reader")?;
    for at in 0..1023_u16 {
        world.create_now(&mut Bundle::at(f32::from(at)))?;
    }
    let share = world.storage_binding()?.share();
    // One block: an event first, then a creation; the plan stops at the event.
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.at_row(0);
        deferred.emit(crate::support::Ping { value: 1 });
        deferred.at_row(1);
        deferred.create(&mut Bundle::at(9.0));
    })?;
    {
        let _reading = share.event_inbox::<crate::support::Ping>(reader)?;
        assert_eq!(world.write_queued_now().err(), Some(EcsError::Busy));
    }
    drop(share);
    // The handle the creation reserved went back: the last index under the bound is free.
    world.create_now(&mut Bundle::at(1023.0))?;
    assert_eq!(world.status()?.entities, 1024);
    Ok(())
}

#[test]
fn a_plan_stopped_inside_a_writer_never_plans_it_again() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 1, 1)?;
    let reader = world.add_event_reader::<crate::support::Ping>("test.reader")?;
    let share = world.storage_binding()?.share();
    world.begin_writes(writers[0], 2)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(1.0));
    })?;
    world.write_deferred(writers[0], 0, 1, &mut |deferred| {
        deferred.emit(crate::support::Ping { value: 1 });
    })?;
    // The queue of the events is read elsewhere: the plan stops at the second block, out of
    // a step, after the first made its entity.
    {
        let _reading = share.event_inbox::<crate::support::Ping>(reader)?;
        assert_eq!(world.write_queued_now().err(), Some(EcsError::Busy));
    }
    // The block not planned is refused and counted; the next call plans nothing again.
    assert_eq!(world.status()?.deferred_refused, 1);
    let again = world.write_queued_now()?;
    assert_eq!(again.created, 0);
    assert_eq!(world.status()?.entities, 1);
    whole(&world, &census)?;
    // And the writer writes again.
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(2.0));
    })?;
    assert_eq!(world.write_queued_now()?.created, 1);
    assert_eq!(world.status()?.entities, 2);
    Ok(())
}

/// Records, in one block: an entity made, and four references to it set in `aimer` — into
/// a field that is not a reference (`Position.x`), into a field of a type by key that is not
/// one either (`Mood.level`), into a field `Aims` does not have, and into `Aims.target` —
/// then applies them; inside a step of base `step` when one is given.
fn set_refs_then_apply(
    world: &mut World,
    writer: t3dd_ecs::WriterId,
    aimer: t3dd_ecs::EntityHandle,
    step: Option<u64>,
) -> Result<t3dd_ecs::ApplyReport, Box<dyn std::error::Error>> {
    let keys = crate::script::Keys::of(world)?;
    let position = key::<Position>(world)?;
    let mut first = t3dd_base::FieldPath::EMPTY;
    first.push(0)?;
    let mut absent = t3dd_base::FieldPath::EMPTY;
    absent.push(3)?;
    let range = step.map(|base| t3dd_ecs::change::VersionRange {
        start: t3dd_ecs::change::WorldVersion(base),
        end: t3dd_ecs::change::WorldVersion(base + 4),
    });
    if let Some(range) = range {
        world.open_step(range)?;
        world.enter_node(t3dd_ecs::change::WorldVersion(range.start.0 + 1))?;
    }
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        let made = deferred.create(&mut Bundle::at(5.0));
        deferred.set_ref(aimer, position, first, made);
        deferred.set_ref(aimer, keys.mood, first, made);
        deferred.set_ref(aimer, keys.aims, absent, made);
        deferred.set_ref(aimer, keys.aims, keys.target, made);
    })?;
    let report = world.write_queued_now()?;
    if let Some(range) = range {
        world.written_in(range, &t3dd_ecs::change::NodeSet::with_capacity(4));
    }
    Ok(report)
}

#[test]
fn a_set_ref_whose_path_leads_to_no_reference_is_refused_and_counted() -> Outcome {
    for step in [None, Some(10)] {
        let (mut world, census, writers) = deferred_world(4096, 1, 1)?;
        let aimer = world.create_now(&mut Bundle {
            aims: Some(crate::support::Aims::default()),
            mood: Some(crate::support::Mood { level: 1.0 }),
            ..Bundle::at(0.0)
        })?;
        let report = set_refs_then_apply(&mut world, writers[0], aimer, step)?;
        // The three paths that lead to no reference refused and counted; the fourth written.
        assert_eq!((report.created, report.refused), (1, 3), "{step:?}");
        let made = *census.live().last().ok_or("made")?;
        assert_eq!(read::<crate::support::Aims>(&world, aimer)?.target, made);
        assert_eq!(read::<Position>(&world, aimer)?.x, 0.0);
        whole(&world, &census)?;
        // The world applies again.
        let again = set_refs_then_apply(&mut world, writers[0], aimer, step.map(|base| base + 5))?;
        assert_eq!((again.created, again.refused), (1, 3), "{step:?}");
        whole(&world, &census)?;
    }
    Ok(())
}
