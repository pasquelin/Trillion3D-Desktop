//! The state of the world on a share, the events of its structure and the reload of its types
//! in a running host (docs/design/ecs.md amendment 52 points 2, 3, 6 (a) and 10).

use t3dd_base::test_support::Outcome;
use t3dd_base::{StableId, TickIndex, TrackId};
use t3dd_command::{EventSorter, Registry, SourceId, TopicId};
use t3dd_ecs::change::NodeSet;
use t3dd_ecs::commands::{
    COMPONENT_CHANGED, ChangeListResult, ENTITY_CREATED, ENTITY_DESTROYED, EventListResult,
    IDENTITY_REFUSED, TYPES_RELOADED, WorldChangeListCommand, WorldEventListCommand,
    WorldStatusCommand, WorldStatusResult, WorldTypesReloadCommand,
};
use t3dd_ecs::test_support::type_key;
use t3dd_ecs::{
    Component, EcsError, EntityHandle, Event, ReflectedValues, RekeyRefusal, ResourceSet,
    StableIdentity, SystemId, TypeRegistry, World, WriterId, component_set,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use crate::support::{Bench, Follows, Health, declared};

/// A type a reload of the code of the game adds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "added.mark")]
struct Mark(u32);

/// The module of the type a reload adds.
static EXTRA: t3dd_ecs::ComponentSet = component_set!(added: Mark);

/// A type of link a reload forgets.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "tied.tie")]
#[component(relation(targets = "one", on_target_destroyed = "remove"))]
struct Tie;

/// The module of the type of link a reload forgets.
static TIED: t3dd_ecs::ComponentSet = component_set!(tied: Tie);

/// The words of the events of `topic` the registry sorted since the last read.
struct Listener {
    sorter: EventSorter,
    after: u64,
}

impl Listener {
    /// Subscribes to `topics` of `registry` and takes its sorter.
    fn new(registry: &Registry, topics: &[TopicId]) -> Outcome<Self> {
        registry
            .subscribe(SourceId::live(9), topics)
            .ok_or("a subscription")?;
        let sorter = registry.event_sorter().ok_or("the sorter")?;
        Ok(Self { sorter, after: 0 })
    }

    /// The payloads of the events of `topic` emitted since the last call.
    fn of(&mut self, registry: &Registry, topic: TopicId) -> Vec<[u64; 6]> {
        registry.sort_events(&mut self.sorter);
        let read = registry.read_events(&[topic], self.after, 10_000);
        self.after = read.last;
        read.events.iter().map(|event| event.payload).collect()
    }
}

/// The topic named `name` in `registry`.
fn topic(registry: &Registry, name: &str) -> Outcome<TopicId> {
    Ok(registry.topic(name).ok_or("a topic of the structure")?)
}

/// Says the structure of the world of `bench` where the loop of the frame does: at the end of
/// node 1 of a step, past the commands of the boundary.
fn tell(bench: &mut Bench) -> Outcome<u32> {
    let time = crate::track::next(&bench.world);
    let step = crate::track::open_only(&mut bench.world, time)?;
    let emitted = bench
        .world
        .tell_structure(&bench.registry, TrackId::MAIN, TickIndex(0));
    bench.world.written_in(step, &NodeSet::with_capacity(0));
    Ok(emitted)
}

/// Moves the version of the world of `bench` by one step.
fn step(bench: &mut Bench) -> Outcome {
    let time = crate::track::next(&bench.world);
    crate::track::track_step(&mut bench.world, time)?;
    Ok(())
}

/// A world with one writer of one lane, and an entity that holds the identity `held`.
fn world_with_identity(bench: &mut Bench, held: StableIdentity) -> Outcome<WriterId> {
    bench.world.set_lanes(1)?;
    let writer = bench.world.add_writer(SystemId(NodeRank(1)))?;
    bench
        .world
        .create_now(&mut ReflectedValues(&[(StableIdentity::DECL, &held)]))?;
    Ok(writer)
}

/// Refuses one identity by a deferred creation of `writer` that asks for `held`.
fn refuse_identity(bench: &mut Bench, writer: WriterId, held: StableIdentity) -> Outcome {
    bench.world.begin_writes(writer, 1)?;
    bench.world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut ReflectedValues(&[(StableIdentity::DECL, &held)]));
    })?;
    bench.world.write_queued_now()?;
    Ok(())
}

