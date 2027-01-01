//! The typed sink of the game actions: an action sampled plays in its step, for the player of
//! its source, and answers nobody; what the sink refuses; nothing allocated, nothing lost.

use t3dd_base::test_support::{Outcome, allocations_of};

use super::*;
use crate::decl::{CommandId, PlayArgs};
use crate::gate::CallRequest;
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

static GI_PRESS: CommandDecl = CommandDecl::new(
    "gi.press.run",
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

static GI_TURN: CommandDecl = CommandDecl::new(
    "gi.turn.run",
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

static GI_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_PRESS, &GI_TURN],
    topics: &[],
};

/// The value of an action, as a sampler hands it.
struct Sampled<T>(CommandId, T);

impl<T: Reflect> PlayArgs for Sampled<T> {
    fn command(&self) -> CommandId {
        self.0
    }

    fn as_any(&self) -> &dyn Any {
        &self.1
    }

    fn as_reflect(&self) -> &dyn Reflect {
        &self.1
    }
}

const DOWN: InputPress = InputPress { down: true };
const UP: InputPress = InputPress { down: false };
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
        Self::within(PlayLimits::with_rules(STEPS_NONZERO))
    }

    /// A bench whose track is opened with `limits`.
    fn within(limits: PlayLimits) -> Outcome<Self> {
        let registry = registry_with(&settings(), host(true), |builder| {
            builder.add_set(&GI_SET)?;
            Ok(())
        })?;
        let mut track = Track::open_within(&registry, TrackId::MAIN, (limits, 0))?;
        track.commands.reserve_actions(&registry);
        let mut sources = ActionSources::new();
        sources.follow(&track.limits);
        Ok(Self {
            press: registry.find("gi.press.run").ok_or("the press")?,
            turn: registry.find("gi.turn.run").ok_or("the turn")?,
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

    /// The script an agent that made nothing exports from the step `from`, every player taken.
    fn exported(&self, from: Option<u64>) -> Outcome<crate::record::ExportedScript> {
        let scope = crate::record::ExportScope {
            from,
            other_players: true,
            ..Default::default()
        };
        let seed = (t3dd_base::SessionSeed(1), 0);
        Ok(self
            .registry
            .export_script(&linked_agent(8), TrackId::MAIN, seed, scope)?)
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
    // Past the reserve, but the places kept for the releases.
    let kept = bench.track.commands.releases_kept();
    for _ in 0..free.ok_or("a reserve")? - kept {
        assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    }
    assert_eq!(bench.push(bench.press, 1, DOWN), Err(PlayRefusal::Full));
    for _ in 0..kept {
        assert_eq!(bench.push(bench.press, 1, UP), Ok(()));
    }
    assert_eq!(bench.push(bench.press, 1, UP), Err(PlayRefusal::Full));
    bench.track.step(&bench.registry);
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

/// Three buttons pressed then released in one step, past the quota of a player: every release
/// plays, and so does the one of a button held since a step before (request 224).
#[test]
fn the_release_of_a_press_played_is_never_refused() -> Outcome {
    let mut bench = Bench::new()?;
    let quota = bench.track.limits.max_per_tick;
    assert_eq!(quota, 5, "five actions a step, three buttons give six");
    for button in 1..=3 {
        assert_eq!(bench.push(bench.press, button, DOWN), Ok(()));
        assert_eq!(bench.push(bench.press, button, UP), Ok(()));
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (6, 0));
    assert_eq!(bench.track.world.moves.last(), Some(&(0, 0)));
    // Held through a step, released in one whose quota is spent before it.
    assert_eq!(bench.push(bench.press, 9, DOWN), Ok(()));
    bench.track.step(&bench.registry);
    for _ in 0..=quota {
        assert_eq!(bench.push(bench.turn, 1, LEFT), Ok(()));
    }
    // The second release is of nothing held: it counts as any action.
    for _ in 0..2 {
        assert_eq!(bench.push(bench.press, 9, UP), Ok(()));
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (quota + 1, 2));
    assert_eq!(bench.track.world.moves.last(), Some(&(0, 0)));
    Ok(())
}

/// A player that holds as many buttons as its places presses no more: the press is refused, and the
/// button held for the longest is released all the same, past the quota (request 224). Fault this test
/// is made to see: the new press takes the place of the oldest one, whose release is refused.
#[test]
fn a_press_past_the_buttons_held_is_refused_never_a_release() -> Outcome {
    let mut bench = Bench::within(PlayLimits {
        held_per_player: 2,
        ..PlayLimits::with_rules(STEPS_NONZERO)
    })?;
    for button in [1, 2] {
        assert_eq!(bench.push(bench.press, button, DOWN), Ok(()));
    }
    assert_eq!(bench.track.step(&bench.registry).play_applied, 2);
    let mut agent = linked_agent(8);
    for _ in 0..2 {
        let call = CallRequest::json("gi.press.run", r#"{"down":true}"#);
        let _queued = bench.registry.call(&mut agent, call);
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (0, 2));
    let told = drain(&bench.registry);
    let refused = told.first().ok_or("an answer")?;
    assert_eq!(refused.error_code(), Some(crate::codes::TOO_MANY_HELD));
    let why = refused.error_text().ok_or("a reason")?;
    assert!(why.contains("command.play.held_per_player"), "{why}");
    let quota = bench.track.limits.max_per_tick;
    for _ in 0..quota {
        assert_eq!(bench.push(bench.turn, 1, LEFT), Ok(()));
    }
    for button in [1, 2] {
        assert_eq!(bench.push(bench.press, button, UP), Ok(()));
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (quota + 2, 0));
    Ok(())
}

/// A press a resimulation plays again still owes its release: the world came back without it.
#[cfg(feature = "rollback")]
#[test]
fn a_press_played_again_from_the_journal_owes_its_release() -> Outcome {
    let mut bench = Bench::new()?;
    let decl = bench.registry.decl(bench.press).ok_or("the press")?;
    let stamp = crate::play::PlayStamp {
        player: PlayerId::FIRST_LOCAL,
        source: SourceId::live(1),
        seq: 0,
        target: crate::play::StampTarget::tick(TickIndex(0)),
        origin: crate::ids::CallOrigin::Local,
        sub_step: 0,
        sampled: false,
        source_left: false,
    };
    let mut log = crate::play_log::PlayLog::new(&bench.registry, 8);
    assert!(log.record(TickIndex(0), decl, &stamp, &DOWN));
    let world = &mut bench.track.world;
    let report =
        crate::play_log::replay_logged_inputs(&bench.registry, &mut log, TickIndex(0), world);
    assert_eq!(report.replayed, 1);
    let quota = bench.track.limits.max_per_tick;
    for _ in 0..quota {
        assert_eq!(bench.push(bench.turn, 1, LEFT), Ok(()));
    }
    assert_eq!(bench.push(bench.press, 2, UP), Ok(()));
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (quota + 1, 0));
    Ok(())
}

/// The record keeps the value of an action sampled: a script exported by another source writes it
/// with its stamp, and a replay plays it again, at its step, for its player (request 225).
#[test]
fn an_exported_script_plays_the_actions_sampled_again() -> Outcome {
    let mut bench = Bench::new()?;
    let up = InputPress { down: false };
    let second = PlayerId::from_raw(1);
    // A binding of the sources that the replay does not have: the stamp says the player.
    assert!(bench.sources.bind(SourceId::live(2), second));
    let table = bench.track.world.resource::<PlayerTable>();
    table.ok_or("players")?.add(true).ok_or("a second player")?;
    for _ in 0..2 {
        assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
        assert_eq!(bench.push(bench.turn, 2, LEFT), Ok(()));
        bench.track.step(&bench.registry);
        assert_eq!(bench.push(bench.press, 1, up), Ok(()));
        bench.track.step(&bench.registry);
    }
    let exported = bench.exported(None)?;
    let (script, lost) = (exported.script, exported.lost_calls);
    assert_eq!((script.lines.len(), lost), (6, 0));
    let mut again = Bench::new()?;
    let table = again.track.world.resource::<PlayerTable>();
    table.ok_or("players")?.add(true).ok_or("a second player")?;
    replayed_as_played(&script, &mut again, 4)?;
    assert_eq!(again.track.world.moves, bench.track.world.moves);
    Ok(())
}

/// Replays `script`, read again from its text, on `again` in `steps` steps: every line played.
fn replayed_as_played(script: &crate::record::Script, again: &mut Bench, steps: usize) -> Outcome {
    let read = crate::record::Script::parse(&script.to_text())?;
    assert_eq!(read, *script, "its text says it whole");
    let number = again.registry.take_source_number().ok_or("a number")?;
    let mut run = crate::record::ScriptRun::new(read, number, Grants::interface(), true);
    for _ in 0..steps {
        run.submit_due(&again.registry, TickIndex(again.track.tick));
        again.track.step(&again.registry);
        for envelope in drain(&again.registry) {
            run.collect(&again.registry, &envelope);
        }
    }
    assert!(run.stopped().is_none(), "{:?}", run.stopped());
    assert!(run.is_done());
    run.end(&again.registry);
    Ok(())
}

/// A player holds more devices than the sources that may resend have places for: each action
/// sampled plays again all the same, since its source never resends (request 406).
#[test]
fn a_replay_plays_more_sources_sampled_than_those_that_may_resend() -> Outcome {
    let mut bench = Bench::new()?;
    let sources = bench.track.limits.seq_sources_per_player + 1;
    assert!(sources <= bench.track.limits.max_per_tick);
    for number in 1..=sources {
        assert_eq!(bench.push(bench.press, number, DOWN), Ok(()));
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (sources, 0));
    let script = bench.exported(None)?.script;
    let mut again = Bench::new()?;
    replayed_as_played(&script, &mut again, 1)?;
    assert_eq!(again.track.world.moves, bench.track.world.moves);
    Ok(())
}

/// An action that waited a step for a place plays again before those of the step it played at, as
/// it did (request 406), even where a late action is refused: it was not late, it waited.
#[test]
fn a_replay_keeps_the_order_of_an_action_that_waited() -> Outcome {
    crate::LatePolicy::ALL
        .into_iter()
        .try_for_each(replayed_after_a_wait)
}

/// The action that waits, then its replay, under `late_policy`.
fn replayed_after_a_wait(late_policy: crate::LatePolicy) -> Outcome {
    let limits = PlayLimits {
        max_players: 2,
        late_policy,
        ..PlayLimits::with_rules(STEPS_NONZERO)
    };
    let bench_of_two = || -> Outcome<(Bench, PlayerId)> {
        let mut bench = Bench::within(limits)?;
        let table = bench.track.world.resource::<PlayerTable>();
        let second = table.ok_or("players")?.add(true).ok_or("a second player")?;
        Ok((bench, second))
    };
    let (mut bench, second) = bench_of_two()?;
    assert!(bench.sources.bind(SourceId::live(2), second));
    let quota = limits.max_per_tick;
    // As many as a step takes, and a release, which no quota refuses.
    for _ in 0..quota {
        assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
        assert_eq!(bench.push(bench.turn, 2, LEFT), Ok(()));
    }
    assert_eq!(bench.push(bench.press, 1, UP), Ok(()));
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (2 * quota, 0));
    // The last turn of the second player waited: it plays before what the first one does now.
    assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    bench.track.step(&bench.registry);
    let played = &bench.track.world.moves;
    assert_eq!(
        played[played.len() - 2..],
        [(second.to_raw(), -PRESSED), (0, PRESSED)]
    );
    let script = bench.exported(None)?.script;
    let (mut again, _) = bench_of_two()?;
    replayed_as_played(&script, &mut again, 2)?;
    assert_eq!(again.track.world.moves, *played);
    // The steps after the wait alone: the script starts at the step the turn aimed at.
    let tail = bench.exported(Some(1))?.script;
    let (mut again, _) = bench_of_two()?;
    replayed_as_played(&tail, &mut again, 2)?;
    assert_eq!(again.track.world.moves, played[played.len() - 2..]);
    Ok(())
}

/// An export gives the actions of the player its source plays for, and counts those of the others,
/// which it takes only when asked, by a source granted `control` (request 407).
#[test]
fn an_export_leaves_the_actions_of_the_other_players_out() -> Outcome {
    let mut bench = Bench::new()?;
    let table = bench.track.world.resource::<PlayerTable>();
    let second = table.ok_or("players")?.add(true).ok_or("a second player")?;
    assert!(bench.sources.bind(SourceId::live(2), second));
    assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    for _ in 0..2 {
        assert_eq!(bench.push(bench.turn, 2, LEFT), Ok(()));
    }
    bench.track.step(&bench.registry);
    let calls = |agent: &mut CallSource, args: &str| -> Outcome<(usize, usize, u64)> {
        let export = exported_with(&bench.registry, agent, args)?;
        let script = crate::record::Script::parse(&export.script)?;
        let mine = |line: &&crate::record::ScriptLine| {
            matches!(line, crate::record::ScriptLine::Call(call)
                if call.stamp.is_some_and(|stamp| stamp.player == second))
        };
        let of_second = script.lines.iter().filter(mine).count();
        Ok((script.lines.len(), of_second, export.other_actions_left))
    };
    let mut agent = linked_agent(8);
    agent.set_grants(Grants::NONE.grant(crate::decl::Effect::Observe));
    assert_eq!(calls(&mut agent, "{}")?, (1, 0, 2));
    let asked = r#"{"other_players":true}"#;
    let refused = called_at_once(&bench.registry, &mut agent, "session.export_script", asked)?;
    assert_eq!(refused.error_code(), Some(crate::codes::PERMISSION_DENIED));
    let confirmed = Grants::NONE
        .grant(crate::decl::Effect::Observe)
        .under_confirmation(crate::decl::Effect::Control);
    agent.set_grants(confirmed);
    let waits = called_at_once(&bench.registry, &mut agent, "session.export_script", asked)?;
    assert_eq!(waits.error_code(), Some(crate::codes::NEEDS_CONFIRMATION));
    agent.set_grants(confirmed.grant(crate::decl::Effect::Control));
    assert_eq!(calls(&mut agent, asked)?, (3, 2, 0));
    // The one bound to the second player gets hers.
    agent.bindings.set(TrackId::MAIN, second);
    assert_eq!(calls(&mut agent, "{}")?, (2, 2, 1));
    Ok(())
}

/// An action sampled then refused, here past the quota, is no line of a script: no caller sent it,
/// and its refusal would stop the replay of the calls of the caller.
#[test]
fn an_action_sampled_then_refused_is_not_exported() -> Outcome {
    let mut bench = Bench::new()?;
    let quota = bench.track.limits.max_per_tick;
    for _ in 0..=quota {
        assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (quota, 1));
    let exported = bench.exported(None)?;
    let (script, lost) = (exported.script, exported.lost_calls);
    assert_eq!((script.lines.len(), lost), (usize::try_from(quota)?, 0));
    Ok(())
}

/// A value JSON does not carry is refused, by the sink as by the gate: the record could not play
/// it again.
#[test]
fn the_sink_refuses_a_value_that_is_no_number() -> Outcome {
    let mut bench = Bench::new()?;
    for broken in [f32::NAN, f32::INFINITY] {
        let value = InputMotion {
            dx: broken,
            dy: 0.0,
        };
        assert_eq!(
            bench.push(bench.turn, 1, value),
            Err(PlayRefusal::WrongValue)
        );
    }
    Ok(())
}

#[test]
fn actions_sampled_allocate_nothing() -> Outcome {
    let mut bench = Bench::new()?;
    let mut pushed = Ok(());
    let mut down = false;
    let mut round = |bench: &mut Bench| {
        down = !down;
        pushed = pushed
            .and(bench.push(bench.press, 1, InputPress { down }))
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

/// A bench whose player holds two buttons at most.
fn bench_of_two_buttons() -> Outcome<Bench> {
    Bench::within(PlayLimits {
        held_per_player: 2,
        ..PlayLimits::with_rules(STEPS_NONZERO)
    })
}

/// Fills the places of the first player by two presses of `source`.
fn hold_both(bench: &mut Bench, source: &mut CallSource) {
    for _ in 0..2 {
        let call = CallRequest::json("gi.press.run", r#"{"down":true}"#);
        let _queued = bench.registry.call(source, call);
    }
}

/// The keyboard of the first player presses again, and the release of a button a source gone left
/// held still plays past the quota.
fn presses_again(bench: &mut Bench) -> Outcome {
    bench.track.step(&bench.registry);
    assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (1, 0));
    let quota = bench.track.limits.max_per_tick;
    for _ in 0..quota {
        assert_eq!(bench.push(bench.turn, 1, LEFT), Ok(()));
    }
    for _ in 0..2 {
        assert_eq!(bench.push(bench.press, 1, UP), Ok(()));
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (quota + 2, 0));
    Ok(())
}

/// A connection closed with its buttons held keeps no place of its player, whether its presses played
/// before its end or wait for their step (request 224). Fault this test is made to see: the player
/// presses nothing more, for ever.
#[test]
fn a_source_gone_without_its_releases_never_blocks_its_player() -> Outcome {
    for played in [true, false] {
        let mut bench = bench_of_two_buttons()?;
        let mut agent = linked_agent(8);
        hold_both(&mut bench, &mut agent);
        if played {
            assert_eq!(bench.track.step(&bench.registry).play_applied, 2);
        }
        bench.registry.end_source(&mut agent);
        presses_again(&mut bench)?;
    }
    Ok(())
}

/// A source that plays for another player from now on keeps no place of the one it leaves.
#[test]
fn a_source_bound_to_another_player_never_blocks_the_first() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    let table = bench.track.world.resource::<PlayerTable>();
    let second = table.ok_or("players")?.add(true).ok_or("a second player")?;
    let mut agent = linked_agent(8);
    hold_both(&mut bench, &mut agent);
    bench.track.step(&bench.registry);
    let args = format!("{{\"player\":{}}}", second.to_raw());
    let bound = called_at_once(&bench.registry, &mut agent, "play.binding.set", &args)?;
    assert_eq!(bound.error_code(), None);
    presses_again(&mut bench)
}

/// A device taken away, or given to another player, keeps no place of the one it leaves.
#[test]
fn a_device_gone_never_blocks_its_player() -> Outcome {
    for taken_away in [true, false] {
        let mut bench = bench_of_two_buttons()?;
        let table = bench.track.world.resource::<PlayerTable>();
        let second = table.ok_or("players")?.add(true).ok_or("a second player")?;
        for _ in 0..2 {
            assert_eq!(bench.push(bench.press, 2, DOWN), Ok(()));
        }
        bench.track.step(&bench.registry);
        if taken_away {
            bench.sources.end(SourceId::live(2));
        } else {
            assert!(bench.sources.bind(SourceId::live(2), second));
        }
        presses_again(&mut bench)?;
    }
    Ok(())
}

/// A late action refused under `drop` played nothing: it is no line of a script. Fault this test is
/// made to see: its replay, which holds it for an action that waited, plays it.
#[test]
fn a_late_action_refused_is_not_exported() -> Outcome {
    let mut bench = Bench::within(PlayLimits {
        late_policy: crate::LatePolicy::Drop,
        ..PlayLimits::with_rules(STEPS_NONZERO)
    })?;
    for _ in 0..3 {
        bench.track.step(&bench.registry);
    }
    let mut agent = linked_agent(8);
    let call = CallRequest::json("gi.press.run", r#"{"down":true}"#)
        .at(crate::play::DateTarget::Tick(TickIndex(1)));
    let _queued = bench.registry.call(&mut agent, call);
    assert_eq!(bench.track.step(&bench.registry).play_refused, 1);
    let told = drain(&bench.registry);
    let refused = told.first().ok_or("an answer")?;
    assert_eq!(refused.error_code(), Some(crate::codes::TOO_LATE));
    let script = exported_script(&bench.registry, &mut agent)?;
    let script = crate::record::Script::parse(&script)?;
    assert!(script.lines.is_empty(), "{script:?}");
    Ok(())
}

/// A local source let go without its close, its buttons held, keeps no place of its player.
#[test]
fn a_local_source_let_go_never_blocks_its_player() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    let (mut local, _wakes) = super::local_source::open_local(&bench.registry)?;
    hold_both(&mut bench, &mut local.source);
    bench.track.step(&bench.registry);
    drop(local);
    bench.registry.end_local_sources_let_go();
    presses_again(&mut bench)
}

/// A world gone back in time lets the places of a source go again, where it left: after its presses
/// of the step, before those that came next.
#[cfg(feature = "rollback")]
#[test]
fn a_source_gone_is_let_go_again_from_the_journal() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    let decl = bench.registry.decl(bench.press).ok_or("the press")?;
    let mut log = crate::play_log::PlayLog::new(&bench.registry, 8);
    let gone = SourceId::live(8);
    for seq in 0..2 {
        let stamp = crate::play::PlayStamp {
            player: PlayerId::FIRST_LOCAL,
            source: gone,
            seq,
            target: crate::play::StampTarget::tick(TickIndex(0)),
            origin: crate::ids::CallOrigin::Link,
            sub_step: 0,
            sampled: false,
            source_left: false,
        };
        assert!(log.record(TickIndex(0), decl, &stamp, &DOWN));
    }
    let left = crate::play::SourceLeft {
        source: gone,
        before: None,
    };
    log.record_left(TickIndex(0), left);
    let world = &mut bench.track.world;
    let report =
        crate::play_log::replay_logged_inputs(&bench.registry, &mut log, TickIndex(0), world);
    assert_eq!(report.replayed, 2);
    presses_again(&mut bench)
}

/// A press, or a release, of `agent` given to the gate for the next step.
fn agent_press(bench: &Bench, agent: &mut CallSource, down: bool) {
    let args = if down {
        r#"{"down":true}"#
    } else {
        r#"{"down":false}"#
    };
    let _queued = bench
        .registry
        .call(agent, CallRequest::json("gi.press.run", args));
}

/// `agent` plays for `player` from now on.
fn bound_to(bench: &Bench, agent: &mut CallSource, player: PlayerId) -> Outcome {
    let args = format!("{{\"player\":{}}}", player.to_raw());
    let bound = called_at_once(&bench.registry, agent, "play.binding.set", &args)?;
    assert_eq!(bound.error_code(), None);
    Ok(())
}

/// Spends the quota of the first player in the step to open.
fn spend_the_quota(bench: &mut Bench) {
    for _ in 0..bench.track.limits.max_per_tick {
        assert_eq!(bench.push(bench.turn, 1, LEFT), Ok(()));
    }
}

/// A source present holds one of the two places of the first player: of two presses of the keyboard
/// one is refused, and every release plays past the quota, the one of `present` last.
fn one_place_is_left(bench: &mut Bench, present: Option<&mut CallSource>) -> Outcome {
    for _ in 0..2 {
        assert_eq!(bench.push(bench.press, 1, DOWN), Ok(()));
    }
    let report = bench.track.step(&bench.registry);
    assert_eq!((report.play_applied, report.play_refused), (1, 1));
    spend_the_quota(bench);
    assert_eq!(bench.push(bench.press, 1, UP), Ok(()));
    assert_eq!(bench.track.step(&bench.registry).play_refused, 0);
    spend_the_quota(bench);
    match present {
        Some(present) => agent_press(bench, present, false),
        None => assert_eq!(bench.push(bench.press, 2, UP), Ok(())),
    }
    assert_eq!(bench.track.step(&bench.registry).play_refused, 0);
    Ok(())
}

/// A bench of two buttons with a second player, whose number it gives.
fn bench_of_two_players() -> Outcome<(Bench, PlayerId)> {
    let mut bench = bench_of_two_buttons()?;
    let table = bench.track.world.resource::<PlayerTable>();
    let second = table.ok_or("players")?.add(true).ok_or("a second player")?;
    Ok((bench, second))
}

/// A source that leaves its player and comes back in one step keeps the place it takes after. Fault
/// this test is made to see: its leaving, let go after its new press, takes that place too.
#[test]
fn a_source_back_in_the_same_step_keeps_its_new_place() -> Outcome {
    let (mut bench, second) = bench_of_two_players()?;
    let mut agent = linked_agent(8);
    agent_press(&bench, &mut agent, true);
    agent_press(&bench, &mut agent, false);
    bench.track.step(&bench.registry);
    bound_to(&bench, &mut agent, second)?;
    bound_to(&bench, &mut agent, PlayerId::FIRST_LOCAL)?;
    agent_press(&bench, &mut agent, true);
    assert_eq!(bench.track.step(&bench.registry).play_applied, 1);
    one_place_is_left(&mut bench, Some(&mut agent))
}

/// A device taken away then plugged again in one step keeps the place it takes after.
#[test]
fn a_device_plugged_again_keeps_its_new_place() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    for down in [DOWN, UP] {
        assert_eq!(bench.push(bench.press, 2, down), Ok(()));
    }
    bench.track.step(&bench.registry);
    bench.sources.end(SourceId::live(2));
    assert_eq!(bench.push(bench.press, 2, DOWN), Ok(()));
    bench.track.step(&bench.registry);
    one_place_is_left(&mut bench, None)
}

/// The number of a local source closed goes to the next one opened, which keeps its places; even when
/// the mark of the first comes after its presses, the queue of the track full at the close.
#[test]
fn a_local_number_taken_again_keeps_its_new_place() -> Outcome {
    for full in [false, true] {
        let mut bench = bench_of_two_buttons()?;
        let (mut local, _wakes) = super::local_source::open_local(&bench.registry)?;
        let before = local.source.id();
        agent_press(&bench, &mut local.source, true);
        agent_press(&bench, &mut local.source, false);
        bench.track.step(&bench.registry);
        if full {
            fill_the_queue(&bench)?;
        }
        local.close(&bench.registry)?;
        if full {
            empty_the_queue(&mut bench)?;
        }
        let (mut next, _wakes) = super::local_source::open_local(&bench.registry)?;
        assert_eq!(before, next.source.id());
        agent_press(&bench, &mut next.source, true);
        bench.track.step(&bench.registry);
        bench.registry.service_storage();
        bench.track.step(&bench.registry);
        one_place_is_left(&mut bench, Some(&mut next.source))?;
    }
    Ok(())
}

/// Fills the queue of the main track.
fn fill_the_queue(bench: &Bench) -> Outcome {
    let inbound = bench.registry.track(TrackId::MAIN).ok_or("the track")?;
    while inbound.inbound.push(filler()).is_ok() {}
    Ok(())
}

/// Steps the track until its queue is read, the answers taken out.
fn empty_the_queue(bench: &mut Bench) -> Outcome {
    let inbound = bench.registry.track(TrackId::MAIN).ok_or("the track")?;
    while !inbound.inbound.is_empty() {
        bench.track.step(&bench.registry);
        let _answers = drain(&bench.registry);
    }
    Ok(())
}

/// The queue of the track full, the mark of a source that left comes after the press it made since it
/// is back: it lets go the place taken before alone.
#[test]
fn a_late_mark_lets_go_the_places_taken_before_it_alone() -> Outcome {
    let (mut bench, second) = bench_of_two_players()?;
    let mut agent = linked_agent(8);
    agent_press(&bench, &mut agent, true);
    bench.track.step(&bench.registry);
    fill_the_queue(&bench)?;
    bound_to(&bench, &mut agent, second)?;
    bound_to(&bench, &mut agent, PlayerId::FIRST_LOCAL)?;
    assert!(bench.registry.scripts.owed_count() > 0);
    empty_the_queue(&mut bench)?;
    agent_press(&bench, &mut agent, true);
    assert_eq!(bench.track.step(&bench.registry).play_applied, 1);
    bench.registry.service_storage();
    assert_eq!(bench.registry.scripts.owed_count(), 0);
    bench.track.step(&bench.registry);
    one_place_is_left(&mut bench, Some(&mut agent))
}

/// A connection cut then taken back is no leaving: its source keeps the place of the button it holds.
#[test]
fn a_source_taken_back_after_a_cut_keeps_its_place() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    let mut agent = linked_agent(8);
    agent_press(&bench, &mut agent, true);
    bench.track.step(&bench.registry);
    bench.registry.cut_source(&mut agent);
    bench.track.step(&bench.registry);
    one_place_is_left(&mut bench, Some(&mut agent))
}

/// The sources that leave are kept no longer than the next step, whatever the changes of player and
/// the actions of theirs that wait.
#[test]
fn the_sources_that_leave_are_bounded() -> Outcome {
    let (mut bench, second) = bench_of_two_players()?;
    let mut agent = linked_agent(8);
    bench.track.step(&bench.registry);
    for player in [second, PlayerId::FIRST_LOCAL] {
        let call = CallRequest::json("gi.press.run", r#"{"down":true}"#)
            .at(crate::play::DateTarget::Tick(TickIndex(6)));
        let _queued = bench.registry.call(&mut agent, call);
        bound_to(&bench, &mut agent, player)?;
    }
    for _ in 0..200 {
        bound_to(&bench, &mut agent, second)?;
        bound_to(&bench, &mut agent, PlayerId::FIRST_LOCAL)?;
        if bench.track.tick < 4 {
            bench.track.step(&bench.registry);
        }
    }
    bench.track.step(&bench.registry);
    assert_eq!(bench.track.commands.left.len(), 0);
    let inbound = bench.registry.track(TrackId::MAIN).ok_or("the track")?;
    assert_eq!(inbound.inbound.len(), 0);
    Ok(())
}

/// The release of a button another source holds plays past the quota, once, and that of the source
/// that holds it plays all the same.
#[test]
fn a_release_by_another_source_leaves_the_owner_its_own() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    assert_eq!(bench.push(bench.press, 2, DOWN), Ok(()));
    bench.track.step(&bench.registry);
    // By number of its source: the keyboard, twice, then the one that holds it.
    for (source, refused) in [(1, 0), (1, 1), (2, 0), (2, 1)] {
        spend_the_quota(&mut bench);
        assert_eq!(bench.push(bench.press, source, UP), Ok(()));
        let report = bench.track.step(&bench.registry);
        assert_eq!(report.play_refused, refused, "source {source}");
    }
    Ok(())
}

/// A journal that lost the leaving of a source never lets its track go back to that step.
#[cfg(feature = "rollback")]
#[test]
fn a_leaving_lost_by_the_journal_raises_its_floor() -> Outcome {
    let bench = bench_of_two_buttons()?;
    let decl = bench.registry.decl(bench.press).ok_or("the press")?;
    let mut log = crate::play_log::PlayLog::new(&bench.registry, 2);
    for step in [5, 6] {
        let stamp = crate::play::PlayStamp {
            player: PlayerId::FIRST_LOCAL,
            source: SourceId::live(8),
            seq: 0,
            target: crate::play::StampTarget::tick(TickIndex(step)),
            origin: crate::ids::CallOrigin::Link,
            sub_step: 0,
            sampled: false,
            source_left: false,
        };
        assert!(log.record(TickIndex(step), decl, &stamp, &UP));
    }
    for (number, floor) in [(1, 5), (2, 5), (3, 6)] {
        let left = crate::play::SourceLeft {
            source: SourceId::live(number),
            before: None,
        };
        log.record_left(TickIndex(5), left);
        assert_eq!(log.floor(), Some(TickIndex(floor)), "leaving {number}");
    }
    Ok(())
}

/// The places kept for the releases of sources present go to a press once another source released
/// their buttons and no other place is left.
#[test]
fn a_press_takes_the_place_of_a_button_released_by_another_source() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    for (source, change) in [(2, DOWN), (3, DOWN), (1, UP), (1, UP), (1, DOWN), (1, UP)] {
        assert_eq!(bench.push(bench.press, source, change), Ok(()));
        let report = bench.track.step(&bench.registry);
        assert_eq!((report.play_applied, report.play_refused), (1, 0));
    }
    Ok(())
}

