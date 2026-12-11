//! The tests of the lot L8a of `docs/design/ecs.md`:
//! - amendment 26 point 1: the share of the storage read by the commands, through
//!   `t3dd_command::WorldRead`, like the world; from several tasks at once, each borrow
//!   shared, none waited for, none refused; a read that meets a write answers no, without
//!   waiting;
//! - amendment 28 point 2: a resource read and written by its key, found once, gives what it
//!   gives by its type: the same values, the same refusals, the same versions marked, by the
//!   world and by a share; the key of another type and a key out of the table refused;
//!   nothing allocated; the resource parameters of a system read and write by the key found
//!   at their plan;
//! - amendment 28 point 3: the version at which a copy of the settings of the world last
//!   changed, read by one atomic load, follows the copies installed and the versions of the
//!   settings applied, and stays when nothing changes.

#[path = "common/machine.rs"]
mod machine;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

use core::any::TypeId;
use core::sync::atomic::{AtomicU64, Ordering};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Barrier;
use std::thread;

use t3dd_base::{HostKind, HostProfile, ModuleName, TrackId};
use t3dd_command::{CommandError, WorldRead, with_resource};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::test_support::step_versions;
use t3dd_ecs::{
    AloneReport, EcsError, EcsRules, Resource, ResourceKey, ResourceRead, ResourceSet,
    ResourceWrite, StorageShare, SystemDecl, TestWorld, TypeRegistry, World, WorldSeed, system,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    Address, EntryValue, FieldIndex, PublishTarget, SettingRef, SettingTarget, SettingValue,
    Settings, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsPublisher, Source, TrackName,
    VersionOut, WriteRequest,
};
use t3dd_tasks::NodeRank;

/// The result of a test that may fail on an error.
type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// A score: a resource of the game, placed in the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "game.score")]
struct Score {
    points: u64,
}

/// A resource declared and never placed: the world has none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "game.bonus")]
struct Bonus {
    points: u64,
}

/// The clock of the game, placed in the world: it changes at each step, never a write of the
/// game.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "game.clock")]
#[resource(changes_every_step)]
struct Clock {
    tick: u64,
}

/// The resources of the module `game`.
static GAME_RESOURCES: ResourceSet = ResourceSet {
    module: "game",
    resources: &[Score::DECL, Bonus::DECL, Clock::DECL],
    events: &[],
};

/// A resource of another module, declared by a world with more resources only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "more.extra")]
struct Extra {
    count: u64,
}

/// The resources of the module `more`.
static MORE_RESOURCES: ResourceSet = ResourceSet {
    module: "more",
    resources: &[Extra::DECL],
    events: &[],
};

/// A type no module declared as a resource.
struct Undeclared;

/// The score the world holds first.
const POINTS: u64 = 42;

/// The tasks that read the same resource at once.
const READERS: usize = 2;

/// The count of versions of a step: its nodes.
const STEP_VERSIONS: u64 = 4;

/// The nodes of the steps of the tests whose writes the summary reads: none, the resources
/// written by a node that declares none being seen apart.
const DECLARED_NODES: u32 = 0;

/// The rules of the worlds of the tests: chunks of one page.
fn rules() -> EcsRules {
    machine::rules_with_chunk(
        machine::facts(None).page_bytes,
        machine::rules().chunk_min_rows,
    )
}

/// A world of the module `game` that holds its score and its clock.
fn game_world() -> Outcome<World> {
    let mut registry = TypeRegistry::new();
    registry.declare_resources(&GAME_RESOURCES);
    let mut world = World::new(&registry.freeze()?, &rules())?;
    world.insert_resource(Score { points: POINTS })?;
    world.insert_resource(Clock::default())?;
    Ok(world)
}

/// `game_world`, and a share of its storage.
fn world_and_share() -> Outcome<(World, StorageShare)> {
    let world = game_world()?;
    let share = world.storage_binding()?.share();
    Ok((world, share))
}

/// The versions of the step of base `base`.
fn step(base: u64) -> VersionRange {
    step_versions(base, STEP_VERSIONS)
}

/// Opens the step that follows the version of `world` and enters its first node: its
/// version.
fn enter_next_step(world: &mut World) -> Outcome<WorldVersion> {
    let base = world.version().next().0;
    world.open_step(step(base), crate::track::next(world))?;
    world.enter_node(WorldVersion(base + 1))?;
    Ok(world.version())
}

