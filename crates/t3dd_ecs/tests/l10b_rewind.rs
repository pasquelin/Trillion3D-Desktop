//! The tests of the lot ecs-L10b under the option `rollback`: the stable key of the events of
//! presentation (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 24 point 28, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md §3.22.5), and
//! the entities born of a system `predicted`, which the scope `all` follows whatever their types
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82 point 11 (b)).
#![cfg(feature = "rollback")]

#[path = "common/rewind.rs"]
mod rewind;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these play no step by hand"
)]
mod track;

#[path = "common/runner.rs"]
#[expect(
    dead_code,
    reason = "the bench of a step is shared by the programs of tests; these use only `Runner` and `Machine`"
)]
mod runner;

use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_base::{StableId, TickIndex};
use t3dd_ecs::rollback::{RollbackScope, RollbackScopeRefusal};
use t3dd_ecs::{
    BatchOrigin, Component, ComponentSet, CreationBatch, DeferredWriter, EcsError, EntityHandle,
    Event, EventInbox, EventOutbox, GraphSlot, GraphSystems, PresentationKey, Query, QueryFilter,
    ReflectedValues, Resource, ResourceRead, ResourceSet, ResourceWrite, StableIdentity,
    SystemDecl, SystemId, SystemSetup, TypeRegistry, World, WriterId, component_set, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use rewind::{last_photo_allocations, open_window, read, step, step_by_system};
use runner::{Machine, Runner, Shape};

/// A thing that bursts: how many times a step. Not predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "keys.fuse")]
pub struct Fuse(pub u32);

/// A thing of the simulation, predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "keys.wick")]
#[component(predicted)]
pub struct Wick(pub u32);

static TYPES: ComponentSet = component_set!(keys: Fuse, Wick);

/// An event of presentation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Event)]
#[reflect(name = "keys.burst")]
#[event(presentation)]
pub struct Burst(pub u32);

/// An event that is not of presentation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Event)]
#[reflect(name = "keys.click")]
pub struct Click(pub u32);

/// The keys heard, in their order: the source, the step, the rank, and the value of the event.
#[derive(Clone, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "keys.heard")]
pub struct Heard {
    /// The sources, `UNSAID` for an event sent without one.
    pub sources: Vec<StableId>,
    /// The steps.
    pub steps: Vec<u64>,
    /// The ranks.
    pub ranks: Vec<u32>,
    /// The values of the events.
    pub values: Vec<u32>,
}

/// The entity the next run aims at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "keys.aim")]
pub struct Aim(pub Option<EntityHandle>);

static RESOURCES: ResourceSet = ResourceSet {
    module: "keys",
    resources: &[Heard::DECL, Aim::DECL],
    events: &[<Burst as Event>::DECL, <Click as Event>::DECL],
};

/// Each fuse bursts as many times as it says, from its identity.
#[system(module = "keys", always)]
pub fn burst(
    mut fuses: Query<'_, (&Fuse, &StableIdentity)>,
    mut bursts: EventOutbox<'_, '_, Burst>,
) -> Result<(), EcsError> {
    fuses.for_each(|(fuse, identity)| {
        for at in 0..fuse.0 {
            bursts.send_from(identity.0, Burst(at));
        }
    })
}

/// Hears each burst with its key.
#[system(module = "keys", always)]
pub fn hear(
    mut bursts: EventInbox<'_, Burst>,
    mut heard: ResourceWrite<'_, Heard>,
) -> Result<(), EcsError> {
    let mut foreign = false;
    bursts.for_each_keyed(|key: PresentationKey, burst| {
        foreign |= key.event != "keys.burst";
        heard.sources.push(key.source.unwrap_or(UNSAID));
        heard.steps.push(key.step.0);
        heard.ranks.push(key.rank);
        heard.values.push(burst.0);
    })?;
    if foreign {
        return Err(EcsError::WrongType);
    }
    Ok(())
}

/// Asks the key of an event that has none, then hears it without: the refusal read nothing.
/// `Busy`: it was not refused.
#[system(module = "keys", always)]
pub fn hear_click(
    mut clicks: EventInbox<'_, Click>,
    mut heard: ResourceWrite<'_, Heard>,
) -> Result<(), EcsError> {
    if clicks.for_each_keyed(|_, _| {}) != Err(EcsError::WrongType) {
        return Err(EcsError::Busy);
    }
    clicks.for_each(|click| heard.values.push(click.0));
    Ok(())
}

/// Fixed (test): what `Heard` writes for an event sent without a source.
const UNSAID: StableId = StableId::from_bits(0);

/// Fixed (test): the identity of the fuse the systems below make.
const LIT: StableId = StableId::from_bits(0x117);

/// The values of the fuse the systems below make: a type the going back does not follow.
macro_rules! lit {
    () => {
        ReflectedValues(&[
            (Fuse::DECL, &Fuse(7)),
            (StableIdentity::DECL, &StableIdentity(LIT)),
        ])
    };
}

/// Makes a fuse, predicted, a type the going back does not follow.
#[system(
    module = "keys",
    always,
    predicted,
    touches(Fuse, StableIdentity),
    destroys_with(Fuse)
)]
pub fn lights(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut lit!());
    Ok(())
}

