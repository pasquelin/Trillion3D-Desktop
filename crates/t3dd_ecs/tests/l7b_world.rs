//! The tests of the lot `ecs-L7b` of `docs/design/ecs.md` (amendment 27): the points the
//! placement and the hierarchy hold to in the rest of the world, tried on types of trial (the
//! placement itself is the lot `ecs-L7`): a value that changes only through an application and
//! its record `Replace` (point 11), the list of the entities that changed place for an observer
//! that asks for it (point 12), a type added with its companion in one move (point 15), a
//! change of group and an insertion of several types in one move (point 20), a system in passes
//! (point 2), a switch set through `TrackedMut` or off at birth (point 7), and what point 22
//! makes precise: a batch birth with its companion, a type declared twice, a companion outside
//! the archetype, a bundle written by hand.

#[path = "common/changed_rows.rs"]
mod changed_rows;
#[path = "common/machine.rs"]
mod machine;
#[path = "common/page_rules.rs"]
mod page_rules;
#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::deferred::SystemId;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::test_support::types_of;
use t3dd_ecs::{
    AppliedFrom, Component, ComponentSet, EcsError, EntityHandle, EntityPlace, FrozenTypes,
    GroupKey, ReflectedValues, StructureKind, StructureObserver, StructureRecord, World, WriterId,
    component_set,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use crate::changed_rows::changed;
use crate::page_rules::page_rules;
use t3dd_ecs::test_support::reflected;
use t3dd_ecs::test_support::{system_by_hand, type_key};

use t3dd_base::test_support::Outcome;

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

/// A key that groups the rows and has a switch: a change of group keeps its switch.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.shelf")]
#[component(group_key, toggle)]
struct Shelf(u16);

impl GroupKey for Shelf {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

/// A spot: what an entity is given with its companion, `Mark`, when it has none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.spot")]
#[component(companion = Mark)]
struct Spot(u32);

/// The companion of a spot: its starting value is not its zero, so that a test sees it given.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "hold.mark", default)]
struct Mark(u32);

impl Default for Mark {
    fn default() -> Self {
        Self(MARK_AT_START)
    }
}

/// The starting value of a `Mark`, a number of trial no test gives.
const MARK_AT_START: u32 = 4_242;

/// A lamp: a switch on at the birth of a row, marked row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.lamp")]
#[component(toggle, tracking = "rows")]
struct Lamp(u32);

/// A flag: a switch off at the birth of a row, for a rare event.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.flag")]
#[component(toggle, switched_off_at_birth, tracking = "rows")]
struct Flag(u32);

/// A leash to another entity: a reference that changes only through an application.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "hold.leash", default)]
#[component(replace_recorded)]
struct Leash {
    to: EntityHandle,
}

impl Default for Leash {
    fn default() -> Self {
        Self {
            to: EntityHandle::DANGLING,
        }
    }
}

/// The same, kept by entity outside the archetypes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "hold.keyed_leash", default)]
#[component(replace_recorded, storage = "keyed")]
struct KeyedLeash {
    to: EntityHandle,
}

impl Default for KeyedLeash {
    fn default() -> Self {
        Self {
            to: EntityHandle::DANGLING,
        }
    }
}

/// The hook of a tether: a reference to an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, t3dd_ecs::SameBits)]
#[reflect(name = "hold.hook", default)]
struct Hook {
    to: EntityHandle,
}

impl Default for Hook {
    fn default() -> Self {
        Self {
            to: EntityHandle::DANGLING,
        }
    }
}

/// A tether that may hold no hook: a reference in an optional value, that changes only
/// through an application.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hold.tether")]
#[component(replace_recorded)]
struct Tether {
    hook: Option<Hook>,
}

static HOLD: ComponentSet = component_set!(
    hold: Anchor,
    KeyedAnchor,
    Plain,
    Band,
    Shelf,
    Spot,
    Mark,
    Lamp,
    Flag,
    Leash,
    KeyedLeash,
    Tether
);

/// The types of the trial.
fn types() -> Result<FrozenTypes, EcsError> {
    types_of(&[&HOLD])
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

/// What a log shared with the test holds since the last call, taken.
fn taken<T>(log: &Arc<Mutex<Vec<T>>>) -> Vec<T> {
    core::mem::take(&mut *log.lock().unwrap_or_else(PoisonError::into_inner))
}

/// A world of `types`, of chunks of a page, with `observer`, one lane and one writer.
fn world_with(
    types: &FrozenTypes,
    observer: Box<dyn StructureObserver>,
) -> Result<(World, WriterId), EcsError> {
    let mut world = World::new(types, &page_rules())?;
    world.add_structure_observer(observer);
    world.set_lanes(1)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    Ok((world, writer))
}

/// A world of the types of the trial, of chunks of a page, with an observer of its records,
/// one lane and one writer.
fn world() -> Result<(World, SeenLog, WriterId), EcsError> {
    let types = types()?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let records = Records {
        types: types.clone(),
        seen: Arc::clone(&seen),
    };
    let (world, writer) = world_with(&types, Box::new(records))?;
    Ok((world, seen, writer))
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
    let anchor = type_key::<Anchor>(&world)?;
    world.insert_reflected(entity, anchor, &Anchor(3))?;
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Replace, Some("hold.anchor"), entity),
            (StructureKind::Replace, Some("hold.keyed_anchor"), entity),
            (StructureKind::Replace, Some("hold.anchor"), entity),
        ]
    );
    assert_eq!(reflected::<Anchor>(&world, entity)?, Anchor(3));
    assert_eq!(reflected::<KeyedAnchor>(&world, entity)?, KeyedAnchor(2));
    assert_eq!(reflected::<Plain>(&world, entity)?, Plain(2));
    // By the reflection: the same bits record nothing; a keyed type records its replacement.
    world.insert_reflected(entity, anchor, &Anchor(3))?;
    world.insert_reflected(entity, type_key::<KeyedAnchor>(&world)?, &KeyedAnchor(8))?;
    assert_eq!(
        taken(&seen),
        vec![(StructureKind::Replace, Some("hold.keyed_anchor"), entity)]
    );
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
    assert_eq!(reflected::<Anchor>(&world, first)?, Anchor(1));
    assert_eq!(reflected::<Anchor>(&world, second)?, Anchor(6));
    assert_eq!(reflected::<Plain>(&world, first)?, Plain(9));
    assert_eq!(reflected::<KeyedAnchor>(&world, second)?, KeyedAnchor(7));
    Ok(())
}

/// The entities an observer that asks was given as having changed place.
type MovedLog = Arc<Mutex<Vec<EntityHandle>>>;

/// An observer that asks for the entities that changed place and keeps them; when `nudge`
/// names an entity, it adds a plain value to it at each application it sees, a move it makes
/// itself.
struct Moves {
    moved: MovedLog,
    nudge: Option<EntityHandle>,
}

impl StructureObserver for Moves {
    fn applied(&mut self, world: &mut World, _records: &[StructureRecord], _from: &AppliedFrom) {
        if let Some(entity) = self.nudge.take() {
            let made = world.insert_now(entity, Plain(77));
            assert_eq!(made, Ok(()));
        }
    }

    fn asks_moves(&self) -> bool {
        true
    }

    fn moved(&mut self, _world: &World, entities: &[EntityHandle]) {
        assert!(!entities.is_empty());
        self.moved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(entities);
    }
}

/// Where an entity is in the storage: its archetype, its chunk and its row in it. Its rank in
/// the archetype is left out: the rows of a later group take other ranks when a row of an
/// earlier group leaves, without moving.
type Place = (t3dd_ecs::ArchetypeId, t3dd_ecs::BlockIndex, u32);