/// Closes the step open in `world` with no node counted as run: whether it wrote, by its write
/// summary.
fn close_step_unrun(world: &mut World) -> Outcome<bool> {
    let open = world.step().ok_or("no step open")?;
    Ok(world.written_in(open, &NodeSet::with_capacity(DECLARED_NODES)))
}

/// One step whose first node runs `write`: whether the step wrote, and the version of that
/// node.
fn step_writing(
    world: &mut World,
    write: impl FnOnce(&mut World) -> Result<(), EcsError>,
) -> Outcome<(bool, WorldVersion)> {
    let at = enter_next_step(world)?;
    write(world)?;
    Ok((close_step_unrun(world)?, at))
}

// The share read by the commands (amendment 26 point 1).

/// The score read through `reader`, a world or a share, seen by the commands.
fn score(reader: &dyn WorldRead) -> Result<u64, CommandError> {
    with_resource::<Score, _>(reader, |score| score.points)
}

/// Whether `reader` holds a resource of the type `T`.
fn holds<T: 'static>(reader: &dyn WorldRead) -> bool {
    reader.with_resource(TypeId::of::<T>(), &mut |_| {})
}

#[test]
fn share_reads_a_resource_like_the_world() -> Outcome {
    let (mut world, share) = world_and_share()?;
    // The same value, read by the world and by its share.
    assert_eq!(score(&world)?, POINTS);
    assert_eq!(score(&share)?, POINTS);
    // A resource declared and not placed, a type not declared: none, for both.
    for reader in [&world as &dyn WorldRead, &share] {
        assert!(holds::<Score>(reader));
        assert!(!holds::<Bonus>(reader));
        assert!(!holds::<Undeclared>(reader));
    }
    // The concrete view is the share itself, as the world is the world.
    let seen = (&share as &dyn WorldRead)
        .as_any()
        .downcast_ref::<StorageShare>()
        .ok_or("the share is not its own view")?;
    assert_eq!(seen.world(), world.id());
    assert!(
        (&world as &dyn WorldRead)
            .as_any()
            .downcast_ref::<World>()
            .is_some()
    );
    // A read through the share allocates nothing, and gives its borrow back: the world
    // writes the resource right after.
    let reader: &dyn WorldRead = &share;
    let mut points = 0;
    let allocations = allocation_counter::measure(|| {
        reader.with_resource(TypeId::of::<Score>(), &mut |value| {
            if let Some(score) = value.downcast_ref::<Score>() {
                points = score.points;
            }
        });
    })
    .count_total;
    assert_eq!(points, POINTS);
    assert_eq!(allocations, 0);
    world.resource_mut::<Score>()?.points += 1;
    assert_eq!(score(&world)?, POINTS + 1);
    Ok(())
}

#[test]
fn share_read_during_a_write_answers_no() -> Outcome {
    let (mut world, share) = world_and_share()?;
    // While the world writes the score, a read through the share answers no at once, without
    // calling its closure.
    let written = world.resource_mut::<Score>()?;
    let mut called = false;
    let held = (&share as &dyn WorldRead).with_resource(TypeId::of::<Score>(), &mut |_| {
        called = true;
    });
    assert!(!held, "a read went through a write");
    assert!(!called);
    // The write given back, the same read goes through.
    drop(written);
    assert_eq!(score(&share)?, POINTS);
    Ok(())
}

#[test]
fn share_reads_from_several_tasks_at_once() -> Outcome {
    let (_world, share) = world_and_share()?;
    let reader: &dyn WorldRead = &share;
    // Every task meets the others while it holds the resource: they all hold it at once. A
    // task whose closure did not run (refused, panicked, or skipped) meets them after its
    // call, so that each meets them once and none waits forever.
    let inside = Barrier::new(READERS);
    let outcomes = thread::scope(|scope| {
        let tasks: Vec<_> = (0..READERS)
            .map(|_| {
                scope.spawn(|| {
                    let mut seen = None;
                    let mut entered = false;
                    let held = catch_unwind(AssertUnwindSafe(|| {
                        reader.with_resource(TypeId::of::<Score>(), &mut |value| {
                            inside.wait();
                            entered = true;
                            seen = value.downcast_ref::<Score>().map(|score| score.points);
                        })
                    }));
                    if !entered {
                        inside.wait();
                    }
                    let held = held.unwrap_or_else(|panic| resume_unwind(panic));
                    (held, entered, seen)
                })
            })
            .collect();
        tasks
            .into_iter()
            .map(|task| task.join().map_err(|_| "a reading task failed"))
            .collect::<Result<Vec<_>, _>>()
    })?;
    for (held, entered, seen) in outcomes {
        assert!(held, "a read was refused");
        assert!(entered, "a read answered yes without reading");
        assert_eq!(seen, Some(POINTS));
    }
    Ok(())
}

