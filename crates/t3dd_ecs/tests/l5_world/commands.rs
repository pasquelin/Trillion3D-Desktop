//! The commands systems send (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8): ranged in the lanes with the key of
//! order of the deferred changes, run on the world at node 1 of the next step
//! (`World::drain_sent_commands`) in that order, without serialization and without allocation.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;

use t3dd_base::{HostSet, IdSource, KnownModule, ModuleName, SessionSeed};
use t3dd_command::test_support::CountingSink;
use t3dd_command::{Registry, command_args};
use t3dd_ecs::{EcsError, FrozenTypes, SystemId, World, WriterId};
use t3dd_tasks::NodeRank;

use crate::apply::one_round;
use crate::support::{Bundle, Score, world};

/// The digit a system adds to the score.
#[command_args]
#[reflect(name = "game.digit_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DigitArgs {
    /// The digit.
    #[reflect(range(0..=9))]
    pub digit: u32,
}

/// The commands of the module `game`.
#[t3dd_command::command_set(module = "game")]
pub mod game {
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx, with_resource_mut};
    use t3dd_ecs::{EcsError, RekeyRefusal, SystemId, World};
    use t3dd_tasks::NodeRank;

    use super::DigitArgs;
    use crate::support::Score;

    /// Append a digit to the score: the order of the calls is read in its value.
    #[command(name = "game.digit.add", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"digit": 1}"#))]
    pub fn add_digit(args: DigitArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        with_resource_mut::<Score, _>(ctx.world(), |score| {
            score.points = score.points * 10 + u64::from(args.digit);
        })?;
        Ok(NoResult::default())
    }

    /// What `game.digit.add` would change.
    #[plan]
    pub fn add_digit_plan(_args: &DigitArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Panic: a fault in the code of a project.
    #[command(name = "game.fault.run", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"digit": 0}"#))]
    pub fn run_fault(_args: DigitArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        panic!("a command sent by a system of the test panics");
    }

    /// What `game.fault.run` would change.
    #[plan]
    pub fn run_fault_plan(_args: &DigitArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Register a writer for the system of rank `digit` on the concrete world.
    ///
    /// The score says whether the world refused it as busy (1) or not (2).
    #[command(name = "game.writer.add", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"digit": 9}"#))]
    pub fn add_writer(args: DigitArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        let added = ctx
            .world()
            .as_any_mut()
            .downcast_mut::<World>()
            .map(|world| world.add_writer(SystemId(NodeRank(args.digit))));
        let refused = matches!(added, Some(Err(EcsError::Busy)));
        with_resource_mut::<Score, _>(ctx.world(), |score| {
            score.points = if refused { 1 } else { 2 };
        })?;
        Ok(NoResult::default())
    }

    /// Ask the concrete world for the new keys the test set aside.
    ///
    /// The score says whether the world refused them for a change that waits (1) or not (2).
    #[command(name = "game.keys.reload", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"digit": 0}"#))]
    pub fn reload_keys(_args: DigitArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        let types = super::NEW_KEYS.locked().take();
        let asked = ctx
            .world()
            .as_any_mut()
            .downcast_mut::<World>()
            .zip(types)
            .map(|(world, types)| world.rekey(&types));
        let refused = matches!(
            asked,
            Some(Err(EcsError::RekeyRefused {
                ty: None,
                reason: RekeyRefusal::DeferredPending,
            }))
        );
        with_resource_mut::<Score, _>(ctx.world(), |score| {
            score.points = if refused { 1 } else { 2 };
        })?;
        Ok(NoResult::default())
    }

    /// What `game.keys.reload` would change.
    #[plan]
    pub fn reload_keys_plan(
        _args: &DigitArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Abandon the step open on the concrete world.
    #[command(name = "game.step.stop", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"digit": 0}"#))]
    pub fn stop_step(_args: DigitArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        if let Some(world) = ctx.world().as_any_mut().downcast_mut::<World>() {
            world.abandon_step();
        }
        Ok(NoResult::default())
    }

    /// What `game.step.stop` would change.
    #[plan]
    pub fn stop_step_plan(_args: &DigitArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// What `game.writer.add` would change.
    #[plan]
    pub fn add_writer_plan(_args: &DigitArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The new keys the command `game.keys.reload` asks the world for.
static NEW_KEYS: Mutex<Option<FrozenTypes>> = Mutex::new(None);

/// The modules the registry knows.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("game"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// A registry of the foundation and of the module `game`.
fn registry() -> Result<Registry, String> {
    t3dd_command::test_support::test_registry_after(
        DIRECTORY,
        &[&t3dd_command::CORE_SET, &game::SET],
        None,
    )
}

/// A sink of `registry`.
fn sink(registry: &Registry) -> Outcome<CountingSink<'_>> {
    Ok(CountingSink::new(
        registry,
        IdSource::new(SessionSeed(0xa1), 0)?,
    ))
}

/// A world with its score and two writers, of the systems of ranks 3 and 5, on two lanes.
fn scored() -> Result<(World, [WriterId; 2]), EcsError> {
    let mut world = world(4096)?;
    world.insert_resource(Score::default())?;
    world.set_lanes(2)?;
    // Added out of the order of their ranks: the order is the ranks'.
    let second = world.add_writer(SystemId(NodeRank(5)))?;
    let first = world.add_writer(SystemId(NodeRank(3)))?;
    Ok((world, [first, second]))
}

/// The digits sent: the system of rank 5 sends 7 then 8 in its block 0; the system of rank 3
/// sends 4 in its block 1 (lane 0, written first), then 1 and 2 in its block 0 (lane 1),
/// rows written backwards.
fn send_digits(world: &mut World, writers: [WriterId; 2]) -> Result<(), EcsError> {
    world.begin_writes(writers[1], 1)?;
    world.write_deferred(writers[1], 0, 0, &mut |deferred| {
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 7 });
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 8 });
    })?;
    world.begin_writes(writers[0], 2)?;
    world.write_deferred(writers[0], 0, 1, &mut |deferred| {
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 4 });
    })?;
    world.write_deferred(writers[0], 1, 0, &mut |deferred| {
        assert_eq!(deferred.at_row(9), Ok(()));
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 2 });
        assert_eq!(deferred.at_row(3), Ok(()));
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 1 });
    })
}

