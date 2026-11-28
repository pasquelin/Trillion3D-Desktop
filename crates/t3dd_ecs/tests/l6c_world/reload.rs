//! A reload whose types keep their shapes: the same types under new keys, nothing lost,
//! nothing copied, nothing that reads at the old keys.

use std::sync::{Arc, Mutex, PoisonError};

use t3dd_ecs::change::LogReaderId;
use t3dd_ecs::deferred::{AuthorityCheck, SystemId};
use t3dd_ecs::stage::RekeyRefusal;
use t3dd_ecs::{Component, EcsError, EntityHandle, StructureKind, World};
use t3dd_tasks::NodeRank;

use crate::support::{
    Anchor, Band, Bundle, Extra, FIRST, FIRST_CLAIMED, FIRST_RESOURCES, FIRST_UNHEATED, Heat,
    IN_ORDER, Keeper, LISTENER, Lamp, Leads, MARK_AT_START, Mark, Modules, Outcome, Pong, RENAMED,
    REVERSED, SECOND, SECOND_RESOURCES, Speed, Spot, THIRD, Weight, key, log_after, member,
    next_boundary, peopled, peopled_of, rows_of, sight, step_after, types, world,
};
use crate::support::{Chirp, THIRD_RESOURCES, Tide, world_of};

/// The address of the first row of the chunk of `entity` in the column of `T`: the same
/// address once the types are given new keys proves the column was not copied.
fn column_address<T: Component>(world: &World, entity: EntityHandle) -> Result<usize, EcsError> {
    let place = world.place(entity)?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    drop(binding);
    let store = share.read_store(key::<T>(world)?)?;
    let block = store.block::<T>(place.archetype, place.block)?;
    Ok(block.as_ptr().addr())
}

#[test]
fn reload_same_layout_loses_no_entity() -> Outcome {
    let population = 100_000_u32;
    let (mut world, made) = peopled(population)?;
    let before = sight(&world)?;
    let speed_before = key::<Speed>(&world)?;
    let first = *made.first().ok_or("an entity")?;
    let address = column_address::<Speed>(&world, first)?;
    let places = made
        .iter()
        .map(|&entity| world.place(entity))
        .collect::<Result<Vec<_>, _>>()?;
    let reversed = types(&REVERSED)?;
    let mut rekeyed = Ok(t3dd_ecs::stage::RekeyReport::default());
    let allocations = allocation_counter::measure(|| rekeyed = world.rekey(&reversed)).count_total;
    let report = rekeyed?;
    // Nothing paid by entity: the same allocations as for a world of the same archetypes and
    // few entities (the members repeat their types every sixty ranks).
    let (mut few, _) = peopled(64)?;
    let few_types = types(&REVERSED)?;
    let mut few_rekeyed = Ok(t3dd_ecs::stage::RekeyReport::default());
    let few_allocations =
        allocation_counter::measure(|| few_rekeyed = few.rekey(&few_types)).count_total;
    assert_eq!(few_rekeyed?.archetypes, report.archetypes);
    assert_eq!(allocations, few_allocations);
    // Every key moved, the world holds the new types.
    assert_ne!(key::<Speed>(&world)?, speed_before);
    assert_eq!(world.types().stamp(), reversed.stamp());
    assert_eq!(report.types_added, 0);
    assert_eq!(report.types_forgotten, 0);
    assert_eq!(report.archetypes, world.status()?.archetypes);
    // The same world: its fingerprints, its entities, its resources and its events, each at
    // its place.
    assert_eq!(sight(&world)?, before);
    for (entity, place) in made.iter().zip(&places) {
        assert_eq!(world.place(*entity)?, *place);
    }
    // The column kept its chunks: never copied.
    assert_eq!(column_address::<Speed>(&world, first)?, address);
    // No query empty: each type is found with its rows at its new key.
    assert_eq!(rows_of::<Speed>(&mut world)?, population);
    assert_eq!(rows_of::<Weight>(&mut world)?, population);
    assert_eq!(rows_of::<Anchor>(&mut world)?, population.div_ceil(3));
    assert_eq!(rows_of::<Spot>(&mut world)?, population.div_ceil(5));
    assert_eq!(rows_of::<Mark>(&mut world)?, population.div_ceil(5));
    assert_eq!(rows_of::<Band>(&mut world)?, population.div_ceil(2));
    assert_eq!(rows_of::<Lamp>(&mut world)?, population / 4);
    // The keyed values and the links, at the new keys.
    let (source, target) = (first, *made.get(1).ok_or("a second entity")?);
    assert!(world.has(source, key::<Heat>(&world)?)?);
    let mut targets = Vec::new();
    world.for_each_target(key::<Leads>(&world)?, source, &mut |to, _| targets.push(to))?;
    assert_eq!(targets, [target]);
    Ok(())
}

