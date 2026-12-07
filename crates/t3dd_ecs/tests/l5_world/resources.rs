//! The resources of a world, its generator and its events (docs/design/ecs.md §3.10): one
//! datum per type with its version; the resources in the step's write summary but the one
//! that changes at each step; the copies of the settings and their version; the draws of the
//! world; the rings of queues of events, read by cursor, their losses counted.

use t3dd_base::{HostKind, HostProfile, ModuleName, TickIndex, TrackId};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::test_support::step_versions;
use t3dd_ecs::{EcsError, EventOutbox, SystemId, World, WorldSeed};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    Address, EntryValue, FieldIndex, PublishTarget, SettingRef, SettingTarget, SettingValue,
    Settings, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsPublisher, Source, TrackName,
    VersionOut, WriteRequest,
};
use t3dd_tasks::NodeRank;

use crate::support::{Clock, Outcome, Ping, Score, world};

/// The versions of the step of base `base`: four nodes.
fn step(base: u64) -> VersionRange {
    step_versions(base, 4)
}

/// The nodes 1, 2 and 3 ran.
fn ran() -> NodeSet {
    let mut set = NodeSet::with_capacity(4);
    for rank in 1..4 {
        set.insert(NodeRank(rank));
    }
    set
}

#[test]
fn a_resource_is_one_datum_with_its_version() -> Outcome {
    let mut world = world(4096)?;
    assert_eq!(world.resource::<Score>().err(), Some(EcsError::NoComponent));
    world.insert_resource(Score { points: 1 })?;
    let key = world.types().resources().key_of::<Score>().ok_or("score")?;
    let first = world.resource_version(key);
    world.open_step(step(10), crate::track::next(&world))?;
    world.enter_node(WorldVersion(12))?;
    // A borrow to write that writes nothing raises nothing.
    drop(world.resource_mut::<Score>()?);
    assert_eq!(world.resource_version(key), first);
    world.resource_mut::<Score>()?.points += 1;
    assert_eq!(world.resource_version(key), WorldVersion(12));
    assert_eq!(world.resource::<Score>()?.points, 2);
    // Read and written by a task through a share: one writer at a time, without waiting.
    world.written_in(step(10), &ran());
    let share = world.storage_binding()?.share();
    world.open_step(step(15), crate::track::next(&world))?;
    {
        let read = share.resource_read::<Score>()?;
        assert_eq!(read.points, 2);
        assert_eq!(
            share.resource_write::<Score>(WorldVersion(16)).err(),
            Some(EcsError::Busy)
        );
    }
    share.resource_write::<Score>(WorldVersion(16))?.points = 3;
    assert_eq!(world.resource_version(key), WorldVersion(16));
    // Out of its step: refused.
    assert!(share.resource_write::<Score>(WorldVersion(30)).is_err());
    world.written_in(step(15), &ran());
    drop(share);
    assert_eq!(world.remove_resource::<Score>()?, Some(Score { points: 3 }));
    assert!(world.resource::<Score>().is_err());
    // Through the reflection.
    world.insert_resource(Score { points: 7 })?;
    let mut seen = None;
    world.read_resource_reflected(key, &mut |value| {
        seen = t3dd_reflect::value_as::<Score>(value).copied();
    })?;
    assert_eq!(seen, Some(Score { points: 7 }));
    Ok(())
}

