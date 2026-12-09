//! The tests of the lot ecs-L7d of `docs/design/ecs.md` (amendment 46 points 1, 2 and 4): the
//! types an entity loses in one move (`World::remove_all_now`), their records in the order
//! given, a refusal that changes nothing, no archetype made between; an entity that leaves every
//! tree loses its links and its depth in one move of its row, without an allocation once the
//! keeper made its room, at once or by the deferred writer.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use t3dd_ecs::spatial::{
    ChildPlace, HierarchyDepth, HierarchyLinks, ParentLink, Placement, SPATIAL_TYPES,
};
use t3dd_ecs::test_support::{test_world, type_key};
use t3dd_ecs::{
    AppliedFrom, Component, EcsError, EntityHandle, ReflectedValues, StructureKind,
    StructureObserver, StructureRecord, TypeRegistry, World, component_set,
};
use t3dd_reflect::Reflect;

/// The outcome of a test.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A count the tests give an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "lot.count")]
struct Count(u32);

/// A mark the tests give an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "lot.mark")]
struct Mark(u16);

/// A value keyed by entity: it moves no row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "lot.note")]
#[component(storage = "keyed")]
struct Note(u8);

/// The types of the tests.
static LOT: t3dd_ecs::ComponentSet = component_set!(lot: Count, Mark, Note);

/// A world of the placement and of the types of the tests.
fn world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare(&LOT);
    test_world(types)
}

/// What an observer saw, shared with the test: the moves of the entity it watches, and the
/// records of each application.
#[derive(Default)]
struct Seen {
    moves: AtomicU32,
    applications: AtomicU32,
    removals: std::sync::Mutex<Vec<StructureRecord>>,
}

/// An observer that asks for the moves and counts those of one entity.
struct Watch {
    entity: EntityHandle,
    seen: Arc<Seen>,
}

impl StructureObserver for Watch {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        self.seen.applications.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut removals) = self.seen.removals.lock() {
            removals.extend(
                records
                    .iter()
                    .filter(|record| record.kind() == StructureKind::Remove)
                    .copied(),
            );
        }
    }

    fn asks_moves(&self) -> bool {
        true
    }

    fn moved(&mut self, _world: &World, entities: &[EntityHandle]) {
        let mine = entities
            .iter()
            .filter(|&&moved| moved == self.entity)
            .count();
        self.seen
            .moves
            .fetch_add(u32::try_from(mine).unwrap_or(u32::MAX), Ordering::Relaxed);
    }
}

/// Watches the moves of `entity` in `world`.
fn watch(world: &mut World, entity: EntityHandle) -> Arc<Seen> {
    let seen = Arc::new(Seen::default());
    world.add_structure_observer(Box::new(Watch {
        entity,
        seen: Arc::clone(&seen),
    }));
    seen
}

/// Two types taken off in one move of the row, in one application: their records come in the
/// order given, and the entity keeps what it was not asked to lose.
#[test]
fn types_taken_off_together_move_the_row_once() -> Outcome {
    let mut world = world()?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Count::DECL, &Count(3)),
        (Mark::DECL, &Mark(4)),
        (Placement::DECL, &Placement::default()),
    ]))?;
    // Another row of the same archetype, which takes the place the entity leaves.
    world.create_now(&mut ReflectedValues(&[
        (Count::DECL, &Count(5)),
        (Mark::DECL, &Mark(6)),
        (Placement::DECL, &Placement::default()),
    ]))?;
    let (count, mark) = (type_key::<Count>(&world)?, type_key::<Mark>(&world)?);
    let placement = type_key::<Placement>(&world)?;
    let seen = watch(&mut world, entity);
    world.remove_all_now(entity, &[mark, count])?;
    assert_eq!(seen.moves.load(Ordering::Relaxed), 1);
    assert_eq!(seen.applications.load(Ordering::Relaxed), 1);
    let removals = seen.removals.lock().map_err(|_| "the records")?.clone();
    let order: Vec<_> = removals.iter().map(StructureRecord::key).collect();
    assert_eq!(order, [Some(mark), Some(count)]);
    assert!(removals.iter().all(|record| record.entity() == entity));
    assert!(!world.has(entity, count)? && !world.has(entity, mark)?);
    assert!(world.has(entity, placement)?);
    // No type: nothing moves, nothing is recorded.
    world.remove_all_now(entity, &[])?;
    assert_eq!(seen.applications.load(Ordering::Relaxed), 1);
    Ok(())
}

