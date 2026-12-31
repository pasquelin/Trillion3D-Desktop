//! The tests of the check of the records of the lot ecs-L10b
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24 points 36, 39 and 42;
//! docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82 point 11): what a system does outside its declaration is refused,
//! counted and said in a world whose authority is elsewhere and in the scope `all` of the going
//! back, and nowhere else.

#[cfg(feature = "rollback")]
#[path = "common/rewind.rs"]
#[expect(
    dead_code,
    reason = "the bench of the going back is shared by the programs of tests; these only open its window"
)]
mod rewind;

use t3dd_base::StableId;
use t3dd_base::test_support::Outcome;
use t3dd_ecs::spatial::{ParentLink, Placement};
use t3dd_ecs::test_support::type_key;
use t3dd_ecs::{
    Authority, AuthorityCheck, BatchOrigin, Component, ComponentKey, ComponentSet, CreationBatch,
    DeferredWriter, EcsError, EntityHandle, Event, EventOutbox, GraphSlot, GraphSystems, MachineId,
    QueryFilter, ReflectedValues, ResourceSet, StableIdentity, SystemDecl, SystemId, SystemSetup,
    TypeRegistry, World, WriterId, component_set, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

/// The type the systems of the tests say they touch and destroy.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reach.mark")]
pub struct Mark(pub u32);

/// A type no system of the tests says it touches.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reach.other")]
pub struct Other(pub u32);

/// A type out of the archetypes, no system says it destroys.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reach.note")]
#[component(storage = "keyed")]
pub struct Note(pub u32);

/// A type `cosmetic`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reach.glint")]
#[component(cosmetic)]
pub struct Glint(pub u32);

/// A type of the simulation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reach.core")]
#[component(predicted)]
pub struct Core(pub u32);

/// A link that destroys its source with its target.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reach.tied")]
#[component(relation(targets = "one", on_target_destroyed = "destroy_source"))]
pub struct Tied;

static TYPES: ComponentSet = component_set!(reach: Mark, Other, Note, Glint, Core, Tied);

/// An event of the tests.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Event)]
#[reflect(name = "reach.ping")]
pub struct Ping(pub u32);

/// A change the writer of a system records.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    /// Creates an entity of the type said.
    CreateSaid,
    /// Creates an entity of a type not said, beside the one said.
    Create,
    /// Adds the type not said to the entity aimed at.
    Insert,
    /// Takes it off.
    Remove,
    /// Adds it to every entity that has a mark.
    InsertMatching,
    /// Takes it off every entity that has a mark.
    RemoveMatching,
    /// Emits an event by the writer.
    Emit,
    /// Destroys the entity aimed at.
    Destroy,
    /// Destroys every entity that has a mark.
    DestroyMatching,
}

static RESOURCES: ResourceSet = ResourceSet {
    module: "reach",
    resources: &[],
    events: &[<Ping as Event>::DECL],
};

/// Every entity that has a mark.
static MARKED: QueryFilter = QueryFilter::new(&[Mark::DECL], &[]);

/// Records `act`, aimed at `aim`; `other` is the key of the type not said.
fn record(act: Act, aim: Option<EntityHandle>, other: ComponentKey, to: &mut DeferredWriter<'_>) {
    match (act, aim) {
        (Act::CreateSaid, _) => {
            to.create(&mut ReflectedValues(&[(Mark::DECL, &Mark(1))]));
        }
        (Act::Create, _) => {
            to.create(&mut ReflectedValues(&[
                (Mark::DECL, &Mark(1)),
                (Other::DECL, &Other(1)),
            ]));
        }
        (Act::Insert, Some(aim)) => to.insert(aim, Other(9)),
        (Act::Remove, Some(aim)) => to.remove(aim, other),
        (Act::InsertMatching, _) => to.insert_matching(&MARKED, Other(9)),
        (Act::RemoveMatching, _) => to.remove_matching(&MARKED, other),
        (Act::Emit, _) => to.emit(Ping(1)),
        (Act::Destroy, Some(aim)) => to.destroy(aim),
        (Act::DestroyMatching, _) => to.destroy_matching(&MARKED),
        (Act::Insert | Act::Remove | Act::Destroy, None) => {}
    }
}