#[test]
fn rekey_keeps_log_readers_exact() -> Outcome {
    let (mut world, made) = peopled(64)?;
    // A reader of the log asks for a window wider than the rule's.
    let reader = LogReaderId("test.reload.reader");
    let window = world.rules().log_window().saturating_mul(2);
    world.require_log_window(reader, window)?;
    let since = next_boundary(&mut world)?;
    let (one, two) = (
        *made.first().ok_or("an entity")?,
        *made.get(1).ok_or("a second entity")?,
    );
    // Records of every kind that names a type: added, replaced, removed, linked, unlinked.
    world.insert_now(two, Anchor(11))?;
    world.insert_now(two, Anchor(12))?;
    world.remove_now(one, key::<Heat>(&world)?)?;
    world.unrelate_now(key::<Leads>(&world)?, one, two)?;
    world.relate_now(key::<Leads>(&world)?, two, one, &Leads)?;
    world.destroy_now(*made.get(2).ok_or("a third entity")?)?;
    let (records, gap) = log_after(&world, since)?;
    assert!(!gap);
    assert!(
        records
            .iter()
            .any(|seen| seen.kind == StructureKind::Replace)
    );
    world.rekey(&types(&REVERSED)?)?;
    // The same records, at the same versions, each naming the same type at its new key.
    assert_eq!(log_after(&world, since)?, (records.clone(), false));
    // The window of the reader stays: the records are kept for its steps, past the rule's.
    for _ in 1..window {
        next_boundary(&mut world)?;
    }
    assert_eq!(log_after(&world, since)?, (records, false));
    Ok(())
}

#[test]
fn a_record_of_a_type_forgotten_names_no_type() -> Outcome {
    let mut world = world()?;
    let one = world.create_now(&mut member(0))?;
    let since = next_boundary(&mut world)?;
    // A heat given then taken back: the world holds none, the log keeps both records.
    world.insert_now(one, Heat(1))?;
    world.remove_now(one, key::<Heat>(&world)?)?;
    let heat = key::<Heat>(&world)?;
    let (records, _) = log_after(&world, since)?;
    let of_heat = records
        .iter()
        .filter(|seen| seen.ty == Some("first.heat"))
        .count();
    assert_eq!(of_heat, 2);
    let without_heat = Modules {
        components: &[&FIRST_UNHEATED, &SECOND],
        resources: IN_ORDER.resources,
    };
    let report = world.rekey(&types(&without_heat)?)?;
    // Another type took the key of the heat; the records of the heat, kept in their places,
    // name no type, never that one, and the report counts them.
    let taken = world.types().keys().find(|&key| key == heat);
    assert!(taken.is_some_and(|key| world.types().name_of(key) != "first.heat"));
    let (after, gap) = log_after(&world, since)?;
    assert!(!gap);
    assert_eq!(after.len(), records.len());
    for (was, is) in records.iter().zip(&after) {
        let ty = if was.ty == Some("first.heat") {
            None
        } else {
            was.ty
        };
        assert_eq!(*is, crate::support::Seen { ty, ..*was });
    }
    assert_eq!(report.log_records_without_type, 2);
    Ok(())
}