/// A change made at once to a world.
type Change<'a> = dyn FnMut(&mut World) -> Result<(), EcsError> + 'a;

/// Where each of `entities` is, `None` for one that is not live.
fn places(world: &World, entities: &[EntityHandle]) -> Vec<Option<Place>> {
    entities
        .iter()
        .map(|&entity| {
            world.place(entity).ok().map(
                |EntityPlace {
                     archetype,
                     block,
                     row_in_block,
                     ..
                 }| { (archetype, block, row_in_block) },
            )
        })
        .collect()
}

/// Checks that every entity of `entities` live before and after whose place changed between
/// `before` and now was given as moved, and that every entity given is one of them or is no
/// longer live (the list is not made unique: an entity may come more than once); empties
/// what was given.
fn every_move_given(
    world: &World,
    entities: &[EntityHandle],
    before: &[Option<Place>],
    moved: &MovedLog,
    what: &str,
) -> usize {
    let given = taken(moved);
    let now = places(world, entities);
    let mut changed = Vec::new();
    for ((&entity, was), is) in entities.iter().zip(before).zip(&now) {
        if let (Some(was), Some(is)) = (was, is)
            && was != is
        {
            changed.push(entity);
            assert!(
                given.contains(&entity),
                "{what}: {entity:?} moved, not given"
            );
        }
    }
    for entity in given {
        assert!(
            changed.contains(&entity) || world.place(entity).is_err(),
            "{what}: {entity:?} given, neither moved nor destroyed"
        );
    }
    changed.len()
}

#[test]
fn an_observer_that_asks_receives_every_move() -> Outcome {
    let (mut world, _, writer) = world()?;
    let moved: MovedLog = Arc::new(Mutex::new(Vec::new()));
    world.add_structure_observer(Box::new(Moves {
        moved: Arc::clone(&moved),
        nudge: None,
    }));
    let mut made = Vec::new();
    for at in 0..12_u16 {
        made.push(world.create_now(&mut ReflectedValues(&[
            (Anchor::DECL, &Anchor(u32::from(at))),
            (Band::DECL, &Band(at % 2)),
        ]))?);
    }
    // A creation moves nobody.
    assert_eq!(
        every_move_given(&world, &made, &places(&world, &made), &moved, "made"),
        0
    );
    let plain = type_key::<Plain>(&world)?;
    let mut seen = 0;
    // At once: a value replaced in place moves nobody; an addition moves the entity and the
    // last of its group into its row; a change of group alone (no record) moves it too; a
    // removal; the destruction of an entity that is not the last of its group moves the last
    // into its row.
    let (Some(&first), Some(&second)) = (made.first(), made.get(1)) else {
        return Err("made".into());
    };
    let steps: [(&str, bool, &mut Change<'_>); 5] = [
        ("replaced", false, &mut |world| {
            world.insert_now(first, Anchor(99))
        }),
        ("added", true, &mut |world| {
            world.insert_now(first, Plain(1))
        }),
        ("regrouped", true, &mut |world| {
            world.insert_now(first, Band(5))
        }),
        ("removed", true, &mut |world| world.remove_now(first, plain)),
        ("destroyed", true, &mut |world| world.destroy_now(second)),
    ];
    for (what, moves, step) in steps {
        let before = places(&world, &made);
        step(&mut world)?;
        let changed = every_move_given(&world, &made, &before, &moved, what);
        assert_eq!(changed > 0, moves, "{what}: {changed} moved");
        seen += changed;
    }
    // By the writer: additions, changes of group and a destruction, given at the application.
    let before = places(&world, &made);
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        for (&entity, at) in made.iter().zip(0_u16..).skip(1) {
            deferred.insert(entity, Band(at % 3 + 7));
            if at % 3 == 0 {
                deferred.insert(entity, Plain(u32::from(at)));
            }
        }
        if let Some(&third) = made.get(2) {
            deferred.destroy(third);
        }
    })?;
    world.write_queued_now()?;
    seen += every_move_given(&world, &made, &before, &moved, "deferred");
    assert!(seen > 10, "{seen} moves seen");
    Ok(())
}

#[test]
fn the_moves_an_observer_makes_are_given_with_the_application() -> Outcome {
    let (mut world, _, _) = world()?;
    let mut made = Vec::new();
    for at in 0..4_u32 {
        made.push(world.create_now(&mut ReflectedValues(&[(Anchor::DECL, &Anchor(at))]))?);
    }
    let nudged = made.first().copied().ok_or("made")?;
    let moved: MovedLog = Arc::new(Mutex::new(Vec::new()));
    world.add_structure_observer(Box::new(Moves {
        moved: Arc::clone(&moved),
        nudge: Some(nudged),
    }));
    let before = places(&world, &made);
    // The change destroys the last entity, which moves nobody; the observer then adds a value
    // to the first, which moves it and the last left into its row.
    let last = made.last().copied().ok_or("made")?;
    world.destroy_now(last)?;
    let changed = every_move_given(&world, &made, &before, &moved, "nudged");
    assert_eq!(changed, 2);
    Ok(())
}

/// A world of the types of the trial whose observer of moves counts them, with one lane and
/// one writer.
fn moving_world() -> Result<(World, SeenLog, MovedLog, WriterId), EcsError> {
    let (mut world, seen, writer) = world()?;
    let moved: MovedLog = Arc::new(Mutex::new(Vec::new()));
    world.add_structure_observer(Box::new(Moves {
        moved: Arc::clone(&moved),
        nudge: None,
    }));
    Ok((world, seen, moved, writer))
}

/// The times `entity` comes in `given`.
fn times_in(given: &[EntityHandle], entity: EntityHandle) -> usize {
    given.iter().filter(|&&other| other == entity).count()
}

/// The times `entity` was given as moved since the last call; the list emptied.
fn moves_of(moved: &MovedLog, entity: EntityHandle) -> usize {
    times_in(&taken(moved), entity)
}

/// The path of fields of `ranks`, one step each.
fn path_of(ranks: &[u32]) -> Result<t3dd_base::FieldPath, t3dd_base::FieldPathFull> {
    let mut path = t3dd_base::FieldPath::EMPTY;
    for &rank in ranks {
        path.push(rank)?;
    }
    Ok(path)
}

/// An entity born with a leash and a keyed leash, each to no entity.
fn leashed_now(world: &mut World) -> Result<EntityHandle, EcsError> {
    world.create_now(&mut ReflectedValues(&[
        (Leash::DECL, &Leash::default()),
        (KeyedLeash::DECL, &KeyedLeash::default()),
    ]))
}

/// Whether `entity` has the type `T`.
fn has<T: Component>(world: &World, entity: EntityHandle) -> Result<bool, EcsError> {
    world.has(entity, type_key::<T>(world)?)
}

#[test]
fn a_birth_gets_its_companion() -> Outcome {
    let (mut world, seen, writer) = world()?;
    // At once: the creation gives the spot alone; the mark comes with it, in its row.
    let now = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(1))]))?;
    assert_eq!(reflected::<Mark>(&world, now)?, Mark(MARK_AT_START));
    // A creation that gives the companion keeps the value given.
    let given = world.create_now(&mut ReflectedValues(&[
        (Mark::DECL, &Mark(9)),
        (Spot::DECL, &Spot(2)),
    ]))?;
    assert_eq!(reflected::<Mark>(&world, given)?, Mark(9));
    assert_eq!(world.place(now)?.archetype, world.place(given)?.archetype);
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Create, None, now),
            (StructureKind::Create, None, given),
        ]
    );
    // By the writer: one creation, and many from one model.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut ReflectedValues(&[(Spot::DECL, &Spot(3))]));
        deferred.create_n(&mut ReflectedValues(&[(Spot::DECL, &Spot(4))]), 3);
    })?;
    let report = world.write_queued_now()?;
    assert_eq!(report.created, 4);
    let born: Vec<EntityHandle> = taken(&seen).iter().map(|&(_, _, entity)| entity).collect();
    assert_eq!(born.len(), 4);
    for entity in born {
        assert_eq!(reflected::<Mark>(&world, entity)?, Mark(MARK_AT_START));
        assert_eq!(world.place(entity)?.archetype, world.place(now)?.archetype);
    }
    Ok(())
}