/// Says it touches the marks alone, and destroys the marks and those tied.
#[system(module = "reach", always, touches(Mark), destroys_with(Mark, Tied))]
pub fn said(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Says it destroys the marks alone, no link.
#[system(module = "reach", always, touches(Mark), destroys_with(Mark))]
pub fn cuts(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Says it touches the marks and destroys no entity.
#[system(module = "reach", always, touches(Mark), destroys_with())]
pub fn spares(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Cosmetic, says it destroys the glints.
#[system(module = "reach", cosmetic, always, touches(), destroys_with(Glint))]
pub fn dims(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Emits by the writer, saying what it touches.
#[system(module = "reach", always, touches(Mark), destroys_with())]
pub fn slips(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.emit(Ping(3));
    Ok(())
}

/// Emits by the outbox it declares, saying it touches nothing.
#[system(module = "reach", always, touches(), destroys_with())]
pub fn pings(mut pings: EventOutbox<'_, '_, Ping>) -> Result<(), EcsError> {
    pings.send(Ping(2));
    Ok(())
}

/// Applies a batch of the world that holds a type it does not say.
#[system(module = "reach", exclusive, predicted, touches(Mark))]
pub fn pours(world: &mut World) -> Result<(), EcsError> {
    pour(world)
}

/// Applies the same batch, saying its two types.
#[system(module = "reach", exclusive, predicted, touches(Mark, Other))]
pub fn pours_said(world: &mut World) -> Result<(), EcsError> {
    pour(world)
}

/// Applies a batch cancelled, of a type it does not say: nothing is left to compare.
#[system(module = "reach", exclusive, predicted, touches(Mark))]
pub fn pours_nothing(world: &mut World) -> Result<(), EcsError> {
    let other = type_key::<Other>(world)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[other])?;
    batch.column(section, other)?.push_reflected(&Other(1))?;
    batch.group(&[(section, 0, 1)])?;
    world.cancel_creation_batch(&mut batch)?;
    world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    Ok(())
}

/// Applies a batch of the world of three entities of a mark and of another type.
fn pour(world: &mut World) -> Result<(), EcsError> {
    let mark = type_key::<Mark>(world)?;
    let other = type_key::<Other>(world)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[mark, other])?;
    for row in 0..3 {
        batch.column(section, mark)?.push_reflected(&Mark(row))?;
        batch.column(section, other)?.push_reflected(&Other(row))?;
    }
    batch.group(&[(section, 0, 3)])?;
    world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    Ok(())
}

/// Where the records are checked, or not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// A world that is its own authority, its window closed: nothing is checked.
    Alone,
    /// A world whose authority is elsewhere.
    Remote,
    /// The scope `all` of the going back.
    #[cfg(feature = "rollback")]
    All,
}

/// The places where the records are checked.
const CHECKED: &[Place] = &[
    Place::Remote,
    #[cfg(feature = "rollback")]
    Place::All,
];

impl Place {
    /// A world of the tests in this place.
    fn world(self) -> Outcome<World> {
        let mut world = plain_world()?;
        match self {
            Self::Alone => {}
            Self::Remote => {
                world.set_local_machine(MachineId(1))?;
                world.set_authority_check(AuthorityCheck::Remote)?;
            }
            #[cfg(feature = "rollback")]
            Self::All => {
                rewind::open_window(&mut world, 8, t3dd_ecs::rollback::RollbackScope::All)?;
            }
        }
        Ok(world)
    }
}

/// A world of the types of the tests.
fn plain_world() -> Outcome<World> {
    let mut types = TypeRegistry::new();
    types.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    types.declare(&TYPES);
    types.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    types.declare_resources(&RESOURCES);
    Ok(t3dd_ecs::test_support::test_world(types)?)
}

/// The writer of `system`, placed at rank 0 of the graph 0 by the preparation of `world`.
fn writer_of(world: &mut World, system: &'static SystemDecl) -> Outcome<WriterId> {
    let types = world.types().clone();
    let setup =
        SystemSetup::new(world.id(), &types, NodeRank(0)).with_authority(world.authority_check());
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(0), system, &system.build_for(&setup)?)?;
    world.prepare_systems(GraphSlot::default(), &systems)?;
    Ok(world.add_writer(SystemId(NodeRank(0)))?)
}