/// Every refusal comes before anything changes: a type the entity does not have, a type given
/// twice, a type keyed by entity; the entity keeps all it had, nothing moves and no observer is
/// called.
#[test]
fn a_refused_removal_changes_nothing() -> Outcome {
    let mut world = world()?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Count::DECL, &Count(2)),
        (Note::DECL, &Note(7)),
    ]))?;
    let (count, mark) = (type_key::<Count>(&world)?, type_key::<Mark>(&world)?);
    let note = type_key::<Note>(&world)?;
    let seen = watch(&mut world, entity);
    let refused = |world: &mut World, keys: &[_]| world.remove_all_now(entity, keys).err();
    assert_eq!(
        refused(&mut world, &[count, mark]),
        Some(EcsError::NoComponent)
    );
    assert_eq!(
        refused(&mut world, &[count, count]),
        Some(EcsError::DuplicateComponent)
    );
    assert_eq!(
        refused(&mut world, &[count, note]),
        Some(EcsError::WrongType)
    );
    assert!(world.has(entity, count)? && world.has(entity, note)?);
    assert_eq!(seen.applications.load(Ordering::Relaxed), 0);
    assert_eq!(seen.moves.load(Ordering::Relaxed), 0);
    Ok(())
}

/// A root whose only child is taken away leaves every tree: its links and its depth go in one
/// move of its row, where they went in two before the lot ecs-L7d (docs/design/ecs.md
/// amendment 31 point 12, amendment 46 point 4).
#[test]
fn a_tree_left_in_one_move() -> Outcome {
    let mut world = world()?;
    let root = world.create_now(&mut ReflectedValues(&[(
        Placement::DECL,
        &Placement::default(),
    )]))?;
    let child = world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &Placement::default()),
        (ParentLink::DECL, &ParentLink { parent: root }),
    ]))?;
    let (links, depth) = (
        type_key::<HierarchyLinks>(&world)?,
        type_key::<HierarchyDepth>(&world)?,
    );
    assert!(world.has(root, links)? && world.has(root, depth)?);
    let seen = watch(&mut world, root);
    world.set_parent_now(child, None, ChildPlace::Last)?;
    assert!(!world.has(root, links)? && !world.has(root, depth)?);
    assert!(!world.has(child, links)? && !world.has(child, depth)?);
    // The root moved once: its links and its depth together.
    assert_eq!(seen.moves.load(Ordering::Relaxed), 1);
    let status = world.hierarchy_status()?;
    assert_eq!((status.trees, status.nodes), (0, 0));
    Ok(())
}

/// Fixed (test): the rounds played before the measure, so that the keeper, the free handles,
/// the lists of the world and the rings of the log made their room.
const WARM: u32 = 32_768;

/// Fixed (test): the rounds measured.
const MEASURED: u32 = 256;

/// A world of the placement and of the types of the tests, its structure log at the floor of
/// `ecs.log.max_bytes`: its two rings reach their bound within the warm rounds, and stop
/// growing (docs/design/ecs.md amendment 47).
fn small_log_world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare(&LOT);
    let mut rules = t3dd_ecs::test_support::test_rules();
    rules.log_max_bytes = *t3dd_ecs::settings::EcsLogSettings::MAX_BYTES_RANGE.start();
    World::new(&types.freeze()?, &rules)
}

/// A root placed, alone.
fn root(world: &mut World) -> Result<EntityHandle, EcsError> {
    world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &Placement::default()),
        (Count::DECL, &Count(1)),
    ]))
}

/// A child placed under `parent`, made at once.
fn child_of(world: &mut World, parent: EntityHandle) -> Result<EntityHandle, EcsError> {
    world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &Placement::default()),
        (ParentLink::DECL, &ParentLink { parent }),
    ]))
}

/// A tree of a root and its one child, made at once: the root and the child.
fn pair(world: &mut World) -> Result<[EntityHandle; 2], EcsError> {
    let root = root(world)?;
    Ok([root, child_of(world, root)?])
}

/// Two roots placed, each alone.
fn two_roots(world: &mut World) -> Result<[EntityHandle; 2], EcsError> {
    Ok([root(world)?, root(world)?])
}

/// What a round of the tests of allocation does to two entities it made out of the measure,
/// in the measure; the entity it makes, if any.
type Act<'a> =
    dyn FnMut(&mut World, [EntityHandle; 2]) -> Result<Option<EntityHandle>, EcsError> + 'a;

/// Plays `rounds` rounds: two entities made by `made` out of the measure, `act` in the
/// measure, every entity of the round destroyed out of it; the allocations of the measures.
/// The keeper wrote rows of the world in each measured application: its count of rows written,
/// read just before and just after the measure, rises at every round (`act` makes the keeper
/// work, the measure counts its work).
fn measured_rounds(
    world: &mut World,
    rounds: u32,
    made: &mut dyn FnMut(&mut World) -> Result<[EntityHandle; 2], EcsError>,
    act: &mut Act<'_>,
) -> Result<u64, EcsError> {
    let mut allocations = 0;
    for _ in 0..rounds {
        let both = made(world)?;
        let written = world.hierarchy_status()?.keeper_rows_written;
        let mut outcome = Ok(None);
        allocations += allocation_counter::measure(|| outcome = act(world, both)).count_total;
        let made_now = outcome?;
        assert!(
            world.hierarchy_status()?.keeper_rows_written > written,
            "the keeper wrote in the application measured"
        );
        let [first, second] = both;
        for entity in [made_now, Some(second), Some(first)].into_iter().flatten() {
            if world.contains(entity) {
                world.destroy_now(entity)?;
            }
        }
    }
    Ok(allocations)
}