#[test]
fn rekey_keeps_replace_and_companions() -> Outcome {
    let mut world = world()?;
    let records = Arc::new(Mutex::new(Vec::new()));
    world.add_structure_observer(Box::new(Keeper {
        records: Arc::clone(&records),
        anchor: Arc::new(Mutex::new(None)),
    }));
    let held = world.create_now(&mut member(1))?;
    world.insert_now(held, Anchor(1))?;
    world.rekey(&types(&REVERSED)?)?;
    let taken = |records: &Arc<Mutex<Vec<_>>>| {
        core::mem::take(&mut *records.lock().unwrap_or_else(PoisonError::into_inner))
    };
    taken(&records);
    // A replacement of other bits records `Replace` for the anchor, at its new key; one of the
    // same bits records nothing.
    world.insert_now(held, Anchor(2))?;
    world.insert_now(held, Anchor(2))?;
    assert_eq!(
        taken(&records),
        [(StructureKind::Replace, Some(key::<Anchor>(&world)?))]
    );
    // A birth with a spot receives the mark, its companion, at its new key, of its starting
    // value.
    let born = world.create_now(&mut Bundle {
        spot: Some(Spot(5)),
        ..Bundle::default()
    })?;
    assert!(world.has(born, key::<Mark>(&world)?)?);
    let mark = world.read_reflected(born, key::<Mark>(&world)?)?;
    assert_eq!(
        t3dd_reflect::value_as::<Mark>(&*mark).copied(),
        Some(Mark(MARK_AT_START))
    );
    // Given later, the spot brings its companion with it, in one move.
    drop(mark);
    let later = world.create_now(&mut Bundle::default())?;
    world.insert_now(later, Spot(6))?;
    let mark = (StructureKind::Add, Some(key::<Mark>(&world)?));
    assert!(taken(&records).contains(&mark));
    // The same through an application of deferred changes: its plan replays the anchor at
    // once, so that the second of two equal values compares with the first and records
    // nothing; and it gives a birth with a spot its mark.
    let marks = rows_of::<Mark>(&mut world)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(held, Anchor(3));
        deferred.insert(held, Anchor(3));
        deferred.create(&mut Bundle {
            spot: Some(Spot(7)),
            ..Bundle::default()
        });
    })?;
    world.write_queued_now()?;
    let anchor = Some(key::<Anchor>(&world)?);
    let replaced = |records: &Arc<Mutex<Vec<_>>>| {
        taken(records)
            .iter()
            .filter(|&&(kind, ty)| kind == StructureKind::Replace && ty == anchor)
            .count()
    };
    assert_eq!(replaced(&records), 1);
    assert_eq!(rows_of::<Mark>(&mut world)?, marks + 1);
    // The same in a world whose authority is elsewhere, which replays the anchor at once too,
    // by its own table at the new keys.
    world.set_authority_check(AuthorityCheck::Remote)?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(held, Anchor(4));
        deferred.insert(held, Anchor(4));
    })?;
    world.write_queued_now()?;
    assert_eq!(replaced(&records), 1);
    Ok(())
}

#[test]
fn an_observer_that_keeps_a_key_reads_its_new_one() -> Outcome {
    let mut world = world()?;
    let anchor = Arc::new(Mutex::new(Some(key::<Anchor>(&world)?)));
    world.add_structure_observer(Box::new(Keeper {
        records: Arc::new(Mutex::new(Vec::new())),
        anchor: Arc::clone(&anchor),
    }));
    let before = key::<Anchor>(&world)?;
    world.rekey(&types(&REVERSED)?)?;
    let told = *anchor.lock().unwrap_or_else(PoisonError::into_inner);
    assert_ne!(told, Some(before));
    assert_eq!(told, Some(key::<Anchor>(&world)?));
    Ok(())
}