#[test]
fn companion_costs_no_second_move() -> Outcome {
    let (mut world, seen, moved, writer) = moving_world()?;
    let spot = type_key::<Spot>(&world)?;
    let mark = type_key::<Mark>(&world)?;
    let mut bare = Vec::new();
    for at in 0..4 {
        bare.push(world.create_now(&mut ReflectedValues(&[(Plain::DECL, &Plain(at))]))?);
    }
    let [first, second, third, fourth] = bare[..] else {
        return Err("four entities".into());
    };
    taken(&seen);
    // At once: the type and its companion in one move, two records.
    world.insert_now(first, Spot(1))?;
    assert_eq!(moves_of(&moved, first), 1);
    assert_eq!(reflected::<Mark>(&world, first)?, Mark(MARK_AT_START));
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Add, Some("hold.spot"), first),
            (StructureKind::Add, Some("hold.mark"), first),
        ]
    );
    // An entity that has its companion keeps it: one move, one record.
    world.insert_now(second, Mark(5))?;
    taken(&seen);
    moves_of(&moved, second);
    world.insert_now(second, Spot(2))?;
    assert_eq!(moves_of(&moved, second), 1);
    assert_eq!(reflected::<Mark>(&world, second)?, Mark(5));
    assert_eq!(
        taken(&seen),
        vec![(StructureKind::Add, Some("hold.spot"), second)]
    );
    // By the writer: one move each, the companion given at the application.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(third, Spot(3));
        deferred.insert(fourth, Spot(4));
    })?;
    let report = world.write_queued_now()?;
    assert_eq!(report.row_moves, 2);
    for entity in [third, fourth] {
        assert!(world.has(entity, spot)? && world.has(entity, mark)?);
        assert_eq!(reflected::<Mark>(&world, entity)?, Mark(MARK_AT_START));
    }
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Add, Some("hold.spot"), third),
            (StructureKind::Add, Some("hold.mark"), third),
            (StructureKind::Add, Some("hold.spot"), fourth),
            (StructureKind::Add, Some("hold.mark"), fourth),
        ]
    );
    assert_eq!(moves_of(&moved, third), 1);
    // An entity that holds its companion keeps it, by an insertion of several types and by
    // the writer; to one without it, a companion given in the same block as its type gives
    // its value, added once.
    let [held_now, held_later] = [5, 6].map(|at| {
        world.create_now(&mut ReflectedValues(&[
            (Plain::DECL, &Plain(at)),
            (Mark::DECL, &Mark(at)),
        ]))
    });
    let [held_now, held_later] = [held_now?, held_later?];
    let given_later = world.create_now(&mut ReflectedValues(&[(Plain::DECL, &Plain(7))]))?;
    taken(&seen);
    taken(&moved);
    world.insert_all_now(
        held_now,
        &mut ReflectedValues(&[(Spot::DECL, &Spot(5)), (Anchor::DECL, &Anchor(5))]),
    )?;
    assert_eq!(moves_of(&moved, held_now), 1);
    assert_eq!(reflected::<Mark>(&world, held_now)?, Mark(5));
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Add, Some("hold.spot"), held_now),
            (StructureKind::Add, Some("hold.anchor"), held_now),
        ]
    );
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(held_later, Spot(6));
        deferred.insert(given_later, Spot(7));
        deferred.insert(given_later, Mark(9));
    })?;
    world.write_queued_now()?;
    assert_eq!(reflected::<Mark>(&world, held_later)?, Mark(6));
    assert_eq!(reflected::<Mark>(&world, given_later)?, Mark(9));
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Add, Some("hold.spot"), held_later),
            (StructureKind::Add, Some("hold.spot"), given_later),
            (StructureKind::Add, Some("hold.mark"), given_later),
        ]
    );
    assert_eq!(moves_of(&moved, held_later), 1);
    Ok(())
}

#[test]
fn a_change_of_group_now_is_one_move() -> Outcome {
    let (mut world, seen, moved, _) = moving_world()?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Band::DECL, &Band(1)),
        (Plain::DECL, &Plain(1)),
    ]))?;
    let archetype = world.place(entity)?.archetype;
    taken(&seen);
    world.insert_now(entity, Band(2))?;
    assert_eq!(moves_of(&moved, entity), 1);
    assert_eq!(world.place(entity)?.archetype, archetype);
    assert_eq!(reflected::<Band>(&world, entity)?, Band(2));
    assert_eq!(reflected::<Plain>(&world, entity)?, Plain(1));
    // A change of group alone writes no record.
    assert_eq!(taken(&seen), vec![]);
    Ok(())
}

#[test]
fn several_types_now_in_one_move() -> Outcome {
    let (mut world, seen, moved, _) = moving_world()?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Anchor::DECL, &Anchor(1)),
        (Band::DECL, &Band(1)),
    ]))?;
    let other = world.create_now(&mut ReflectedValues(&[
        (Anchor::DECL, &Anchor(2)),
        (Band::DECL, &Band(1)),
    ]))?;
    taken(&seen);
    // Two types added, the companion of one, a value replaced that records it, a new group:
    // one move.
    world.insert_all_now(
        entity,
        &mut ReflectedValues(&[
            (Plain::DECL, &Plain(7)),
            (Anchor::DECL, &Anchor(3)),
            (Spot::DECL, &Spot(8)),
            (Band::DECL, &Band(4)),
        ]),
    )?;
    // The entity moved, and the one that took the row it left.
    let given = taken(&moved);
    for mover in [entity, other] {
        assert_eq!(times_in(&given, mover), 1);
    }
    assert_eq!(reflected::<Plain>(&world, entity)?, Plain(7));
    assert_eq!(reflected::<Anchor>(&world, entity)?, Anchor(3));
    assert_eq!(reflected::<Spot>(&world, entity)?, Spot(8));
    assert_eq!(reflected::<Mark>(&world, entity)?, Mark(MARK_AT_START));
    assert_eq!(reflected::<Band>(&world, entity)?, Band(4));
    assert_eq!(
        taken(&seen),
        vec![
            (StructureKind::Add, Some("hold.plain"), entity),
            (StructureKind::Replace, Some("hold.anchor"), entity),
            (StructureKind::Add, Some("hold.spot"), entity),
            (StructureKind::Add, Some("hold.mark"), entity),
        ]
    );
    // The entity that took its row keeps its values.
    assert_eq!(reflected::<Anchor>(&world, other)?, Anchor(2));
    // Values only, replaced in place: no move, the records of what records its replacements.
    world.insert_all_now(
        entity,
        &mut ReflectedValues(&[(Plain::DECL, &Plain(9)), (Anchor::DECL, &Anchor(3))]),
    )?;
    assert_eq!(moves_of(&moved, entity), 0);
    assert_eq!(reflected::<Plain>(&world, entity)?, Plain(9));
    assert_eq!(taken(&seen), vec![]);
    // A change of group alone, given with a value kept: one move, no record.
    world.insert_all_now(
        entity,
        &mut ReflectedValues(&[(Band::DECL, &Band(5)), (Spot::DECL, &Spot(8))]),
    )?;
    assert_eq!(moves_of(&moved, entity), 1);
    assert_eq!(reflected::<Band>(&world, entity)?, Band(5));
    assert_eq!(taken(&seen), vec![]);
    Ok(())
}