/// Records `act` at `aim` by the writer of `system`, then applies it; the changes refused, by
/// the report and by the count of the world.
fn order(
    world: &mut World,
    system: &'static SystemDecl,
    act: Act,
    aim: Option<EntityHandle>,
) -> Outcome<(u32, u64)> {
    let writer = writer_of(world, system)?;
    written(world, writer, act, aim)
}

/// `order`, by the writer `writer`.
fn written(
    world: &mut World,
    writer: WriterId,
    act: Act,
    aim: Option<EntityHandle>,
) -> Outcome<(u32, u64)> {
    let before = world.status()?.authority_refused;
    let other = type_key::<Other>(world)?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        record(act, aim, other, deferred);
    })?;
    let refused = world.write_queued_now()?.refused;
    Ok((refused, world.status()?.authority_refused - before))
}

/// Runs `system` alone, its changes applied; the changes refused.
fn run(world: &mut World, system: &'static SystemDecl) -> Outcome<u32> {
    assert_eq!(world.run_system_alone(system)?.blocks, 1);
    Ok(world.write_queued_now()?.refused)
}

fn has<T: Component>(world: &World, entity: EntityHandle) -> Outcome<bool> {
    Ok(world.has(entity, type_key::<T>(world)?)?)
}

#[test]
fn a_type_outside_touches_is_refused_where_the_records_are_checked() -> Outcome {
    let acts = [
        Act::Create,
        Act::Insert,
        Act::Remove,
        Act::InsertMatching,
        Act::RemoveMatching,
    ];
    for &place in CHECKED {
        for act in acts {
            let mut world = place.world()?;
            let takes = matches!(act, Act::Remove | Act::RemoveMatching);
            let aim = world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark(1))]))?;
            if takes {
                world.insert_now(aim, Other(1))?;
            }
            let live = world.status()?.entities;
            let refused = order(&mut world, &SAID, act, Some(aim))?;
            assert_eq!(refused, (1, 1), "{act:?} in {place:?}");
            assert_eq!(world.status()?.entities, live, "{act:?} in {place:?}");
            assert_eq!(has::<Other>(&world, aim)?, takes, "{act:?} in {place:?}");
            // What it says passes.
            assert_eq!(
                order(&mut world, &SAID, Act::CreateSaid, None)?,
                (0, 0),
                "{place:?}"
            );
            assert_eq!(world.status()?.entities, live + 1);
        }
    }
    // A world that is its own authority trusts the declaration, as before.
    for act in acts {
        let mut world = Place::Alone.world()?;
        let aim = world.create_now(&mut ReflectedValues(&[
            (Mark::DECL, &Mark(1)),
            (Other::DECL, &Other(1)),
        ]))?;
        assert_eq!(order(&mut world, &SAID, act, Some(aim))?, (0, 0), "{act:?}");
    }
    Ok(())
}

#[test]
fn an_event_by_the_writer_of_a_system_that_says_its_touches_is_refused() -> Outcome {
    for &place in CHECKED {
        let mut world = place.world()?;
        assert_eq!(order(&mut world, &SAID, Act::Emit, None)?, (1, 1));
        assert_eq!(run(&mut world, &SLIPS)?, 1, "{place:?}");
        // By the outbox it declares, it passes, `touches()` empty or not.
        assert_eq!(run(&mut world, &PINGS)?, 0, "{place:?}");
    }
    let mut world = Place::Alone.world()?;
    assert_eq!(run(&mut world, &SLIPS)?, 0);
    Ok(())
}