#[test]
fn world_status_reads_the_same_on_a_share() -> Outcome {
    let mut bench = Bench::new()?;
    let held = StableIdentity(StableId::from_parts(4, 4));
    let writer = world_with_identity(&mut bench, held)?;
    refuse_identity(&mut bench, writer, held)?;
    bench.world.set_pair_running(true);
    bench.world.ask_rekey(5)?;
    let on_world = bench.world.status()?;
    assert_eq!(on_world.identities_refused, 1);
    assert!(on_world.deferred_refused >= 1);
    assert!(on_world.types_waiting);
    let share = bench.world.storage_binding()?.share();
    assert!(share.pair_running());
    let mut on_share = share.status()?;
    // The share counts itself; the world is read at its boundary, where both versions agree.
    assert_eq!(on_share.storage_shares, on_world.storage_shares + 1);
    on_share.storage_shares = on_world.storage_shares;
    assert_eq!(on_share, on_world);
    drop(share);
    // The command reads the same, on the world and on a share.
    let by_command: WorldStatusResult = bench.call(WorldStatusCommand::NAME, "{}")?;
    let mut by_share: WorldStatusResult = bench.call_on_share(WorldStatusCommand::NAME, "{}")?;
    // The share the reads are played on counts itself.
    assert_eq!(by_share.storage_shares, by_command.storage_shares + 1);
    by_share.storage_shares = by_command.storage_shares;
    assert_eq!(by_share, by_command);
    assert_eq!(by_command.identities_refused, 1);
    assert!(by_command.types_waiting);
    assert_eq!(by_command.version, bench.world.version().0);
    Ok(())
}

/// An event of the tests.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Event)]
#[reflect(name = "told.ping")]
struct Ping(u32);

/// The module of the event of the tests.
static PINGS: ResourceSet = ResourceSet {
    module: "told",
    resources: &[],
    events: &[<Ping as Event>::DECL],
};

/// The types of the bench, and the event of the tests.
fn with_pings() -> TypeRegistry {
    let mut types = declared();
    types.declare_resources(&PINGS);
    types
}

#[test]
fn world_event_list_reads_on_a_share() -> Outcome {
    let mut bench = Bench::holding(with_pings(), with_pings())?;
    bench.world.add_event_reader::<Ping>("told.reader")?;
    let key = bench
        .world
        .types()
        .events()
        .key_of::<Ping>()
        .ok_or(EcsError::UnknownType)?;
    let mut on_world = (Vec::new(), Vec::new());
    bench.world.event_readers(
        key,
        &mut |name, lost| on_world.0.push((name, lost)),
        &mut |length| on_world.1.push(length),
    )?;
    let share = bench.world.storage_binding()?.share();
    let mut on_share = (Vec::new(), Vec::new());
    share.event_readers(
        key,
        &mut |name, lost| on_share.0.push((name, lost)),
        &mut |length| on_share.1.push(length),
    )?;
    drop(share);
    assert_eq!(on_world, on_share);
    assert_eq!(on_world.0, vec![("told.reader", 0)]);
    // The command reads the same, on the world and on a share.
    let args = r#"{"module":"told"}"#;
    let by_command: EventListResult = bench.call(WorldEventListCommand::NAME, args)?;
    let by_share: EventListResult = bench.call_on_share(WorldEventListCommand::NAME, args)?;
    assert_eq!(by_command, by_share);
    let [row] = by_command.events.as_slice() else {
        return Err("one type of event in the module".into());
    };
    assert_eq!(
        (row.name.as_str(), row.module.as_str()),
        ("told.ping", "told")
    );
    assert_eq!(row.steps_kept as usize, on_world.1.len());
    assert_eq!(
        row.readers
            .iter()
            .map(|reader| (reader.name.as_str(), reader.lost))
            .collect::<Vec<_>>(),
        vec![("told.reader", 0)]
    );
    assert_eq!(by_command.next, None);
    // A page of one from the start, of another module: nothing, and no next page.
    let other: EventListResult = bench.call(
        WorldEventListCommand::NAME,
        r#"{"module":"game","limit":1}"#,
    )?;
    assert!(other.events.is_empty() && other.next.is_none());
    Ok(())
}