#[test]
fn written_in_ignores_a_resource_that_changes_every_step() -> Outcome {
    let mut world = world(4096)?;
    world.insert_resource(Clock::default())?;
    world.insert_resource(Score::default())?;
    let resources = world.types().resources();
    let (clock, score) = (
        resources.key_of::<Clock>().ok_or("clock")?,
        resources.key_of::<Score>().ok_or("score")?,
    );
    world.declare_node_resource_writes(NodeRank(1), &[clock])?;
    world.declare_node_resource_writes(NodeRank(2), &[score])?;
    // Only the clock moves: the step wrote nothing.
    world.open_step(step(10), crate::track::next(&world))?;
    world.enter_node(WorldVersion(11))?;
    world.resource_mut::<Clock>()?.tick += 1;
    assert!(!world.written_in(step(10), &ran()));
    // The score is written by node 2, which ran: written.
    world.open_step(step(15), crate::track::next(&world))?;
    world.enter_node(WorldVersion(17))?;
    world.resource_mut::<Score>()?.points += 1;
    assert!(world.written_in(step(15), &ran()));
    // Written by a task of a node that did not run this step: not this step's.
    let share = world.storage_binding()?.share();
    world.open_step(step(20), crate::track::next(&world))?;
    share.resource_write::<Score>(WorldVersion(22))?.points += 1;
    let mut only_first = NodeSet::with_capacity(4);
    only_first.insert(NodeRank(1));
    assert!(!world.written_in(step(20), &only_first));
    // Written outside the nodes, by a command at node 1 (a player who joins): written, even
    // when no node declares the resource (ecs.md amendment 23 point 8).
    let limits =
        t3dd_command::PlayLimits::with_rules(core::num::NonZeroU32::new(120).ok_or("a rate")?);
    world.insert_resource(t3dd_command::PlayerTable::new(&limits)?)?;
    world.open_step(step(25), crate::track::next(&world))?;
    world.enter_node(WorldVersion(25))?;
    t3dd_command::with_resource_mut::<t3dd_command::PlayerTable, _>(&mut world, |table| {
        table.add(true)
    })?;
    assert!(world.written_in(step(25), &only_first));
    Ok(())
}

#[test]
fn removing_a_resource_the_world_lacks_writes_nothing() -> Outcome {
    // A module that stops without ever having placed its resource.
    let mut world = world(4096)?;
    let key = world.types().resources().key_of::<Score>().ok_or("score")?;
    let before = world.resource_version(key);
    world.open_step(step(10), crate::track::next(&world))?;
    world.enter_node(WorldVersion(10))?;
    assert!(world.remove_resource::<Score>()?.is_none());
    assert_eq!(world.resource_version(key), before);
    assert!(!world.written_in(step(10), &NodeSet::with_capacity(4)));
    Ok(())
}

#[test]
fn a_step_that_only_emits_events_has_written() -> Outcome {
    let mut world = world(4096)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    let ping = world.types().events().key_of::<Ping>().ok_or("ping")?;
    // Nothing done: nothing written.
    world.open_step(step(10), crate::track::next(&world))?;
    assert!(!world.written_in(step(10), &ran()));
    // A system that only emits an event: its readers have something to read.
    world.open_step(step(15), crate::track::next(&world))?;
    world.enter_node(WorldVersion(16))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.emit(Ping { value: 1 });
    })?;
    world.write_queued_now()?;
    assert!(world.written_in(step(15), &ran()));
    // An event ranged at node 1 (`world.event.add`) alone, too.
    world.open_step(step(20), crate::track::next(&world))?;
    world.enter_node(WorldVersion(20))?;
    world.add_event(ping, &Ping { value: 2 })?;
    assert!(world.written_in(step(20), &ran()));
    // The next step, calm again.
    world.open_step(step(25), crate::track::next(&world))?;
    assert!(!world.written_in(step(25), &ran()));
    Ok(())
}