// The resources by their key (amendment 28 point 2).

/// The keys of the resources of the module `game`, found once.
struct Keys {
    score: ResourceKey,
    bonus: ResourceKey,
    clock: ResourceKey,
    seed: ResourceKey,
}

/// The keys of the resources of `world`.
fn keys_of(world: &World) -> Outcome<Keys> {
    let resources = world.types().resources();
    Ok(Keys {
        score: resources.key_of::<Score>().ok_or("score")?,
        bonus: resources.key_of::<Bonus>().ok_or("bonus")?,
        clock: resources.key_of::<Clock>().ok_or("clock")?,
        seed: resources.key_of::<WorldSeed>().ok_or("seed")?,
    })
}

/// The writes of each resource the steps make: one by its type, one by its key.
const WRITES: u64 = 2;

#[test]
fn resource_by_key_matches_by_type() -> Outcome {
    let (mut world, share) = world_and_share()?;
    let keys = keys_of(&world)?;
    // The same values, by the world and by a share.
    assert_eq!(world.resource_at::<Score>(keys.score)?.points, POINTS);
    assert_eq!(world.resource::<Score>()?.points, POINTS);
    assert_eq!(share.resource_read_at::<Score>(keys.score)?.points, POINTS);
    assert_eq!(share.resource_read::<Score>()?.points, POINTS);
    // The same refusal for a resource the world does not hold now.
    assert_eq!(world.resource::<Bonus>().err(), Some(EcsError::NoComponent));
    assert_eq!(
        world.resource_at::<Bonus>(keys.bonus).err(),
        Some(EcsError::NoComponent)
    );
    assert_eq!(
        share.resource_read_at::<Bonus>(keys.bonus).err(),
        Some(EcsError::NoComponent)
    );
    assert_eq!(
        world.resource_mut_at::<Bonus>(keys.bonus).err(),
        Some(EcsError::NoComponent)
    );
    // The key of another type: refused, whether that resource is held or not.
    assert_eq!(
        world.resource_at::<Score>(keys.bonus).err(),
        Some(EcsError::WrongType)
    );
    assert_eq!(
        world.resource_at::<Bonus>(keys.score).err(),
        Some(EcsError::WrongType)
    );
    assert_eq!(
        share.resource_read_at::<Bonus>(keys.score).err(),
        Some(EcsError::WrongType)
    );
    assert_eq!(
        world.resource_mut_at::<Score>(keys.clock).err(),
        Some(EcsError::WrongType)
    );
    // The seed is written by the world only, by its type or by its key.
    assert_eq!(
        world.resource_mut::<WorldSeed>().err(),
        Some(EcsError::WrongType)
    );
    assert_eq!(
        world.resource_mut_at::<WorldSeed>(keys.seed).err(),
        Some(EcsError::WrongType)
    );
    // A read through the share during a write answers `Busy`, by its type or by its key,
    // and so does the key of another type: the borrow is refused before the type is checked.
    let written = world.resource_mut_at::<Score>(keys.score)?;
    assert_eq!(share.resource_read::<Score>().err(), Some(EcsError::Busy));
    assert_eq!(
        share.resource_read_at::<Score>(keys.score).err(),
        Some(EcsError::Busy)
    );
    assert_eq!(
        share.resource_read_at::<Bonus>(keys.score).err(),
        Some(EcsError::Busy)
    );
    drop(written);
    // A read by its key allocates nothing, by the world or by the share.
    let mut read = Ok(0);
    let allocations = allocation_counter::measure(|| {
        read = world
            .resource_at::<Score>(keys.score)
            .and_then(|world_score| {
                let share_score = share.resource_read_at::<Score>(keys.score)?;
                Ok(world_score.points + share_score.points)
            });
    })
    .count_total;
    assert_eq!(read?, POINTS + POINTS);
    assert_eq!(allocations, 0);
    // The same versions marked. A borrow to write that writes nothing raises nothing.
    let before = world.resource_version(keys.score);
    drop(world.resource_mut_at::<Score>(keys.score)?);
    assert_eq!(world.resource_version(keys.score), before);
    // The clock changes at each step: never a write of the game, by its type or by its key.
    let (wrote, at) = step_writing(&mut world, |world| {
        world.resource_mut::<Clock>()?.tick += 1;
        Ok(())
    })?;
    assert!(!wrote);
    assert_eq!(world.resource_version(keys.clock), at);
    let (wrote, at) = step_writing(&mut world, |world| {
        world.resource_mut_at::<Clock>(keys.clock)?.tick += 1;
        Ok(())
    })?;
    assert!(!wrote);
    assert_eq!(world.resource_version(keys.clock), at);
    // The score is a write of the game, by its type or by its key, at the version of its node.
    let (wrote, at) = step_writing(&mut world, |world| {
        world.resource_mut::<Score>()?.points += 1;
        Ok(())
    })?;
    assert!(wrote);
    assert_eq!(world.resource_version(keys.score), at);
    let (wrote, at) = step_writing(&mut world, |world| {
        world.resource_mut_at::<Score>(keys.score)?.points += 1;
        Ok(())
    })?;
    assert!(wrote);
    assert_eq!(world.resource_version(keys.score), at);
    assert_eq!(
        world.resource_at::<Score>(keys.score)?.points,
        POINTS + WRITES
    );
    assert_eq!(world.resource::<Clock>()?.tick, WRITES);
    // A key out of the table, from a world that declares more resources: refused as a type
    // unknown, never a panic, by every function by key.
    let mut registry = TypeRegistry::new();
    registry.declare_resources(&GAME_RESOURCES);
    registry.declare_resources(&MORE_RESOURCES);
    let foreign = registry
        .freeze()?
        .resources()
        .key_of::<Extra>()
        .ok_or("extra")?;
    assert!(world.types().resources().decl(foreign).is_none());
    assert_eq!(
        world.resource_at::<Extra>(foreign).err(),
        Some(EcsError::UnknownType)
    );
    assert_eq!(
        world.resource_mut_at::<Extra>(foreign).err(),
        Some(EcsError::UnknownType)
    );
    assert_eq!(
        share.resource_read_at::<Extra>(foreign).err(),
        Some(EcsError::UnknownType)
    );
    let at = enter_next_step(&mut world)?;
    assert_eq!(
        share.resource_write_at::<Extra>(foreign, at).err(),
        Some(EcsError::UnknownType)
    );
    Ok(())
}

