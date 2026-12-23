//! What only the crate sees of a node of a system: its plan and its tasks called one by one,
//! without a scheduler, so that the borrows, the activations and the allocations of a task
//! are read exactly.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use t3dd_base::test_support::allocations_of;

use t3dd_base::TickIndex;
use t3dd_reflect::Reflect;
use t3dd_tasks::{NodeKind, NodeRank};

use crate::change::step::{next_test_time, test_time};
use crate::change::{LogReaderId, NodeSet, VersionRange, WorldVersion};
use crate::deferred::{ApplyNodes, ApplyPoint, AuthorityCheck, apply_nodes};
use crate::entity::ReflectedValues;
use crate::entity::world::WorldId;
use crate::event::EventInbox;
use crate::query::{Query, QueryRun, QueryState};
use crate::registry::decl::{Component, ComponentSet};
use crate::registry::error::EcsError;
use crate::registry::error::codes;
use crate::registry::frozen::TypeRegistry;
use crate::registry::rules::small_page_rules;
use crate::resource::{ResourceRead, ResourceSet};
use crate::stage::need::{RowsAdded, WakeAt};
use crate::stage::node::{StageNode, StageTask};
use crate::stage::{GraphSlot, GraphSystems, SystemDecl, SystemSetup};
use crate::test_support::{close_step, log_held, system_by_hand};
use crate::{DeferredWriter, StepTime, World};

/// A place.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
#[reflect(name = "unit.position")]
struct Position {
    x: f32,
}

/// A speed.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
#[reflect(name = "unit.speed")]
struct Speed {
    x: f32,
}

/// An event of the tests.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Event)]
#[reflect(name = "unit.ping")]
struct Ping {
    value: u32,
}

/// The clock of the tests: it changes at each step.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Resource)]
#[reflect(name = "unit.clock")]
#[resource(changes_every_step)]
struct Clock {
    step: u64,
}

static UNIT: ComponentSet = crate::component_set!(unit: Position, Speed);

static UNIT_RESOURCES: ResourceSet = ResourceSet {
    module: "unit",
    resources: &[Clock::DECL_REF],
    events: &[<Ping as crate::Event>::DECL],
};

impl Clock {
    /// The declaration, for the set.
    const DECL_REF: &'static crate::ResourceDecl = <Clock as crate::Resource>::DECL;
}

#[crate::system(module = "unit")]
fn advance(mut movers: Query<'_, (&mut Position, &Speed)>) -> Result<(), EcsError> {
    move_by_speed(&mut movers)
}

/// Moves each mover by its speed: the work of `advance` and of `drift`.
fn move_by_speed(movers: &mut Query<'_, (&mut Position, &Speed)>) -> Result<(), EcsError> {
    movers.for_each_chunk(|view| {
        let (mut positions, speeds) = view.split();
        positions.write_tracked_with(speeds, |p, s| Position { x: p.x + s.x });
    })
}

/// `advance`, run at each pass: the tests of the borrows run it step after step.
#[crate::system(module = "unit", always)]
fn drift(mut movers: Query<'_, (&mut Position, &Speed)>) -> Result<(), EcsError> {
    move_by_speed(&mut movers)
}

#[crate::system(module = "unit")]
fn watch(movers: Query<'_, &Position>) -> Result<(), EcsError> {
    let _ = movers;
    Ok(())
}

#[crate::system(module = "unit")]
fn tick(clock: ResourceRead<'_, Clock>) {
    let _ = clock.step;
}

#[crate::system(module = "unit", always)]
fn pulse() {}

#[crate::system(module = "unit")]
fn sleeper(mut wake: WakeAt<'_>) {
    wake.after(2);
}

/// Whether `doze` fails at its next run.
static DOZE_FAILS: AtomicBool = AtomicBool::new(false);

/// Asks to be called back at the next step; fails once when asked, before it asks.
#[crate::system(module = "unit")]
fn doze(mut wake: WakeAt<'_>) -> Result<(), EcsError> {
    next_step_unless(&mut wake, &DOZE_FAILS)
}

/// Fails once when `fails` asks, before it asks; else asks `wake` for the next step.
fn next_step_unless(wake: &mut WakeAt<'_>, fails: &AtomicBool) -> Result<(), EcsError> {
    if fails.swap(false, Ordering::AcqRel) {
        return Err(EcsError::Full);
    }
    wake.after(1);
    Ok(())
}

/// Whether `nap` fails at its next run.
static NAP_FAILS: AtomicBool = AtomicBool::new(false);

/// `doze`, for a step abandoned: its own flag, the tests run side by side.
#[crate::system(module = "unit")]
fn nap(mut wake: WakeAt<'_>) -> Result<(), EcsError> {
    next_step_unless(&mut wake, &NAP_FAILS)
}

/// Whether `stumble` fails at its next run.
static STUMBLE_FAILS: AtomicBool = AtomicBool::new(false);