#[test]
fn the_key_of_the_draws_follows_the_seed() -> Outcome {
    let mut set = world(4096)?;
    let mut inserted = world(4096)?;
    set.set_world_seed(WorldSeed([5, 6]))?;
    inserted.insert_resource(WorldSeed([5, 6]))?;
    let draw = |world: &World| world.random().draw(1, TickIndex(2), 3);
    assert_eq!(draw(&inserted), draw(&set));
    // The seed taken away: the draws of a world of the seed zero.
    let fresh = world(4096)?;
    inserted.remove_resource::<WorldSeed>()?;
    assert_eq!(draw(&inserted), draw(&fresh));
    // Written by a command, through the world the commands see: the key follows as well.
    let mut commanded = world(4096)?;
    let mut expected = world(4096)?;
    expected.set_world_seed(WorldSeed([7, 8]))?;
    assert_ne!(draw(&commanded), draw(&expected));
    let seed = commanded
        .types()
        .resources()
        .key_of::<WorldSeed>()
        .ok_or("seed")?;
    let before = commanded.resource_version(seed);
    commanded.open_step(step(30), crate::track::next(&commanded))?;
    commanded.enter_node(WorldVersion(30))?;
    t3dd_command::with_resource_mut::<WorldSeed, _>(&mut commanded, |seed| {
        *seed = WorldSeed([7, 8]);
    })?;
    assert_eq!(draw(&commanded), draw(&expected));
    // Its version raised and the write noted for the step, though no node ran.
    assert_ne!(before, WorldVersion(30));
    assert_eq!(commanded.resource_version(seed), WorldVersion(30));
    assert!(commanded.written_in(step(30), &NodeSet::with_capacity(4)));
    // Never written in place, where the key could not follow it.
    assert_eq!(
        set.resource_mut::<WorldSeed>().err(),
        Some(EcsError::WrongType)
    );
    // Nor by a task of a node.
    let share = set.storage_binding()?.share();
    set.open_step(step(10), crate::track::next(&set))?;
    assert_eq!(
        share.resource_write::<WorldSeed>(WorldVersion(11)).err(),
        Some(EcsError::WrongType)
    );
    set.written_in(step(10), &ran());
    Ok(())
}

