//! The commands systems send (docs/design/ecs.md §3.8): ranged in the lanes with the key of
//! order of the deferred changes, run on the world at node 1 of the next step
//! (`World::drain_sent_commands`) in that order, without serialization and without allocation.

use std::panic::AssertUnwindSafe;

use t3dd_base::{
    HostKind, HostProfile, HostSet, IdSource, KnownModule, ModuleName, SessionSeed, TickIndex,
    TrackId,
};
use t3dd_command::{
    Capabilities, CommandId, CommandSettingsValues, HostFacts, NoDocuments, Registry,
    RegistryBuilder, SentCommandSink, ShippedOutput, Status, StepSink, command_args,
};
use t3dd_ecs::{EcsError, SystemId, World, WriterId};
use t3dd_tasks::NodeRank;

use crate::support::{Bundle, Outcome, Score, world};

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
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx, with_resource_mut};
    use t3dd_ecs::{EcsError, SystemId, World};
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
    pub fn panic_digit(_args: DigitArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        panic!("a command sent by a system of the test panics");
    }

    /// What `game.fault.run` would change.
    #[plan]
    pub fn panic_digit_plan(
        _args: &DigitArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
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

    /// What `game.writer.add` would change.
    #[plan]
    pub fn add_writer_plan(_args: &DigitArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The modules the registry knows.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("game"),
    extra_domains: &[],
    hosts: HostSet::of(&HostKind::ALL),
}];

/// A registry of the foundation and of the module `game`.
fn registry() -> Result<Registry, Box<dyn std::error::Error>> {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(
        DIRECTORY,
        &settings,
        HostFacts {
            kind: HostKind::Game,
            profile: HostProfile::Development,
            output: ShippedOutput::Development,
            capabilities: Capabilities::NONE,
            caller_may_wait: true,
            session_seed: SessionSeed(0xa1),
            steps_per_second: 120,
            project_fingerprint: 0x7e57,
        },
    );
    builder.add_set(&t3dd_command::CORE_SET)?;
    builder.add_set(&game::SET)?;
    Ok(builder.freeze()?)
}

/// What the commands of the systems report: counted.
struct Sink<'r> {
    registry: &'r Registry,
    steps: NoDocuments,
    ids: IdSource,
    rank: u32,
    done: u32,
    failed: u32,
}

impl SentCommandSink for Sink<'_> {
    fn registry(&self) -> &Registry {
        self.registry
    }

    fn tick(&self) -> TickIndex {
        TickIndex(1)
    }

    fn track(&self) -> TrackId {
        TrackId::from_raw(0)
    }

    fn steps(&mut self) -> &mut dyn StepSink {
        &mut self.steps
    }

    fn ids(&mut self) -> &mut IdSource {
        &mut self.ids
    }

    fn next_rank(&mut self) -> u32 {
        self.rank += 1;
        self.rank
    }

    fn record(&mut self, _command: CommandId, status: Status) {
        match status {
            Status::Done => self.done += 1,
            _ => self.failed += 1,
        }
    }
}

/// A sink of `registry`.
fn sink(registry: &Registry) -> Result<Sink<'_>, Box<dyn std::error::Error>> {
    Ok(Sink {
        registry,
        steps: NoDocuments,
        ids: IdSource::new(SessionSeed(0xa1), 0)?,
        rank: 0,
        done: 0,
        failed: 0,
    })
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
        deferred.at_row(9);
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 2 });
        deferred.at_row(3);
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
    assert_eq!((sink.done, sink.failed), (5, 0));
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
    let allocations = allocation_counter::measure(|| {
        outcome = world.drain_sent_commands(&mut sink);
    })
    .count_total;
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
        deferred.send::<game::PanicDigitCommand>(DigitArgs { digit: 0 });
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 2 });
    })?;
    world.begin_writes(writers[1], 1)?;
    world.write_deferred(writers[1], 0, 0, &mut |deferred| {
        deferred.send::<game::AddDigitCommand>(DigitArgs { digit: 7 });
    })?;
    world.write_queued_now()?;
    let caught =
        std::panic::catch_unwind(AssertUnwindSafe(|| world.drain_sent_commands(&mut sink)));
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
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.send::<game::AddWriterCommand>(DigitArgs { digit: 9 });
    })?;
    world.write_queued_now()?;
    assert!(world.drain_sent_commands(&mut sink)?);
    // Refused as busy, never written into a table the drain would then replace.
    assert_eq!(world.resource::<Score>()?.points, 1);
    // The writers of before are still the world's, and the writer refused takes a place of its
    // own once the drain is over.
    for writer in writers {
        world.begin_writes(writer, 1)?;
    }
    let added = world.add_writer(SystemId(NodeRank(9)))?;
    assert!(writers.iter().all(|&writer| writer != added));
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