/// Records a change and asks to be called back at each run, then fails when asked: what a run
/// alone that fails gives back, for the test of its allocations.
#[crate::system(module = "unit", always)]
fn stumble(mut wake: WakeAt<'_>, deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[]));
    wake.after(1);
    if STUMBLE_FAILS.swap(false, Ordering::AcqRel) {
        return Err(EcsError::Full);
    }
    Ok(())
}

/// Sends one event at its first run.
#[crate::system(module = "unit")]
fn herald(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.emit(Ping { value: 1 });
    Ok(())
}

/// Makes one entity at its first run.
#[crate::system(module = "unit")]
fn builder(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[(
        Position::DECL,
        &Position { x: 1.0 },
    )]));
    Ok(())
}

/// Whether `deaf` fails at its next run.
static DEAF_FAILS: AtomicBool = AtomicBool::new(false);

/// Reads its events; fails once when asked, before it reads them.
#[crate::system(module = "unit")]
fn deaf(mut pings: EventInbox<'_, Ping>) -> Result<(), EcsError> {
    if DEAF_FAILS.swap(false, Ordering::AcqRel) {
        return Err(EcsError::Full);
    }
    pings.for_each(|_| ());
    Ok(())
}

/// Records one creation at each pass of each block, at the first row of its run of movers (the
/// row said by the view: docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment 35 point 1): the test of the allocations
/// runs it step after step, and applies what it recorded out of the measure.
#[crate::system(module = "unit", always)]
fn spawner(movers: Query<'_, &Speed>, deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    let mut movers = movers;
    movers.for_each_chunk(|view| {
        if view.rows().next().is_some() {
            deferred.create(&mut ReflectedValues(&[]));
        }
    })
}

/// The rows `react` walked at its last run.
static REACTED_ROWS: AtomicU64 = AtomicU64::new(0);

/// Walks every speed and reads the speeds added: the log, taken whole, makes it one task.
#[crate::system(module = "unit", always)]
fn react(movers: Query<'_, &Speed>, added: RowsAdded<'_, Speed>) -> Result<(), EcsError> {
    let mut movers = movers;
    let mut rows = 0_u64;
    movers.for_each(|_| rows += 1)?;
    added.for_each(|_| ())?;
    REACTED_ROWS.store(rows, Ordering::Relaxed);
    Ok(())
}

/// A world of the types of the tests, of chunks of one page, `movers` entities in it.
fn world(movers: u32) -> Result<World, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&UNIT);
    registry.declare_resources(&UNIT_RESOURCES);
    let types = registry.freeze()?;
    let mut world = World::new(&types, &small_page_rules())?;
    world.insert_resource(Clock::default())?;
    for at in 0..movers {
        let start = Position { x: at as f32 };
        world.create_now(&mut ReflectedValues(&[
            (Position::DECL, &start),
            (Speed::DECL, &Speed { x: 1.0 }),
        ]))?;
    }
    Ok(world)
}

/// The parallel node of `decl` for `world` at rank `rank`, the world prepared and the node
/// bound.
fn bound(
    world: &mut World,
    decl: &'static SystemDecl,
    rank: u32,
) -> Result<Box<dyn StageTask>, EcsError> {
    bound_all(world, &[(decl, rank)])?
        .pop()
        .ok_or(EcsError::WrongType)
}