/// Makes and destroys wicks, predicted: a graph the scope `all` admits.
#[system(module = "keys", always, predicted, touches(Wick), destroys_with(Wick))]
pub fn wicks(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// The same, not predicted.
#[system(
    module = "keys",
    always,
    touches(Fuse, StableIdentity),
    destroys_with(Fuse)
)]
pub fn lights_alone(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut lit!());
    Ok(())
}

/// Makes a fuse at once, predicted.
#[system(module = "keys", exclusive, predicted, touches(Fuse, StableIdentity))]
pub fn lights_now(world: &mut World) -> Result<(), EcsError> {
    world.create_now(&mut lit!())?;
    Ok(())
}

/// Makes an entity without any type, predicted: what a system that touches none can make.
#[system(module = "keys", always, predicted, touches(), destroys_with())]
pub fn lights_bare(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[]));
    Ok(())
}

/// Makes a fuse by a batch of the world, predicted.
#[system(module = "keys", exclusive, predicted, touches(Fuse, StableIdentity))]
pub fn lights_batch(world: &mut World) -> Result<(), EcsError> {
    let fuse = world
        .types()
        .key_of::<Fuse>()
        .ok_or(EcsError::UnknownType)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[fuse])?;
    batch.column(section, fuse)?.push_reflected(&Fuse(7))?;
    batch.group(&[(section, 0, 1)])?;
    world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    Ok(())
}

/// Makes an entity without any type at once, predicted, and aims at it.
#[system(module = "keys", exclusive, predicted, touches())]
pub fn lights_bare_now(world: &mut World) -> Result<(), EcsError> {
    let made = world.create_now(&mut ReflectedValues(&[]))?;
    world.insert_resource(Aim(Some(made)))
}

/// Destroys the entity aimed at.
#[system(module = "keys", always, predicted, touches(Fuse), destroys_with(Fuse))]
pub fn snuffs(
    aim: ResourceRead<'_, Aim>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    if let Some(entity) = aim.0 {
        deferred.destroy(entity);
    }
    Ok(())
}

/// A world of the types of the tests.
fn keys_world() -> Outcome<World> {
    let mut types = TypeRegistry::new();
    types.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    types.declare(&TYPES);
    types.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    types.declare_resources(&RESOURCES);
    let mut world = t3dd_ecs::test_support::test_world(types)?;
    world.insert_resource(Heard::default())?;
    world.insert_resource(Aim::default())?;
    Ok(world)
}

/// Makes an entity of the identity `id` that bursts `times` times a step.
fn fuse(world: &mut World, id: u128, times: u32) -> Result<EntityHandle, EcsError> {
    world.create_now(&mut ReflectedValues(&[
        (Fuse::DECL, &Fuse(times)),
        (
            StableIdentity::DECL,
            &StableIdentity(StableId::from_bits(id)),
        ),
    ]))
}

/// What was heard since the last call, by the system `hear` run alone after `burst`.
fn heard(world: &mut World) -> Outcome<Heard> {
    world.run_system_alone_at(&HEAR, NodeRank(1))?;
    Ok(core::mem::take(&mut *world.resource_mut::<Heard>()?))
}