/// Warms `world` with `WARM` rounds, then measures `MEASURED`: no allocation, the keeper having
/// written in every round (`measured_rounds`), every tree gone at the end.
fn allocates_nothing(
    world: &mut World,
    made: &mut dyn FnMut(&mut World) -> Result<[EntityHandle; 2], EcsError>,
    act: &mut Act<'_>,
) -> Outcome {
    measured_rounds(world, WARM, made, act)?;
    assert_eq!(measured_rounds(world, MEASURED, made, act)?, 0);
    let after = world.hierarchy_status()?;
    assert_eq!((after.trees, after.nodes), (0, 0));
    Ok(())
}

/// The deferred writer of `world`, of one lane.
fn deferred_writer(world: &mut World) -> Result<t3dd_ecs::deferred::WriterId, EcsError> {
    world.set_lanes(1)?;
    world.add_writer(t3dd_ecs::deferred::SystemId(t3dd_tasks::NodeRank(1)))
}

/// The last child of a root destroyed at once: the root leaves every tree, its links and its
/// depth taken off by the keeper during the application of the destruction, which holds the
/// list of the records of the world. Once the keeper made its room, the round allocates
/// nothing (docs/design/ecs.md amendment 46 point 4).
#[test]
fn a_tree_left_at_a_destruction_allocates_nothing() -> Outcome {
    let mut world = small_log_world()?;
    allocates_nothing(&mut world, &mut pair, &mut |world, [_, child]| {
        world.destroy_now(child).map(|()| None)
    })
}

/// The link of the one child of a root taken off by the deferred writer, applied at a point
/// of application: the root and the child leave every tree in the application. Once the keeper
/// made its room, the round allocates nothing.
#[test]
fn a_tree_left_by_the_deferred_writer_allocates_nothing() -> Outcome {
    let mut world = small_log_world()?;
    let link = type_key::<ParentLink>(&world)?;
    let writer = deferred_writer(&mut world)?;
    allocates_nothing(&mut world, &mut pair, &mut |world, [_, child]| {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| deferred.remove(child, link))?;
        world.write_queued_now().map(|_| None)
    })
}

/// A child born under a root at once: the keeper gives the root and the child their links,
/// their depth and their global placement during the application of the birth, which holds the
/// list of the records of the world. Once the keeper made its room, the round allocates
/// nothing.
#[test]
fn a_tree_entered_at_a_birth_allocates_nothing() -> Outcome {
    let mut world = small_log_world()?;
    let mut alone = |world: &mut World| root(world).map(|root| [root, root]);
    allocates_nothing(&mut world, &mut alone, &mut |world, [root, _]| {
        child_of(world, root).map(Some)
    })
}

/// A link to a root given to an entity alone by the deferred writer, applied at a point of
/// application: both enter a tree in the application. Once the keeper made its room, the round
/// allocates nothing.
#[test]
fn a_tree_entered_by_the_deferred_writer_allocates_nothing() -> Outcome {
    let mut world = small_log_world()?;
    let writer = deferred_writer(&mut world)?;
    allocates_nothing(&mut world, &mut two_roots, &mut |world, [parent, child]| {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.insert(child, ParentLink { parent });
        })?;
        world.write_queued_now().map(|_| None)
    })
}

/// A link to a root given to an entity alone with another type, in one move at once
/// (`insert_all_now`, which holds the list of the records of the world while it applies): both
/// enter a tree during that application. Once the keeper made its room, the round allocates
/// nothing.
#[test]
fn a_tree_entered_by_an_insertion_of_several_allocates_nothing() -> Outcome {
    let mut world = small_log_world()?;
    allocates_nothing(&mut world, &mut two_roots, &mut |world, [parent, child]| {
        world
            .insert_all_now(
                child,
                &mut ReflectedValues(&[
                    (ParentLink::DECL, &ParentLink { parent }),
                    (Mark::DECL, &Mark(2)),
                ]),
            )
            .map(|()| None)
    })
}

/// Three types taken off at once make one archetype, the one without them, and none between;
/// the same removal again follows the edge kept, and makes none.
#[test]
fn types_taken_off_together_make_no_archetype_between() -> Outcome {
    let mut world = world()?;
    let make = |world: &mut World, at: u32| {
        world.create_now(&mut ReflectedValues(&[
            (Count::DECL, &Count(at)),
            (Mark::DECL, &Mark(1)),
            (Placement::DECL, &Placement::default()),
        ]))
    };
    let (first, second) = (make(&mut world, 1)?, make(&mut world, 2)?);
    let (count, mark) = (type_key::<Count>(&world)?, type_key::<Mark>(&world)?);
    let placement = type_key::<Placement>(&world)?;
    let archetypes = world.status()?.archetypes;
    world.remove_all_now(first, &[count, mark, placement])?;
    // Only the global placement is left: its archetype, made now, and no other.
    assert_eq!(world.status()?.archetypes, archetypes + 1);
    world.remove_all_now(second, &[placement, count, mark])?;
    assert_eq!(world.status()?.archetypes, archetypes + 1);
    Ok(())
}