/// The parallel nodes of `decls` for `world`, each at its rank, prepared together for the
/// graph 0 and bound.
fn bound_all(
    world: &mut World,
    decls: &[(&'static SystemDecl, u32)],
) -> Result<Vec<Box<dyn StageTask>>, EcsError> {
    let types = world.types().clone();
    let mut systems = GraphSystems::new(world.id(), &types);
    let mut built = Vec::new();
    for &(decl, rank) in decls {
        let made = decl.build_for(&SystemSetup::new(world.id(), &types, NodeRank(rank)))?;
        systems.add(NodeRank(rank), decl, &made)?;
        built.push(made);
    }
    world.prepare_systems(GraphSlot(0), &systems)?;
    let mut nodes = Vec::new();
    for made in built {
        nodes.push(bound_task(world, made.node)?);
    }
    Ok(nodes)
}

/// The task of the parallel node `node`, bound to the storage of `world`.
pub(super) fn bound_task(
    world: &mut World,
    node: StageNode,
) -> Result<Box<dyn StageTask>, EcsError> {
    let StageNode::Parallel(mut task) = node else {
        return Err(EcsError::WrongType);
    };
    task.bind_to(&mut world.storage_binding()?)?;
    Ok(task)
}

/// The writes of the versions of the types so far.
fn world_writes(world: &World) -> u64 {
    world
        .cells
        .stores
        .type_version_writes
        .load(Ordering::Relaxed)
}

/// The step of the track the world was last given: what the tests of the deadlines count from.
pub(super) fn track_tick(world: &World) -> u64 {
    world.cells.run_versions.tick().0
}

/// Opens a step of one node after the boundary, at the step of the track after the one the
/// world was last given: the tests of the deadlines count the steps one by one; its version.
pub(super) fn open(world: &mut World) -> Result<(VersionRange, WorldVersion), EcsError> {
    open_in_mode(world, false)
}

/// Plays a step of `task` alone in `world`: opens the step, runs every block the task plans
/// and closes the step; the blocks planned.
pub(super) fn play_step(world: &mut World, task: &dyn StageTask) -> Result<u32, EcsError> {
    let (step, version) = open(world)?;
    let blocks = task.plan_at(version).blocks;
    task.run_blocks(0, 0..blocks)?;
    close_step(world, step);
    Ok(blocks)
}

/// `open`, the step of variable length when `variable_step` says so.
pub(super) fn open_in_mode(
    world: &mut World,
    variable_step: bool,
) -> Result<(VersionRange, WorldVersion), EcsError> {
    let step = VersionRange::after(world.version(), 1);
    let time = StepTime {
        variable_step,
        ..test_time(track_tick(world).saturating_add(1))
    };
    world.open_step(step, time)?;
    Ok((step, step.start))
}

#[test]
fn node_borrow_released_at_finish() -> Result<(), EcsError> {
    // 64 chunks of rows at least: a page of 4 KiB holds 512 rows of 8 bytes.
    let mut world = world(64 * 512)?;
    let any = world.create_now(&mut ReflectedValues(&[(
        Position::DECL,
        &Position { x: 0.0 },
    )]))?;
    let task = bound(&mut world, &DRIFT, 0)?;
    let key = world
        .types()
        .key_of::<Position>()
        .ok_or(EcsError::UnknownType)?;
    // Tasks of one chunk each, one after the other: the version of the type is written once.
    let (step, version) = open(&mut world)?;
    let plan = task.plan_at(version);
    assert!(plan.blocks >= 64, "{} chunks", plan.blocks);
    let before = world_writes(&world);
    for block in 0..plan.blocks {
        task.run_blocks(0, block..block + 1)?;
    }
    assert_eq!(world_writes(&world) - before, 1);
    close_step(&mut world, step);
    // No borrow is left after the node: the store taken in exclusive mode at once.
    drop(world.read_reflected(any, key)?);
    // One task of every chunk: once again.
    let (step, version) = open(&mut world)?;
    let plan = task.plan_at(version);
    let before = world_writes(&world);
    task.run_blocks(0, 0..plan.blocks)?;
    assert_eq!(world_writes(&world) - before, 1);
    close_step(&mut world, step);
    drop(world.read_reflected(any, key)?);
    // Eight threads at once, a chunk per task: one write, the one that raised the version,
    // whatever the race.
    let (step, version) = open(&mut world)?;
    let plan = task.plan_at(version);
    let before = world_writes(&world);
    let threads = 8_u32;
    std::thread::scope(|scope| {
        let task = &task;
        for thread in 0..threads {
            scope.spawn(move || {
                let mut block = thread;
                while block < plan.blocks {
                    assert!(task.run_blocks(thread, block..block + 1).is_ok());
                    block += threads;
                }
            });
        }
    });
    let written = world_writes(&world) - before;
    assert_eq!(written, 1, "{written} writes");
    close_step(&mut world, step);
    drop(world.read_reflected(any, key)?);
    Ok(())
}

#[test]
fn a_borrow_refused_is_an_access_conflict_with_the_type() -> Result<(), EcsError> {
    let mut world = world(16)?;
    let task = bound(&mut world, &ADVANCE, 0)?;
    let share = world.storage_binding()?.share();
    let (step, version) = open(&mut world)?;
    let plan = task.plan_at(version);
    let mut holder = QueryState::<&mut Position>::new(world.types())?;
    holder.plan(&share)?;
    let mut refused = None;
    share
        .query(
            &holder,
            QueryRun {
                version,
                since: WorldVersion(0),
                blocks: 0..1,
            },
        )?
        .for_each_chunk(|_| refused = Some(task.run_blocks(0, 0..plan.blocks)))?;
    assert_eq!(
        refused,
        Some(Err(EcsError::AccessConflict {
            system: "unit.advance",
            other: "unit.position",
        }))
    );
    close_step(&mut world, step);
    Ok(())
}

#[test]
fn a_change_of_structure_during_a_walk_is_refused() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let share = world.storage_binding()?.share();
    let mut reader = QueryState::<&Position>::new(world.types())?;
    reader.plan(&share)?;
    let version = world.version();
    let query = share.query(
        &reader,
        QueryRun {
            version,
            since: WorldVersion(0),
            blocks: 0..1,
        },
    )?;
    let created = world.create_now(&mut ReflectedValues(&[(
        Position::DECL,
        &Position { x: 0.0 },
    )]));
    assert_eq!(created.err(), Some(EcsError::Busy));
    drop(query);
    Ok(())
}

#[test]
fn each_activation_plans_as_it_says() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let watch = bound(&mut world, &WATCH, 1)?;
    let tick = bound(&mut world, &TICK, 2)?;
    let pulse = bound(&mut world, &PULSE, 3)?;
    let sleeper = bound(&mut world, &SLEEPER, 4)?;
    // On change: the first run, then nothing while nothing moves, then a run after a row.
    assert!(play_step(&mut world, &*watch)? > 0);
    assert_eq!(play_step(&mut world, &*watch)?, 0);
    world.create_now(&mut ReflectedValues(&[(
        Position::DECL,
        &Position { x: 9.0 },
    )]))?;
    assert!(play_step(&mut world, &*watch)? > 0);
    assert_eq!(play_step(&mut world, &*watch)?, 0);
    // At each step: a resource that changes at each step.
    for _ in 0..3 {
        assert_eq!(play_step(&mut world, &*tick)?, 1);
    }
    // Always.
    for _ in 0..3 {
        assert_eq!(play_step(&mut world, &*pulse)?, 1);
    }
    // At a deadline: called back two steps after each run, not before.
    assert_eq!(play_step(&mut world, &*sleeper)?, 1);
    let asked = sleeper.deadline().ok_or(EcsError::NoSuchRow)?;
    assert_eq!(asked, track_tick(&world) + 2);
    assert_eq!(play_step(&mut world, &*sleeper)?, 0);
    assert_eq!(play_step(&mut world, &*sleeper)?, 1);
    Ok(())
}