/// The keys heard in the last of three steps played on `workers` workers.
fn keys_on(workers: u32) -> Outcome<Heard> {
    let mut world = keys_world()?;
    for at in 0..2_000_u32 {
        fuse(&mut world, u128::from(at) + 1, 1 + at % 3)?;
    }
    let mut runner = Runner::start(workers)?;
    let shape = Shape {
        simulate: &[&BURST],
        passes: 1,
        react: &[&HEAR],
        resim: false,
    };
    let mut machine = Machine::with_shape(&mut runner, world, shape)?;
    machine.play(3)?;
    let heard = core::mem::take(&mut *machine.world()?.resource_mut::<Heard>()?);
    machine.release()?;
    Ok(heard)
}

#[test]
fn presentation_event_key_is_stable() -> Outcome {
    let one = keys_on(1)?;
    assert_eq!(one, keys_on(8)?);
    // Three steps, each of 2 000 sources of one, two or three bursts, each rank from zero.
    assert_eq!(one.ranks.len(), 3 * (667 + 2 * 667 + 3 * 666));
    assert_eq!(one.ranks, one.values);
    // No key twice.
    let mut keys: Vec<_> = (0..one.ranks.len())
        .map(|at| (one.sources[at], one.steps[at], one.ranks[at]))
        .collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), one.ranks.len());
    Ok(())
}

#[test]
fn presentation_event_same_key_after_resim() -> Outcome {
    let mut world = keys_world()?;
    open_window(&mut world, 16, RollbackScope::All)?;
    let first = fuse(&mut world, 1, 2)?;
    fuse(&mut world, 2, 3)?;
    // The reader is placed before the first event: it reads from there on.
    heard(&mut world)?;
    for tick in 44..50 {
        step(&mut world, tick, |_| Ok(()))?;
    }
    step_by_system(&mut world, 50, &BURST)?;
    let played = heard(&mut world)?;
    assert_eq!(played.steps, [50; 5]);
    assert_eq!(played.ranks, [0, 1, 0, 1, 2]);
    // Back to 45, the steps played again: the same keys.
    world.rollback_to(TickIndex(45))?;
    for tick in 46..50 {
        step(&mut world, tick, |_| Ok(()))?;
    }
    step_by_system(&mut world, 50, &BURST)?;
    assert_eq!(heard(&mut world)?, played);
    // The bursts of one source vanish: the keys of the other do not move.
    world.rollback_to(TickIndex(45))?;
    for tick in 46..50 {
        step(&mut world, tick, |_| Ok(()))?;
    }
    world.insert_now(first, Fuse(0))?;
    step_by_system(&mut world, 50, &BURST)?;
    let second = heard(&mut world)?;
    assert_eq!(second.sources, [StableId::from_bits(2); 3]);
    assert_eq!(second.ranks, [0, 1, 2]);
    assert_eq!(second.steps, [50; 3]);
    Ok(())
}

#[test]
fn an_event_not_of_presentation_has_no_key() -> Outcome {
    let mut world = keys_world()?;
    // The reader is placed before the event: it reads from there on.
    world.run_system_alone(&HEAR_CLICK)?;
    let click = world.types().events().key_of::<Click>().ok_or("click")?;
    world.add_event(click, &Click(3))?;
    world.run_system_alone(&HEAR_CLICK)?;
    assert_eq!(world.resource::<Heard>()?.values, [3]);
    Ok(())
}

/// Sends a burst of the value `value` without a source, by the writer `writer`.
fn burst_unsaid(world: &mut World, writer: WriterId, value: u32) -> Result<(), EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| deferred.emit(Burst(value)))
}