#[test]
fn several_types_keep_a_toggle_off() -> Outcome {
    let (mut world, _, _) = world()?;
    let lamp = type_key::<Lamp>(&world)?;
    let flag = type_key::<Flag>(&world)?;
    // A lamp switched off, then given again with a type it lacks, first or second: the move
    // keeps its switch off. A flag switched on keeps it on the same way.
    let orders: [&[(&t3dd_ecs::ComponentDecl, &dyn Reflect)]; 2] = [
        &[(Lamp::DECL, &Lamp(2)), (Plain::DECL, &Plain(2))],
        &[(Plain::DECL, &Plain(2)), (Lamp::DECL, &Lamp(2))],
    ];
    for values in orders {
        let entity = world.create_now(&mut ReflectedValues(&[(Lamp::DECL, &Lamp(1))]))?;
        world.set_enabled_now(entity, lamp, false)?;
        world.insert_all_now(entity, &mut ReflectedValues(values))?;
        assert!(!world.is_enabled(entity, lamp)?, "a lamp switched off");
        assert_eq!(reflected::<Lamp>(&world, entity)?, Lamp(2));
        assert_eq!(reflected::<Plain>(&world, entity)?, Plain(2));
    }
    let entity = world.create_now(&mut ReflectedValues(&[(Flag::DECL, &Flag(1))]))?;
    world.set_enabled_now(entity, flag, true)?;
    world.insert_all_now(
        entity,
        &mut ReflectedValues(&[(Flag::DECL, &Flag(2)), (Plain::DECL, &Plain(2))]),
    )?;
    assert!(world.is_enabled(entity, flag)?, "a flag switched on");
    assert_eq!(reflected::<Flag>(&world, entity)?, Flag(2));
    Ok(())
}

#[test]
fn a_change_of_group_keeps_switches_and_marks() -> Outcome {
    let (mut world, _, writer) = world()?;
    let [lamp, plain, shelf] = [
        type_key::<Lamp>(&world)?,
        type_key::<Plain>(&world)?,
        type_key::<Shelf>(&world)?,
    ];
    let grouped = world.create_now(&mut ReflectedValues(&[
        (Band::DECL, &Band(1)),
        (Lamp::DECL, &Lamp(1)),
        (Plain::DECL, &Plain(1)),
    ]))?;
    let shelved = world.create_now(&mut ReflectedValues(&[(Shelf::DECL, &Shelf(1))]))?;
    let by_writer = world.create_now(&mut ReflectedValues(&[(Shelf::DECL, &Shelf(1))]))?;
    world.set_enabled_now(grouped, lamp, false)?;
    world.set_enabled_now(shelved, shelf, false)?;
    world.set_enabled_now(by_writer, shelf, false)?;
    // By the writer: a key of group with a switch, given a new group, keeps its switch off.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(by_writer, Shelf(2));
    })?;
    world.write_queued_now()?;
    assert!(!world.is_enabled(by_writer, shelf)?, "by the writer");
    assert_eq!(reflected::<Shelf>(&world, by_writer)?, Shelf(2));
    // At once, in a node: the other types of the row keep their switch and their marks; the
    // key itself, with a switch, keeps its switch.
    in_a_node(&mut world)?;
    world.insert_now(grouped, Band(2))?;
    world.insert_now(shelved, Shelf(2))?;
    assert!(!world.is_enabled(grouped, lamp)?, "the other types");
    assert!(!world.is_enabled(shelved, shelf)?, "the key itself");
    assert_eq!(changed(&world, lamp, WorldVersion(11))?, 0);
    assert_eq!(changed(&world, plain, WorldVersion(11))?, 0);
    assert_eq!(reflected::<Band>(&world, grouped)?, Band(2));
    assert_eq!(reflected::<Shelf>(&world, shelved)?, Shelf(2));
    Ok(())
}

#[test]
fn several_types_refused_change_nothing() -> Outcome {
    let (mut world, seen, moved, _) = moving_world()?;
    let entity = world.create_now(&mut ReflectedValues(&[(Anchor::DECL, &Anchor(1))]))?;
    let place = world.place(entity)?;
    taken(&seen);
    // A type given twice: refused, every value dropped, the entity where it was.
    let twice = world.insert_all_now(
        entity,
        &mut ReflectedValues(&[
            (Plain::DECL, &Plain(1)),
            (KeyedAnchor::DECL, &KeyedAnchor(1)),
            (Anchor::DECL, &Anchor(2)),
            (Plain::DECL, &Plain(2)),
        ]),
    );
    assert_eq!(twice, Err(EcsError::DuplicateComponent));
    // The stable identity is given by `insert_now`, which keeps its index.
    let identity = world.insert_all_now(
        entity,
        &mut ReflectedValues(&[(
            t3dd_ecs::StableIdentity::DECL,
            &t3dd_ecs::StableIdentity(t3dd_base::StableId::from_bits(7)),
        )]),
    );
    assert_eq!(identity, Err(EcsError::WrongType));
    assert_eq!(world.place(entity)?, place);
    assert_eq!(reflected::<Anchor>(&world, entity)?, Anchor(1));
    assert!(!has::<Plain>(&world, entity)?);
    assert!(!has::<KeyedAnchor>(&world, entity)?);
    assert_eq!(taken(&seen), vec![]);
    assert_eq!(moves_of(&moved, entity), 0);
    // A value staged and dropped is not given by the next insertion.
    world.insert_all_now(entity, &mut ReflectedValues(&[(Plain::DECL, &Plain(3))]))?;
    assert_eq!(reflected::<Plain>(&world, entity)?, Plain(3));
    assert_eq!(reflected::<Anchor>(&world, entity)?, Anchor(1));
    Ok(())
}

/// An observer that asks for the moves and counts them, without allocating.
struct CountedMoves(Arc<AtomicUsize>);

impl StructureObserver for CountedMoves {
    fn applied(&mut self, _world: &mut World, _records: &[StructureRecord], _from: &AppliedFrom) {}

    fn asks_moves(&self) -> bool {
        true
    }

    fn moved(&mut self, _world: &World, entities: &[EntityHandle]) {
        self.0.fetch_add(entities.len(), Ordering::Relaxed);
    }
}

/// The entities that hold a spot and no anchor: what a cycle of trial creates by the writer.
static LONE_SPOTS: t3dd_ecs::deferred::QueryFilter =
    t3dd_ecs::deferred::QueryFilter::new(&[Spot::DECL], &[Anchor::DECL]);

