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

/// Fixed (test): the bytes of the structure log of the worlds of the tests of allocation, the
/// floor of `ecs.log.max_bytes`: its two rings reach their bound within the warm rounds, and
/// stop growing (docs/design/ecs.md amendment 47).
const LOG_BYTES: u64 = 1 << 20;

/// Fixed (test): the rounds played before the measure, so that the keeper, the free handles,
/// the lists of the world and the rings of the log at `LOG_BYTES` made their room.
const WARM: u32 = 32_768;

/// Fixed (test): the rounds measured.
const MEASURED: u32 = 256;

/// A world of the placement and of the types of the tests, its structure log at `LOG_BYTES`.
fn small_log_world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare(&LOT);
    let mut rules = t3dd_ecs::test_support::test_rules();
    rules.log_max_bytes = LOG_BYTES;
    World::new(&types.freeze()?, &rules)
}

/// A tree of a root and its one child, made at once: the root and the child.
fn pair(world: &mut World) -> Result<(EntityHandle, EntityHandle), EcsError> {
    let root = world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &Placement::default()),
        (Count::DECL, &Count(1)),
    ]))?;
    let child = world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &Placement::default()),
        (ParentLink::DECL, &ParentLink { parent: root }),
    ]))?;
    Ok((root, child))
}

/// Plays `rounds` rounds: a tree made out of the measure, taken apart by `apart` in the
/// measure, its entities destroyed out of it; the allocations of the measures.
fn rounds_apart(
    world: &mut World,
    rounds: u32,
    apart: &mut dyn FnMut(&mut World, EntityHandle) -> Result<(), EcsError>,
) -> Result<u64, EcsError> {
    let mut allocations = 0;
    for _ in 0..rounds {
        let (root, child) = pair(world)?;
        let mut outcome = Ok(());
        allocations += allocation_counter::measure(|| outcome = apart(world, child)).count_total;
        outcome?;
        // The root alone again: out of every tree.
        let links = type_key::<HierarchyLinks>(world)?;
        assert!(!world.has(root, links)?);
        for entity in [root, child] {
            if world.contains(entity) {
                world.destroy_now(entity)?;
            }
        }
    }
    Ok(allocations)
}

/// The last child of a root destroyed at once: the root leaves every tree, its links and its
/// depth taken off by the keeper during the application of the destruction, which holds the
/// list of the records of the world. Once the keeper made its room, the round allocates
/// nothing (docs/design/ecs.md amendment 46 point 4).
#[test]
fn a_tree_left_at_a_destruction_allocates_nothing() -> Outcome {
    let mut world = small_log_world()?;
    let mut apart = |world: &mut World, child| world.destroy_now(child);
    rounds_apart(&mut world, WARM, &mut apart)?;
    let before = world.hierarchy_status()?;
    assert_eq!(rounds_apart(&mut world, MEASURED, &mut apart)?, 0);
    // The keeper did take the roots off.
    let after = world.hierarchy_status()?;
    assert_eq!((after.trees, after.nodes), (0, 0));
    assert!(after.keeper_rows_written > before.keeper_rows_written);
    Ok(())
}

/// The link of the one child of a root taken off by the deferred writer, applied at a point
/// of application: the root and the child leave every tree in the application. Once the keeper
/// made its room, the round allocates nothing.
#[test]
fn a_tree_left_by_the_deferred_writer_allocates_nothing() -> Outcome {
    let mut world = small_log_world()?;
    let link = type_key::<ParentLink>(&world)?;
    world.set_lanes(1)?;
    let writer = world.add_writer(t3dd_ecs::deferred::SystemId(t3dd_tasks::NodeRank(1)))?;
    let mut apart = |world: &mut World, child| -> Result<(), EcsError> {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| deferred.remove(child, link))?;
        world.write_queued_now().map(|_| ())
    };
    rounds_apart(&mut world, WARM, &mut apart)?;
    let before = world.hierarchy_status()?;
    assert_eq!(rounds_apart(&mut world, MEASURED, &mut apart)?, 0);
    let after = world.hierarchy_status()?;
    assert_eq!((after.trees, after.nodes), (0, 0));
    assert!(after.keeper_rows_written > before.keeper_rows_written);
    Ok(())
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