#[test]
fn a_type_new_gets_an_empty_store_and_one_held_nowhere_is_forgotten() -> Outcome {
    // The module `second` held nothing: no entity, no gauge, no pong.
    let mut world = world()?;
    let lone = world.create_now(&mut Bundle {
        speed: Some(Speed { x: 1.0 }),
        ..Bundle::default()
    })?;
    let without_second = Modules {
        components: &[&FIRST, &THIRD],
        resources: &[&FIRST_RESOURCES],
    };
    let report = world.rekey(&types(&without_second)?)?;
    // Three types of components, a resource and an event forgotten; one type new.
    assert_eq!((report.types_forgotten, report.types_added), (5, 1));
    assert_eq!(world.types().key_of::<Weight>(), None);
    world.insert_now(lone, Extra(3))?;
    assert_eq!(rows_of::<Extra>(&mut world)?, 1);
    assert_eq!(rows_of::<Speed>(&mut world)?, 1);
    // The module `second` comes back, empty, beside the third.
    let all = Modules {
        components: &[&FIRST, &SECOND, &THIRD],
        resources: IN_ORDER.resources,
    };
    let report = world.rekey(&types(&all)?)?;
    assert_eq!((report.types_forgotten, report.types_added), (0, 5));
    assert_eq!(rows_of::<Weight>(&mut world)?, 0);
    assert_eq!(rows_of::<Extra>(&mut world)?, 1);
    Ok(())
}

#[test]
fn a_writer_kept_records_at_the_new_keys() -> Outcome {
    let mut world = world()?;
    let held = world.create_now(&mut member(4))?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    // A round recorded and applied: the queues of its lanes hold a mark and an anchor, of the
    // keys that the anchor and another type take after.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(held, Anchor(1));
        deferred.insert(held, Mark(1));
    })?;
    world.write_queued_now()?;
    world.rekey(&types(&REVERSED)?)?;
    // The same writer, its queues moved to the new keys: what it records lands on its type.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(held, Anchor(2));
        deferred.insert(held, Weight(9.0));
    })?;
    let report = world.write_queued_now()?;
    assert_eq!(report.refused, 0);
    let anchor = world.read_reflected(held, key::<Anchor>(&world)?)?;
    assert_eq!(
        t3dd_reflect::value_as::<Anchor>(&*anchor).copied(),
        Some(Anchor(2))
    );
    drop(anchor);
    let weight = world.read_reflected(held, key::<Weight>(&world)?)?;
    assert_eq!(
        t3dd_reflect::value_as::<Weight>(&*weight).copied(),
        Some(Weight(9.0))
    );
    Ok(())
}

/// Sets a speed on each of `held` through `writer`, then applies: one round of the trial.
fn write_speeds(
    world: &mut World,
    writer: t3dd_ecs::deferred::WriterId,
    held: &[EntityHandle],
) -> Result<(), EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        for &entity in held {
            deferred.insert(entity, Speed { x: 2.0 });
        }
    })
}