#[test]
fn a_step_without_refusal_writes_no_tally() -> Outcome {
    let mut bench = Bench::new()?;
    bench.world.set_lanes(1)?;
    let writer = bench.world.add_writer(SystemId(NodeRank(1)))?;
    let write = |world: &mut World| -> Outcome {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.create(&mut ReflectedValues(&[(Health::DECL, &Health(1))]));
        })?;
        world.write_queued_now()?;
        Ok(())
    };
    // Enough times to make the room of the lists and of the log, then measured.
    for _ in 0..100 {
        write(&mut bench.world)?;
    }
    let before = bench.world.status()?;
    tell(&mut bench)?;
    let mut outcome = Ok(());
    let allocations = allocation_counter::measure(|| {
        outcome = write(&mut bench.world);
    })
    .count_total;
    outcome?;
    let after = bench.world.status()?;
    assert_eq!(
        (
            after.identities_refused,
            after.values_refused,
            after.deferred_refused,
            after.authority_refused,
            after.rows_unsaid,
        ),
        (
            before.identities_refused,
            before.values_refused,
            before.deferred_refused,
            before.authority_refused,
            before.rows_unsaid,
        ),
        "nothing counted"
    );
    // No reader: nothing said.
    assert_eq!(tell(&mut bench)?, 0, "no reader, no event");
    assert_eq!(
        allocations, 0,
        "an application that refuses nothing allocates nothing"
    );
    Ok(())
}

#[test]
fn structure_events_are_one_list_per_boundary() -> Outcome {
    let mut bench = Bench::new()?;
    let created = topic(&bench.registry, ENTITY_CREATED.name)?;
    let destroyed = topic(&bench.registry, ENTITY_DESTROYED.name)?;
    let mut listener = Listener::new(&bench.registry, &[created, destroyed])?;
    tell(&mut bench)?;
    listener.of(&bench.registry, created);
    step(&mut bench)?;
    let from = bench.world.version().0;
    let mut first = EntityHandle::DANGLING;
    let mut last = EntityHandle::DANGLING;
    for at in 0..1_000_u32 {
        last = bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))?;
        if at == 0 {
            first = last;
        }
    }
    assert!(tell(&mut bench)? >= 1);
    let said = listener.of(&bench.registry, created);
    assert_eq!(said.len(), 1, "one event for the boundary");
    let [said_from, to, count, said_first, said_last, gap] = said[0];
    assert!(
        said_from < from && to > from,
        "the window ends past the boundary"
    );
    assert_eq!(count, 1_000);
    assert_eq!(
        (said_first, said_last),
        (first.raw().to_word(), last.raw().to_word())
    );
    assert_eq!(gap, 0);
    // The list is read again by the command, from the version the event names.
    let listed: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(r#"{{"after":"{said_from}","kinds":["create"],"limit":1000}}"#),
    )?;
    assert_eq!(listed.records.len(), 1_000);
    // Nothing more: nothing said.
    assert_eq!(tell(&mut bench)?, 0);
    assert!(listener.of(&bench.registry, created).is_empty());
    Ok(())
}

