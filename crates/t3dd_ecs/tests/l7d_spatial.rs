//! The tests of the lot ecs-L7d of `docs/design/ecs.md` (amendment 46 points 1, 2 and 4): the
//! types an entity loses in one move (`World::remove_all_now`), their records in the order
//! given, a refusal that changes nothing; an entity that leaves every tree loses its links and
//! its depth in one move of its row.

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