#[test]
fn first_apply_after_rekey_allocates_nothing() -> Outcome {
    // The speeds of many entities, and no other type: each store keeps room for its own steps,
    // and the type that takes the old key of the speed had none.
    let population = 256_u32;
    let rounds = 4;
    let mut world = world()?;
    let held = (0..population)
        .map(|rank| world.create_now(&mut member(rank)))
        .collect::<Result<Vec<_>, _>>()?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    for _ in 0..rounds {
        write_speeds(&mut world, writer, &held)?;
        world.write_queued_now()?;
    }
    let speed_before = key::<Speed>(&world)?;
    world.rekey(&types(&REVERSED)?)?;
    assert_ne!(key::<Speed>(&world)?, speed_before);
    // The first round at the new keys, its changes recorded then applied: what a step plays.
    let mut applied = Ok(t3dd_ecs::ApplyReport::default());
    let allocations = allocation_counter::measure(|| {
        applied = write_speeds(&mut world, writer, &held).and_then(|()| world.write_queued_now());
    })
    .count_total;
    assert_eq!(applied?.refused, 0);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn rekey_finds_a_type_by_its_former_name() -> Outcome {
    let population = 512;
    let (mut world, made) = peopled(population)?;
    // A former name of a type found by its own name is not taken: the anchor keeps its own, and
    // the speed, whose name only the anchor claims, is gone while the world holds it.
    let claimed = Modules {
        components: &[&SECOND, &FIRST_CLAIMED],
        resources: &[&SECOND_RESOURCES, &FIRST_RESOURCES],
    };
    assert_eq!(
        world.rekey(&types(&claimed)?).err(),
        Some(EcsError::RekeyRefused {
            ty: Some("first.speed"),
            reason: RekeyRefusal::TypeGone,
        })
    );
    // A component, a resource and an event renamed, their former names kept: each found by
    // it, with its values. The world is the one made at once of the renamed types, its
    // fingerprints included, which read the types of each entity in the order of their new
    // names.
    let report = world.rekey(&types(&RENAMED)?)?;
    assert_eq!((report.types_added, report.types_forgotten), (0, 0));
    assert_eq!(world.types().name_of(key::<Speed>(&world)?), "first.zeal");
    let (made_renamed, _) = peopled_of(&RENAMED, population)?;
    assert_eq!(sight(&world)?, sight(&made_renamed)?);
    assert_eq!(rows_of::<Speed>(&mut world)?, population);
    let first = *made.first().ok_or("an entity")?;
    let speed = world.read_reflected(first, key::<Speed>(&world)?)?;
    assert_eq!(
        t3dd_reflect::value_as::<Speed>(&*speed).copied(),
        Some(member(0).speed.unwrap_or_default())
    );
    Ok(())
}

/// Gives `entity` an anchor, then a mark, then a band, each taken back before the next, and
/// says after each which of the three it has: each move through the edges of its archetypes.
fn give_each(world: &mut World, entity: EntityHandle) -> Result<[[bool; 3]; 3], EcsError> {
    let keys = [
        key::<Anchor>(world)?,
        key::<Mark>(world)?,
        key::<Band>(world)?,
    ];
    let has_each = |world: &World| -> Result<[bool; 3], EcsError> {
        Ok([
            world.has(entity, keys[0])?,
            world.has(entity, keys[1])?,
            world.has(entity, keys[2])?,
        ])
    };
    world.insert_now(entity, Anchor(1))?;
    let anchored = has_each(world)?;
    world.remove_now(entity, keys[0])?;
    world.insert_now(entity, Mark(1))?;
    let marked = has_each(world)?;
    world.remove_now(entity, keys[1])?;
    world.insert_now(entity, Band(1))?;
    let banded = has_each(world)?;
    world.remove_now(entity, keys[2])?;
    Ok([anchored, marked, banded])
}

/// What the moves of `give_each` on a second member did, after a first made them.
#[derive(PartialEq, Debug)]
struct Followed {
    /// Which of the three types the second had after each move.
    seen: [[bool; 3]; 3],
    /// The allocations of its moves.
    allocations: u64,
    /// Whether it ended where the first did, without an archetype made.
    same: bool,
}

/// The moves of `give_each` on a second member after a first made them, in a world given new
/// keys between the two when `rekeyed`.
fn edges_followed(rekeyed: bool) -> Result<Followed, Box<dyn std::error::Error>> {
    let mut world = world()?;
    // Two members of the same types (ranks 1 and 13: a speed, a weight and a lamp).
    let (one, two) = (
        world.create_now(&mut member(1))?,
        world.create_now(&mut member(13))?,
    );
    let before = give_each(&mut world, one)?;
    if rekeyed {
        world.rekey(&types(&REVERSED)?)?;
    }
    let archetypes = world.status()?.archetypes;
    let mut after = Ok(before);
    let allocations =
        allocation_counter::measure(|| after = give_each(&mut world, two)).count_total;
    let after = after?;
    assert_eq!(after, before);
    let same = world.status()?.archetypes == archetypes
        && world.place(two)?.archetype == world.place(one)?.archetype;
    Ok(Followed {
        seen: after,
        allocations,
        same,
    })
}

#[test]
fn rekey_keeps_the_edges_of_the_archetypes() -> Outcome {
    // The same moves after new keys as without them, for the second member: each through an
    // edge kept, to the archetype it led to, at the new keys; no archetype made, and nothing
    // allocated that the same moves without new keys do not allocate (a move without its edge
    // looks its archetype up by a list of its types).
    assert_eq!(edges_followed(true)?, edges_followed(false)?);
    assert!(edges_followed(true)?.same);
    Ok(())
}

/// The values of the pongs `reader` has not read yet, read.
fn unread_pongs(world: &World, reader: t3dd_ecs::EventReaderId) -> Result<Vec<u32>, EcsError> {
    let mut values = Vec::new();
    world
        .event_inbox::<Pong>(reader)?
        .for_each(|pong| values.push(pong.value));
    Ok(values)
}

#[test]
fn a_hand_held_reader_is_found_again_after_rekey() -> Outcome {
    let mut world = world()?;
    let pong = world.types().events().key_of::<Pong>().ok_or("pong")?;
    let reader = world.add_event_reader::<Pong>(LISTENER)?;
    assert_eq!(world.event_reader::<Pong>(LISTENER), Some(reader));
    // Two pongs read, a third left for later.
    world.add_event(pong, &Pong { value: 1 })?;
    world.add_event(pong, &Pong { value: 2 })?;
    assert_eq!(unread_pongs(&world, reader)?, [1, 2]);
    world.add_event(pong, &Pong { value: 3 })?;
    world.rekey(&types(&REVERSED)?)?;
    // The former identifier is refused, never read as the reader of another type; the reader
    // is found again by its name, its cursor where it was.
    assert!(unread_pongs(&world, reader).is_err());
    let found = world.event_reader::<Pong>(LISTENER).ok_or("found again")?;
    assert_ne!(found, reader);
    assert_eq!(unread_pongs(&world, found)?, [3]);
    // A name no reader has, or a step open: none.
    assert_eq!(world.event_reader::<Pong>("test.reload.nobody"), None);
    world.open_step(step_after(&world))?;
    assert_eq!(world.event_reader::<Pong>(LISTENER), None);
    world.abandon_step();
    Ok(())
}

/// The names of the readers of the pongs of `world`.
fn pong_readers(world: &World) -> Result<Vec<&'static str>, EcsError> {
    let pong = world
        .types()
        .events()
        .key_of::<Pong>()
        .ok_or(EcsError::UnknownType)?;
    let mut names = Vec::new();
    world.event_readers(pong, &mut |name, _| names.push(name), &mut |_| {})?;
    Ok(names)
}

