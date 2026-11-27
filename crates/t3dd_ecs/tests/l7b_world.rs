//! The tests of the lot `ecs-L7b` of `docs/design/ecs.md` (amendment 27): the points the
//! placement and the hierarchy hold to in the rest of the world, tried on types of trial (the
//! placement itself is the lot `ecs-L7`): a value that changes only through an application and
//! its record `Replace` (point 11), the list of the entities that changed place for an observer
//! that asks for it (point 12), a type added with its companion in one move (point 15), a
//! change of group and an insertion of several types in one move (point 20).

#[path = "common/machine.rs"]
mod machine;

use std::sync::{Arc, Mutex, PoisonError};

use t3dd_ecs::deferred::SystemId;
use t3dd_ecs::{
    AppliedFrom, Component, ComponentSet, EcsError, EntityHandle, FrozenTypes, GroupKey,
    ReflectedValues, StructureKind, StructureObserver, StructureRecord, TypeRegistry, World,
    WriterId, component_set,
};
use t3dd_reflect::{Reflect, value_as};
use t3dd_tasks::NodeRank;

/// The result of a test that may fail on an error of the world.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The anchor of an entity: a value that changes only through an application.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.anchor")]
#[component(replace_recorded)]
struct Anchor(u32);

/// The same, kept by entity outside the archetypes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.keyed_anchor")]
#[component(replace_recorded, storage = "keyed")]
struct KeyedAnchor(u32);

/// A value written as any other: its replacements write no record.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.plain")]
struct Plain(u32);

/// A key that groups the rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.band")]
#[component(group_key)]
struct Band(u16);

impl GroupKey for Band {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

static HOLD: ComponentSet = component_set!(hold: Anchor, KeyedAnchor, Plain, Band);

/// The types of the trial.
fn types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&HOLD);
    registry.freeze()
}

/// What an observer saw of one record: what was done, to which type, and to whom.
type Seen = (StructureKind, Option<&'static str>, EntityHandle);

/// The records an observer saw, shared with the test.
type SeenLog = Arc<Mutex<Vec<Seen>>>;

/// An observer that keeps every record it receives, by the stable name of its type.
struct Records {
    types: FrozenTypes,
    seen: SeenLog,
}

impl StructureObserver for Records {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.extend(records.iter().map(|record| {
            let name = record.key().map(|key| self.types.name_of(key));
            (record.kind(), name, record.entity())
        }));
    }
}

/// The records seen since the last call, taken.
fn taken(seen: &SeenLog) -> Vec<Seen> {
    core::mem::take(&mut *seen.lock().unwrap_or_else(PoisonError::into_inner))
}

/// A world of the types of the trial, of chunks of a page, with an observer of its records,
/// one lane and one writer.
fn world() -> Result<(World, SeenLog, WriterId), EcsError> {
    let types = types()?;
    let mut world = World::new(&types, &machine::rules_with_chunk(4096, 1))?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    world.add_structure_observer(Box::new(Records {
        types,
        seen: Arc::clone(&seen),
    }));
    world.set_lanes(1)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    Ok((world, seen, writer))
}

/// The value of the type `T` of `entity`.
fn read<T: Component + Copy>(world: &World, entity: EntityHandle) -> Result<T, EcsError> {
    let key = world.types().key_of::<T>().ok_or(EcsError::UnknownType)?;
    let value = world.read_reflected(entity, key)?;
    value_as::<T>(&*value).copied().ok_or(EcsError::WrongType)
}

/// An entity of an anchor, a keyed anchor and a plain value.
fn anchored(world: &mut World, at: u32) -> Result<EntityHandle, EcsError> {
    world.create_now(&mut ReflectedValues(&[
        (Anchor::DECL, &Anchor(at)),
        (KeyedAnchor::DECL, &KeyedAnchor(at)),
        (Plain::DECL, &Plain(at)),
    ]))
}

#[test]
fn a_replacement_now_records_replace_when_its_bits_change() -> Outcome {
    let (mut world, seen, _) = world()?;
    let entity = anchored(&mut world, 1)?;
    assert_eq!(taken(&seen), vec![(StructureKind::Create, None, entity)]);
    // The same bits: nothing is recorded, of any type.
    world.insert_now(entity, Anchor(1))?;
    world.insert_now(entity, KeyedAnchor(1))?;
    world.insert_now(entity, Plain(1))?;
    assert_eq!(taken(&seen), vec![]);
    // Other bits: a type `replace_recorded` writes `Replace`, a type written as any other
    // nothing.
    world.insert_now(entity, Anchor(2))?;
    world.insert_now(entity, KeyedAnchor(2))?;
    world.insert_now(entity, Plain(2))?;
    let anchor = world.types().key_of::<Anchor>().ok_or("anchor")?;
    world.insert_reflected(entity, anchor, &Anchor(3))?;
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Replace, Some("hold.anchor"), entity),
            (StructureKind::Replace, Some("hold.keyed_anchor"), entity),
            (StructureKind::Replace, Some("hold.anchor"), entity),
        ]
    );
    assert_eq!(read::<Anchor>(&world, entity)?, Anchor(3));
    assert_eq!(read::<KeyedAnchor>(&world, entity)?, KeyedAnchor(2));
    assert_eq!(read::<Plain>(&world, entity)?, Plain(2));
    // The first value of a type is an addition, never a replacement.
    let bare = world.create_now(&mut ReflectedValues(&[(Plain::DECL, &Plain(0))]))?;
    world.insert_now(bare, Anchor(4))?;
    let taken_now = taken(&seen);
    assert_eq!(
        taken_now.last(),
        Some(&(StructureKind::Add, Some("hold.anchor"), bare))
    );
    Ok(())
}

#[test]
fn a_replacement_by_the_writer_records_replace_when_its_bits_change() -> Outcome {
    let (mut world, seen, writer) = world()?;
    let first = anchored(&mut world, 1)?;
    let second = anchored(&mut world, 1)?;
    taken(&seen);
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        // The same bits on the first: nothing; other bits on the second, then the bits it
        // just took (nothing more), then others again; a plain value: nothing.
        deferred.insert(first, Anchor(1));
        deferred.insert(second, Anchor(5));
        deferred.insert(second, Anchor(5));
        deferred.insert(second, Anchor(6));
        deferred.insert(first, Plain(9));
        deferred.insert(second, KeyedAnchor(7));
    })?;
    // Recorded, not applied: nothing seen yet.
    assert_eq!(taken(&seen), vec![]);
    world.write_queued_now()?;
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Replace, Some("hold.anchor"), second),
            (StructureKind::Replace, Some("hold.anchor"), second),
            (StructureKind::Replace, Some("hold.keyed_anchor"), second),
        ]
    );
    assert_eq!(read::<Anchor>(&world, first)?, Anchor(1));
    assert_eq!(read::<Anchor>(&world, second)?, Anchor(6));
    assert_eq!(read::<Plain>(&world, first)?, Plain(9));
    assert_eq!(read::<KeyedAnchor>(&world, second)?, KeyedAnchor(7));
    Ok(())
}