#[test]
fn the_points_of_hold_allocate_nothing_once_warm() -> Outcome {
    let moves = Arc::new(AtomicUsize::new(0));
    let (mut world, writer) = world_with(&types()?, Box::new(CountedMoves(Arc::clone(&moves))))?;
    let [spot, mark, plain, lamp, shelf, leash, keyed_leash] = [
        type_key::<Spot>(&world)?,
        type_key::<Mark>(&world)?,
        type_key::<Plain>(&world)?,
        type_key::<Lamp>(&world)?,
        type_key::<Shelf>(&world)?,
        type_key::<Leash>(&world)?,
        type_key::<KeyedLeash>(&world)?,
    ];
    let base: Vec<EntityHandle> = (0..40)
        .map(|at| {
            world.create_now(&mut ReflectedValues(&[
                (Anchor::DECL, &Anchor(at)),
                (KeyedAnchor::DECL, &KeyedAnchor(at)),
            ]))
        })
        .collect::<Result<_, _>>()?;
    // A lamp switched off, two shelves switched off, and an entity whose leashes are written
    // by key.
    let lit = world.create_now(&mut ReflectedValues(&[(Lamp::DECL, &Lamp(0))]))?;
    world.set_enabled_now(lit, lamp, false)?;
    let shelved_now = world.create_now(&mut ReflectedValues(&[(Shelf::DECL, &Shelf(0))]))?;
    let shelved_later = world.create_now(&mut ReflectedValues(&[(Shelf::DECL, &Shelf(0))]))?;
    for entity in [shelved_now, shelved_later] {
        world.set_enabled_now(entity, shelf, false)?;
    }
    let leashed = leashed_now(&mut world)?;
    let to = path_of(&[0])?;
    // A cycle of each path the lot writes, each taken at every round: a companion given at
    // birth, by an insertion and by an insertion of several types, at once and by the writer
    // (the spot and its mark both removed after); a replacement that changes its bits, dense
    // and keyed, at once and by the writer (each writes other bits than the one before); a
    // reference written by key, dense and keyed, to an entity born in the round; several types
    // in one move, a switch kept among them; a change of group, a key with a switch among
    // them, at once and by the writer; the moves given to an observer that asks. What the
    // round creates it destroys: the world is the same at the end of each round.
    let cycle = |world: &mut World, round: u32| -> Result<(), EcsError> {
        let mut born = [EntityHandle::DANGLING; 16];
        for (slot, at) in born.iter_mut().zip(0_u32..) {
            *slot = world.create_now(&mut ReflectedValues(&[
                (Plain::DECL, &Plain(at)),
                (Spot::DECL, &Spot(at)),
            ]))?;
        }
        for (&entity, at) in base.iter().zip(0_u16..) {
            world.insert_now(entity, Spot(u32::from(at)))?;
            world.insert_now(entity, Anchor(2 * round + u32::from(at)))?;
            world.insert_now(entity, KeyedAnchor(2 * round + u32::from(at)))?;
            world.insert_all_now(
                entity,
                &mut ReflectedValues(&[(Plain::DECL, &Plain(round)), (Band::DECL, &Band(at % 3))]),
            )?;
            world.insert_now(entity, Band(at % 2))?;
            world.remove_now(entity, spot)?;
            world.remove_now(entity, mark)?;
            world.insert_all_now(
                entity,
                &mut ReflectedValues(&[
                    (Spot::DECL, &Spot(round)),
                    (Plain::DECL, &Plain(at.into())),
                ]),
            )?;
            world.remove_now(entity, spot)?;
            world.remove_now(entity, mark)?;
        }
        for &entity in &born {
            world.destroy_now(entity)?;
        }
        // The lamp switched off given again with a type it lacks, then left as it was; the
        // shelf given another group than the round before.
        world.insert_all_now(
            lit,
            &mut ReflectedValues(&[(Lamp::DECL, &Lamp(round)), (Plain::DECL, &Plain(round))]),
        )?;
        world.remove_now(lit, plain)?;
        let group = u16::try_from(round % 2).map_err(|_| EcsError::Full)?;
        world.insert_now(shelved_now, Shelf(group))?;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            for (&entity, at) in base.iter().zip(0_u32..) {
                deferred.insert(entity, Spot(at));
                deferred.insert(entity, Anchor(2 * round + at + 1));
                deferred.insert(entity, KeyedAnchor(2 * round + at + 1));
            }
            deferred.insert(shelved_later, Shelf(group));
            let made = deferred.create(&mut ReflectedValues(&[(Spot::DECL, &Spot(round))]));
            deferred.set_ref(leashed, leash, to, made);
            deferred.set_ref(leashed, keyed_leash, to, made);
        })?;
        world.write_queued_now()?;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            for &entity in &base {
                deferred.remove(entity, spot);
                deferred.remove(entity, mark);
            }
            deferred.destroy_matching(&LONE_SPOTS);
        })?;
        world.write_queued_now()?;
        Ok(())
    };
    for round in 0..3 {
        cycle(&mut world, round)?;
    }
    world.reserve_log(4096)?;
    let live = world.status()?.entities;
    let before = moves.load(Ordering::Relaxed);
    let mut outcome = Ok(());
    let allocations = allocation_counter::measure(|| outcome = cycle(&mut world, 3)).count_total;
    outcome?;
    assert_eq!(allocations, 0);
    // The cycle measured did move rows, and gave them; the world is as it was, the switches
    // kept off.
    assert!(moves.load(Ordering::Relaxed) > before);
    assert_eq!(world.status()?.entities, live);
    assert!(!world.is_enabled(lit, lamp)?);
    for entity in [shelved_now, shelved_later] {
        assert!(!world.is_enabled(entity, shelf)?);
    }
    Ok(())
}

#[test]
fn a_raw_write_beside_a_type_replace_recorded_is_kept() -> Outcome {
    // The raw slice of a chunk of a type `replace_recorded` is refused when the code compiles
    // (the examples of `ComponentDecl::replace_recorded`); another type of the same chunk is
    // written so, the value that changes only through an application left as it was.
    let (mut world, _, _) = world()?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Anchor::DECL, &Anchor(1)),
        (Plain::DECL, &Plain(1)),
    ]))?;
    let archetype = world.place(entity)?.archetype;
    let block = world.place(entity)?.block;
    let plain = type_key::<Plain>(&world)?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let plain_store = share.read_store(plain)?;
    let mut written = plain_store.block_mut::<Plain>(archetype, block, WorldVersion(0))?;
    if let Some(row) = written.first_mut() {
        row.0 = 2;
    }
    drop(written);
    drop(plain_store);
    drop(share);
    drop(binding);
    assert_eq!(reflected::<Plain>(&world, entity)?, Plain(2));
    assert_eq!(reflected::<Anchor>(&world, entity)?, Anchor(1));
    Ok(())
}

/// Opens a step of base 10 and enters its node of rank 2: what is written there is marked at
/// 12.
fn in_a_node(world: &mut World) -> Result<(), EcsError> {
    world.open_step(
        t3dd_ecs::test_support::step_versions(10, 4),
        crate::track::next(world),
    )?;
    world.enter_node(WorldVersion(12))
}

#[test]
fn toggle_through_tracked_mut_marks_once() -> Outcome {
    let (mut world, _, _) = world()?;
    let lamp = type_key::<Lamp>(&world)?;
    let mut lit = Vec::new();
    for at in 0..4 {
        lit.push(world.create_now(&mut ReflectedValues(&[(Lamp::DECL, &Lamp(at))]))?);
    }
    in_a_node(&mut world)?;
    let mut state = QueryState::<&mut Lamp>::new(world.types())?;
    // Its switch as it is: no change, nothing marked.
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|mut row| {
            assert!(row.toggle());
            assert!(!row.set_toggle(true));
        })?;
    assert_eq!(changed(&world, lamp, WorldVersion(11))?, 0);
    // The first switched off, twice, nothing else written: its row marked by the switch
    // alone, once, and it alone.
    let mut rank = 0;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|mut row| {
            if rank == 0 {
                assert!(row.set_toggle(false));
                assert!(!row.set_toggle(false));
            }
            rank += 1;
        })?;
    assert_eq!(changed(&world, lamp, WorldVersion(11))?, 1);
    // At a later version, the second switched off and written: its row marked once.
    world.enter_node(WorldVersion(13))?;
    rank = 0;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|mut row| {
            if rank == 1 {
                assert!(row.set_toggle(false));
                row.0 += 10;
            }
            rank += 1;
        })?;
    assert_eq!(changed(&world, lamp, WorldVersion(12))?, 1);
    let off: Vec<bool> = lit
        .iter()
        .map(|&entity| world.is_enabled(entity, lamp))
        .collect::<Result<_, _>>()?;
    assert_eq!(off.iter().filter(|on| !**on).count(), 2);
    Ok(())
}

