//! An application that fails on its way never leaves the world half changed (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md
//! amendment 23 point 1): a reserve refused at the bound of the entities, a store busy
//! at its replay, a value that does not copy.

use std::panic::{AssertUnwindSafe, catch_unwind};

use t3dd_base::test_support::Outcome;
use t3dd_ecs::{
    AppliedFrom, Component, ComponentDecl, ComponentSet, EcsError, StructureObserver,
    StructureRecord, World, WriterId,
};
use t3dd_reflect::Reflect;

use crate::apply::{deferred_world, one_round};
use crate::script::Census;
use crate::support::{Bundle, Position, Velocity, reflected, type_key};
use t3dd_ecs::FingerprintForm;
use t3dd_ecs::test_support::Two;

/// Every live entity of `census` reads its position: the layouts and the columns agree.
fn whole(world: &World, census: &Census) -> Result<(), EcsError> {
    for entity in census.live() {
        reflected::<Position>(world, entity)?;
    }
    world.fingerprint(FingerprintForm::Layout).map(drop)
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
                assert_eq!(deferred.at_row(at), Ok(()));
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
    let position = type_key::<Position>(&world)?;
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
    assert_eq!(
        reflected::<Velocity>(&world, known[1])?,
        Velocity { x: 1.0 }
    );
    assert_eq!(
        one_round(&mut world, writers[0], &mut |deferred| {
            deferred.create(&mut Bundle::at(6.0));
        })?
        .created,
        1
    );
    whole(&world, &census)?;
    Ok(())
}

/// An observer that panics at the call of rank `at` (from 0), and at no other.
struct PanicsAt {
    at: u32,
    calls: u32,
}

impl StructureObserver for PanicsAt {
    fn applied(&mut self, _: &mut World, _: &[StructureRecord], _: &AppliedFrom) {
        let call = self.calls;
        self.calls += 1;
        assert!(call != self.at, "an observer of the test panics");
    }
}

/// A call that ends an application left, then applies what waits, its observer panicking at the
/// first or at the second: the report read after it says what each application closed did.
#[test]
fn an_observer_that_panics_takes_nothing_from_the_report() -> Outcome {
    for (at, created) in [(0, 1), (1, 3)] {
        let (mut world, _, writers) = deferred_world(4096, 2, 1)?;
        let known = world.create_now(&mut Bundle::at(1.0))?;
        world.add_structure_observer(Box::new(PanicsAt { at, calls: 0 }));
        let share = world.storage_binding()?.share();
        let position = type_key::<Position>(&world)?;
        world.begin_writes(writers[0], 1)?;
        world.write_deferred(writers[0], 0, 0, &mut |deferred| {
            deferred.destroy(known);
            deferred.create(&mut Bundle::at(2.0));
        })?;
        {
            let _reading = share.read_store(position)?;
            assert_eq!(world.write_queued_now().err(), Some(EcsError::Busy));
        }
        world.begin_writes(writers[1], 1)?;
        world.write_deferred(writers[1], 0, 0, &mut |deferred| {
            deferred.create(&mut Bundle::at(3.0));
            deferred.create(&mut Bundle::at(4.0));
        })?;
        let caught = catch_unwind(AssertUnwindSafe(|| world.write_queued_now()));
        assert!(caught.is_err(), "the panic reaches the caller");
        let report = world.last_apply_report();
        assert_eq!((report.created, report.destroyed), (created, 1));
    }
    Ok(())
}

/// An observer that applies what waits, at its first call.
struct AppliesMore {
    writer: Option<WriterId>,
}

impl StructureObserver for AppliesMore {
    fn applied(&mut self, world: &mut World, _: &[StructureRecord], _: &AppliedFrom) {
        if let Some(writer) = self.writer.take() {
            let wrote = world.begin_writes(writer, 1).and_then(|_| {
                world.write_deferred(writer, 0, 0, &mut |deferred| {
                    for x in [3.0, 4.0] {
                        deferred.create(&mut Bundle::at(x));
                    }
                })
            });
            assert!(wrote.is_ok(), "{wrote:?}");
            assert_eq!(world.write_queued_now().map(|report| report.created), Ok(2));
        }
    }
}