#[test]
fn a_gap_is_said_in_the_event() -> Outcome {
    let mut bench = Bench::new()?;
    let created = topic(&bench.registry, ENTITY_CREATED.name)?;
    let mut listener = Listener::new(&bench.registry, &[created])?;
    tell(&mut bench)?;
    listener.of(&bench.registry, created);
    // Steps past the window of the log, each with creations: the oldest records are let go.
    let window = u64::from(bench.world.rules().log_window()) + 2;
    for at in 0..window {
        step(&mut bench)?;
        bench.world.create_now(&mut ReflectedValues(&[(
            Health::DECL,
            &Health(u32::try_from(at)?),
        )]))?;
    }
    step(&mut bench)?;
    tell(&mut bench)?;
    let said = listener.of(&bench.registry, created);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0][5], 1, "the gap is said, never a silence");
    Ok(())
}

#[test]
fn component_changed_names_each_type_once_per_boundary() -> Outcome {
    let mut bench = Bench::new()?;
    let changed = topic(&bench.registry, COMPONENT_CHANGED.name)?;
    let mut listener = Listener::new(&bench.registry, &[changed])?;
    tell(&mut bench)?;
    listener.of(&bench.registry, changed);
    step(&mut bench)?;
    for at in 0..10_u32 {
        bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))?;
    }
    step(&mut bench)?;
    tell(&mut bench)?;
    let said = listener.of(&bench.registry, changed);
    let health = t3dd_collections::name_head("game.health");
    assert_eq!(
        said.iter().filter(|words| words[0] == health).count(),
        1,
        "one event for the type, whatever its rows"
    );
    let follows = t3dd_collections::name_head("game.follows");
    assert!(said.iter().all(|words| words[0] != follows));
    Ok(())
}

/// A track paused plays no step: the commands of each of its lots are applied at the version of
/// its last step, which the end of its lot before said already. What they write is said all the
/// same, at the next telling, and once (docs/design/ecs.md amendment 79 point 2).
#[test]
fn a_paused_track_says_what_its_boundary_writes() -> Outcome {
    let mut bench = Bench::new()?;
    let created = topic(&bench.registry, ENTITY_CREATED.name)?;
    let changed = topic(&bench.registry, COMPONENT_CHANGED.name)?;
    let mut listener = Listener::new(&bench.registry, &[created, changed])?;
    step(&mut bench)?;
    let first = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
    // The end of a lot of service, no step open: said at the version of the boundary.
    let version = bench.world.version();
    assert!(
        bench
            .world
            .tell_structure(&bench.registry, TrackId::MAIN, TickIndex(0))
            >= 1
    );
    assert_eq!(listener.of(&bench.registry, created).len(), 1);
    listener.of(&bench.registry, changed);
    // The next lot of the paused track writes at the same version.
    let second = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(2))]))?;
    bench.world.insert_now(first, Health(7))?;
    assert_eq!(bench.world.version(), version);
    assert!(
        bench
            .world
            .tell_structure(&bench.registry, TrackId::MAIN, TickIndex(0))
            >= 2
    );
    let said = listener.of(&bench.registry, created);
    assert_eq!(said.len(), 1, "the creation of the second lot is said");
    let [from, to, count, said_first, said_last, gap] = said[0];
    let word = second.raw().to_word();
    assert_eq!(
        (count, said_first, said_last, gap),
        (1, word, word, 0),
        "counted once, from the record past the last said"
    );
    assert!(from < version.0 && to == version.0);
    // The list from the version the event names holds it.
    let listed: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(r#"{{"after":"{from}","kinds":["create"],"limit":10}}"#),
    )?;
    assert_eq!(listed.records.len(), 2);
    let health = t3dd_collections::name_head("game.health");
    assert!(
        listener
            .of(&bench.registry, changed)
            .iter()
            .any(|words| words[0] == health),
        "the value written at the version said is said"
    );
    // Nothing more: nothing said.
    assert_eq!(
        bench
            .world
            .tell_structure(&bench.registry, TrackId::MAIN, TickIndex(0)),
        0
    );
    Ok(())
}