#[test]
fn commands_of_a_round_not_applied_keep_key_order() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    let (mut world, writers) = scored()?;
    send_digits(&mut world, writers)?;
    // Drained before any point of application: the block written backwards plays in the order of
    // its rows all the same.
    world.drain_sent_commands(&mut sink)?;
    assert_eq!(world.resource::<Score>()?.points, 12_478);
    Ok(())
}

#[test]
fn sent_commands_keep_key_order() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    let (mut world, writers) = scored()?;
    assert!(!world.sent_commands_pending(), "nothing sent yet");
    send_digits(&mut world, writers)?;
    world.write_queued_now()?;
    assert!(world.sent_commands_pending());
    // Applied, the commands wait for the boundary: the writers cannot start another round.
    assert_eq!(world.resource::<Score>()?.points, 0);
    assert_eq!(world.begin_writes(writers[0], 1), Err(EcsError::Busy));
    assert!(world.drain_sent_commands(&mut sink)?, "it ran them");
    // System 3: block 0, rows 3 then 9; block 1. Then system 5.
    assert_eq!(world.resource::<Score>()?.points, 12_478);
    assert_eq!(
        (sink.done, sink.unchanged, sink.failed, sink.pending),
        (5, 0, 0, 0)
    );
    assert!(!world.sent_commands_pending(), "run, none waits");
    // Run once.
    assert!(!world.drain_sent_commands(&mut sink)?, "none left to run");
    assert_eq!(world.resource::<Score>()?.points, 12_478);
    // The writers start again.
    world.begin_writes(writers[0], 1)?;
    Ok(())
}

#[test]
fn drain_sent_commands_allocates_nothing() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    let (mut world, writers) = scored()?;
    let round = |world: &mut World| -> Result<(), EcsError> {
        world.resource_mut::<Score>()?.points = 0;
        send_digits(world, writers)?;
        world.write_queued_now()?;
        Ok(())
    };
    for _ in 0..20 {
        round(&mut world)?;
        world.drain_sent_commands(&mut sink)?;
    }
    round(&mut world)?;
    let mut outcome = Ok(false);
    let allocations = allocations_of!(|| {
        outcome = world.drain_sent_commands(&mut sink);
    });
    outcome?;
    assert_eq!(allocations, 0);
    assert_eq!(world.resource::<Score>()?.points, 12_478);
    Ok(())
}

#[test]
fn a_sent_command_that_panics_leaves_the_writers_to_the_world() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    let (mut world, writers) = scored()?;
    // The system of rank 3 sends 1, a command that panics, then 2; the system of rank 5 sends 7.
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 1 });
        deferred.send::<game::RunFaultCommand>(DigitArgs { digit: 0 });
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 2 });
    })?;
    one_round(&mut world, writers[1], &mut |deferred| {
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 7 });
    })?;
    let caught = catch_unwind(AssertUnwindSafe(|| world.drain_sent_commands(&mut sink)));
    assert!(caught.is_err(), "the panic reaches the caller");
    // What ran before the panic stays; what was sent after it is dropped, and nothing runs
    // twice.
    assert_eq!(world.resource::<Score>()?.points, 1);
    assert!(!world.sent_commands_pending());
    assert!(!world.drain_sent_commands(&mut sink)?);
    assert_eq!(world.resource::<Score>()?.points, 1);
    // The world serves on: both systems open a round, one writes a change and sends a command,
    // the point applies the change, the next boundary runs the command.
    for writer in writers {
        world.begin_writes(writer, 1)?;
    }
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(5.0));
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 3 });
    })?;
    assert_eq!(world.write_queued_now()?.created, 1);
    assert!(world.drain_sent_commands(&mut sink)?);
    assert_eq!(world.resource::<Score>()?.points, 13);
    Ok(())
}