#[test]
fn a_toggle_declared_off_is_off_at_birth() -> Outcome {
    let (mut world, seen, writer) = world()?;
    let lamp = type_key::<Lamp>(&world)?;
    let flag = type_key::<Flag>(&world)?;
    // Born at once, in a creation, by an addition and by an addition of several types; then
    // by the writer, by an addition and in a creation (the last row).
    let made = world.create_now(&mut ReflectedValues(&[
        (Lamp::DECL, &Lamp(1)),
        (Flag::DECL, &Flag(1)),
    ]))?;
    let [added, added_all, added_later] =
        [2, 3, 4].map(|at| world.create_now(&mut ReflectedValues(&[(Lamp::DECL, &Lamp(at))])));
    let [added, added_all, added_later] = [added?, added_all?, added_later?];
    world.insert_now(added, Flag(2))?;
    world.insert_all_now(added_all, &mut ReflectedValues(&[(Flag::DECL, &Flag(3))]))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(added_later, Flag(4));
        deferred.create(&mut ReflectedValues(&[
            (Lamp::DECL, &Lamp(5)),
            (Flag::DECL, &Flag(5)),
        ]));
    })?;
    taken(&seen);
    world.write_queued_now()?;
    let mut born = vec![made, added, added_all, added_later];
    born.extend(created(&seen));
    assert_eq!(born.len(), 5);
    for &entity in &born {
        assert!(!world.is_enabled(entity, flag)?, "a flag is off at birth");
        assert!(world.is_enabled(entity, lamp)?, "a lamp is on at birth");
    }
    // Switched on, it is on. The last row of the chunk, switched on, then destroyed: the row
    // born next takes its place, and finds its bit cleared.
    let last = born.last().copied().ok_or("born")?;
    world.set_enabled_now(last, flag, true)?;
    assert!(world.is_enabled(last, flag)?);
    world.destroy_now(last)?;
    let again = world.create_now(&mut ReflectedValues(&[
        (Lamp::DECL, &Lamp(4)),
        (Flag::DECL, &Flag(4)),
    ]))?;
    assert!(!world.is_enabled(again, flag)?);
    Ok(())
}

/// A system compiled in the passes of a setting of the world (a count with bounds, taken at a
/// reload of the graph of the step).
#[t3dd_ecs::system(module = "hold", passes = "ecs.spatial.depth_passes")]
fn spread(_query: t3dd_ecs::Query<'_, &Plain>) {}

/// A system without passes.
#[t3dd_ecs::system(module = "hold")]
fn gather(_query: t3dd_ecs::Query<'_, &Plain>) {}

/// A declaration written by hand, in the passes of `passes`, exclusive or in a family.
const fn by_hand(
    passes: &'static str,
    exclusive: bool,
    family: Option<&'static str>,
) -> t3dd_ecs::SystemDecl {
    system_by_hand(("hold.by_hand", "hold"), exclusive, family, Some(passes))
}

static EXCLUSIVE_IN_PASSES: t3dd_ecs::SystemDecl = by_hand("hold.passes", true, None);
static MEMBER_IN_PASSES: t3dd_ecs::SystemDecl = by_hand("hold.passes", false, Some("hold_team"));
static KEY_REFUSED: t3dd_ecs::SystemDecl = by_hand("Hold Passes", false, None);
static UNKNOWN_SETTING: t3dd_ecs::SystemDecl = by_hand("hold.no_such_setting", false, None);
static FLOAT_SETTING: t3dd_ecs::SystemDecl = by_hand(
    t3dd_ecs::settings::EcsArchetypeSettings::WARN_TAIL_FRACTION_NAME,
    false,
    None,
);

#[test]
fn a_system_in_passes_is_refused_where_it_cannot_be() -> Outcome {
    let (world, _, _) = world()?;
    let types = world.types().clone();
    let setup = t3dd_ecs::SystemSetup::new(world.id(), &types, NodeRank(0));
    // Declared by the attribute: built, its setting said.
    assert_eq!(
        SPREAD.passes,
        Some(t3dd_ecs::settings::EcsSpatialSettings::DEPTH_PASSES_NAME)
    );
    assert_eq!(GATHER.passes, None);
    SPREAD.build_for(&setup)?;
    // Written by hand: what the attribute refuses when it compiles is refused when it is
    // built, with its reason.
    for (decl, said) in [
        (&EXCLUSIVE_IN_PASSES, "an exclusive system is a barrier"),
        (
            &MEMBER_IN_PASSES,
            "a member of a family is cut by the passes of its family",
        ),
        (&KEY_REFUSED, "the key of a setting is segments"),
    ] {
        let refused = decl.build_for(&setup).err().ok_or("refused")?;
        assert_eq!(
            t3dd_base::HasErrorCode::code(&refused),
            t3dd_ecs::codes::PASSES_REFUSED
        );
        assert!(refused.to_string().contains(said), "{said}: {refused}");
    }
    Ok(())
}

#[test]
fn the_setting_of_passes_is_judged_in_the_index() -> Outcome {
    let mut builder = t3dd_settings::SettingsBuilder::new(
        &[],
        t3dd_base::HostKind::Tool,
        t3dd_base::HostProfile::Development,
    );
    for set in t3dd_ecs::settings::EcsSettings::SETS {
        builder.add_set(t3dd_ecs::MODULE_NAME, set)?;
    }
    builder.add_set(
        t3dd_ecs::MODULE_NAME,
        t3dd_ecs::settings::EcsSpatialSettings::DECL,
    )?;
    let index = builder.decl_index();
    // An integer with bounds: its key, for the compiler of the graph to read the count.
    let key = SPREAD.passes_setting(index)?.ok_or("a key")?;
    assert!(matches!(
        index.lookup(t3dd_ecs::settings::EcsSpatialSettings::DEPTH_PASSES_NAME),
        t3dd_settings::Lookup::Found { key: found, .. } if found == key
    ));
    // No passes: nothing to judge.
    assert_eq!(GATHER.passes_setting(index)?, None);
    // A setting the index does not hold, and one that is no integer: refused, said why.
    for (decl, said) in [
        (&UNKNOWN_SETTING, "no setting of the build has this key"),
        (
            &FLOAT_SETTING,
            "the count of passes is an integer with bounds",
        ),
    ] {
        let refused = decl.passes_setting(index).err().ok_or("refused")?;
        assert_eq!(
            t3dd_base::HasErrorCode::code(&refused),
            t3dd_ecs::codes::PASSES_REFUSED
        );
        assert!(refused.to_string().contains(said), "{said}: {refused}");
    }
    Ok(())
}

#[test]
fn a_reference_written_by_key_records_replace() -> Outcome {
    let (mut world, seen, writer) = world()?;
    let leashed = leashed_now(&mut world)?;
    let leash = type_key::<Leash>(&world)?;
    let keyed_leash = type_key::<KeyedLeash>(&world)?;
    let to = path_of(&[0])?;
    taken(&seen);
    // An entity made in the block, and a reference to it written by key into each leash: an
    // application that replaces the value, recorded, the write made. The same reference
    // written again in the block changes nothing: no second replacement.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        let made = deferred.create(&mut ReflectedValues(&[(Plain::DECL, &Plain(1))]));
        for _ in 0..2 {
            deferred.set_ref(leashed, leash, to, made);
            deferred.set_ref(leashed, keyed_leash, to, made);
        }
    })?;
    world.write_queued_now()?;
    let records = taken(&seen);
    let made = records
        .iter()
        .find(|(kind, _, _)| *kind == StructureKind::Create)
        .map(|&(_, _, entity)| entity)
        .ok_or("made")?;
    assert_eq!(reflected::<Leash>(&world, leashed)?, Leash { to: made });
    assert_eq!(
        reflected::<KeyedLeash>(&world, leashed)?,
        KeyedLeash { to: made }
    );
    let replaced: Vec<Seen> = records
        .into_iter()
        .filter(|(kind, _, _)| *kind == StructureKind::Replace)
        .collect();
    assert_eq!(
        replaced,
        [
            (StructureKind::Replace, Some("hold.leash"), leashed),
            (StructureKind::Replace, Some("hold.keyed_leash"), leashed),
        ]
    );
    Ok(())
}