#[test]
fn system_node_allocates_nothing() -> Result<(), EcsError> {
    // Several blocks: the tasks of many blocks allocate nothing either.
    let mut world = world(8 * 512)?;
    // Three systems that run at each step: one cut in blocks, one recording deferred changes,
    // one that reads the log whole and runs as one task over every block.
    let react = bound(&mut world, &REACT, 2)?;
    let drift = bound(&mut world, &DRIFT, 0)?;
    let spawner = bound(&mut world, &SPAWNER, 1)?;
    let frame = |world: &mut World| -> Result<u64, EcsError> {
        let (step, version) = open(world)?;
        let mut outcome: Result<(u32, u32, u32), EcsError> = Ok((0, 0, 0));
        let allocations = allocations_of!(|| {
            outcome = (|| {
                let moved = drift.plan_at(version).blocks;
                drift.run_blocks(0, 0..moved)?;
                let spawned = spawner.plan_at(version).blocks;
                spawner.run_blocks(0, 0..spawned)?;
                let reacted = react.plan_at(version).blocks;
                react.run_blocks(0, 0..reacted)?;
                Ok((moved, spawned, reacted))
            })();
        });
        let (moved, spawned, reacted) = outcome?;
        // All ran: an allocation-free step that runs nothing proves nothing.
        assert!(moved > 1 && spawned > 1, "{moved} {spawned}");
        assert_eq!(reacted, 1);
        assert_eq!(REACTED_ROWS.load(Ordering::Relaxed), 8 * 512);
        close_step(world, step);
        // Each block of the spawner recorded one creation, applied here, out of the measure.
        assert_eq!(world.write_queued_now()?.created, spawned);
        Ok(allocations)
    };
    // The first steps make the room of the lanes and of the cases.
    for _ in 0..3 {
        frame(&mut world)?;
    }
    for _ in 0..10 {
        assert_eq!(frame(&mut world)?, 0);
    }
    Ok(())
}

#[test]
fn a_parameter_taken_whole_makes_one_task() -> Result<(), EcsError> {
    let mut world = world(8 * 512)?;
    let drift = bound(&mut world, &DRIFT, 0)?;
    let react = bound(&mut world, &REACT, 1)?;
    let (step, version) = open(&mut world)?;
    // The same rows: cut in blocks for a system whose parameters are shared, one task over
    // every block for one that reads the log whole.
    assert!(drift.plan_at(version).blocks > 1);
    assert_eq!(react.plan_at(version).blocks, 1);
    react.run_blocks(0, 0..1)?;
    assert_eq!(REACTED_ROWS.load(Ordering::Relaxed), 8 * 512);
    close_step(&mut world, step);
    Ok(())
}

#[test]
fn steps_alone_never_move_a_deadline() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let sleeper = bound(&mut world, &SLEEPER, 0)?;
    // Its first run asks to be called back two steps of the track later.
    assert_eq!(play_step(&mut world, &*sleeper)?, 1);
    let asked = sleeper.deadline();
    assert_eq!(asked, Some(track_tick(&world) + 2));
    // Systems run alone open steps of their own, which never move the step of the track.
    for _ in 0..3 {
        world.run_system_alone(&PULSE)?;
    }
    assert_eq!(sleeper.deadline(), asked);
    let (step, version) = open(&mut world)?;
    assert_eq!(sleeper.plan_at(version).blocks, 0);
    close_step(&mut world, step);
    Ok(())
}

