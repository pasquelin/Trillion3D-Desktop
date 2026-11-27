//! The tests of the lot L8a of `docs/design/ecs.md` (amendment 28 point 2): a resource read
//! and written by its key, found once, gives what it gives by its type: the same values, the
//! same refusals, the same versions marked, by the world and by a share; the key of another
//! type refused; nothing allocated.

#[path = "common/machine.rs"]
mod machine;

use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{
    EcsError, Resource, ResourceKey, ResourceSet, StorageShare, TypeRegistry, World, WorldSeed,
};
use t3dd_reflect::Reflect;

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

/// A share of the storage of `world`, taken out of a step.
fn share_of(world: &World) -> Result<StorageShare, EcsError> {
    Ok(world.storage_binding()?.share())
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
    let share = share_of(&world)?;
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
    {
        let written = world.resource_mut_at::<Score>(keys.score)?;
        assert_eq!(share.resource_read::<Score>().err(), Some(EcsError::Busy));
        assert_eq!(
            share.resource_read_at::<Score>(keys.score).err(),
            Some(EcsError::Busy)
        );
        drop(written);
    }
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
    Ok(())
}
