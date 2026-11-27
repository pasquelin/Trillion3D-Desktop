//! The tests of the lot L8a of `docs/design/ecs.md` (amendment 28 point 2): a resource read
//! and written by its key, found once, gives what it gives by its type: the same values, the
//! same refusals, the same versions marked, by the world and by a share; the key of another
//! type refused; nothing allocated. The resource parameters of a system read and write by
//! the key found at their plan.

#[path = "common/machine.rs"]
mod machine;

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{
    AloneReport, EcsError, Resource, ResourceKey, ResourceRead, ResourceSet, ResourceWrite,
    SystemDecl, TestWorld, TypeRegistry, World, WorldSeed, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

/// The result of a test that may fail on an error.
type Outcome = Result<(), Box<dyn std::error::Error>>;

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

/// The clock of the game: it changes at each step, never a write of the game.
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

/// The score the world holds first.
const POINTS: u64 = 42;

/// The count of versions of a step: its nodes.
const STEP_VERSIONS: u64 = 4;

/// The nodes of the steps of the test whose writes the summary reads: none, the resources
/// written by a node that declares none being seen apart.
const DECLARED_NODES: u32 = 0;

/// The writes of each resource the steps make: one by its type, one by its key.
const WRITES: u64 = 2;

/// The versions of the step of base `base`.
fn step(base: u64) -> VersionRange {
    VersionRange {
        start: WorldVersion(base),
        end: WorldVersion(base + STEP_VERSIONS),
    }
}

/// The keys of the resources of the module `game`, found once.
struct Keys {
    score: ResourceKey,
    bonus: ResourceKey,
    clock: ResourceKey,
    seed: ResourceKey,
}

/// A world of the module `game` that holds its score and its clock, its chunks of one page,
/// and the keys of its resources.
fn world_and_keys() -> Result<(World, Keys), Box<dyn std::error::Error>> {
    let mut registry = TypeRegistry::new();
    registry.declare_resources(&GAME_RESOURCES);
    let rules = machine::rules_with_chunk(
        machine::facts(None).page_bytes,
        machine::rules().chunk_min_rows,
    );
    let mut world = World::new(&registry.freeze()?, &rules)?;
    world.insert_resource(Score { points: POINTS })?;
    world.insert_resource(Clock::default())?;
    let resources = world.types().resources();
    let keys = Keys {
        score: resources.key_of::<Score>().ok_or("score")?,
        bonus: resources.key_of::<Bonus>().ok_or("bonus")?,
        clock: resources.key_of::<Clock>().ok_or("clock")?,
        seed: resources.key_of::<WorldSeed>().ok_or("seed")?,
    };
    Ok((world, keys))
}

/// One step of base `base` whose node `base + 1` runs `write`: whether the step wrote, by its
/// write summary.
fn step_writing(
    world: &mut World,
    base: u64,
    write: impl FnOnce(&mut World) -> Result<(), EcsError>,
) -> Result<bool, EcsError> {
    world.open_step(step(base))?;
    world.enter_node(WorldVersion(base + 1))?;
    write(world)?;
    Ok(world.written_in(step(base), &NodeSet::with_capacity(DECLARED_NODES)))
}

#[test]
fn resource_by_key_matches_by_type() -> Outcome {
    let (mut world, keys) = world_and_keys()?;
    // The same values, by the world and by a share.
    assert_eq!(world.resource_at::<Score>(keys.score)?.points, POINTS);
    assert_eq!(world.resource::<Score>()?.points, POINTS);
    // A share of the storage, taken out of a step.
    let share = world.storage_binding()?.share();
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
    // A read through the share during a write answers `Busy`, by its type or by its key.
    let written = world.resource_mut_at::<Score>(keys.score)?;
    assert_eq!(share.resource_read::<Score>().err(), Some(EcsError::Busy));
    assert_eq!(
        share.resource_read_at::<Score>(keys.score).err(),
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
    drop(share);
    // The same versions marked. A borrow to write that writes nothing raises nothing.
    let before = world.resource_version(keys.score);
    drop(world.resource_mut_at::<Score>(keys.score)?);
    assert_eq!(world.resource_version(keys.score), before);
    // The clock changes at each step: never a write of the game, by its type or by its key.
    let base = world.version().0 + 1;
    assert!(!step_writing(&mut world, base, |world| {
        world.resource_mut::<Clock>()?.tick += 1;
        Ok(())
    })?);
    assert_eq!(world.resource_version(keys.clock), WorldVersion(base + 1));
    let base = world.version().0 + 1;
    assert!(!step_writing(&mut world, base, |world| {
        world.resource_mut_at::<Clock>(keys.clock)?.tick += 1;
        Ok(())
    })?);
    assert_eq!(world.resource_version(keys.clock), WorldVersion(base + 1));
    // The score is a write of the game, by its type or by its key, at the version of its node.
    let base = world.version().0 + 1;
    assert!(step_writing(&mut world, base, |world| {
        world.resource_mut::<Score>()?.points += 1;
        Ok(())
    })?);
    assert_eq!(world.resource_version(keys.score), WorldVersion(base + 1));
    let base = world.version().0 + 1;
    assert!(step_writing(&mut world, base, |world| {
        world.resource_mut_at::<Score>(keys.score)?.points += 1;
        Ok(())
    })?);
    assert_eq!(world.resource_version(keys.score), WorldVersion(base + 1));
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
    let share = world.storage_binding()?.share();
    assert_eq!(
        share.resource_read_at::<Extra>(foreign).err(),
        Some(EcsError::UnknownType)
    );
    let base = world.version().0 + 1;
    world.open_step(step(base))?;
    assert_eq!(
        share
            .resource_write_at::<Extra>(foreign, WorldVersion(base + 1))
            .err(),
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

#[test]
fn system_resource_parameters_read_by_key() -> Outcome {
    let rules = machine::rules_with_chunk(
        machine::facts(None).page_bytes,
        machine::rules().chunk_min_rows,
    );
    let mut world = TestWorld::new(&[], &[&GAME_RESOURCES], &rules)?;
    world.insert_resource(Score { points: POINTS })?;
    let key = world.types().resources().key_of::<Score>().ok_or("score")?;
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