#[test]
fn failed_run_keeps_its_deadline() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let doze = bound(&mut world, &DOZE, 0)?;
    let step_of = |world: &mut World, fails: bool| -> Result<u32, EcsError> {
        DOZE_FAILS.store(fails, Ordering::Release);
        let (step, version) = open(world)?;
        let blocks = doze.plan_at(version).blocks;
        let ran = doze.run_blocks(0, 0..blocks);
        if ran.is_err() {
            doze.abandon_writes()?;
        }
        close_step(world, step);
        Ok(blocks)
    };
    // Its first run asks for the next step.
    assert_eq!(step_of(&mut world, false)?, 1);
    // At that step it runs, and fails: the deadline it had comes back with the state of the
    // node, and the next step calls it again.
    assert_eq!(step_of(&mut world, true)?, 1);
    assert_eq!(step_of(&mut world, false)?, 1);
    Ok(())
}

#[test]
fn two_steps_abandoned_in_a_row_give_back_the_state_before_the_first() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let watch = bound(&mut world, &WATCH, 0)?;
    // Its first run, in a step played.
    assert!(play_step(&mut world, &*watch)? > 0);
    // A place made: it runs in the next step, which is abandoned.
    world.create_now(&mut ReflectedValues(&[(
        Position::DECL,
        &Position { x: 9.0 },
    )]))?;
    let (_, version) = open(&mut world)?;
    let blocks = watch.plan_at(version).blocks;
    assert!(blocks > 0);
    watch.run_blocks(0, 0..blocks)?;
    world.abandon_step();
    // A second step abandoned, the node not planned in it, as when another graph of the world
    // plays the step.
    open(&mut world)?;
    world.abandon_step();
    // Its next plan takes back the state before the first: the place made is seen again.
    let (step, version) = open(&mut world)?;
    assert!(watch.plan_at(version).blocks > 0);
    close_step(&mut world, step);
    Ok(())
}

#[test]
fn abandoned_step_gives_back_its_deadline_at_once() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let nap = bound(&mut world, &NAP, 0)?;
    // Its first run asks for the next step.
    assert_eq!(play_step(&mut world, &*nap)?, 1);
    let asked = world.next_deadline(GraphSlot(0));
    assert_eq!(asked, Some(TickIndex(track_tick(&world) + 1)));
    // At that step it runs and fails, and the step is abandoned: the deadline it had is back
    // at once, before any plan, for the end of the step to read.
    NAP_FAILS.store(true, Ordering::Release);
    let (_, version) = open(&mut world)?;
    assert_eq!(nap.plan_at(version).blocks, 1);
    assert!(nap.run_blocks(0, 0..1).is_err());
    world.abandon_step();
    assert_eq!(world.next_deadline(GraphSlot(0)), asked);
    // The next step calls it again.
    assert_eq!(play_step(&mut world, &*nap)?, 1);
    Ok(())
}

/// The deadline of a system switched off or suspended is one nothing waits for, at a fixed step
/// and at a variable one, for as long as either holds; then it is the one asked before.
#[test]
fn a_deadline_switched_off_is_waited_for_by_nothing() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let types = world.types().clone();
    let mut systems = GraphSystems::new(world.id(), &types);
    let made = SLEEPER.build_for(&SystemSetup::new(world.id(), &types, NodeRank(0)))?;
    systems.add(NodeRank(0), &SLEEPER, &made)?;
    world.prepare_systems(GraphSlot(0), &systems)?;
    let sleeper = bound_task(&mut world, made.node)?;
    assert_eq!(play_step(&mut world, &*sleeper)?, 1);
    let read = |world: &World| {
        (
            world.next_deadline(GraphSlot(0)),
            world.next_deadlines(GraphSlot(0)),
        )
    };
    let asked = Some(TickIndex(track_tick(&world) + 2));
    assert_eq!(read(&world), (asked, (asked, None)));
    systems.switch_deadline("unit.another", false);
    assert_eq!(read(&world), (asked, (asked, None)));
    systems.switch_deadline("unit.sleeper", false);
    assert_eq!(read(&world), (None, (None, None)));
    let suspend = |world: &World, node: Option<NodeRank>| {
        t3dd_base::test_support::allocations_of!(|| {
            world.suspend_deadlines(GraphSlot(0), &|rank| Some(rank) == node);
        })
    };
    assert_eq!(suspend(&world, Some(NodeRank(0))), 0);
    systems.switch_deadline("unit.sleeper", true);
    assert_eq!(read(&world), (None, (None, None)));
    assert_eq!(suspend(&world, None), 0);
    assert_eq!(read(&world), (asked, (asked, None)));
    Ok(())
}