#[test]
fn written_in_with_resources_allocates_nothing() -> Outcome {
    let mut world = world(4096)?;
    world.insert_resource(Clock::default())?;
    world.insert_resource(Score::default())?;
    let clock = world.types().resources().key_of::<Clock>().ok_or("clock")?;
    world.declare_node_resource_writes(NodeRank(1), &[clock])?;
    let ran = ran();
    let mut base = 10;
    for _ in 0..50 {
        world.open_step(step(base), crate::track::next(&world))?;
        world.enter_node(WorldVersion(base + 1))?;
        world.resource_mut::<Clock>()?.tick += 1;
        world.written_in(step(base), &ran);
        base += 5;
    }
    let mut outcome: Result<bool, EcsError> = Ok(true);
    let allocations = allocation_counter::measure(|| {
        outcome = world
            .open_step(step(base), crate::track::next(&world))
            .and_then(|()| {
                world.enter_node(WorldVersion(base + 1))?;
                world.resource_mut::<Clock>()?.tick += 1;
                Ok(world.written_in(step(base), &ran))
            });
    })
    .count_total;
    assert!(!outcome?);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn the_seed_of_the_world_makes_its_draws() -> Outcome {
    let mut one = world(4096)?;
    let mut two = world(4096)?;
    // A world made from the seed zero has its seed as a resource.
    assert_eq!(*one.resource::<WorldSeed>()?, WorldSeed([0, 0]));
    one.set_world_seed(WorldSeed([3, 4]))?;
    two.set_world_seed(WorldSeed([3, 4]))?;
    let draw = |world: &World, key: u64, tick: u64, index: u32| {
        world.random().draw(key, TickIndex(tick), index)
    };
    // The same seed, the same draws; each counter its own.
    assert_eq!(draw(&one, 1, 2, 3), draw(&two, 1, 2, 3));
    assert_ne!(draw(&one, 1, 2, 3), draw(&one, 1, 2, 4));
    assert_ne!(draw(&one, 1, 2, 3), draw(&one, 1, 3, 3));
    assert_ne!(draw(&one, 1, 2, 3), draw(&one, 2, 2, 3));
    // The step counts by its low 32 bits.
    assert_eq!(draw(&one, 1, 2, 3), draw(&one, 1, (7 << 32) | 2, 3));
    // From a share, the same.
    let share = one.storage_binding()?.share();
    assert_eq!(share.random().draw(1, TickIndex(2), 3), draw(&two, 1, 2, 3));
    drop(share);
    two.set_world_seed(WorldSeed([3, 5]))?;
    assert_ne!(draw(&one, 1, 2, 3), draw(&two, 1, 2, 3));
    assert_eq!(*two.resource::<WorldSeed>()?, WorldSeed([3, 5]));
    Ok(())
}

#[test]
fn events_keep_the_order_of_the_key_and_count_their_losses() -> Outcome {
    let mut world = world(4096)?;
    world.set_lanes(2)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    let early = world.add_event_reader::<Ping>("test.early")?;
    let ping = world.types().events().key_of::<Ping>().ok_or("ping")?;
    world.open_step(step(10), crate::track::next(&world))?;
    world.enter_node(WorldVersion(11))?;
    // Ranged at node 1, before the systems.
    world.add_event(ping, &Ping { value: 0 })?;
    world.begin_writes(writer, 2)?;
    // The second block is written first, on another lane: the order is the key's.
    world.write_deferred(writer, 1, 1, &mut |deferred| {
        let mut outbox = EventOutbox::<Ping>::new(deferred);
        outbox.send(Ping { value: 3 });
        outbox.send(Ping { value: 4 });
    })?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        assert_eq!(deferred.at_row(5), Ok(()));
        deferred.emit(Ping { value: 2 });
        assert_eq!(deferred.at_row(1), Ok(()));
        deferred.emit(Ping { value: 1 });
    })?;
    world.enter_node(WorldVersion(12))?;
    world.write_queued_now()?;
    let mut seen = Vec::new();
    world
        .event_inbox::<Ping>(early)?
        .for_each(|ping| seen.push(ping.value));
    assert_eq!(seen, [0, 1, 2, 3, 4]);
    // Seen once.
    assert_eq!(world.event_inbox::<Ping>(early)?.for_each(|_| {}), 0);
    // Read by number, as `world.event.read` does.
    let mut numbered = Vec::new();
    world.read_events(ping, 0, &mut |number, value| {
        if let Some(ping) = t3dd_reflect::value_as::<Ping>(value as &dyn Reflect) {
            numbered.push((number, ping.value));
        }
    })?;
    assert_eq!(numbered, [(0, 0), (1, 1), (2, 2), (3, 3), (4, 4)]);
    world.written_in(step(10), &ran());
    // A reader that waits past the retention of the queues (2 steps: the step of the event
    // and the next) loses the older ones, counted: read after the step 25, it keeps the
    // event of the step 25 and loses those of the steps 15 and 20.
    let late = world.add_event_reader::<Ping>("test.late")?;
    for base in [15, 20, 25] {
        world.open_step(step(base), crate::track::next(&world))?;
        world.enter_node(WorldVersion(base + 1))?;
        world.add_event(ping, &Ping { value: 9 })?;
        world.written_in(step(base), &ran());
    }
    let mut inbox = world.event_inbox::<Ping>(late)?;
    let got = inbox.for_each(|_| {});
    assert_eq!(got, 1);
    assert_eq!(inbox.lost(), 2);
    drop(inbox);
    assert_eq!(world.status()?.events_lost, 2);
    Ok(())
}

/// The settings of the module `game`.
#[derive(Clone, Debug, PartialEq, Settings, t3dd_reflect::Reflect)]
#[reflect(name = "game.settings", version = 1, default)]
#[settings(domain = "game", group = none)]
pub struct GameSettings {
    /// A count of lanes.
    #[reflect(range(1..=8), unit = "count(lanes)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a value of a test",
              scope = track, sources = "project, session", writer = player)]
    pub lanes: u8,
    /// A banner: a text, whose copy moves the new text in and the old one out.
    #[reflect(length(1..=32))]
    #[setting(default = String::from("start"), machine = none,
              origin = "reasoning: a value of a test", scope = track,
              sources = "project, session", writer = player)]
    pub banner: String,
}

