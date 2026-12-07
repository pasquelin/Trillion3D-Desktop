//! The types, the systems and the worlds the tests of the lot L6a share: declared by the
//! derivations and the attribute of the systems, as a game declares its own.

use core::sync::atomic::{AtomicBool, Ordering};

use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    Component, ComponentSet, DeferredWriter, EcsError, Event, EventInbox, EventKey, EventOutbox,
    FingerprintForm, Query, ReflectedValues, Resource, ResourceSet, ResourceWrite, RowsAdded,
    SystemDecl, SystemNeeds, TestWorld, World, component_set, system,
};
use t3dd_reflect::Reflect;

pub use crate::page_rules::page_rules;

/// The result of a test that may fail on an error of the world.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A place.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "flock.position")]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

/// A speed.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "flock.speed")]
pub struct Speed {
    pub x: f32,
    pub y: f32,
}

/// A mark kept by entity, outside the archetypes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "flock.mark")]
#[component(storage = "keyed")]
pub struct Mark(pub u32);

/// What the author wrote: marked row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "flock.health")]
#[component(role = "authored")]
pub struct Health(pub u32);

/// The clock of the tests: it changes at each step.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "flock.clock")]
#[resource(changes_every_step)]
pub struct Clock {
    pub step: u64,
}

/// What the systems counted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "flock.tally")]
pub struct Tally {
    pub moved: u64,
    pub heard: u64,
    pub greeted: u64,
    /// The reads of the log that found records lost.
    pub lost: u64,
}

/// An event: an entity went past the limit.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Event)]
#[reflect(name = "flock.wrapped")]
pub struct Wrapped {
    pub x: f32,
}

/// The components of the tests.
pub static FLOCK: ComponentSet = component_set!(flock: Position, Speed, Mark, Health);

/// The resources and the events of the tests.
pub static FLOCK_RESOURCES: ResourceSet = ResourceSet {
    module: "flock",
    resources: &[<Clock as Resource>::DECL, <Tally as Resource>::DECL],
    events: &[<Wrapped as Event>::DECL],
};

/// Where an entity goes back to the start.
pub const LIMIT: f32 = 8.0;

/// A parameter written through an alias, as an author would.
pub type Movers<'w> = Query<'w, (&'w mut Position, &'w Speed)>;

/// A function that receives a query: a type that can be named.
pub fn push(movers: &mut Query<'_, (&mut Position, &Speed)>) -> Result<(), EcsError> {
    movers.for_each_chunk(|view| {
        let (mut positions, speeds) = view.split();
        positions.write_tracked_with(speeds, |position, speed| Position {
            x: position.x + speed.x,
            y: position.y + speed.y,
        });
    })
}

/// Moves every mover by its speed, at each pass.
#[system(module = "flock", always)]
pub fn advance(mut movers: Movers<'_>) -> Result<(), EcsError> {
    push(&mut movers)
}

/// A grouping of parameters, used as one.
#[derive(SystemNeeds)]
pub struct Steering<'w> {
    pub movers: Query<'w, (&'w mut Position, &'w Speed)>,
    pub tally: ResourceWrite<'w, Tally>,
}

/// Moves every mover row by row, and counts them.
#[system(module = "flock", always)]
pub fn steer(mut steering: Steering<'_>) -> Result<(), EcsError> {
    let mut moved = 0_u64;
    steering.movers.for_each(|(mut position, speed)| {
        position.x += speed.x;
        moved += 1;
    })?;
    steering.tally.moved += moved;
    Ok(())
}

/// Sends back to the start every mover past the limit: destroyed, and made again at 0 with its
/// speed; and says so by an event.
#[system(module = "flock", always)]
pub fn wrap(
    mut movers: Query<'_, (&Position, &Speed)>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    movers.for_each_chunk(|view| {
        // Each row the view gives says itself: the records of the row are keyed by it.
        let rows = view.rows();
        let (positions, speeds) = view.split();
        for ((_, entity), (position, speed)) in rows.zip(positions.iter().zip(speeds)) {
            if position.x >= LIMIT {
                deferred.destroy(entity);
                deferred.create(&mut ReflectedValues(&[
                    (
                        Position::DECL,
                        &Position {
                            x: 0.0,
                            y: position.y,
                        },
                    ),
                    (Speed::DECL, speed),
                ]));
                deferred.emit(Wrapped { x: position.x });
            }
        }
    })
}

/// Counts the events of the wraps.
#[system(module = "flock")]
pub fn listen(
    mut wrapped: EventInbox<'_, Wrapped>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    let heard = wrapped.for_each(|_| {});
    tally.heard += u64::from(heard);
    Ok(())
}