#[test]
fn a_refusal_without_a_new_version_is_said() -> Outcome {
    let mut bench = Bench::new()?;
    let refused = topic(&bench.registry, IDENTITY_REFUSED.name)?;
    let reloaded = topic(&bench.registry, TYPES_RELOADED.name)?;
    let mut listener = Listener::new(&bench.registry, &[refused, reloaded])?;
    let held = StableIdentity(StableId::from_parts(6, 6));
    let writer = world_with_identity(&mut bench, held)?;
    let holder = bench.world.find_stable(held.0).ok_or("the holder")?;
    tell(&mut bench)?;
    listener.of(&bench.registry, refused);
    // A refused identity alone, the version kept.
    refuse_identity(&mut bench, writer, held)?;
    assert_eq!(tell(&mut bench)?, 1);
    let said = listener.of(&bench.registry, refused);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0][0], 1, "one refusal");
    assert_eq!(said[0][2], holder.raw().to_word(), "the holder named");
    // A refused reload alone.
    bench.world.types_reloaded(Err(EcsError::RekeyRefused {
        ty: None,
        reason: RekeyRefusal::DeferredPending,
    }))?;
    assert_eq!(tell(&mut bench)?, 1);
    let said = listener.of(&bench.registry, reloaded);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0][1], 0, "nothing rekeyed");
    assert_eq!(said[0][5], t3dd_collections::name_head("ecs.rekey_refused"));
    Ok(())
}

#[test]
fn prepare_then_apply_is_rekey() -> Outcome {
    let mut reloaded = declared();
    reloaded.declare(&EXTRA);
    let frozen = reloaded.freeze()?;
    let mut whole = Bench::new()?;
    let mut parted = Bench::new()?;
    for bench in [&mut whole, &mut parted] {
        let target = bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
        let source = bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(2))]))?;
        let follows = type_key::<Follows>(&bench.world)?;
        bench.world.relate_now(follows, source, target, &Follows)?;
    }
    let at_once = whole.world.rekey(&frozen)?;
    let prepared = parted.world.prepare_rekey(&frozen)?;
    let in_two = parted.world.apply_rekey(prepared)?;
    assert_eq!(at_once, in_two);
    assert_eq!(whole.world.types().stamp(), parted.world.types().stamp());
    assert_eq!(
        whole.world.status()?.archetypes,
        parted.world.status()?.archetypes
    );
    Ok(())
}

#[test]
fn apply_refuses_a_world_changed_since_its_preparation() -> Outcome {
    let mut reloaded = declared();
    reloaded.declare(&EXTRA);
    let frozen = reloaded.freeze()?;
    let mut bench = Bench::new()?;
    let stamp = bench.world.types().stamp();
    let prepared = bench.world.prepare_rekey(&frozen)?;
    // An archetype made at the boundary, the version kept.
    bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
    assert_eq!(
        bench.world.apply_rekey(prepared),
        Err(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::ChangedSincePrepared
        })
    );
    assert_eq!(bench.world.types().stamp(), stamp, "the world as it was");
    // A step later: refused too.
    let prepared = bench.world.prepare_rekey(&frozen)?;
    step(&mut bench)?;
    assert!(bench.world.apply_rekey(prepared).is_err());
    assert_eq!(bench.world.types().stamp(), stamp);
    Ok(())
}

/// The dry run of a reload on a share says what the reload refuses, the type named: an event
/// kept in a queue of a type the new code forgets. Fault caught: a dry run that says « types
/// kept » where the reload refuses.
#[test]
fn types_reload_dry_run_names_an_event_left() -> Outcome {
    let mut bench = Bench::holding(with_pings(), declared())?;
    let key = bench
        .world
        .types()
        .events()
        .key_of::<Ping>()
        .ok_or(EcsError::UnknownType)?;
    bench.world.add_event(key, &Ping(1))?;
    let plan = bench.plan_on_share(WorldTypesReloadCommand::NAME, "{}")?;
    assert!(
        plan.summary
            .contains("the type `told.ping` is absent from the new types"),
        "{}",
        plan.summary
    );
    Ok(())
}