/// An observer that applies changes of its own in a notice leaves the report of the call it
/// answers as it was: each call says what it applied.
#[test]
fn an_observer_that_applies_changes_leaves_the_report_of_its_caller() -> Outcome {
    let (mut world, _, writers) = deferred_world(4096, 2, 1)?;
    world.add_structure_observer(Box::new(AppliesMore {
        writer: Some(writers[1]),
    }));
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(1.0));
    })?;
    assert_eq!(world.write_queued_now()?.created, 1);
    assert_eq!(world.last_apply_report().created, 1);
    Ok(())
}

/// An observer applies changes of its own, then the next one panics: the report read after it is
/// that of the caller, not that of the observer.
#[test]
fn a_panic_after_an_observer_that_applies_leaves_the_report_of_the_caller() -> Outcome {
    let (mut world, _, writers) = deferred_world(4096, 2, 1)?;
    world.add_structure_observer(Box::new(AppliesMore {
        writer: Some(writers[1]),
    }));
    world.add_structure_observer(Box::new(PanicsAt { at: 0, calls: 0 }));
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(1.0));
    })?;
    let caught = catch_unwind(AssertUnwindSafe(|| world.write_queued_now()));
    assert!(caught.is_err(), "the panic reaches the caller");
    assert_eq!(world.last_apply_report().created, 1);
    assert_eq!(world.status()?.entities, 3);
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

#[test]
fn create_many_of_a_value_that_does_not_copy_is_refused() -> Outcome {
    let (mut world, census, writers) = crate::apply::deferred_world_with(
        &crate::support::types_of(&[&SOLO_TYPES])?,
        &crate::support::rules(4096),
        1,
        1,
    )?;
    let writer = writers[0];
    let report = one_round(&mut world, writer, &mut |deferred| {
        deferred.create_n(&mut Two(Some(Position::default()), Some(Unique(1))), 5);
        deferred.create(&mut Two(Some(Position::default()), Some(Unique(2))));
    })?;
    // The five copies refused, counted; the single creation made; the world whole.
    assert_eq!(report.created, 1);
    assert_eq!(report.refused, 5);
    whole(&world, &census)?;
    // And the world applies again.
    assert_eq!(
        one_round(&mut world, writer, &mut |deferred| {
            deferred.create(&mut Two(Some(Position::default()), Some(Unique(3))));
        })?
        .created,
        1
    );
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
    let report = one_round(&mut world, writers[0], &mut |deferred| {
        deferred.create(&mut Bundle {
            identity: Some(held),
            ..Bundle::at(1.0)
        });
    })?;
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
        assert_eq!(deferred.at_row(0), Ok(()));
        deferred.emit(crate::support::Ping { value: 1 });
        assert_eq!(deferred.at_row(1), Ok(()));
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
    // What the call applied all the same is read after its error.
    let applied = world.last_apply_report();
    assert_eq!((applied.created, applied.refused), (1, 1));
    // The block not planned is refused and counted; the next call plans nothing again.
    assert_eq!(world.status()?.deferred_refused, 1);
    let again = world.write_queued_now()?;
    assert_eq!(again.created, 0);
    assert_eq!(world.status()?.entities, 1);
    whole(&world, &census)?;
    // And the writer writes again.
    assert_eq!(
        one_round(&mut world, writers[0], &mut |deferred| {
            deferred.create(&mut Bundle::at(2.0));
        })?
        .created,
        1
    );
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
) -> Outcome<t3dd_ecs::ApplyReport> {
    let keys = crate::script::Keys::of(world)?;
    let position = type_key::<Position>(world)?;
    // The first field of each type: `Position.x`, `Mood.level`, `Aims.target`.
    let first = keys.target;
    let mut absent = t3dd_base::FieldPath::EMPTY;
    absent.push(3)?;
    let range = step.map(|base| t3dd_ecs::test_support::step_versions(base, 4));
    if let Some(range) = range {
        world.open_step(range, crate::track::next(world))?;
        world.enter_node(t3dd_ecs::change::WorldVersion(range.start.0 + 1))?;
    }
    let report = one_round(world, writer, &mut |deferred| {
        let made = deferred.create(&mut Bundle::at(5.0));
        deferred.set_ref(aimer, position, first, made);
        deferred.set_ref(aimer, keys.mood, first, made);
        deferred.set_ref(aimer, keys.aims, absent, made);
        deferred.set_ref(aimer, keys.aims, keys.target, made);
    })?;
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
        assert_eq!(
            reflected::<crate::support::Aims>(&world, aimer)?.target,
            made
        );
        assert_eq!(reflected::<Position>(&world, aimer)?.x, 0.0);
        whole(&world, &census)?;
        // The world applies again.
        let again = set_refs_then_apply(&mut world, writers[0], aimer, step.map(|base| base + 5))?;
        assert_eq!((again.created, again.refused), (1, 3), "{step:?}");
        whole(&world, &census)?;
    }
    Ok(())
}

