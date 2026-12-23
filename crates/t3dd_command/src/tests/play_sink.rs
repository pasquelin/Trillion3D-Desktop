//! The typed sink of the game actions: an action sampled plays in its step, for the player of
//! its source, and answers nobody; what the sink refuses; nothing allocated, nothing lost.

use t3dd_base::test_support::{Outcome, allocations_of};

use super::*;
use crate::decl::{CommandId, PlayArgs};
use crate::ids::SourceId;
use crate::play_sink::{ActionSources, InputMotion, InputPress, PlayActionSink, PlayRefusal};

/// What a press adds to the moves of the world.
const PRESSED: i32 = 1;

fn press(raw: &dyn Reflect, _out: &mut dyn Reflect, ctx: &mut PlayCtx<'_>) -> HandlerResult {
    let down = value_as::<InputPress>(raw)
        .ok_or_else(crate::gate::internal)?
        .down;
    note(ctx, if down { PRESSED } else { 0 })
}

fn turn(raw: &dyn Reflect, _out: &mut dyn Reflect, ctx: &mut PlayCtx<'_>) -> HandlerResult {
    let motion = *value_as::<InputMotion>(raw).ok_or_else(crate::gate::internal)?;
    note(ctx, if motion.dx < motion.dy { -PRESSED } else { 0 })
}

/// Writes `move_by` in the moves of the world, for the player of the stamp.
fn note(ctx: &mut PlayCtx<'_>, move_by: i32) -> HandlerResult {
    let player = ctx.stamp().player.to_raw();
    let world = world_of(ctx.world())?;
    if world.moves.len() < world.moves.capacity() {
        world.moves.push((player, move_by));
    }
    Ok(Applied::Done)
}

static PROBE_PRESS: CommandDecl = CommandDecl::new(
    "probe.press.run",
    "Press a button.",
    desc!(InputPress),
    desc!(crate::commands::NoResult),
    Entry::Play(press),
)
.examples(&[Example {
    args: "{\"down\":true}",
    result: None,
}])
.plan(plan)
.alloc_free()
.play_input(0);

static PROBE_TURN: CommandDecl = CommandDecl::new(
    "probe.turn.run",
    "Turn the view.",
    desc!(InputMotion),
    desc!(crate::commands::NoResult),
    Entry::Play(turn),
)
.examples(&[Example {
    args: "{\"dx\":1.0,\"dy\":2.0}",
    result: None,
}])
.plan(plan)
.alloc_free()
.play_input(0);

static PROBE_SET: CommandSet = CommandSet {
    module: Some(ModuleName("probe")),
    commands: &[&PROBE_PRESS, &PROBE_TURN],
    topics: &[],
};

/// The value of an action, as a sampler hands it.
struct Sampled<T>(CommandId, T);

impl<T: Send + 'static> PlayArgs for Sampled<T> {
    fn command(&self) -> CommandId {
        self.0
    }

    fn as_any(&self) -> &dyn Any {
        &self.1
    }
}

const DOWN: InputPress = InputPress { down: true };
const LEFT: InputMotion = InputMotion { dx: -1.0, dy: 0.5 };

/// The registry of the tests, the commands of a press and of a turn, a track that samples, and
/// the table of its sources.
struct Bench {
    registry: Registry,
    press: CommandId,
    turn: CommandId,
    track: Track,
    sources: ActionSources,
}

impl Bench {
    fn new() -> Outcome<Self> {
        let registry = registry_with(&settings(), host(true), |builder| {
            builder.add_set(&PROBE_SET)?;
            Ok(())
        })?;
        let mut track = Track::open(&registry, TrackId::MAIN)?;
        track.commands.reserve_actions(&registry);
        let mut sources = ActionSources::new();
        sources.follow(&track.limits);
        Ok(Self {
            press: registry.find("probe.press.run").ok_or("the press")?,
            turn: registry.find("probe.turn.run").ok_or("the turn")?,
            registry,
            track,
            sources,
        })
    }