/// New keys prepared on one world are refused by another, which they were not made for.
#[test]
fn apply_refuses_new_keys_prepared_for_another_world() -> Outcome {
    let mut reloaded = declared();
    reloaded.declare(&EXTRA);
    let frozen = reloaded.freeze()?;
    let first = Bench::new()?;
    let mut second = Bench::new()?;
    let stamp = second.world.types().stamp();
    let prepared = first.world.prepare_rekey(&frozen)?;
    assert_eq!(
        second.world.apply_rekey(prepared),
        Err(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::PreparedForAnotherWorld
        })
    );
    assert_eq!(second.world.types().stamp(), stamp, "the world as it was");
    Ok(())
}

/// What the boundary writes between the two phases, the version and the archetypes kept, is
/// judged again: a link of a type the new keys forget refuses them (`TypeGone`, the type
/// named). Fault caught: the link lost with its type.
#[test]
fn apply_judges_again_what_the_boundary_wrote() -> Outcome {
    let mut held = declared();
    held.declare(&TIED);
    let frozen = declared().freeze()?;
    let mut bench = Bench::holding(held, declared())?;
    let target = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
    let source = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(2))]))?;
    let stamp = bench.world.types().stamp();
    let prepared = bench.world.prepare_rekey(&frozen)?;
    bench
        .world
        .relate_now(type_key::<Tie>(&bench.world)?, source, target, &Tie)?;
    assert_eq!(
        bench.world.apply_rekey(prepared),
        Err(EcsError::RekeyRefused {
            ty: Some("tied.tie"),
            reason: RekeyRefusal::TypeGone
        })
    );
    assert_eq!(bench.world.types().stamp(), stamp, "the world as it was");
    Ok(())
}

/// Rules given between the two phases, which keep the version, refuse the new keys prepared
/// under the rules before (`ChangedSincePrepared`) when the tables of the new keys are made with
/// them: a size of chunk, a size of page, a retention of the events, kept until a new world as it
/// is. A rule the tables do not read (the room of the log, the cadence) refuses nothing. Faults
/// caught: the tables of the new keys made under a size of page, of chunk or a retention the
/// world no longer has; a reload refused for a change of the cadence.
#[test]
fn apply_refuses_new_keys_prepared_under_other_rules() -> Outcome {
    let mut reloaded = declared();
    reloaded.declare(&EXTRA);
    let frozen = reloaded.freeze()?;
    let base = *Bench::new()?.world.rules();
    let mut chunked = base;
    chunked.chunk_target_bytes = Some(CHUNK_GIVEN);
    let mut paged = base;
    paged.facts.page_bytes = base.facts.page_bytes.saturating_mul(2);
    let mut kept_longer = base;
    kept_longer.events_retention_steps = base.events_retention_steps.saturating_add(1);
    for rules in [chunked, paged, kept_longer] {
        let mut bench = Bench::new()?;
        let stamp = bench.world.types().stamp();
        let prepared = bench.world.prepare_rekey(&frozen)?;
        bench.world.apply_rules(&rules)?;
        assert_eq!(
            bench.world.apply_rekey(prepared),
            Err(EcsError::RekeyRefused {
                ty: None,
                reason: RekeyRefusal::ChangedSincePrepared
            }),
            "{rules:?}"
        );
        assert_eq!(bench.world.types().stamp(), stamp, "the world as it was");
    }
    let mut logged = base;
    logged.log_max_bytes = base.log_max_bytes.saturating_mul(2);
    logged.facts.step_nanos = base.facts.step_nanos.saturating_mul(2);
    let mut bench = Bench::new()?;
    let stamp = bench.world.types().stamp();
    let prepared = bench.world.prepare_rekey(&frozen)?;
    bench.world.apply_rules(&logged)?;
    bench.world.apply_rekey(prepared)?;
    assert_ne!(bench.world.types().stamp(), stamp, "the new keys taken");
    Ok(())
}