/// A press that waited when its source left is noted so in the journal: played again, its place goes to
/// the presses that find no other, as it did.
#[cfg(feature = "rollback")]
#[test]
fn a_press_of_a_source_gone_plays_again_from_the_journal_without_it() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    let decl = bench.registry.decl(bench.press).ok_or("the press")?;
    let mut log = crate::play_log::PlayLog::new(&bench.registry, 2);
    for seq in 0..2 {
        let stamp = crate::play::PlayStamp {
            player: PlayerId::FIRST_LOCAL,
            source: SourceId::live(8),
            seq,
            target: crate::play::StampTarget::tick(TickIndex(0)),
            origin: crate::ids::CallOrigin::Link,
            sub_step: 0,
            sampled: false,
            source_left: true,
        };
        assert!(log.record(TickIndex(0), decl, &stamp, &DOWN));
    }
    let world = &mut bench.track.world;
    crate::play_log::replay_logged_inputs(&bench.registry, &mut log, TickIndex(0), world);
    presses_again(&mut bench)
}

/// A source whose presses another source releases never fills the places of its player.
#[test]
fn presses_released_by_another_source_take_one_place() -> Outcome {
    let mut bench = bench_of_two_buttons()?;
    for _ in 0..4 {
        for (source, change) in [(2, DOWN), (1, UP)] {
            assert_eq!(bench.push(bench.press, source, change), Ok(()));
            let report = bench.track.step(&bench.registry);
            assert_eq!((report.play_applied, report.play_refused), (1, 0));
        }
    }
    Ok(())
}