/// Counts the movers that gained a speed since its last run, read in the log of the structure.
#[system(module = "flock")]
pub fn greet(
    added: RowsAdded<'_, Speed>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    let mut greeted = 0_u64;
    let gap = added.for_each(|_| greeted += 1)?;
    tally.lost += u64::from(gap.is_some());
    tally.greeted += greeted;
    Ok(())
}

/// Speeds every mover up by a hundredth for each place read: its first query reads, its
/// second writes (each task would walk the second whole).
#[system(module = "flock", always)]
pub fn hasten(
    mut places: Query<'_, &Position>,
    mut speeds: Query<'_, &mut Speed>,
) -> Result<(), EcsError> {
    places.for_each(|_| ())?;
    speeds.for_each(|mut speed| speed.y += 0.01)
}

/// Gives a health of ten to each entity that received one since its last run: the rows added,
/// and the same type written.
#[system(module = "flock")]
pub fn heal(
    added: RowsAdded<'_, Health>,
    mut healths: Query<'_, &mut Health>,
) -> Result<(), EcsError> {
    let mut found = Vec::new();
    added.for_each(|entity| found.push(entity))?;
    for entity in found {
        healths.get_mut(entity, |mut health| health.0 = 10)?;
    }
    Ok(())
}

/// Records the creation of one entity with a health.
fn create_health(deferred: &mut DeferredWriter<'_>) {
    deferred.create(&mut ReflectedValues(&[(Health::DECL, &Health(1))]));
}

/// Records the creation of one entity with a health at the first row of each run of `rows`,
/// the query that cuts the system into blocks: the row is said by the view, as a system cut
/// into blocks must (docs/design/ecs.md amendment 35 point 1). One creation in a world of one
/// row.
fn create_health_in<T: Component>(
    rows: &mut Query<'_, &T>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    rows.for_each_chunk(|view| {
        if view.rows().next().is_some() {
            create_health(deferred);
        }
    })
}

/// Fails if `fails` says so, and lowers it: a run that fails once when asked.
fn fail_if(fails: &AtomicBool) -> Result<(), EcsError> {
    if fails.swap(false, Ordering::AcqRel) {
        return Err(EcsError::Full);
    }
    Ok(())
}

/// Creates one entity at each run, by a deferred change.
#[system(module = "flock", always)]
pub fn spawn(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    create_health(deferred);
    Ok(())
}

/// Whether `falter` fails at its next run (a run alone that fails).
pub static FALTER_ALONE_FAILS: AtomicBool = AtomicBool::new(false);

/// Whether `falter_in_graph` fails at its next run (a step of a graph that fails).
pub static FALTER_IN_GRAPH_FAILS: AtomicBool = AtomicBool::new(false);

/// Creates one entity with a health at the first row of `speeds`, then fails if `fails` says
/// so: what it recorded is dropped.
fn create_then_fail(
    speeds: &mut Query<'_, &Speed>,
    deferred: &mut DeferredWriter<'_>,
    fails: &AtomicBool,
) -> Result<(), EcsError> {
    create_health_in(speeds, deferred)?;
    fail_if(fails)
}

/// Woken when a speed changes; creates an entity at each run, in a world of one mover, and
/// fails once when asked.
#[system(module = "flock")]
pub fn falter(
    mut speeds: Query<'_, &Speed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    create_then_fail(&mut speeds, deferred, &FALTER_ALONE_FAILS)
}

/// `falter`, for a graph: an entity at each run, in a world of one mover.
#[system(module = "flock")]
pub fn falter_in_graph(
    mut speeds: Query<'_, &Speed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    create_then_fail(&mut speeds, deferred, &FALTER_IN_GRAPH_FAILS)
}

/// Woken when a speed changes; creates an entity at each run, in a world of one mover: the
/// count of the healths is the count of its runs.
#[system(module = "flock")]
pub fn sprout(
    mut speeds: Query<'_, &Speed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    create_health_in(&mut speeds, deferred)
}

/// Woken when a place changes; creates an entity at each run, in a world of one mover: a
/// system of `react` the abandon of its step takes back.
#[system(module = "flock")]
pub fn bloom(
    mut places: Query<'_, &Position>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    create_health_in(&mut places, deferred)
}

/// Creates one entity with a health, then always fails, during its run: what it recorded is
/// dropped.
#[system(module = "flock", always)]
pub fn crumble(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    create_health(deferred);
    Err(EcsError::Full)
}

/// An exclusive system that always fails.
#[system(module = "flock", exclusive)]
pub fn collapse(_world: &mut World) -> Result<(), EcsError> {
    Err(EcsError::Full)
}

/// Whether `snag` fails at its next run.
pub static SNAG_FAILS: AtomicBool = AtomicBool::new(false);