#[test]
fn a_reader_name_is_held_once_per_type() -> Outcome {
    let mut world = world()?;
    let reader = world.add_event_reader::<Pong>(LISTENER)?;
    // The same name for the same type is refused, the readers as they were; for another type
    // it is free.
    let before = pong_readers(&world)?;
    let taken = Some(EcsError::EventReaderNameTaken {
        event: "second.pong",
        name: LISTENER,
    });
    assert_eq!(world.add_event_reader::<Pong>(LISTENER).err(), taken);
    assert_eq!(pong_readers(&world)?, before);
    world.add_event_reader::<crate::support::Ping>(LISTENER)?;
    // After new keys, the name still finds the one reader, and is still held.
    world.rekey(&types(&REVERSED)?)?;
    let found = world.event_reader::<Pong>(LISTENER).ok_or("found again")?;
    assert_ne!(found, reader);
    assert_eq!(world.add_event_reader::<Pong>(LISTENER).err(), taken);
    assert_eq!(pong_readers(&world)?, before);
    Ok(())
}

/// An observer that keeps the keys of the score and of the ping, and reads their new ones when
/// the types are given new keys.
struct KeysKept {
    score: Arc<Mutex<Option<t3dd_ecs::ResourceKey>>>,
    ping: Arc<Mutex<Option<t3dd_ecs::EventKey>>>,
}