#[test]
fn a_reference_left_by_key_is_refused() -> Outcome {
    let (mut world, seen, writer) = world()?;
    let tethered = world.create_now(&mut ReflectedValues(&[(Tether::DECL, &Tether::default())]))?;
    let tether = type_key::<Tether>(&world)?;
    // The field of the hook, in the optional value: a path the type leads to an entity by.
    let to = path_of(&[0, 0])?;
    taken(&seen);
    // The optional value holds nothing: the reference has no field to go to, refused and
    // counted, nothing written, no replacement recorded.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        let made = deferred.create(&mut ReflectedValues(&[(Plain::DECL, &Plain(1))]));
        deferred.set_ref(tethered, tether, to, made);
    })?;
    let report = world.write_queued_now()?;
    assert_eq!(report.refused, 1);
    assert_eq!(reflected::<Tether>(&world, tethered)?, Tether::default());
    assert!(
        taken(&seen)
            .iter()
            .all(|(kind, _, _)| *kind != StructureKind::Replace)
    );
    Ok(())
}

/// A batch of `rows` spots, with their companion when `says_mark` (else the application gives
/// it), and as many plain values, in two sections and one group.
fn spot_batch(
    world: &World,
    rows: u32,
    says_mark: bool,
) -> Result<t3dd_ecs::CreationBatch, EcsError> {
    let [spot, mark, plain] = [
        type_key::<Spot>(world)?,
        type_key::<Mark>(world)?,
        type_key::<Plain>(world)?,
    ];
    let both = [spot, mark];
    let said = if says_mark { &both[..] } else { &both[..1] };
    let mut batch = t3dd_ecs::CreationBatch::new(world.types());
    let spots = batch.section(said)?;
    let plains = batch.section(&[plain])?;
    for at in 0..rows {
        batch.column(spots, spot)?.push_reflected(&Spot(at))?;
        if says_mark {
            batch
                .column(spots, mark)?
                .push_reflected(&Mark(MARK_AT_START))?;
        }
        batch.column(plains, plain)?.push_reflected(&Plain(at))?;
    }
    batch.group(&[(spots, 0, rows), (plains, 0, rows)])?;
    Ok(batch)
}

/// The allocations of the application of `batch`, made whole.
fn applied(world: &mut World, batch: &mut t3dd_ecs::CreationBatch) -> Result<u64, EcsError> {
    let mut progress = Ok(t3dd_ecs::BatchProgress::default());
    let allocations = allocation_counter::measure(|| {
        progress = world.apply_creation_batch(batch, t3dd_ecs::BatchOrigin::World);
    })
    .count_total;
    if progress?.done() {
        Ok(allocations)
    } else {
        Err(EcsError::Busy)
    }
}

/// The entities the records of `seen` say were created, taken.
fn created(seen: &SeenLog) -> Vec<EntityHandle> {
    taken(seen)
        .iter()
        .filter(|(kind, _, _)| *kind == StructureKind::Create)
        .map(|&(_, _, entity)| entity)
        .collect()
}

/// The rows of a batch of trial, over many chunks of a page.
const BATCH_ROWS: u32 = 2_048;

#[test]
fn a_batch_birth_gets_its_companion() -> Outcome {
    let (mut world, seen, _) = world()?;
    let spot = type_key::<Spot>(&world)?;
    let reference = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(0))]))?;
    let placed = world.place(reference)?.archetype;
    world.destroy_now(reference)?;
    // The rows reserved where they land, with the companion for the spots: the batch takes
    // no chunk more.
    let plain = type_key::<Plain>(&world)?;
    // Rows over many chunks: a reserve made for another archetype would leave them to take.
    let rows = BATCH_ROWS;
    world.reserve_rows(&[spot], rows, None)?;
    world.reserve_rows(&[plain], rows, None)?;
    let chunks = world.status()?.chunks;
    taken(&seen);
    let mut spots = spot_batch(&world, rows, false)?;
    applied(&mut world, &mut spots)?;
    assert_eq!(world.status()?.chunks, chunks);
    let born = created(&seen);
    assert_eq!(born.len(), 2 * usize::try_from(rows)?);
    let mut with_spot = 0;
    for &entity in &born {
        if world.has(entity, spot)? {
            with_spot += 1;
            assert_eq!(reflected::<Mark>(&world, entity)?, Mark(MARK_AT_START));
            assert_eq!(world.place(entity)?.archetype, placed);
        } else {
            assert!(!has::<Mark>(&world, entity)?);
        }
    }
    assert_eq!(with_spot, rows);
    // Once warm, the companion given by the batch costs it nothing more than the companion
    // said by the caller: the same allocations (those of a batch, made once each).
    let cost = |world: &mut World, says_mark: bool| -> Result<u64, EcsError> {
        let mut batch = spot_batch(world, 32, says_mark)?;
        taken(&seen);
        let allocations = applied(world, &mut batch)?;
        for entity in created(&seen) {
            world.destroy_now(entity)?;
        }
        Ok(allocations)
    };
    for &entity in &born {
        world.destroy_now(entity)?;
    }
    for _ in 0..3 {
        cost(&mut world, false)?;
        cost(&mut world, true)?;
    }
    world.reserve_log(512)?;
    let with_companion = cost(&mut world, false)?;
    let said = cost(&mut world, true)?;
    assert_eq!(with_companion, said);
    Ok(())
}

#[test]
fn a_batch_counts_the_bytes_of_its_companions() -> Outcome {
    // A step holds the bytes of the spots of 1024 rows (the least bytes a step may hold), not
    // of their marks: with the companion counted, half of the rows fit, a row a group.
    let rows: u32 = 1024;
    let spot_bytes = u64::try_from(core::mem::size_of::<Spot>())?;
    let mut rules = page_rules();
    rules.world_batch_rows_per_step = rows;
    rules.world_batch_bytes_per_step = spot_bytes * u64::from(rows);
    let mut world = World::new(&types()?, &rules)?;
    let spot = type_key::<Spot>(&world)?;
    let mut batch = t3dd_ecs::CreationBatch::new(world.types());
    let spots = batch.section(&[spot])?;
    for at in 0..rows {
        batch.column(spots, spot)?.push_reflected(&Spot(at))?;
        batch.group(&[(spots, at, 1)])?;
    }
    let progress = world.apply_creation_batch(&mut batch, t3dd_ecs::BatchOrigin::World)?;
    assert_eq!(progress.rows_applied, rows / 2);
    assert_eq!(progress.groups_left, rows / 2);
    Ok(())
}

/// The shape of the plain value under another stable name: what a declaration written by hand
/// may give its type.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "hold.twin")]
struct Twin(u32);