/// Where an entity aims: nowhere, or at an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "aim.target")]
pub enum Target {
    #[default]
    Nowhere,
    At(t3dd_ecs::EntityHandle),
}

/// A component whose reference lives in a variant: a field the value may not have now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "aim.aiming")]
pub struct Aiming {
    pub target: Target,
}

impl Component for Aiming {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Aiming>();
}

/// The module `aim`.
static AIM_TYPES: ComponentSet = ComponentSet {
    module: "aim",
    components: &[<Aiming as Component>::DECL],
};

#[test]
fn a_set_ref_into_a_variant_the_value_has_not_is_refused_and_raises_nothing() -> Outcome {
    let types = crate::support::types_of(&[&crate::support::GAME_TYPES, &AIM_TYPES])?;
    let (mut world, _, writers) =
        crate::apply::deferred_world_with(&types, &crate::support::rules(4096), 1, 1)?;
    let aiming = type_key::<Aiming>(&world)?;
    let idle = world.create_now(&mut Bundle::at(0.0))?;
    world.insert_now(idle, Aiming::default())?;
    let aimed = world.create_now(&mut Bundle::at(1.0))?;
    world.insert_now(
        aimed,
        Aiming {
            target: Target::At(t3dd_ecs::EntityHandle::DANGLING),
        },
    )?;
    // The field of the variant `At`: the shape of the type has it.
    let mut path = t3dd_base::FieldPath::EMPTY;
    path.push(0)?;
    path.push(1)?;
    path.push(0)?;
    // Applied inside a step of base `base`: the versions of the step are those of its nodes.
    let apply = |world: &mut World,
                 entity: t3dd_ecs::EntityHandle,
                 base: u64|
     -> Result<t3dd_ecs::ApplyReport, EcsError> {
        let step = t3dd_ecs::test_support::step_versions(base, 4);
        world.open_step(step, crate::track::next(world))?;
        world.enter_node(t3dd_ecs::change::WorldVersion(base + 1))?;
        let report = one_round(world, writers[0], &mut |deferred| {
            let made = deferred.create(&mut Bundle::at(5.0));
            deferred.set_ref(entity, aiming, path, made);
        })?;
        world.written_in(step, &t3dd_ecs::change::NodeSet::with_capacity(4));
        Ok(report)
    };
    // The value aims nowhere: the field is not there now, nothing is written, the change is
    // refused and counted, and the version of the type does not rise.
    let before = world.type_version(aiming)?;
    let report = apply(&mut world, idle, 10)?;
    assert_eq!((report.created, report.refused), (1, 1));
    assert_eq!(world.type_version(aiming)?, before);
    assert_eq!(reflected::<Aiming>(&world, idle)?, Aiming::default());
    // The value aims at an entity: the field is written, the version rises to the step's.
    let report = apply(&mut world, aimed, 15)?;
    assert_eq!((report.created, report.refused), (1, 0));
    assert_eq!(
        world.type_version(aiming)?,
        t3dd_ecs::change::WorldVersion(16)
    );
    assert_ne!(
        reflected::<Aiming>(&world, aimed)?.target,
        Target::At(t3dd_ecs::EntityHandle::DANGLING)
    );
    Ok(())
}