/// Other settings of the module `game`, not changed by the test.
#[derive(Clone, Debug, PartialEq, Settings, t3dd_reflect::Reflect)]
#[reflect(name = "game.view_settings", version = 1, default)]
#[settings(domain = "game", group = none)]
pub struct ViewSettings {
    /// A width.
    #[reflect(range(1..=8), unit = "count(columns)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a value of a test",
              scope = track, sources = "project, session", writer = player)]
    pub width: u8,
}

#[test]
fn settings_copies_are_applied_at_their_version() -> Outcome {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.add_set(ModuleName("game"), GameSettings::DECL)?;
    builder.add_set(ModuleName("game"), ViewSettings::DECL)?;
    let (mut registry, _) = builder.freeze()?;
    let track = TrackId::from_raw(0);
    let mut world = world(4096)?;
    world.install_settings(registry.track_born(track, None, None))?;
    let read = |world: &World| -> Result<(SettingValue, bool), EcsError> {
        let mut seen = (SettingValue::Unsigned(0), false);
        world.with_settings(GameSettings::DECL, &mut |copy, changed| {
            seen = (copy.read(FieldIndex(0)), changed.contains(FieldIndex(0)));
        })?;
        Ok(seen)
    };
    assert_eq!(read(&world)?, (SettingValue::Unsigned(4), false));
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    batch.push(
        1,
        SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Ref(
                SettingRef {
                    set: GameSettings::DECL,
                    field: FieldIndex(0),
                },
                Address::Track(TrackName::Id(track)),
            ),
            value: EntryValue::Value(SettingValue::Unsigned(6)),
            source: Source::Session,
            dry_run: false,
        }),
    );
    let mut version = registry
        .apply_batch(&mut batch, &mut out)
        .ok_or("no version")?;
    let mut delta = version
        .take_delta(PublishTarget::Track(track))
        .ok_or("no delta")?;
    // A step that writes nothing but applies a version of the settings: written.
    world.open_step(step(10), crate::track::next(&world))?;
    world.enter_node(WorldVersion(11))?;
    world.apply_delta(&mut delta);
    assert_eq!(read(&world)?, (SettingValue::Unsigned(6), true));
    // One version per copy: only the set changed moves (ecs.md amendment 23 point 7).
    assert_eq!(
        world.settings_version(GameSettings::DECL)?,
        Some(WorldVersion(11))
    );
    assert_eq!(
        world.settings_version(ViewSettings::DECL)?,
        Some(WorldVersion(0))
    );
    assert!(world.written_in(step(10), &ran()));
    // The next step, without a version: nothing written.
    world.open_step(step(15), crate::track::next(&world))?;
    assert!(!world.written_in(step(15), &ran()));
    Ok(())
}

#[test]
fn the_players_are_found_by_their_table() -> Outcome {
    let mut world = world(4096)?;
    let limits =
        t3dd_command::PlayLimits::with_rules(core::num::NonZeroU32::new(120).ok_or("a rate")?);
    let mut table = t3dd_command::PlayerTable::new(&limits)?;
    let player = table.add(true).ok_or("a player")?;
    world.insert_resource(table)?;
    // A command reaches the table, a resource by itself, through the world it sees.
    let live = t3dd_command::with_resource::<t3dd_command::PlayerTable, _>(&world, |table| {
        table.is_live(player)
    })?;
    assert!(live);
    let removed =
        t3dd_command::with_resource_mut::<t3dd_command::PlayerTable, _>(&mut world, |table| {
            table.remove(player)
        })?;
    assert!(removed);
    assert!(
        !world
            .resource::<t3dd_command::PlayerTable>()?
            .is_live(player)
    );
    Ok(())
}