#[test]
fn a_destruction_outside_destroys_with_is_refused() -> Outcome {
    for &place in CHECKED {
        for act in [Act::Destroy, Act::DestroyMatching] {
            let mut world = place.world()?;
            let mine = world.create_now(&mut ReflectedValues(&[
                (Mark::DECL, &Mark(1)),
                // Set by the engine: never to be named.
                (
                    StableIdentity::DECL,
                    &StableIdentity(StableId::from_bits(0x77)),
                ),
            ]))?;
            let dense = world.create_now(&mut ReflectedValues(&[
                (Mark::DECL, &Mark(1)),
                (Other::DECL, &Other(1)),
            ]))?;
            let keyed = world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark(1))]))?;
            world.insert_now(keyed, Note(1))?;
            if act == Act::Destroy {
                assert_eq!(order(&mut world, &SPARES, act, Some(mine))?, (1, 1));
                assert!(world.contains(mine), "{place:?}");
                for aim in [dense, keyed] {
                    assert_eq!(order(&mut world, &SAID, act, Some(aim))?, (1, 1));
                }
                assert_eq!(order(&mut world, &SAID, act, Some(mine))?, (0, 0));
            } else {
                assert_eq!(order(&mut world, &SAID, act, None)?, (2, 2), "{place:?}");
            }
            assert!(world.contains(dense), "{act:?} in {place:?}");
            assert!(world.contains(keyed), "{act:?} in {place:?}");
            assert!(!world.contains(mine), "{act:?} in {place:?}");
        }
    }
    let mut world = Place::Alone.world()?;
    let dense = world.create_now(&mut ReflectedValues(&[(Other::DECL, &Other(1))]))?;
    order(&mut world, &SPARES, Act::Destroy, Some(dense))?;
    assert!(!world.contains(dense));
    Ok(())
}

#[test]
fn a_cascade_spares_what_the_system_does_not_say() -> Outcome {
    for &place in CHECKED {
        let mut world = place.world()?;
        let target = world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark(1))]))?;
        let said = world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark(2))]))?;
        let other = world.create_now(&mut ReflectedValues(&[(Other::DECL, &Other(2))]))?;
        let tied = type_key::<Tied>(&world)?;
        world.relate_now(tied, said, target, &Tied)?;
        world.relate_now(tied, other, target, &Tied)?;
        // A link is a type its source carries: destroyed only by a system that says it.
        let refused = order(&mut world, &CUTS, Act::Destroy, Some(said))?;
        assert_eq!(refused, (1, 1), "{place:?}");
        assert!(world.contains(said), "{place:?}");
        let refused = order(&mut world, &SAID, Act::Destroy, Some(target))?;
        assert_eq!(refused, (1, 1), "{place:?}");
        assert!(!world.contains(target));
        assert!(!world.contains(said));
        assert!(world.contains(other), "{place:?}");
    }
    Ok(())
}

#[test]
fn a_cosmetic_system_destroys_only_its_own() -> Outcome {
    for &place in CHECKED {
        let mut world = place.world()?;
        let own = world.create_now(&mut ReflectedValues(&[(Glint::DECL, &Glint(1))]))?;
        // The same types, and what the network sets on an entity of the simulation.
        let sent = world.create_now(&mut ReflectedValues(&[
            (Glint::DECL, &Glint(1)),
            (
                Authority::DECL,
                &Authority {
                    owner: MachineId(1),
                },
            ),
        ]))?;
        assert_eq!(
            order(&mut world, &DIMS, Act::Destroy, Some(sent))?,
            (1, 1),
            "{place:?}"
        );
        assert_eq!(
            order(&mut world, &DIMS, Act::Destroy, Some(own))?,
            (0, 0),
            "{place:?}"
        );
        assert!(world.contains(sent));
        assert!(!world.contains(own));
    }
    Ok(())
}