/// The description of the twin, carrying the identity of the plain value: a description
/// written by hand for that type, under another name.
static TWIN_AS_PLAIN: t3dd_reflect::TypeDesc = t3dd_reflect::TypeDesc {
    identity: core::any::TypeId::of::<Plain>(),
    ..*<Twin as t3dd_reflect::Reflected>::TYPE_DESC
};

/// The plain value declared a second time, under the stable name of the twin.
static PLAIN_AGAIN: t3dd_ecs::ComponentDecl = {
    let mut decl = t3dd_ecs::ComponentDecl::of::<Plain>();
    decl.desc = &TWIN_AS_PLAIN;
    decl
};

static TWICE: ComponentSet = ComponentSet {
    module: "hold",
    components: &[&PLAIN_AGAIN],
};

#[test]
fn a_type_declared_twice_is_refused_at_the_freeze() -> Outcome {
    let refused = t3dd_ecs::test_support::types_of(&[&HOLD, &TWICE])
        .err()
        .ok_or("a second declaration of a type")?;
    // Both names and both modules said: where the other declaration is.
    assert_eq!(
        refused,
        EcsError::TypeUnderTwoNames {
            first: "hold.plain",
            first_module: "hold",
            second: "hold.twin",
            second_module: "hold",
        }
    );
    Ok(())
}

/// The plain value declared with the description of the twin, which carries the identity of
/// the twin: a description of another type.
static PLAIN_AS_TWIN: t3dd_ecs::ComponentDecl = {
    let mut decl = t3dd_ecs::ComponentDecl::of::<Plain>();
    decl.desc = <Twin as t3dd_reflect::Reflected>::TYPE_DESC;
    decl
};

static MISDESCRIBED: ComponentSet = ComponentSet {
    module: "hold",
    components: &[&PLAIN_AS_TWIN],
};

/// An opaque description that carries the identity of `u32`.
static GAUGE_DESC: t3dd_reflect::TypeDesc = t3dd_reflect::TypeDesc::opaque(
    core::any::TypeId::of::<u32>(),
    "hold.gauge",
    t3dd_reflect::ValueKind::Composite,
    None,
);

/// A resource of `u64` given the description of `u32`.
static GAUGE: t3dd_ecs::ResourceDecl = t3dd_ecs::ResourceDecl::opaque::<u64>(&GAUGE_DESC);

static GAUGES: t3dd_ecs::ResourceSet = t3dd_ecs::ResourceSet {
    module: "hold",
    resources: &[&GAUGE],
    events: &[],
};

/// An event of the plain value given the description of the twin.
static PLAIN_EVENT_AS_TWIN: t3dd_ecs::EventDecl = {
    let mut decl = t3dd_ecs::EventDecl::of::<Plain>();
    decl.desc = <Twin as t3dd_reflect::Reflected>::TYPE_DESC;
    decl
};

static MISDESCRIBED_EVENTS: t3dd_ecs::ResourceSet = t3dd_ecs::ResourceSet {
    module: "hold",
    resources: &[],
    events: &[&PLAIN_EVENT_AS_TWIN],
};

/// The twin, declared with its own description.
static TWIN: t3dd_ecs::ComponentDecl = t3dd_ecs::ComponentDecl::of::<Twin>();

/// The twin, then the plain value given its description, in one module: the borrowed
/// description shares the stable name of a declaration met before it.
static TWIN_AND_MISDESCRIBED: ComponentSet = ComponentSet {
    module: "hold",
    components: &[&TWIN, &PLAIN_AS_TWIN],
};

#[test]
fn a_description_of_another_type_is_refused_at_the_freeze() -> Outcome {
    // A component: refused in every build, with its name and its module, never frozen to
    // share the verdicts on references of the other type.
    let refused = types_of(&[&MISDESCRIBED])
        .err()
        .ok_or("a component given the description of another type")?;
    assert_eq!(
        refused,
        EcsError::DescriptionOfAnotherType {
            name: "hold.twin",
            module: "hold",
        }
    );
    // A resource: the same refusal, by the same check.
    let mut registry = t3dd_ecs::TypeRegistry::new();
    registry.declare_resources(&GAUGES);
    let refused = registry
        .freeze()
        .err()
        .ok_or("a resource given the description of another type")?;
    assert_eq!(
        refused,
        EcsError::DescriptionOfAnotherType {
            name: "hold.gauge",
            module: "hold",
        }
    );
    // An event: the same refusal, by the same check.
    let mut registry = t3dd_ecs::TypeRegistry::new();
    registry.declare_resources(&MISDESCRIBED_EVENTS);
    let refused = registry
        .freeze()
        .err()
        .ok_or("an event given the description of another type")?;
    assert_eq!(
        refused,
        EcsError::DescriptionOfAnotherType {
            name: "hold.twin",
            module: "hold",
        }
    );
    // Beside the type whose description it borrows: the true refusal, never a stable name
    // declared twice.
    let refused = types_of(&[&TWIN_AND_MISDESCRIBED])
        .err()
        .ok_or("a component given the description of a type declared before it")?;
    assert_eq!(
        refused,
        EcsError::DescriptionOfAnotherType {
            name: "hold.twin",
            module: "hold",
        }
    );
    Ok(())
}

/// The spot declared by hand without its companion: a declaration the registry does not hold.
static SPOT_BY_HAND: t3dd_ecs::ComponentDecl = t3dd_ecs::ComponentDecl::of_cloneable::<Spot>();

#[test]
fn a_bundle_by_hand_is_born_by_the_registry() -> Outcome {
    let (mut world, seen, writer) = world()?;
    // A creation at once that names the spot by its declaration written by hand: the
    // registry's declaration rules, and the mark comes with it.
    let made = world.create_now(&mut ReflectedValues(&[(&SPOT_BY_HAND, &Spot(1))]))?;
    assert_eq!(reflected::<Mark>(&world, made)?, Mark(MARK_AT_START));
    // So does an insertion of several types.
    let plain = world.create_now(&mut ReflectedValues(&[(Plain::DECL, &Plain(1))]))?;
    world.insert_all_now(plain, &mut ReflectedValues(&[(&SPOT_BY_HAND, &Spot(2))]))?;
    assert_eq!(reflected::<Mark>(&world, plain)?, Mark(MARK_AT_START));
    // So does a creation by the writer.
    taken(&seen);
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut ReflectedValues(&[(&SPOT_BY_HAND, &Spot(3))]));
    })?;
    world.write_queued_now()?;
    let later = created(&seen);
    assert_eq!(later.len(), 1);
    for entity in later {
        assert_eq!(reflected::<Mark>(&world, entity)?, Mark(MARK_AT_START));
    }
    Ok(())
}

/// The twin with a companion, then kept by entity outside the archetypes: a declaration
/// written by hand that the builder of the companion cannot see.
static KEYED_WITH_COMPANION: ComponentSet = ComponentSet {
    module: "hold",
    components: &[&t3dd_ecs::ComponentDecl::of::<Twin>()
        .with_companion::<Mark>()
        .with_storage(t3dd_ecs::Storage::Keyed)],
};

#[test]
fn a_companion_outside_the_archetype_is_refused() -> Outcome {
    let refused = World::new(
        &t3dd_ecs::test_support::types_of(&[&HOLD, &KEYED_WITH_COMPANION])?,
        &page_rules(),
    )
    .err()
    .ok_or("a companion it would never give")?;
    assert!(matches!(
        refused,
        EcsError::DeclarationRefused {
            ty: "hold.twin",
            ..
        }
    ));
    Ok(())
}