#[test]
fn players_copy_allocates_nothing() -> Outcome {
    use t3dd_ecs::RollbackCopy;
    let limits =
        t3dd_command::PlayLimits::with_rules(core::num::NonZeroU32::new(120).ok_or("a rate")?);
    let mut source = t3dd_command::PlayerTable::new(&limits)?;
    for _ in 0..8 {
        source.add(true).ok_or("a player")?;
    }
    // Two tables of the same capacity: the copy of the rollback writes one into the other,
    // through the copy the resource declares.
    let mut copy = t3dd_command::PlayerTable::new(&limits)?;
    RollbackCopy::copy_into(&source, &mut copy);
    let allocations =
        allocation_counter::measure(|| RollbackCopy::copy_into(&source, &mut copy)).count_total;
    assert_eq!(allocations, 0);
    assert_eq!(copy.rows().len(), source.rows().len());
    Ok(())
}

#[test]
fn stable_id_of_reads_the_identity_of_an_entity() -> Outcome {
    let mut world = world(4096)?;
    let id = t3dd_base::StableId::from_parts(9, 9);
    let named = world.create_now(&mut crate::support::Bundle {
        identity: Some(t3dd_ecs::StableIdentity(id)),
        ..crate::support::Bundle::at(1.0)
    })?;
    let plain = world.create_now(&mut crate::support::Bundle::at(2.0))?;
    assert_eq!(world.stable_id_of(named)?, Some(id));
    assert_eq!(world.stable_id_of(plain)?, None);
    world.destroy_now(named)?;
    assert_eq!(world.stable_id_of(named), Err(EcsError::Stale));
    Ok(())
}

#[test]
fn the_room_of_lanes_and_events_is_counted_and_given_back() -> Outcome {
    // What a trim gives back after one round of 100 000 records written by `f`.
    let given_back =
        |f: &mut dyn FnMut(&mut t3dd_ecs::DeferredWriter<'_>)| -> Result<u64, EcsError> {
            let mut world = world(1024 * 1024)?;
            world.set_lanes(1)?;
            let writer = world.add_writer(SystemId(NodeRank(1)))?;
            world.add_event_reader::<Ping>("test.reader")?;
            world.begin_writes(writer, 1)?;
            world.write_deferred(writer, 0, 0, f)?;
            world.write_queued_now()?;
            let before = world.status()?.resident_bytes;
            let mut report = t3dd_alloc::TrimReport::new();
            world.trim(t3dd_alloc::TrimScope::All, &mut report)?;
            Ok(before.saturating_sub(world.status()?.resident_bytes))
        };
    // 100 000 records alone (destructions of nothing), then 100 000 records that each
    // carry an event: the second gives back the queue of the events of the lane as well,
    // 8 bytes an event, which the memory of the world counted only once the first review of
    // L5 was settled (C2 and E1).
    let records = given_back(&mut |deferred| {
        for _ in 0..100_000 {
            deferred.destroy(t3dd_ecs::EntityHandle::DANGLING);
        }
    })?;
    let events = given_back(&mut |deferred| {
        for value in 0..100_000 {
            deferred.emit(Ping { value });
        }
    })?;
    assert!(
        events >= records + 100_000 * 8,
        "{events} given back with the events, {records} with the records alone"
    );
    Ok(())
}