/// Runs at every step, and fails once when asked: what makes a step be abandoned.
#[system(module = "flock", always)]
pub fn snag() -> Result<(), EcsError> {
    fail_if(&SNAG_FAILS)
}

/// Whether `stall` fails at its next run.
pub static STALL_FAILS: AtomicBool = AtomicBool::new(false);

/// `snag`, for the phase `react`: what makes a step be abandoned after its first point of
/// application.
#[system(module = "flock", always)]
pub fn stall() -> Result<(), EcsError> {
    fail_if(&STALL_FAILS)
}

/// Whether `stall_after_quiet` fails at its next run.
pub static STALL_AFTER_QUIET_FAILS: AtomicBool = AtomicBool::new(false);

/// `stall`, for a step whose first point of application had nothing to apply.
#[system(module = "flock", always)]
pub fn stall_after_quiet() -> Result<(), EcsError> {
    fail_if(&STALL_AFTER_QUIET_FAILS)
}

/// Creates one entity with a health for each speed added since its last run, by deferred
/// changes.
#[system(module = "flock", always)]
pub fn mirror(
    added: RowsAdded<'_, Speed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let gap = added.for_each(|_| create_health(deferred))?;
    if gap.is_some() {
        return Err(EcsError::Stale);
    }
    Ok(())
}

/// Whether `hear` fails at its next run, after it read its events (a run alone).
pub static HEAR_ALONE_FAILS: AtomicBool = AtomicBool::new(false);

/// Whether `hear_in_graph` fails at its next run, after it read its events (a step of a graph).
pub static HEAR_IN_GRAPH_FAILS: AtomicBool = AtomicBool::new(false);

/// Reads the events of the wraps, then fails if `fails` says so; counts them only if not.
fn hear_then_fail(
    wrapped: &mut EventInbox<'_, Wrapped>,
    tally: &mut Tally,
    fails: &AtomicBool,
) -> Result<(), EcsError> {
    let heard = wrapped.for_each(|_| {});
    fail_if(fails)?;
    tally.heard += u64::from(heard);
    Ok(())
}

/// Whether `hear_measured` fails at its next run (the allocations of a step abandoned).
pub static HEAR_MEASURED_FAILS: AtomicBool = AtomicBool::new(false);

/// `hear`, for the allocations of a step abandoned and of the step after it.
#[system(module = "flock")]
pub fn hear_measured(
    mut wrapped: EventInbox<'_, Wrapped>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    hear_then_fail(&mut wrapped, &mut tally, &HEAR_MEASURED_FAILS)
}

/// Whether `hear_retired` fails at its next run (a reader retired after it lost events).
pub static HEAR_RETIRED_FAILS: AtomicBool = AtomicBool::new(false);

/// `hear`, for a reader that loses events, fails, then is retired.
#[system(module = "flock")]
pub fn hear_retired(
    mut wrapped: EventInbox<'_, Wrapped>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    hear_then_fail(&mut wrapped, &mut tally, &HEAR_RETIRED_FAILS)
}

/// Whether `hear_late` fails at its next run (a step abandoned after the step of the events).
pub static HEAR_LATE_FAILS: AtomicBool = AtomicBool::new(false);

/// Whether `hear_reloaded` fails at its next run (a graph prepared again after the abandon).
pub static HEAR_RELOADED_FAILS: AtomicBool = AtomicBool::new(false);

/// Whether `hear_behind` fails at its next run (a reader that lost events).
pub static HEAR_BEHIND_FAILS: AtomicBool = AtomicBool::new(false);

/// `hear`, for a step abandoned after the step its events were sent in.
#[system(module = "flock")]
pub fn hear_late(
    mut wrapped: EventInbox<'_, Wrapped>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    hear_then_fail(&mut wrapped, &mut tally, &HEAR_LATE_FAILS)
}

/// `hear`, for a graph prepared again after a step abandoned.
#[system(module = "flock")]
pub fn hear_reloaded(
    mut wrapped: EventInbox<'_, Wrapped>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    hear_then_fail(&mut wrapped, &mut tally, &HEAR_RELOADED_FAILS)
}

/// `hear`, for a reader left behind.
#[system(module = "flock")]
pub fn hear_behind(
    mut wrapped: EventInbox<'_, Wrapped>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    hear_then_fail(&mut wrapped, &mut tally, &HEAR_BEHIND_FAILS)
}

/// Emits one event for each mover at the start, through `outbox`.
fn send_at_start(
    movers: &mut Query<'_, &Position>,
    outbox: &mut EventOutbox<'_, '_, Wrapped>,
) -> Result<(), EcsError> {
    movers.for_each(|position| {
        if position.x == 0.0 {
            outbox.send(Wrapped { x: position.x });
        }
    })
}