#[test]
fn failed_run_alone_gives_back_without_allocating() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let stumble = bound(&mut world, &STUMBLE, 0)?;
    // A run that fails, as a run alone ends: its round dropped, its deadline and what it
    // compared with given back (`abandon_writes`), its step closed as dropped; then a run that
    // succeeds, applied.
    let round = |world: &mut World| -> Result<u64, EcsError> {
        let (_, version) = open(world)?;
        STUMBLE_FAILS.store(true, Ordering::Release);
        let mut outcome = Ok(());
        let allocations = allocations_of!(|| {
            let blocks = stumble.plan_at(version).blocks;
            let ran = stumble.run_blocks(0, 0..blocks);
            outcome = match ran {
                Err(EcsError::Full) => stumble.abandon_writes(),
                other => other.and(Err(EcsError::WrongType)),
            };
            world.close_dropped_step();
        });
        outcome?;
        play_step(world, &*stumble)?;
        world.write_queued_now()?;
        Ok(allocations)
    };
    // The first rounds make the room of the lane of its writer.
    for _ in 0..3 {
        round(&mut world)?;
    }
    for _ in 0..3 {
        assert_eq!(round(&mut world)?, 0);
    }
    Ok(())
}

#[test]
fn a_reader_behind_that_fails_before_reading_counts_its_losses() -> Result<(), EcsError> {
    let mut world = world(0)?;
    let deaf = bound(&mut world, &DEAF, 0)?;
    let key = world
        .types()
        .events()
        .key_of::<Ping>()
        .ok_or(EcsError::UnknownType)?;
    let step_of = |world: &mut World, abandoned: bool| -> Result<(), EcsError> {
        let (step, version) = open(world)?;
        let blocks = deaf.plan_at(version).blocks;
        let ran = deaf.run_blocks(0, 0..blocks);
        if abandoned {
            assert_eq!(ran, Err(EcsError::Full));
            world.abandon_step();
        } else {
            ran?;
            close_step(world, step);
        }
        Ok(())
    };
    // Its first run; then an event, gone after two steps it is not planned in.
    step_of(&mut world, false)?;
    world.add_event(key, &Ping { value: 1 })?;
    for _ in 0..2 {
        let (step, _) = open(&mut world)?;
        close_step(&mut world, step);
    }
    // Behind, it takes its inbox and fails before it reads: its cursor never passes where it
    // is, and the run played again counts the loss.
    DEAF_FAILS.store(true, Ordering::Release);
    step_of(&mut world, true)?;
    step_of(&mut world, false)?;
    assert_eq!(world.status()?.events_lost, 1);
    Ok(())
}

/// A step of four versions after the boundary: the senders at the ranks 1 and 2, the node
/// of plan at the rank 3; the nodes `nodes` planned and run at their ranks.
fn step_of_two(world: &mut World, nodes: &[Box<dyn StageTask>]) -> Result<VersionRange, EcsError> {
    let step = VersionRange::after(world.version(), 4);
    let start = step.start.0;
    world.open_step(step, next_test_time(world))?;
    for (node, rank) in nodes.iter().zip(1_u64..) {
        let blocks = node.plan_at(WorldVersion(start + rank)).blocks;
        node.run_blocks(0, 0..blocks)?;
    }
    world.enter_node(WorldVersion(start + 3))?;
    Ok(step)
}

/// The nodes of the step of two senders, every rank of it.
fn ran_of_two() -> NodeSet {
    let mut ran = NodeSet::with_capacity(4);
    for rank in 0..4 {
        ran.insert(NodeRank(rank));
    }
    ran
}

#[test]
fn a_plan_stopped_in_a_step_lets_the_writers_left_play_again() -> Result<(), EcsError> {
    let mut world = world(0)?;
    let reader = world.add_event_reader::<Ping>("unit.reader")?;
    let nodes = bound_all(&mut world, &[(&HERALD, 1), (&BUILDER, 2)])?;
    let share = world.storage_binding()?.share();
    // The herald sends an event, the builder makes an entity; the queue of the events read
    // elsewhere, the plan stops at the herald, and the step is abandoned.
    step_of_two(&mut world, &nodes)?;
    {
        let _reading = share.event_inbox::<Ping>(reader)?;
        assert_eq!(world.plan_application().err(), Some(EcsError::Busy));
    }
    world.abandon_step();
    drop(share);
    // The next step: the builder, never reached, is taken back and makes its entity again;
    // the herald keeps its run. Only the event the plan stopped on is refused.
    let step = step_of_two(&mut world, &nodes)?;
    world.written_in(step, &ran_of_two());
    world.write_queued_now()?;
    assert_eq!(world.status()?.entities, 1);
    assert_eq!(world.status()?.deferred_refused, 1);
    // The point ended at the builder: the herald was not taken back, and never sends again.
    assert_eq!(world.event_inbox::<Ping>(reader)?.for_each(|_| {}), 0);
    Ok(())
}