#[test]
fn a_sent_command_cannot_change_the_writers_while_they_drain() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    let (mut world, writers) = scored()?;
    one_round(&mut world, writers[0], &mut |deferred| {
        deferred.send::<game::AddWriterCommand>(DigitArgs { digit: 9 });
    })?;
    assert!(world.drain_sent_commands(&mut sink)?);
    // Refused as busy, never written into a table the drain would then replace.
    assert_eq!(world.resource::<Score>()?.points, 1);
    // The writers of before are still the world's, and the writer refused is registered once
    // the drain is over.
    for writer in writers {
        world.begin_writes(writer, 1)?;
    }
    world.add_writer(SystemId(NodeRank(9)))?;
    Ok(())
}

#[test]
fn a_sent_command_is_refused_new_keys_for_the_changes_that_wait() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    let (mut world, writers) = scored()?;
    *NEW_KEYS.locked() = Some(crate::support::types()?);
    one_round(&mut world, writers[0], &mut |deferred| {
        deferred.send::<game::ReloadKeysCommand>(DigitArgs { digit: 0 });
    })?;
    assert!(world.drain_sent_commands(&mut sink)?);
    // The reason is the round being drained, never a share of the storage nobody holds.
    assert_eq!(world.resource::<Score>()?.points, 1);
    // The drain over, the same keys are taken.
    world.rekey(&crate::support::types()?)?;
    Ok(())
}

#[test]
fn a_step_abandoned_by_a_sent_command_drops_all_that_waits() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    let (mut world, writers) = scored()?;
    // The system of rank 3 sends 1, the abandon, then 2; that of rank 5 sends 7, and leaves a
    // creation that no point of application has read yet.
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 1 });
        deferred.send::<game::StopStepCommand>(DigitArgs { digit: 0 });
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 2 });
    })?;
    world.begin_writes(writers[1], 1)?;
    world.write_deferred(writers[1], 0, 0, &mut |deferred| {
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 7 });
        deferred.create(&mut Bundle::at(1.0));
    })?;
    let step = t3dd_ecs::test_support::step_versions(world.version().0 + 1, 4);
    world.open_step(step, crate::track::next(&world))?;
    assert!(world.drain_sent_commands(&mut sink)?);
    // The abandon is the last command run, as out of a drain: no command, no change is left, and
    // every writer is at rest.
    assert_eq!(world.resource::<Score>()?.points, 1);
    assert!(!world.sent_commands_pending());
    for &writer in &writers {
        world.begin_writes(writer, 1)?;
    }
    assert_eq!(world.write_queued_now()?.created, 0);
    // The next drain is a drain as any other.
    send_digits(&mut world, writers)?;
    assert!(world.drain_sent_commands(&mut sink)?);
    assert_eq!(world.resource::<Score>()?.points, 112_478);
    Ok(())
}

/// An application a call left unfinished, ended by the boundary or by the step abandoned, is no
/// part of the report of that call.
#[test]
fn an_application_ended_elsewhere_is_no_part_of_the_last_report() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    for abandoned in [false, true] {
        let (mut world, writers) = scored()?;
        world.create_now(&mut Bundle::at(0.0))?;
        let share = world.storage_binding()?.share();
        let position = crate::support::type_key::<crate::support::Position>(&world)?;
        if abandoned {
            let step = t3dd_ecs::test_support::step_versions(world.version().0 + 1, 4);
            world.open_step(step, crate::track::next(&world))?;
        }
        world.begin_writes(writers[0], 1)?;
        world.write_deferred(writers[0], 0, 0, &mut |deferred| {
            deferred.create(&mut Bundle::at(1.0));
            deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 1 });
        })?;
        {
            let _reading = share.read_store(position)?;
            assert_eq!(world.write_queued_now().err(), Some(EcsError::Busy));
        }
        if abandoned {
            world.abandon_step();
        } else {
            assert!(world.drain_sent_commands(&mut sink)?);
        }
        assert_eq!(world.status()?.entities, 2, "the application ended");
        assert_eq!(world.last_apply_report().created, 0, "{abandoned}");
    }
    Ok(())
}

#[test]
fn a_trim_counts_only_what_it_gives_back_of_the_lanes() -> Outcome {
    let registry = registry()?;
    let mut sink = sink(&registry)?;
    let (mut world, writers) = scored()?;
    send_digits(&mut world, writers)?;
    world.write_queued_now()?;
    world.drain_sent_commands(&mut sink)?;
    let trim = |world: &mut World| -> Result<u64, EcsError> {
        let mut report = t3dd_alloc::TrimReport::new();
        world.trim(t3dd_alloc::TrimScope::Buffers, &mut report)?;
        Ok(report.total_bytes())
    };
    assert!(trim(&mut world)? > 0);
    // Nothing more to give back: the list of the queues of commands, kept, is not counted
    // as given back again.
    assert_eq!(trim(&mut world)?, 0);
    Ok(())
}