/// An effect attached to a character goes by the system `cosmetic` that made it its own: the link to
/// its parent and its placement, `predicted` for every entity, are no part of the simulation there.
/// A node of the scene, which carries them alone, and an effect the network knows stay. Fault seen
/// failing: the link judged as any other type.
#[test]
fn a_cosmetic_system_destroys_its_effect_attached_to_a_parent() -> Outcome {
    for &place in CHECKED {
        let mut world = place.world()?;
        let parent = world.create_now(&mut ReflectedValues(&[
            (Mark::DECL, &Mark(1)),
            (Placement::DECL, &Placement::default()),
        ]))?;
        let link = ParentLink { parent };
        let effect = world.create_now(&mut ReflectedValues(&[
            (Glint::DECL, &Glint(1)),
            (Placement::DECL, &Placement::default()),
            (ParentLink::DECL, &link),
        ]))?;
        let node = world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &Placement::default()),
            (ParentLink::DECL, &link),
        ]))?;
        let owner = MachineId(1);
        let sent = world.create_now(&mut ReflectedValues(&[
            (Glint::DECL, &Glint(1)),
            (ParentLink::DECL, &link),
            (Authority::DECL, &Authority { owner }),
        ]))?;
        for (aim, refused) in [(node, 1), (sent, 1), (effect, 0)] {
            assert_eq!(
                order(&mut world, &DIMS, Act::Destroy, Some(aim))?,
                (refused, u64::from(refused)),
                "{place:?}"
            );
            assert_eq!(world.contains(aim), refused == 1, "{place:?}");
        }
        assert!(world.contains(parent), "{place:?}");
        // A system of the simulation can name the link: it does, or the entity stays.
        let marked = world.create_now(&mut ReflectedValues(&[
            (Mark::DECL, &Mark(1)),
            (ParentLink::DECL, &link),
        ]))?;
        assert_eq!(
            order(&mut world, &SAID, Act::Destroy, Some(marked))?,
            (1, 1),
            "{place:?}"
        );
    }
    Ok(())
}

/// The destruction of an effect takes the links of what is under it: a thing of the simulation
/// attached to it, at any depth, holds it, and keeps its link; another effect does not. Fault seen
/// failing: what is under the effect not looked at (the link of the simulation taken off by a system
/// `cosmetic`, which no replay plays again).
#[test]
fn a_cosmetic_system_never_detaches_a_thing_of_the_simulation() -> Outcome {
    for &place in CHECKED {
        let mut world = place.world()?;
        let effect = world.create_now(&mut ReflectedValues(&[
            (Glint::DECL, &Glint(1)),
            (Placement::DECL, &Placement::default()),
        ]))?;
        let node = world.create_now(&mut ReflectedValues(&[(
            ParentLink::DECL,
            &ParentLink { parent: effect },
        )]))?;
        let link = ParentLink { parent: node };
        let core = world.create_now(&mut ReflectedValues(&[
            (Core::DECL, &Core(1)),
            (ParentLink::DECL, &link),
        ]))?;
        let refused = order(&mut world, &DIMS, Act::Destroy, Some(effect))?;
        assert_eq!(refused, (1, 1), "{place:?}");
        assert!(world.contains(effect), "{place:?}");
        assert_eq!(world.parent_of(core)?, Some(node), "{place:?}");
        world.destroy_now(core)?;
        let sparks = world.create_now(&mut ReflectedValues(&[
            (Glint::DECL, &Glint(2)),
            (ParentLink::DECL, &link),
        ]))?;
        let refused = order(&mut world, &DIMS, Act::Destroy, Some(effect))?;
        assert_eq!(refused, (0, 0), "{place:?}");
        assert!(!world.contains(effect), "{place:?}");
        assert!(world.contains(sparks), "{place:?}");
        assert_eq!(world.parent_of(node)?, None, "{place:?}");
    }
    Ok(())
}

/// In the scope `all`, a going back past the death of an attached effect gives it back whole,
/// attached: the system takes it off again at the next step it plays.
#[cfg(feature = "rollback")]
#[test]
fn a_going_back_gives_back_an_effect_attached_to_a_parent() -> Outcome {
    let mut world = Place::All.world()?;
    let parent = world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark(1))]))?;
    let effect = world.create_now(&mut ReflectedValues(&[
        (Glint::DECL, &Glint(3)),
        (ParentLink::DECL, &ParentLink { parent }),
    ]))?;
    rewind::step(&mut world, 1, |_| Ok(()))?;
    let writer = writer_of(&mut world, &DIMS)?;
    let destroys = |world: &mut World| {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| deferred.destroy(effect))?;
        world.write_queued_now().map(|_| ())
    };
    rewind::step(&mut world, 2, destroys)?;
    assert!(!world.contains(effect));
    world.rollback_to(t3dd_base::TickIndex(1))?;
    assert_eq!(rewind::read::<Glint>(&world, effect)?, Some(Glint(3)));
    assert_eq!(
        rewind::read::<ParentLink>(&world, effect)?,
        Some(ParentLink { parent })
    );
    rewind::step(&mut world, 2, destroys)?;
    assert!(!world.contains(effect));
    Ok(())
}