#[test]
fn write_queued_now_in_a_step_leaves_the_writers_left_waiting() -> Result<(), EcsError> {
    let mut world = world(0)?;
    let reader = world.add_event_reader::<Ping>("unit.reader")?;
    let nodes = bound_all(&mut world, &[(&HERALD, 1), (&BUILDER, 2)])?;
    let share = world.storage_binding()?.share();
    let step = step_of_two(&mut world, &nodes)?;
    {
        // Stopped at the herald, inside a step that goes on.
        let _reading = share.event_inbox::<Ping>(reader)?;
        assert_eq!(world.write_queued_now().err(), Some(EcsError::Busy));
    }
    // The builder waited, never refused: the next application makes its entity.
    world.write_queued_now()?;
    world.written_in(step, &ran_of_two());
    drop(share);
    assert_eq!(world.status()?.entities, 1);
    assert_eq!(world.status()?.deferred_refused, 1);
    Ok(())
}

#[test]
fn the_world_bounds_the_room_of_its_log() -> Result<(), EcsError> {
    let mut world = world(0)?;
    let rule = log_held(&world)?;
    // A reader of the world widens the window as far as it may, the bound of the declaration:
    // the bound of the world (`ecs.log.max_bytes`) stops it, beside the room of the window of
    // the rule.
    let widest = *crate::settings::EcsLogSettings::RETAINED_TICKS_RANGE.end();
    world.require_log_window(LogReaderId("unit.widest"), widest)?;
    let wide = log_held(&world)?;
    assert!(wide > rule);
    assert!(wide <= world.rules.log_max_bytes.saturating_add(rule));
    // Past the bound: refused, the window of the reader before kept. A room that shrinks goes
    // back only at a trim, to the room computed last: another reader withdrawing computes it
    // again from the requests that stand, then a trim; the room is the same only if the request
    // before still stands.
    let mut report = t3dd_alloc::TrimReport::new();
    world.trim(t3dd_alloc::TrimScope::All, &mut report)?;
    let kept = log_held(&world)?;
    assert!(matches!(
        world.require_log_window(LogReaderId("unit.widest"), widest.saturating_add(1)),
        Err(EcsError::WindowOutOfRange {
            setting: crate::settings::EcsLogSettings::RETAINED_TICKS_NAME,
            ..
        })
    ));
    // Right after the refusal, the room has not moved.
    assert_eq!(log_held(&world)?, kept);
    world.require_log_window(LogReaderId("unit.other"), 0)?;
    world.trim(t3dd_alloc::TrimScope::All, &mut report)?;
    assert_eq!(log_held(&world)?, kept);
    assert!(kept > rule);
    Ok(())
}

#[test]
fn the_room_of_the_log_comes_back_with_its_window() -> Result<(), EcsError> {
    let mut world = world(0)?;
    let rule = log_held(&world)?;
    let reader = LogReaderId("unit.wide");
    // A reader widens the window, within the bound, then withdraws: the next trim gives the
    // room back to that of the rule.
    world.require_log_window(reader, world.log_window.saturating_mul(8))?;
    assert!(log_held(&world)? > rule);
    world.require_log_window(reader, 0)?;
    let mut report = t3dd_alloc::TrimReport::new();
    world.trim(t3dd_alloc::TrimScope::All, &mut report)?;
    assert_eq!(log_held(&world)?, rule);
    Ok(())
}

#[test]
fn the_first_steps_allocate_nothing() -> Result<(), EcsError> {
    let mut world = world(4)?;
    // Past the window of the change log, and a trim between: opening a step never allocates,
    // even the first ones, nor the boundaries between them.
    let window = world.log_window;
    let rounds = window.saturating_mul(2);
    // A row made at each boundary between two steps, its room and its record made first:
    // the segments of the boundaries are measured with those of the steps.
    let position = world
        .types()
        .key_of::<Position>()
        .ok_or(EcsError::UnknownType)?;
    let reserve = |world: &mut World| -> Result<(), EcsError> {
        world.reserve_rows(&[position], rounds, None)?;
        world.reserve_log(rounds)
    };
    // The set of the nodes that ran, made once: the steps, not the test, are measured.
    let mut ran = NodeSet::with_capacity(1);
    ran.insert(NodeRank(0));
    let steps = |world: &mut World| -> Result<u64, EcsError> {
        let mut outcome: Result<(), EcsError> = Ok(());
        let allocations = allocations_of!(|| {
            outcome = (0..rounds).try_for_each(|_| {
                world.create_now(&mut ReflectedValues(&[(
                    Position::DECL,
                    &Position { x: 1.0 },
                )]))?;
                let (step, _) = open(world)?;
                world.written_in(step, &ran);
                Ok(())
            });
        });
        outcome?;
        Ok(allocations)
    };
    reserve(&mut world)?;
    assert_eq!(steps(&mut world)?, 0);
    // A trim gives back the room of the loader, not that of the window: reserved again for
    // the rows, the steps after it allocate nothing either.
    let mut report = t3dd_alloc::TrimReport::new();
    world.trim(t3dd_alloc::TrimScope::All, &mut report)?;
    reserve(&mut world)?;
    assert_eq!(steps(&mut world)?, 0);
    Ok(())
}