/// Emits one event for each mover at the start when the places change: at its first run, then
/// not while nothing moves.
#[system(module = "flock")]
pub fn herald(
    mut movers: Query<'_, &Position>,
    mut outbox: EventOutbox<'_, '_, Wrapped>,
) -> Result<(), EcsError> {
    send_at_start(&mut movers, &mut outbox)
}

/// Counts the events of the wraps; fails once when asked, after it read them.
#[system(module = "flock")]
pub fn hear(
    mut wrapped: EventInbox<'_, Wrapped>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    hear_then_fail(&mut wrapped, &mut tally, &HEAR_ALONE_FAILS)
}

/// `hear`, for a graph.
#[system(module = "flock")]
pub fn hear_in_graph(
    mut wrapped: EventInbox<'_, Wrapped>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    hear_then_fail(&mut wrapped, &mut tally, &HEAR_IN_GRAPH_FAILS)
}

/// Emits one event for each mover at the start, through an outbox.
#[system(module = "flock", always)]
pub fn announce(
    mut movers: Query<'_, &Position>,
    mut outbox: EventOutbox<'_, '_, Wrapped>,
) -> Result<(), EcsError> {
    send_at_start(&mut movers, &mut outbox)
}

/// A world of the types of the tests, of `movers` movers spread in place and in speed, the
/// resources placed.
pub fn flock(movers: u32) -> Result<TestWorld, EcsError> {
    let mut world = TestWorld::new(&[&FLOCK], &[&FLOCK_RESOURCES], &page_rules())?;
    world.insert_resource(Clock::default())?;
    world.insert_resource(Tally::default())?;
    populate(&mut world, movers)?;
    Ok(world)
}

/// Adds `movers` movers to `world`, spread in place and in speed.
pub fn populate(world: &mut World, movers: u32) -> Result<(), EcsError> {
    for at in 0..movers {
        let place = Position {
            x: (at % 7) as f32,
            y: at as f32,
        };
        let speed = Speed {
            x: 1.0 + (at % 3) as f32 * 0.5,
            y: 0.0,
        };
        world.create_now(&mut ReflectedValues(&[
            (Position::DECL, &place),
            (Speed::DECL, &speed),
        ]))?;
    }
    Ok(())
}

/// The events `Wrapped` the inboxes heard.
pub fn heard(world: &World) -> Result<u64, EcsError> {
    Ok(world.resource::<Tally>()?.heard)
}

/// The key of the events `Wrapped`.
pub fn wrapped(world: &World) -> Result<EventKey, EcsError> {
    world
        .types()
        .events()
        .key_of::<Wrapped>()
        .ok_or(EcsError::UnknownType)
}

/// Opens a step of one node after the boundary of `world`; its versions.
pub fn open_step(world: &mut World) -> Result<VersionRange, EcsError> {
    let start = world.version().0 + 1;
    let step = VersionRange {
        start: WorldVersion(start),
        end: WorldVersion(start + 1),
    };
    world.open_step(step, crate::track::next(world))?;
    Ok(step)
}

pub use t3dd_ecs::test_support::close_step;

/// The entities that have a health.
pub fn healths(world: &mut World) -> Result<u32, EcsError> {
    let mut all = QueryState::<&Health>::new(world.types())?;
    let mut count = 0_u32;
    world
        .query(&mut all, WorldVersion(0))?
        .for_each(|_| count += 1)?;
    Ok(count)
}

/// Leaves the reader of `system` behind one event, then makes the run that finds it lost fail
/// (`fails` raised): its first run makes its reader, an event is sent, then as many steps of
/// another system as the world keeps queues make the queue of the event go.
pub fn lose_one_then_fail(
    world: &mut TestWorld,
    system: &'static SystemDecl,
    fails: &AtomicBool,
) -> Outcome {
    let key = wrapped(world)?;
    world.run(system)?;
    world.add_event(key, &Wrapped { x: 1.0 })?;
    for _ in 0..page_rules().events_retention_steps {
        world.run_system_alone(&ADVANCE)?;
    }
    fails.store(true, Ordering::Release);
    assert_eq!(world.run(system).err(), Some(EcsError::Full));
    Ok(())
}

/// The readers of the events `Wrapped` that `world` lists.
pub fn readers(world: &World) -> Result<usize, EcsError> {
    let mut count = 0_usize;
    world.event_readers(wrapped(world)?, &mut |_, _| count += 1, &mut |_| {})?;
    Ok(count)
}

/// The fingerprint of the layout of `world`.
pub fn layout(world: &World) -> Result<t3dd_collections::ContentHash, EcsError> {
    world.fingerprint(FingerprintForm::Layout)
}