#[test]
fn a_batch_of_the_world_outside_touches_is_refused_whole() -> Outcome {
    for &place in CHECKED {
        let mut world = place.world()?;
        let live = world.status()?.entities;
        assert_eq!(
            world.run_system_alone(&POURS).err(),
            Some(EcsError::BatchOutsideTouches {
                system: POURS.name,
                ty: "reach.other",
            }),
            "{place:?}"
        );
        assert_eq!(world.status()?.entities, live);
        assert_eq!(world.status()?.authority_refused, 1);
        world.run_system_alone(&POURS_NOTHING)?;
        assert_eq!(world.status()?.authority_refused, 1);
        world.run_system_alone(&POURS_SAID)?;
        assert_eq!(world.status()?.entities, live + 3);
        // Out of a system, no declaration to compare with.
        pour(&mut world)?;
        assert_eq!(world.status()?.entities, live + 6);
    }
    let mut world = Place::Alone.world()?;
    world.run_system_alone(&POURS)?;
    Ok(())
}

/// Changes written, then the rank prepared for another system before they are applied: they
/// are judged by the declaration of the system that wrote them, the next by the new one.
#[test]
fn changes_that_wait_are_judged_by_the_system_that_wrote_them() -> Outcome {
    for &place in CHECKED {
        let mut world = place.world()?;
        let writer = writer_of(&mut world, &SAID)?;
        let other = type_key::<Other>(&world)?;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            record(Act::CreateSaid, None, other, deferred);
        })?;
        assert_eq!(writer_of(&mut world, &DIMS)?, writer);
        assert_eq!(world.write_queued_now()?.refused, 0, "{place:?}");
        assert_eq!(
            written(&mut world, writer, Act::CreateSaid, None)?,
            (1, 1),
            "{place:?}"
        );
    }
    Ok(())
}

/// Another system named as `said`.
mod twin {
    use super::{DeferredWriter, EcsError, Mark, system};

    /// Named as the other, and destroying nothing.
    #[system(module = "reach", always, touches(Mark), destroys_with())]
    pub fn said(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
        Ok(())
    }
}

#[test]
fn two_systems_of_one_name_are_refused_in_a_graph() -> Outcome {
    let world = plain_world()?;
    let setup = SystemSetup::new(world.id(), world.types(), NodeRank(0));
    let second = SystemSetup::new(world.id(), world.types(), NodeRank(1));
    let mut systems = GraphSystems::new(world.id(), world.types());
    systems.add(NodeRank(0), &SAID, &SAID.build_for(&setup)?)?;
    assert_eq!(
        systems
            .add(NodeRank(1), &twin::SAID, &twin::SAID.build_for(&second)?)
            .err(),
        Some(EcsError::SystemNameTaken { system: SAID.name })
    );
    // The passes of one system share its declaration.
    systems.add(NodeRank(1), &SAID, &SAID.build_for(&second)?)?;
    Ok(())
}

#[test]
fn the_check_follows_a_reload_of_the_types() -> Outcome {
    let mut world = Place::Remote.world()?;
    let writer = writer_of(&mut world, &SAID)?;
    // A module declared first: every key of the world moves.
    let mut types = TypeRegistry::new();
    types.declare(&LATER);
    types.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    types.declare(&TYPES);
    types.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    types.declare_resources(&RESOURCES);
    let before = type_key::<Mark>(&world)?;
    world.rekey(&types.freeze()?)?;
    assert_ne!(type_key::<Mark>(&world)?, before);
    assert_eq!(written(&mut world, writer, Act::CreateSaid, None)?, (0, 0));
    assert_eq!(written(&mut world, writer, Act::Create, None)?, (1, 1));
    Ok(())
}

/// A type of the module declared first after the reload.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "earlier.first")]
pub struct First(pub u32);

static LATER: ComponentSet = component_set!(earlier: First);