/// The node of plan of a point of application binds `world`'s storage: whether it refuses,
/// and with what code.
fn plan_binds(
    world: &World,
    built_for: WorldId,
    authority: AuthorityCheck,
) -> Result<Result<(), t3dd_base::ErrorCode>, EcsError> {
    let ApplyNodes { plan, .. } = apply_nodes(
        built_for,
        world.types(),
        ApplyPoint::AfterSimulate,
        authority,
    );
    let NodeKind::Exclusive(mut task) = plan.kind else {
        return Err(EcsError::WrongType);
    };
    let mut binding = world.storage_binding()?;
    Ok(task.bind(&mut binding).map_err(|refused| refused.code))
}

/// A graph keeps the mode of authority it was built for and compares it itself where it binds
/// to the world, at its point of application (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md amendment 24 points 42 (b)
/// and 43): a graph whose every system is left out, without any node of system, is refused by
/// a world of another mode as a system is, with the same code; and by another world.
#[test]
fn a_graph_without_a_system_is_refused_by_a_world_of_another_mode() -> Result<(), EcsError> {
    let mut world = world(1)?;
    for (built_for, world_in) in [
        (AuthorityCheck::Off, AuthorityCheck::Off),
        (AuthorityCheck::Remote, AuthorityCheck::Off),
        (AuthorityCheck::Off, AuthorityCheck::Remote),
        (AuthorityCheck::Remote, AuthorityCheck::Remote),
    ] {
        world.set_authority_check(world_in)?;
        let expected = if built_for == world_in {
            Ok(())
        } else {
            Err(codes::BIND_WRONG_VALUE)
        };
        assert_eq!(
            plan_binds(&world, world.id(), built_for)?,
            expected,
            "{built_for:?} in {world_in:?}"
        );
    }
    let other = self::world(1)?;
    assert_eq!(
        plan_binds(&world, other.id(), world.authority_check())?,
        Err(codes::BIND_WRONG_VALUE)
    );
    Ok(())
}

/// Runs nothing: the run of an exclusive system written by hand.
fn idle(_world: &mut World) -> Result<(), EcsError> {
    Ok(())
}

/// A declaration of the module `unit` written by hand: exclusive or not, in a family or not,
/// in the passes of a setting or not.
const fn by_hand(
    exclusive: bool,
    family: Option<&'static str>,
    passes: Option<&'static str>,
) -> SystemDecl {
    system_by_hand(("unit.by_hand", "unit"), exclusive, family, passes)
}

static EXCLUSIVE_IN_PASSES: SystemDecl = by_hand(true, None, Some("unit.passes"));
static MEMBER_IN_PASSES: SystemDecl = by_hand(false, Some("unit_team"), Some("unit.passes"));
static KEY_REFUSED: SystemDecl = by_hand(false, None, Some("Unit Passes"));
static EXCLUSIVE_IN_FAMILY: SystemDecl = by_hand(true, Some("unit_team"), None);

#[test]
fn a_refusal_by_hand_says_the_text_of_the_derivation() -> Result<(), EcsError> {
    let world = world(0)?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    // What the derivation refuses when it compiles, a declaration written by hand is refused
    // when it is built, with the same text.
    for (decl, text) in [
        (
            &EXCLUSIVE_IN_PASSES,
            t3dd_ecs_macros::refusal_text!(passes_on_exclusive),
        ),
        (
            &MEMBER_IN_PASSES,
            t3dd_ecs_macros::refusal_text!(passes_in_family),
        ),
        (
            &KEY_REFUSED,
            t3dd_ecs_macros::refusal_text!(passes_key_invalid),
        ),
    ] {
        let refused = decl.build_for(&setup).err();
        assert!(
            matches!(refused, Some(EcsError::PassesRefused { reason, .. }) if reason == text),
            "{refused:?}"
        );
    }
    let refused = super::node::build_exclusive(&setup, &EXCLUSIVE_IN_FAMILY, idle).err();
    assert!(
        refused.as_ref().is_some_and(|refused| refused
            .to_string()
            .ends_with(t3dd_ecs_macros::refusal_text!(family_on_exclusive))),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn a_rekey_to_the_same_freeze_keeps_what_each_graph_writes() -> Result<(), EcsError> {
    let mut world = world(4)?;
    let types = world.types().clone();
    let made = ADVANCE.build_for(&SystemSetup::new(world.id(), &types, NodeRank(0)))?;
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(0), &ADVANCE, &made)?;
    world.prepare_systems(GraphSlot(0), &systems)?;
    // The freeze the world has: nothing touched, the graph prepared before kept.
    assert_eq!(
        world.rekey(&types)?,
        crate::registry::RekeyReport::default()
    );
    let task = bound_task(&mut world, made.node)?;
    // A step of the graph prepared before, not prepared again: what its node writes is seen
    // by the write summary of the step.
    let (step, version) = open(&mut world)?;
    let blocks = task.plan_at(version).blocks;
    assert!(blocks > 0);
    task.run_blocks(0, 0..blocks)?;
    assert!(close_step(&mut world, step));
    Ok(())
}