/// What a command of node 1 ranges, before its step opens, is of that step: no key of the step
/// before given twice, and the same key when the command is played again.
#[test]
fn an_event_of_the_boundary_is_of_the_step_that_opens() -> Outcome {
    let mut world = keys_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    let burst = world.types().events().key_of::<Burst>().ok_or("burst")?;
    heard(&mut world)?;
    step(&mut world, 1, |world| burst_unsaid(world, writer, 4))?;
    let first = heard(&mut world)?;
    assert_eq!((first.steps, first.ranks), (vec![1], vec![0]));
    // Read before any step opens: after the ranks of the step before, no key twice.
    world.add_event(burst, &Burst(8))?;
    let early = heard(&mut world)?;
    assert_eq!((early.steps, early.ranks), (vec![1], vec![1]));
    let mut played = Vec::new();
    for _ in 0..2 {
        world.add_event(burst, &Burst(9))?;
        step(&mut world, 2, |world| burst_unsaid(world, writer, 5))?;
        played.push(heard(&mut world)?);
        world.rollback_to(TickIndex(1))?;
    }
    let again = played.pop().ok_or("played twice")?;
    assert_eq!(again.steps, [2, 2]);
    assert_eq!(again.ranks, [0, 1]);
    assert_eq!(again.values, [9, 5]);
    assert_eq!(played, [again]);
    Ok(())
}

#[test]
fn the_keys_allocate_nothing_once_warm() -> Outcome {
    let mut world = keys_world()?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    let mut last = u64::MAX;
    for tick in 1..40 {
        step(&mut world, tick, |world| {
            let mut done = Ok(());
            last = allocations_of!(|| {
                done = (|| {
                    world.begin_writes(writer, 1)?;
                    world.write_deferred(writer, 0, 0, &mut |deferred| {
                        for at in 0..64 {
                            deferred.emit_from(StableId::from_bits(u128::from(at % 8)), Burst(at));
                        }
                    })?;
                    world.write_queued_now().map(|_| ())
                })();
            });
            done
        })?;
    }
    assert_eq!(last, 0);
    Ok(())
}

/// Every wick of the world.
static WICK_ROWS: QueryFilter = QueryFilter::new(&[Wick::DECL], &[]);

/// A window left open: the records checked, the births noted and the deaths kept allocate
/// nothing once warm, and the room of the going back stays where it is.
#[test]
fn a_window_left_open_allocates_and_grows_no_more() -> Outcome {
    let mut world = keys_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(0), &WICKS, &WICKS.build_for(&setup)?)?;
    world.prepare_systems(GraphSlot::default(), &systems)?;
    let writer = world.add_writer(SystemId(NodeRank(0)))?;
    let (mut allocations, mut room) = (0, 0);
    for tick in 1..=300 {
        let mut made = 0;
        step(&mut world, tick, |world| {
            let mut done = Ok(());
            made = allocations_of!(|| {
                done = (|| {
                    world.begin_writes(writer, 1)?;
                    world.write_deferred(writer, 0, 0, &mut |deferred| {
                        deferred.destroy_matching(&WICK_ROWS);
                        for at in 0..16 {
                            deferred.create(&mut ReflectedValues(&[(Wick::DECL, &Wick(at))]));
                        }
                    })?;
                    world.write_queued_now().map(|_| ())
                })();
            });
            done
        })?;
        if tick == 100 {
            room = world.rollback_status().bytes;
        }
        if tick > 100 {
            allocations += made + last_photo_allocations();
        }
    }
    assert_eq!(allocations, 0);
    assert_eq!(world.rollback_status().bytes, room);
    // The births and the deaths of the window were followed all along.
    let report = world.rollback_to(TickIndex(299))?;
    assert_eq!((report.births_undone, report.deaths_undone), (16, 16));
    Ok(())
}

#[test]
fn a_birth_of_a_predicted_system_is_undone_whatever_its_types() -> Outcome {
    // The bare one is what `check_rollback_all_scope` admits; the others are what the types of
    // a game never declared `predicted` would make, were a graph not checked.
    for maker in [&LIGHTS, &LIGHTS_BARE, &LIGHTS_NOW, &LIGHTS_BATCH] {
        let mut world = keys_world()?;
        open_window(&mut world, 8, RollbackScope::All)?;
        step(&mut world, 1, |_| Ok(()))?;
        let live = world.status()?.entities;
        step_by_system(&mut world, 2, maker)?;
        assert_eq!(world.status()?.entities, live + 1, "{}", maker.name);
        let report = world.rollback_to(TickIndex(1))?;
        assert_eq!(report.births_undone, 1, "{}", maker.name);
        assert_eq!(world.status()?.entities, live, "{}", maker.name);
    }
    // The birth of a system not predicted is not followed.
    let mut world = keys_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |_| Ok(()))?;
    step_by_system(&mut world, 2, &LIGHTS_ALONE)?;
    world.rollback_to(TickIndex(1))?;
    assert!(world.find_stable(LIT).is_some());
    Ok(())
}