    /// Pushes a value of `command`, from the source `number`, for the step to open.
    fn push<T: Send + 'static>(
        &mut self,
        command: CommandId,
        number: u32,
        value: T,
    ) -> Result<(), PlayRefusal> {
        let tick = TickIndex(self.track.tick);
        self.track
            .commands
            .action_sink(tick, &mut self.sources)
            .ok_or(PlayRefusal::Full)?
            .push(command, SourceId::live(number), &Sampled(command, value))
    }

    /// The actions the reserve can still take.
    fn free(&self) -> Option<usize> {
        self.track.commands.sampled.as_ref().map(|it| it.free())
    }
}

#[test]
fn an_action_sampled_plays_in_its_step_for_the_player_of_its_source() -> Outcome {
    let mut bench = Bench::new()?;
    let table = bench.track.world.resource::<PlayerTable>();
    let second = table.ok_or("players")?.add(true).ok_or("a second player")?;
    assert!(bench.sources.bind(SourceId::live(2), second));
    let free = bench.free();
    assert_eq!(bench.push(bench.turn, 2, LEFT), Ok(()));
    assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    let up = InputPress { down: false };
    assert_eq!(bench.push(bench.press, 1, up), Ok(()));
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (3, 0));
    // In the order of the stamps: the player, then the numbers of its source.
    assert_eq!(
        bench.track.world.moves,
        [(0, PRESSED), (0, 0), (second.to_raw(), -PRESSED)]
    );
    // Nobody waits for them: nothing goes out, and the envelopes are back.
    assert!(drain(&bench.registry).is_empty());
    assert_eq!(bench.free(), free);
    // One left in the table of a track closed answers nobody either.
    assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    let Bench {
        registry, track, ..
    } = bench;
    registry.close_track_for_good(track.commands, None);
    assert!(drain(&registry).is_empty());
    Ok(())
}

#[test]
fn the_sink_refuses_what_it_cannot_play() -> Outcome {
    let mut bench = Bench::new()?;
    // A game action of another type of arguments, and a command that is none.
    for name in ["demo.move", "demo.get"] {
        let command = bench.registry.find(name).ok_or(name)?;
        assert_eq!(bench.push(command, 1, DOWN), Err(PlayRefusal::NotAnInput));
    }
    assert_eq!(
        bench.push(bench.press, 1, LEFT),
        Err(PlayRefusal::WrongValue)
    );
    // Past the quota of a player, the boundary refuses, counts, and the envelopes come back.
    let free = bench.free();
    let quota = bench.track.limits.max_per_tick;
    for _ in 0..=quota {
        assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (quota, 1));
    assert_eq!(bench.free(), free);
    // Past the reserve.
    for _ in 0..free.ok_or("a reserve")? {
        assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    }
    assert_eq!(bench.push(bench.press, 1, DOWN), Err(PlayRefusal::Full));
    bench.track.step(&bench.registry);
    // Past the places of the sources; one that ends gives its own.
    let limits = bench.track.limits;
    let places = limits.max_players * limits.seq_sources_per_player;
    for number in 0..places {
        assert!(
            bench
                .sources
                .bind(SourceId::live(number), PlayerId::FIRST_LOCAL)
        );
    }
    assert_eq!(
        bench.push(bench.press, places, DOWN),
        Err(PlayRefusal::TooManySources)
    );
    bench.sources.end(SourceId::live(0));
    assert_eq!(bench.push(bench.press, places, DOWN), Ok(()));
    Ok(())
}

#[test]
fn actions_sampled_allocate_nothing() -> Outcome {
    let mut bench = Bench::new()?;
    let mut pushed = Ok(());
    let mut round = |bench: &mut Bench| {
        pushed = pushed
            .and(bench.push(bench.press, 1, DOWN))
            .and(bench.push(bench.turn, 2, LEFT));
        bench.track.step(&bench.registry).play_applied
    };
    // The first boundary makes what a track makes once.
    round(&mut bench);
    let mut played = 0;
    let allocations = allocations_of!(|| {
        for _ in 0..100 {
            played += round(&mut bench);
        }
    });
    assert_eq!(allocations, 0);
    assert_eq!(played, 200);
    assert_eq!(pushed, Ok(()));
    Ok(())
}