/// The number of the call that asked a reload of a service, in the tests.
const INVOCATION_ASKED: u64 = 7;

/// A size of chunk given between the two phases of a reload, the smallest the rules admit.
const CHUNK_GIVEN: u32 = 4096;

/// A reload asked while a graph is bound (a running host) is refused (`ecs.binding_open`), by the
/// call and by its dry run, until a service of the host gives the new keys (docs/design/ecs.md
/// amendment 79 point 4); that service, asked by the world (`World::ask_rekey`), gives them in
/// two phases and keeps their outcome.
#[test]
fn types_reload_with_a_binding_waits_for_its_service() -> Outcome {
    let mut reloaded = declared();
    reloaded.declare(&EXTRA);
    let mut bench = Bench::publishing(reloaded)?;
    let stamp = bench.world.types().stamp();
    let binding = bench.world.storage_binding()?;
    assert_eq!(
        bench.refusal(WorldTypesReloadCommand::NAME, "{}")?,
        "ecs.binding_open"
    );
    assert_eq!(bench.world.types().stamp(), stamp, "the keys kept");
    assert!(!bench.world.types_waiting(), "nothing asked of a service");
    let plan = bench.plan_on_share(WorldTypesReloadCommand::NAME, "{}")?;
    assert!(
        plan.summary.contains("ecs.binding_open"),
        "{}",
        plan.summary
    );
    // The service: asked, the binding let go, the two phases, the outcome kept.
    bench.world.ask_rekey(INVOCATION_ASKED)?;
    assert!(bench.world.status()?.types_waiting);
    drop(binding);
    let frozen = {
        let mut types = declared();
        types.declare(&EXTRA);
        types.freeze()?
    };
    let prepared = bench.world.prepare_rekey(&frozen)?;
    let report = bench.world.apply_rekey(prepared);
    assert!(report.is_ok());
    let outcome = bench.world.types_reloaded(report)?;
    assert_eq!(
        outcome.invocation, INVOCATION_ASKED,
        "the call that asked it"
    );
    let status = bench.world.status()?;
    assert!(!status.types_waiting);
    assert_eq!(status.last_types_reload, Some(outcome));
    assert_ne!(bench.world.types().stamp(), stamp);
    Ok(())
}

#[test]
fn types_reload_in_a_running_pair_is_refused() -> Outcome {
    let mut reloaded = declared();
    reloaded.declare(&EXTRA);
    let mut bench = Bench::publishing(reloaded)?;
    let stamp = bench.world.types().stamp();
    bench.world.set_pair_running(true);
    assert_eq!(
        bench.refusal(WorldTypesReloadCommand::NAME, "{}")?,
        "world.pair_running"
    );
    assert_eq!(bench.world.types().stamp(), stamp);
    assert!(!bench.world.types_waiting());
    Ok(())
}

#[test]
fn types_reload_dry_run_reads_a_share() -> Outcome {
    let mut reloaded = declared();
    reloaded.declare(&EXTRA);
    let mut bench = Bench::publishing(reloaded)?;
    bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
    // The comparison of the declarations allocates nothing (its test in the crate); the dry
    // run of the command, read at node 2 on a share of the storage.
    let stamp = bench.world.types().stamp();
    let plan = bench.plan_on_share(WorldTypesReloadCommand::NAME, "{}")?;
    assert!(plan.summary.contains("types kept"), "{}", plan.summary);
    assert_eq!(
        bench.world.types().stamp(),
        stamp,
        "a dry run changes nothing"
    );
    Ok(())
}