/// The world applies the rule of the scope `all` itself: to a graph prepared while the scope is
/// open, and to a graph prepared before it opens. Faults seen failing: a graph prepared without
/// being judged; the scope opened without reading what the graphs break.
#[test]
fn the_scope_all_refuses_a_graph_that_breaks_its_rule() -> Outcome {
    let refusal = |system| {
        EcsError::RollbackScopeRefused(RollbackScopeRefusal::PredictedWritesOther {
            system,
            ty: "keys.fuse",
        })
    };
    let prepare = |world: &mut World, system: &'static SystemDecl| -> Outcome {
        let types = world.types().clone();
        let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
        let mut systems = GraphSystems::new(world.id(), &types);
        systems.add(NodeRank(0), system, &system.build_for(&setup)?)?;
        Ok(world.prepare_systems(GraphSlot::default(), &systems)?)
    };
    let said = |done: Outcome| {
        done.err()
            .and_then(|error| error.downcast::<EcsError>().ok())
    };
    let broken = refusal(LIGHTS.name);
    let mut world = keys_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    prepare(&mut world, &WICKS)?;
    assert_eq!(said(prepare(&mut world, &LIGHTS)).as_deref(), Some(&broken));
    // The graph before stays, and the scope opens again over it.
    world.set_rollback_scope(RollbackScope::All)?;
    // The other scope follows only what is marked: the graph passes, then holds `all` closed.
    world.set_rollback_scope(RollbackScope::Marked)?;
    prepare(&mut world, &LIGHTS)?;
    assert_eq!(world.set_rollback_scope(RollbackScope::All), Err(broken));
    assert_eq!(world.rollback_window(), 8);
    // Another graph in its place, and the scope opens.
    prepare(&mut world, &WICKS)?;
    world.set_rollback_scope(RollbackScope::All)?;
    Ok(())
}

#[test]
fn a_death_after_such_a_birth_is_undone_with_its_handle() -> Outcome {
    let mut world = keys_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step_by_system(&mut world, 1, &LIGHTS)?;
    let made = world.find_stable(LIT).ok_or("made")?;
    world.insert_resource(Aim(Some(made)))?;
    step_by_system(&mut world, 2, &SNUFFS)?;
    assert!(!world.contains(made));
    // Its index is held while its step can come back.
    step_by_system(&mut world, 3, &LIGHTS)?;
    let later = world.find_stable(LIT).ok_or("later")?;
    assert_ne!(later.raw().index(), made.raw().index());
    let report = world.rollback_to(TickIndex(1))?;
    assert_eq!((report.deaths_undone, report.births_undone), (1, 1));
    assert!(world.contains(made));
    assert_eq!(world.find_stable(LIT), Some(made));
    assert_eq!(read::<Fuse>(&world, made)?, Some(Fuse(7)));
    assert!(!world.contains(later));
    Ok(())
}

#[test]
fn the_death_of_an_entity_without_a_column_is_undone_with_its_handle() -> Outcome {
    let mut world = keys_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step_by_system(&mut world, 1, &LIGHTS_BARE_NOW)?;
    let made = world.resource::<Aim>()?.0.ok_or("made")?;
    step_by_system(&mut world, 2, &SNUFFS)?;
    assert!(!world.contains(made));
    step(&mut world, 3, |world| {
        let later = world.create_now(&mut ReflectedValues(&[(Fuse::DECL, &Fuse(1))]))?;
        // No sink of a store holds the index: the world does, for the birth it noted.
        assert_ne!(later.raw().index(), made.raw().index());
        Ok(())
    })?;
    let report = world.rollback_to(TickIndex(1))?;
    assert_eq!(report.deaths_undone, 1);
    assert!(world.contains(made));
    Ok(())
}
