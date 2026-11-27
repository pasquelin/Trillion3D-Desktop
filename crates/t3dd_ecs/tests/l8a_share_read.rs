//! The tests of the lot L8a of `docs/design/ecs.md` (amendment 26 point 1): the share of the
//! storage read by the commands, through `t3dd_command::WorldRead`, like the world; from
//! several tasks at once, each borrow shared, none waited for, none refused; a read that meets
//! a write answers no, without waiting.

#[path = "common/machine.rs"]
mod machine;

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Barrier;
use std::thread;

use t3dd_command::{CommandError, WorldRead, with_resource};
use t3dd_ecs::{EcsError, Resource, ResourceSet, StorageShare, TypeRegistry, World};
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

/// A type no module declared as a resource.
struct Undeclared;

/// The resources of the module `game`.
static GAME_RESOURCES: ResourceSet = ResourceSet {
    module: "game",
    resources: &[Score::DECL, Bonus::DECL],
    events: &[],
};

/// The score the world holds.
const POINTS: u64 = 42;

/// The tasks that read the same resource at once.
const READERS: usize = 2;

/// A world of the module `game` that holds its score, its chunks of one page, and a share of
/// its storage.
fn world_and_share() -> Result<(World, StorageShare), EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare_resources(&GAME_RESOURCES);
    let rules = machine::rules_with_chunk(
        machine::facts(None).page_bytes,
        machine::rules().chunk_min_rows,
    );
    let mut world = World::new(&registry.freeze()?, &rules)?;
    world.insert_resource(Score { points: POINTS })?;
    let share = world.storage_binding()?.share();
    Ok((world, share))
}

/// The score read through `reader`, a world or a share, seen by the commands.
fn score(reader: &dyn WorldRead) -> Result<u64, CommandError> {
    with_resource::<Score, _>(reader, |score| score.points)
}

/// Whether `reader` holds a resource of the type `T`.
fn holds<T: 'static>(reader: &dyn WorldRead) -> bool {
    reader.with_resource(core::any::TypeId::of::<T>(), &mut |_| {})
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
        reader.with_resource(core::any::TypeId::of::<Score>(), &mut |value| {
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
    let held = (&share as &dyn WorldRead)
        .with_resource(core::any::TypeId::of::<Score>(), &mut |_| called = true);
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
                        reader.with_resource(core::any::TypeId::of::<Score>(), &mut |value| {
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