#[test]
fn events_allocate_nothing() -> Outcome {
    let mut world = world(4096)?;
    world.set_lanes(2)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    let reader = world.add_event_reader::<Ping>("test.reader")?;
    let ping = world.types().events().key_of::<Ping>().ok_or("ping")?;
    let ran = ran();
    // A step that emits 64 events on two lanes and one at node 1, ranges them, reads them.
    let play = |world: &mut World, base: u64| -> Result<u32, EcsError> {
        world.open_step(step(base), crate::track::next(world))?;
        world.enter_node(WorldVersion(base + 1))?;
        world.add_event(ping, &Ping { value: 0 })?;
        world.begin_writes(writer, 2)?;
        for block in 0..2_u32 {
            world.write_deferred(writer, block, block, &mut |deferred| {
                let mut outbox = EventOutbox::<Ping>::new(deferred);
                for value in 0..32 {
                    outbox.send(Ping { value });
                }
            })?;
        }
        world.enter_node(WorldVersion(base + 2))?;
        world.write_queued_now()?;
        let read = world.event_inbox::<Ping>(reader)?.for_each(|_| {});
        world.written_in(step(base), &ran);
        Ok(read)
    };
    // Warm up: the lanes, the queues of the steps and the rings reach their size.
    let mut base = 10;
    for _ in 0..20 {
        assert_eq!(play(&mut world, base)?, 65);
        base += 5;
    }
    let mut outcome = Ok(0);
    let allocations = allocation_counter::measure(|| outcome = play(&mut world, base)).count_total;
    assert_eq!(outcome?, 65);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn settings_copies_allocate_nothing() -> Outcome {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.add_set(ModuleName("game"), GameSettings::DECL)?;
    builder.add_set(ModuleName("game"), ViewSettings::DECL)?;
    let (mut registry, _) = builder.freeze()?;
    let track = TrackId::from_raw(0);
    let mut world = world(4096)?;
    world.install_settings(registry.track_born(track, None, None))?;
    // A version of the settings for the track, a count and a text: made by the registry, off
    // the world.
    let mut delta_of = |lanes: u64, banner: &str| -> Result<_, Box<dyn std::error::Error>> {
        let mut batch = SettingsBatch::new();
        let mut out = VersionOut::new();
        let values = [
            (FieldIndex(0), SettingValue::Unsigned(lanes)),
            (FieldIndex(1), SettingValue::Text(Box::from(banner))),
        ];
        for (field, value) in values {
            batch.push(
                1,
                SettingsEntry::Write(WriteRequest {
                    target: SettingTarget::Ref(
                        SettingRef {
                            set: GameSettings::DECL,
                            field,
                        },
                        Address::Track(TrackName::Id(track)),
                    ),
                    value: EntryValue::Value(value),
                    source: Source::Session,
                    dry_run: false,
                }),
            );
        }
        let mut version = registry
            .apply_batch(&mut batch, &mut out)
            .ok_or("no version")?;
        Ok(version
            .take_delta(PublishTarget::Track(track))
            .ok_or("no delta")?)
    };
    let mut base = 10;
    // Warm up, then the copy at step 1c, measured.
    for (lanes, banner) in [(5, "five"), (6, "six"), (7, "seven")] {
        let mut delta = delta_of(lanes, banner)?;
        world.open_step(step(base), crate::track::next(&world))?;
        world.enter_node(WorldVersion(base + 1))?;
        world.apply_delta(&mut delta);
        world.written_in(step(base), &ran());
        base += 5;
    }
    let mut delta = delta_of(3, "three")?;
    world.open_step(step(base), crate::track::next(&world))?;
    world.enter_node(WorldVersion(base + 1))?;
    let info = allocation_counter::measure(|| world.apply_delta(&mut delta));
    world.written_in(step(base), &ran());
    // Nothing allocated, and nothing freed: the old text leaves in the buffer of the delta,
    // freed off the frame when the delta goes.
    assert_eq!((info.count_total, info.count_current), (0, 0));
    let mut copied = (SettingValue::Unsigned(0), SettingValue::Empty);
    world.with_settings(GameSettings::DECL, &mut |copy, _| {
        copied = (copy.read(FieldIndex(0)), copy.read(FieldIndex(1)));
    })?;
    assert_eq!(
        copied,
        (
            SettingValue::Unsigned(3),
            SettingValue::Text(Box::from("three"))
        )
    );
    Ok(())
}