/// The points the system `read_score` read last.
static POINTS_READ: AtomicU64 = AtomicU64::new(0);

/// Reads the score by its parameter, and keeps what it read.
#[system(module = "game", always)]
fn read_score(score: ResourceRead<'_, Score>) -> Result<(), EcsError> {
    POINTS_READ.store(score.points, Ordering::Release);
    Ok(())
}

/// Adds a point to the score by its parameter.
#[system(module = "game", always)]
fn add_point(mut score: ResourceWrite<'_, Score>) -> Result<(), EcsError> {
    score.points += 1;
    Ok(())
}

/// Does nothing: what a run alone costs by itself, its parameters apart.
#[system(module = "game", always)]
fn idle() -> Result<(), EcsError> {
    Ok(())
}

/// The runs of each system before the one measured: the first builds and binds its node.
const WARM_RUNS: u64 = 2;

/// The allocations of a run of `system`, kept by `world` at `rank`, and what it reported.
fn measured_run(
    world: &mut TestWorld,
    system: &'static SystemDecl,
    rank: NodeRank,
) -> Result<(u64, AloneReport), EcsError> {
    let mut report = Err(EcsError::NodeNotBound);
    let allocations =
        allocation_counter::measure(|| report = world.run_alone_at(system, rank)).count_total;
    Ok((allocations, report?))
}