impl t3dd_ecs::StructureObserver for KeysKept {
    fn applied(
        &mut self,
        _world: &mut World,
        _records: &[t3dd_ecs::StructureRecord],
        _from: &t3dd_ecs::AppliedFrom,
    ) {
    }

    fn rekeyed(&mut self, map: &t3dd_ecs::stage::KeyMap) {
        let mut score = self.score.lock().unwrap_or_else(PoisonError::into_inner);
        *score = score.and_then(|key| map.resource(key));
        let mut ping = self.ping.lock().unwrap_or_else(PoisonError::into_inner);
        *ping = ping.and_then(|key| map.event(key));
    }
}

#[test]
fn rekey_turns_three_keys_of_each_kind() -> Outcome {
    // Three modules, then the same turned by one: no key goes back where another came from,
    // so that a table moved the other way is seen.
    let three = Modules {
        components: &[&FIRST, &SECOND, &THIRD],
        resources: &[&FIRST_RESOURCES, &SECOND_RESOURCES, &THIRD_RESOURCES],
    };
    let turned = Modules {
        components: &[&SECOND, &THIRD, &FIRST],
        resources: &[&SECOND_RESOURCES, &THIRD_RESOURCES, &FIRST_RESOURCES],
    };
    let mut world = world_of(&three)?;
    world.insert_resource(crate::support::Score { points: 7 })?;
    world.insert_resource(crate::support::Gauge(3))?;
    world.insert_resource(Tide(9))?;
    let events = world.types().events();
    let ping = events.key_of::<crate::support::Ping>().ok_or("ping")?;
    let pong = events.key_of::<Pong>().ok_or("pong")?;
    let chirp = events.key_of::<Chirp>().ok_or("chirp")?;
    world.add_event(ping, &crate::support::Ping { value: 1 })?;
    world.add_event(pong, &Pong { value: 2 })?;
    world.add_event(chirp, &Chirp(3))?;
    let resources = world.types().resources();
    let score = resources.key_of::<crate::support::Score>();
    let kept = KeysKept {
        score: Arc::new(Mutex::new(score)),
        ping: Arc::new(Mutex::new(Some(ping))),
    };
    let (told_score, told_ping) = (Arc::clone(&kept.score), Arc::clone(&kept.ping));
    world.add_structure_observer(Box::new(kept));
    world.rekey(&types(&turned)?)?;
    // Each resource and each queue of events at the new key of its own type.
    assert_eq!(world.resource::<crate::support::Score>()?.points, 7);
    assert_eq!(world.resource::<crate::support::Gauge>()?.0, 3);
    assert_eq!(world.resource::<Tide>()?.0, 9);
    let first_of = |world: &World, event| -> Result<Option<u64>, EcsError> {
        let mut first = None;
        world.read_events(event, 0, &mut |_, value| {
            first = first.or(t3dd_reflect::value_as::<crate::support::Ping>(value)
                .map(|ping| u64::from(ping.value))
                .or(t3dd_reflect::value_as::<Pong>(value).map(|pong| u64::from(pong.value)))
                .or(t3dd_reflect::value_as::<Chirp>(value).map(|chirp| u64::from(chirp.0))));
        })?;
        Ok(first)
    };
    let events = world.types().events();
    let new_ping = events.key_of::<crate::support::Ping>().ok_or("ping")?;
    assert_eq!(first_of(&world, new_ping)?, Some(1));
    assert_eq!(
        first_of(&world, events.key_of::<Pong>().ok_or("pong")?)?,
        Some(2)
    );
    assert_eq!(
        first_of(&world, events.key_of::<Chirp>().ok_or("chirp")?)?,
        Some(3)
    );
    // The observer read the new key of each.
    let new_score = world.types().resources().key_of::<crate::support::Score>();
    assert_eq!(
        *told_score.lock().unwrap_or_else(PoisonError::into_inner),
        new_score
    );
    assert_eq!(
        *told_ping.lock().unwrap_or_else(PoisonError::into_inner),
        Some(new_ping)
    );
    Ok(())
}