/// What the resource parameters of a system give when they read and write by the key found
/// at their plan: the same values, the version of the node of the writer, and no allocation
/// beyond what a run alone makes by itself. A read by the type would give the same, without
/// allocating either: that the parameters read by their key is not seen here, only in the
/// code of their fetch (`src/stage/need.rs`).
#[test]
fn system_resource_parameters_read_by_key() -> Outcome {
    let mut world = TestWorld::new(&[], &[&GAME_RESOURCES], &rules())?;
    world.insert_resource(Score { points: POINTS })?;
    let key = keys_of(&world)?.score;
    // Kept at the ranks 0, 1 and 2, in this order; each run reads what the one before wrote.
    let mut expected = POINTS;
    for _ in 0..WARM_RUNS {
        world.run(&READ_SCORE)?;
        assert_eq!(POINTS_READ.load(Ordering::Acquire), expected);
        world.run(&ADD_POINT)?;
        expected += 1;
        world.run(&IDLE)?;
    }
    let [reader, writer, nothing] = [0, 1, 2].map(NodeRank);
    // The writer: the value written, read by its type too, at the version of its node.
    let (write_allocations, written) = measured_run(&mut world, &ADD_POINT, writer)?;
    expected += 1;
    assert_eq!(world.resource::<Score>()?.points, expected);
    assert_eq!(world.resource_version(key), written.version);
    // The reader: the value the writer wrote.
    let (read_allocations, _) = measured_run(&mut world, &READ_SCORE, reader)?;
    assert_eq!(POINTS_READ.load(Ordering::Acquire), expected);
    // The parameters add no allocation to what a run alone makes by itself.
    let (idle_allocations, _) = measured_run(&mut world, &IDLE, nothing)?;
    assert_eq!(write_allocations, idle_allocations);
    assert_eq!(read_allocations, idle_allocations);
    Ok(())
}

// The version of the settings of the world (amendment 28 point 3).

/// The settings of the module `game`, changed by the test.
#[derive(Clone, Debug, PartialEq, Settings, t3dd_reflect::Reflect)]
#[reflect(name = "game.settings", version = 1, default)]
#[settings(domain = "game", group = none)]
struct GameSettings {
    /// A count of lanes.
    #[reflect(range(1..=8), unit = "count(lanes)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a value of a test",
              scope = track, sources = "project, session", writer = player)]
    lanes: u8,
}

/// Other settings of the module `game`, never changed by the test.
#[derive(Clone, Debug, PartialEq, Settings, t3dd_reflect::Reflect)]
#[reflect(name = "game.view_settings", version = 1, default)]
#[settings(domain = "game", group = none)]
struct ViewSettings {
    /// A width.
    #[reflect(range(1..=8), unit = "count(columns)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a value of a test",
              scope = track, sources = "project, session", writer = player)]
    width: u8,
}

/// The count of lanes the test writes.
const LANES: u64 = 6;

#[test]
fn settings_changed_at_follows_applied_and_installed_copies() -> Outcome {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.add_set(ModuleName("game"), GameSettings::DECL)?;
    builder.add_set(ModuleName("game"), ViewSettings::DECL)?;
    let (mut registry, _) = builder.freeze()?;
    let track = TrackId::from_raw(0);
    let mut world = game_world()?;
    let born = world.settings_changed_at();
    // The copies installed after a step: their version is the version of the boundary.
    enter_next_step(&mut world)?;
    close_step_unrun(&mut world)?;
    let installed = world.version();
    assert!(installed > born);
    world.install_settings(registry.track_born(track, None, None))?;
    assert_eq!(world.settings_changed_at(), installed);
    // A version of the settings applied at a node: the version of that node, for every set
    // together, while the copy of the set unchanged keeps its version.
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
            value: EntryValue::Value(SettingValue::Unsigned(LANES)),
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
    let applied = enter_next_step(&mut world)?;
    world.apply_delta(&mut delta);
    assert_eq!(world.settings_changed_at(), applied);
    assert_eq!(world.settings_version(GameSettings::DECL)?, Some(applied));
    assert_eq!(world.settings_version(ViewSettings::DECL)?, Some(installed));
    close_step_unrun(&mut world)?;
    // A step that changes no copy: the version stays.
    enter_next_step(&mut world)?;
    close_step_unrun(&mut world)?;
    assert!(world.version() > applied);
    assert_eq!(world.settings_changed_at(), applied);
    Ok(())
}
