//! The exact replay (design `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/`, §3.11 and §12;
//! spec 092): the script of the example
//! (`scripts/frame-replay.jsonl`) played over 10 000 steps of the module of the game, once in
//! real time at 120 steps a second, once as fast as possible, on one worker of frame, the sleep
//! off, gives the same world: the same fingerprint every 100 steps, and every call applied at the
//! same step.
//!
//! The replay is driven by its host at each step, as `ScriptRun` asks: a system of the tests,
//! exclusive, after the systems of the game, gives the calls due at its step to the queue of the
//! main track (applied at the boundary of the next step, whatever the lots the clock makes) and,
//! every `FINGERPRINT_EVERY` steps, takes the fingerprint of the world (`layout`: every entity,
//! its generation and its values). The module of the tests served at each lot hands the answers
//! back to the replay and asks the stop once the last step is played. The script pauses the track
//! twice, plays steps one call at a time and resumes it: while the track is paused neither a step
//! nor a lot of service runs, so the hand of the host, a thread of the test, gives the lines due
//! at the step the track stands at, the one it plays next, whatever the time the pause lasted. A
//! pause the script records is replayed at its step, and changes nothing of the world (spec 092,
//! point 3). The game action of the example (`demo.move`) joins the script once the main track of
//! the host holds its table of players (spec 343, point 7).
//!
//! A pause posed by hand during a replay, outside its script, changes the hour, never the
//! world: the hand pauses the main track between two lines, holds it, resumes it, and the run
//! gives the same answers and the same fingerprints as a run without it (spec 343, point 7).
//!
//! When two fingerprints differ, the test does not stop at "somewhere in these 100 steps": it
//! plays both runs again with a fingerprint at every step between the last fingerprints equal and
//! the first that differs, and names the first step that differs. The way of the deterministic
//! simulations that check their peers by a hash of the whole state at a fixed interval (G. Fiedler,
//! "Deterministic Lockstep", <https://gafferongames.com/post/deterministic_lockstep/>; Factorio,
//! "Friday Facts #302", <https://www.factorio.com/blog/post/fff-302>; the checks at an interval of
//! GGRS, `SessionBuilder::with_desync_detection_mode`,
//! <https://docs.rs/ggrs/latest/ggrs/struct.SessionBuilder.html>), with one step more: the
//! interval costs nothing until a failure, and a failure is narrowed to its step by a replay,
//! never by a fingerprint at every step of every run.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use p1_simulation::world_demo;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName, TickIndex};
use t3dd_command::{Grants, Registry, Script, ScriptLine, ScriptRun, Status};
use t3dd_ecs::{EcsError, FingerprintForm, World, system};
use t3dd_frame::clock::SimClock;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule,
};

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Fixed (test): the steps each run plays, the count of the design (§12).
const STEPS: u64 = 10_000;

/// Fixed (test): the steps between two fingerprints of a run, the interval of the design (§12).
const FINGERPRINT_EVERY: u64 = 100;

/// Fixed (test): the number of the replay, a number of a host: never 0, below the numbers
/// `script.run` draws, so that the answers of its calls come back to the host that drives it.
const REPLAY_RUN: u32 = 1;

/// Fixed (test): the births of a step: a swarm small enough to be fingerprinted often, whose
/// movers each carry thousands of steps of their past.
const SPAWN_PER_STEP: &str = "--set=demo.spawn_per_step=4";

/// Fixed (test): the span of a mover, the most its setting takes: a step that went wrong keeps
/// showing in the fingerprints for half a minute of steps, and the swarm, full from step 3 600,
/// ends as many movers as it makes from there.
const LIFESPAN_STEPS: &str = "--set=demo.lifespan_steps=3600";

/// Fixed (test): the seed of the session, the same for both runs.
const SESSION_SEED: &str = "--set=id.session_seed=42";

/// Fixed (test): one worker of frame, as the design runs it (§12).
const ONE_WORKER: &str = "--set=task.frame_workers=1";

/// Fixed (test): the sleep off, as the design runs it (§12).
const SLEEP_OFF: &str = "--set=frame.idle.sleep=false";

/// Fixed (test): the replay stops at the first call that fails, so that a run that goes wrong
/// ends at its fault instead of playing on.
const STOP_ON_ERROR: bool = true;

/// Fixed (test): how often the hand of the host looks at the replay while the run lasts.
const HAND_PERIOD: Duration = Duration::from_millis(1);

/// Fixed (test): how long a run may last before the hand gives up, resumes the track, asks the
/// stop and the test fails: ten times the 83 seconds of the 10 000 steps in real time, room for
/// a machine under load, never a test that waits for ever.
const RUN_DEADLINE: Duration = Duration::from_secs(830);

/// Fixed (format): the command that resumes the main track, which the hand gives when it gives a
/// run up.
const RESUME: &str = "frame.resume";

/// Fixed (format): the name of the setting of the clock mode, followed by its value.
const CLOCK_MODE: &str = "--set=frame.clock_mode=";

/// Fixed (format): the clock mode of real time.
const REALTIME: &str = "realtime";

/// Fixed (format): the clock mode as fast as possible.
const FASTEST: &str = "as_fast_as_possible";

/// Fixed (format): the command of the script after whose answer the main track stands paused.
const PAUSE: &str = "frame.pause";

/// Fixed (format): the command of the script that plays steps of the paused track, answered
/// `pending` at once, then once its steps are played and the track paused again.
const STEP: &str = "frame.step";

/// Fixed (test): the step from which the hand of the host pauses the main track by hand, once:
/// between the lines of the script, where none awaits its answer.
const HAND_PAUSE_FROM: u64 = 4_500;

/// Fixed (test): how long the hand holds its own pause: many steps of real time, none played.
const HAND_PAUSE_FOR: Duration = Duration::from_millis(200);

/// The script of the example, as its file holds it.
const SCRIPT: &str = include_str!("../scripts/frame-replay.jsonl");

/// Which steps a run takes a fingerprint of.
#[derive(Clone, Copy, Debug)]
enum Prints {
    /// Every `FINGERPRINT_EVERY` steps.
    Interval,
    /// Every step after the first, up to the last, both counted from the start of the track.
    EachStepIn(u64, u64),
}

impl Prints {
    /// The last step a run that takes these fingerprints plays.
    fn last(self) -> u64 {
        match self {
            Self::Interval => STEPS,
            Self::EachStepIn(_, last) => last,
        }
    }

    /// Whether the step `tick` is fingerprinted.
    fn wants(self, tick: u64) -> bool {
        match self {
            Self::Interval => tick.is_multiple_of(FINGERPRINT_EVERY),
            Self::EachStepIn(after, last) => tick > after && tick <= last,
        }
    }
}

/// A pause the hand of the host poses by hand during a replay, outside its script.
#[derive(Clone, Copy, Debug)]
enum HandPause {
    /// It pauses the track once its system saw this step.
    From(u64),
    /// `frame.pause` asked: it waits for the track to stand paused.
    Asked,
    /// The track stands paused since this instant.
    Since(Instant),
    /// `frame.resume` given: the pause by hand is over.
    Done,
}

/// What a run keeps between its steps and its services; it stops once the last step its
/// fingerprints ask is played.
struct Drive {
    /// The registry of the host, which the calls of the replay go through.
    registry: Arc<Registry>,
    /// The replay.
    run: ScriptRun,
    /// The steps fingerprinted.
    prints: Prints,
    /// The fingerprints taken, with their step.
    taken: Vec<(u64, String)>,
    /// The last step its system saw.
    seen: u64,
    /// Whether the stop was asked.
    stop_asked: bool,
    /// The final answers of the calls the replay took as answered by their first, `pending`
    /// (`frame.step`): their status and the step they were applied at.
    held: Vec<(Status, Option<u64>)>,
    /// Whether a final answer came since the replay last gave a line.
    held_answered: bool,
    /// The first refusal of the system, if any: the run fails on it.
    refused: Option<String>,
    /// The first step its system saw (the last is `seen`).
    first_step: Option<u64>,
    /// The steps its system did not see, each run of them as the step before and the step after:
    /// none in a run whose steps all played.
    gaps: Vec<(u64, u64)>,
    /// Why the hand gave the run up, if it did: the test fails on it.
    given_up: Option<String>,
    /// The lines of the script that pause the main track (`PAUSE`), read once.
    pauses: Vec<usize>,
    /// The lines of the script that play steps of the paused track (`STEP`), read once.
    steps: Vec<usize>,
    /// The pause the hand poses by hand, if it poses one.
    by_hand: Option<HandPause>,
    /// How long the hand holds the main track at rest after a pause of the script, before it
    /// gives the next line: zero, not at all.
    rest: Duration,
    /// Since when the track stands paused by the script, while the hand holds it at rest.
    rested_since: Option<Instant>,
    /// The rests the hand held whole.
    rests_held: u32,
}

/// The run going on, if one is.
static DRIVE: Mutex<Option<Drive>> = Mutex::new(None);

/// Held by each test that runs an engine: the run of the replay, the stage the module of the
/// game deposits and the registry of the host are one per process.
static ENGINES: Mutex<()> = Mutex::new(());

/// The host of the replay, at each step, after the systems of the game: the calls due given to
/// the queue of the main track, then the fingerprint of the world when the step asks one.
///
/// Ordered after each system of the game by name: an exclusive node is a barrier, but only its
/// order constraints place it after a given system, never the order of the modules.
#[system(
    module = "replay",
    exclusive,
    after = "demo.take_rules",
    after = "demo.spawn",
    after = "demo.advance",
    after = "demo.expire"
)]
fn drive_replay(world: &mut World) -> Result<(), EcsError> {
    let tick = world.resource::<SimClock>()?.tick;
    let mut held = DRIVE.locked();
    let Some(drive) = held.as_mut() else {
        return Ok(());
    };
    if drive.first_step.is_some() && tick.0 != drive.seen.saturating_add(1) {
        drive.gaps.push((drive.seen, tick.0));
    }
    drive.first_step.get_or_insert(tick.0);
    drive.seen = tick.0;
    drive.run.at_step(tick);
    // The script holds no checkpoint: the fingerprints are the host's.
    while drive.run.submit_due(&drive.registry, tick).is_some() {}
    if drive.prints.wants(tick.0) {
        match world.fingerprint(FingerprintForm::Layout) {
            Ok(print) => drive.taken.push((tick.0, print.to_string())),
            Err(refused) => {
                drive.refused.get_or_insert_with(|| refused.to_string());
            }
        }
    }
    Ok(())
}

/// The module of the host of the replay: its system alone.
struct ReplayHost;

impl ModuleDefinition for ReplayHost {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.system(&DRIVE_REPLAY);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(ReplayInstalled))
    }
}

/// The module of the host of the replay, installed: its state is the run's.
struct ReplayInstalled;

impl PreparedModule for ReplayInstalled {
    t3dd_module::installs_as_is!();
}

impl RunningModule for ReplayInstalled {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();
}

/// The host of the replay.
static REPLAY_HOST: ReplayHost = ReplayHost;

/// Its entry.
static REPLAY_ENTRY: PresentModule = PresentModule::new(
    ModuleName("replay"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &REPLAY_HOST,
);

/// At each service: the answers of the replay handed back to it, and the stop asked once the last
/// step is played, or once the replay stopped on a refusal.
fn serve(commands: &Registry) {
    if let Some(drive) = DRIVE.locked().as_mut() {
        look(drive, commands);
    }
}

/// What the hand of the host does at each of its looks, `started` the start of the run. Nothing
/// while no answer of the replay is awaited and the track plays its steps (`pausing`). Otherwise
/// the answers are handed back (no lot of service runs while the track stands paused); once the
/// track stands paused, the lines due at the step it plays next are given, as
/// its system would give them at that step. Past `RUN_DEADLINE`, or a paused track with no line
/// left to give, the run is given up: the track resumed, the stop asked, the reason noted for
/// the test.
fn hand_look(commands: &Registry, started: Instant) {
    let mut held = DRIVE.locked();
    let Some(drive) = held.as_mut() else {
        return;
    };
    if drive.stop_asked {
        return;
    }
    if started.elapsed() > RUN_DEADLINE {
        let reason = format!("still running after {RUN_DEADLINE:?}");
        return give_up(drive, commands, reason);
    }
    if holds_by_hand(drive, commands) {
        return;
    }
    if !pausing(drive) {
        return;
    }
    look(drive, commands);
    if drive.stop_asked || drive.run.answers_awaited() || !leaves_paused(drive) {
        return;
    }
    if holds_at_rest(drive) {
        return;
    }
    let next = TickIndex(drive.seen.saturating_add(1));
    drive.run.at_step(next);
    while drive.run.submit_due(commands, next).is_some() {}
    drive.held_answered = false;
    // Nothing given: the track would stand paused for ever.
    if !drive.run.answers_awaited() && leaves_paused(drive) {
        let reason = format!(
            "the track stands paused at step {} with no line due",
            next.0
        );
        give_up(drive, commands, reason);
    }
}

/// The pause by hand of `drive`, if it poses one: asked once its step is seen, between two
/// lines of the script; held `HAND_PAUSE_FOR` once the main track stands paused; then resumed.
/// Whether the hand holds it now: it gives no line meanwhile, and none is due.
fn holds_by_hand(drive: &mut Drive, commands: &Registry) -> bool {
    let Some(pause) = drive.by_hand else {
        return false;
    };
    let next = match pause {
        HandPause::From(step) => {
            if drive.seen < step || drive.run.answers_awaited() || leaves_paused(drive) {
                return false;
            }
            let _queued = answer(commands, PAUSE, "{}");
            HandPause::Asked
        }
        HandPause::Asked => {
            if !main_stands_paused(commands) {
                return true;
            }
            HandPause::Since(Instant::now())
        }
        HandPause::Since(since) => {
            if since.elapsed() < HAND_PAUSE_FOR {
                return true;
            }
            let _queued = answer(commands, RESUME, "{}");
            HandPause::Done
        }
        HandPause::Done => return false,
    };
    drive.by_hand = Some(next);
    true
}

/// Whether the hand of `drive` holds the main track at rest after a pause of the script: for
/// `rest` from the look that found it paused, then once more no more.
fn holds_at_rest(drive: &mut Drive) -> bool {
    let after_pause = drive
        .run
        .results()
        .last()
        .is_some_and(|last| drive.pauses.contains(&last.line));
    if drive.rest.is_zero() || !after_pause {
        return false;
    }
    let since = *drive.rested_since.get_or_insert_with(Instant::now);
    if since.elapsed() < drive.rest {
        return true;
    }
    drive.rested_since = None;
    drive.rests_held += 1;
    false
}

/// Whether the main track stands paused, as `frame.status` says it.
fn main_stands_paused(commands: &Registry) -> bool {
    answer(commands, "frame.status", "{}").is_some_and(|status| {
        status["result"]["tracks"].as_array().is_some_and(|tracks| {
            tracks
                .iter()
                .any(|track| track["main"] == true && track["state"] == "paused")
        })
    })
}

/// Whether the hand acts: an answer of the replay of `drive` is awaited, which may be that of a
/// line that pauses the track (no lot of service runs once it stands paused); the track stands
/// paused after a line; or steps are played one call at a time, whose final answer comes with
/// the track paused. Whatever the order of the boundary and the lots of service, every answer
/// is taken by the hand at its next look, and every line due at a paused track given then.
fn pausing(drive: &Drive) -> bool {
    drive.run.answers_awaited()
        || leaves_paused(drive)
        || drive
            .run
            .results()
            .last()
            .is_some_and(|last| drive.steps.contains(&last.line))
}

/// The answers of the replay of `drive` handed back to it; the stop asked once the last step is
/// played, or the run given up once the replay stopped.
fn look(drive: &mut Drive, commands: &Registry) {
    while let Some(envelope) = commands.take_outbound() {
        // The replay takes the first answer of a call held by its handler, `pending`, for its
        // result: the final one comes after, and is kept here.
        if !drive.run.collect(commands, &envelope) && envelope.invocation.source.run == REPLAY_RUN {
            drive
                .held
                .push((envelope.status, envelope.applied_at_tick.map(|tick| tick.0)));
            drive.held_answered = true;
        }
    }
    if drive.stop_asked {
        return;
    }
    if let Some(stopped) = drive.run.stopped() {
        let reason = format!("the replay stopped: {stopped}");
        return give_up(drive, commands, reason);
    }
    if drive.seen >= drive.prints.last() {
        drive.stop_asked = true;
        ask_stop(commands);
    }
}

/// Gives the run of `drive` up for `reason`: the track resumed, should it stand paused, then the
/// stop asked.
fn give_up(drive: &mut Drive, commands: &Registry, reason: String) {
    drive.given_up.get_or_insert(reason);
    drive.stop_asked = true;
    let _resumed = answer(commands, RESUME, "{}");
    ask_stop(commands);
}

/// Whether the last line the replay of `drive` answered leaves the main track paused: a pause
/// played; or steps played one call at a time (`frame.step`), either their final answer come
/// after a first `pending` (`held_answered`), or their first answer `Done` already.
fn leaves_paused(drive: &Drive) -> bool {
    let Some(last) = drive.run.results().last() else {
        return false;
    };
    (drive.pauses.contains(&last.line) && last.status == Status::Done)
        // Steps played: their final answer came, or their first was final already.
        || (drive.steps.contains(&last.line)
            && (drive.held_answered || last.status == Status::Done))
}

/// The lines of `script` that call `name`.
fn lines_calling(script: &Script, name: &str) -> Vec<usize> {
    script
        .lines
        .iter()
        .filter_map(|line| match line {
            ScriptLine::Call(call) if call.name == name => Some(call.line),
            _ => None,
        })
        .collect()
}

/// The module of the tests, which serves.
static SERVED: Served = Served(serve, nothing_at_stop);

/// Its entry.
static SERVED_ENTRY: PresentModule = present(&SERVED);

/// The module of the game.
static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

/// The modules of the engine of the test: the game's, the host of the replay, the module of
/// the tests.
static PRESENT: [&PresentModule; 3] = [&GAME, &REPLAY_ENTRY, &SERVED_ENTRY];

/// A line of the script as a run answered it: its line, its status, the step it was applied at.
type LineAnswer = (usize, Status, serde_json::Value);

/// What a run gave: its fingerprints, the answer of each line of the script, and the final
/// answers of the calls held.
struct Replayed {
    /// The first step and the last its system saw, and the steps it did not see.
    steps: (Option<u64>, Option<u64>, Vec<(u64, u64)>),
    prints: Vec<(u64, String)>,
    lines: Vec<LineAnswer>,
    held: Vec<(Status, Option<u64>)>,
    /// Whether the hand held its pause by hand and resumed the track.
    paused_by_hand: bool,
    /// The rests the hand held whole after a pause of the script.
    rests_held: u32,
}

/// The script of the example, read.
fn script() -> Script {
    Script::parse(SCRIPT).unwrap_or_else(|error| panic!("the script of the example reads: {error}"))
}

/// The script of the example played in the clock mode `mode`, `prints` its fingerprints, paused
/// by hand once its system saw the step `by_hand`, when given.
fn replayed(mode: &str, prints: Prints, by_hand: Option<u64>) -> Replayed {
    replayed_script(SCRIPT, (mode, prints), by_hand, Duration::ZERO)
}

/// The script `text` played in the clock mode and with the fingerprints of `run`, paused by hand
/// once its system saw the step `by_hand`, when given, and held at rest `rest` after each of its
/// pauses.
fn replayed_script(
    text: &str,
    (mode, prints): (&str, Prints),
    by_hand: Option<u64>,
    rest: Duration,
) -> Replayed {
    let folder = Folder::new();
    let clock = format!("{CLOCK_MODE}{mode}");
    let (engine, registry) = started(
        &folder,
        &PRESENT,
        &[
            &clock,
            SPAWN_PER_STEP,
            LIFESPAN_STEPS,
            SESSION_SEED,
            ONE_WORKER,
            SLEEP_OFF,
        ],
    );
    // Set before the run, whose first step is the first of the replay.
    let script =
        Script::parse(text).unwrap_or_else(|error| panic!("the script of the run reads: {error}"));
    let pauses = lines_calling(&script, PAUSE);
    let steps = lines_calling(&script, STEP);
    *DRIVE.locked() = Some(Drive {
        registry: Arc::clone(&registry),
        run: ScriptRun::new(
            script,
            REPLAY_RUN,
            Grants::interface().grant_all(),
            STOP_ON_ERROR,
        ),
        prints,
        taken: Vec::new(),
        seen: 0,
        stop_asked: false,
        held: Vec::new(),
        held_answered: false,
        refused: None,
        first_step: None,
        gaps: Vec::new(),
        given_up: None,
        pauses,
        steps,
        by_hand: by_hand.map(HandPause::From),
        rest,
        rested_since: None,
        rests_held: 0,
    });
    // The hand of the host: while the track stands paused, neither its steps nor its lots of
    // service run, and the lines that resume it are given from here.
    let hand = Hand::start(registry);
    run_to_its_stop(engine);
    let drive = hand
        .finish()
        .unwrap_or_else(|| panic!("{mode}: the run kept its replay"));
    if let Some(reason) = drive.given_up {
        panic!(
            "{mode}: the run was given up ({reason}) at step {}, {} fingerprints taken",
            drive.seen,
            drive.taken.len()
        );
    }
    if let Some(refused) = drive.refused {
        panic!("{mode}: a fingerprint was refused: {refused}");
    }
    if let Some(stopped) = drive.run.stopped() {
        panic!("{mode}: the replay stopped: {stopped}");
    }
    // A run cut short to name a step ends before the last lines of the script.
    if matches!(prints, Prints::Interval) {
        assert!(
            drive.run.is_done(),
            "{mode}: the replay ended within its run"
        );
    }
    let lines = drive
        .run
        .results()
        .iter()
        .map(|line| {
            let envelope: serde_json::Value = serde_json::from_str(&line.envelope)
                .unwrap_or_else(|error| panic!("{mode}: an envelope is JSON: {error}"));
            (line.line, line.status, envelope["applied_at_tick"].clone())
        })
        .collect();
    Replayed {
        steps: (
            drive.first_step,
            drive.first_step.map(|_| drive.seen),
            drive.gaps,
        ),
        prints: drive.taken,
        lines,
        held: drive.held,
        paused_by_hand: matches!(drive.by_hand, Some(HandPause::Done)),
        rests_held: drive.rests_held,
    }
}

/// The hand of the host, a thread of the test, and what ends it: dropped, even by a panic of the
/// run, it stops its thread and takes the replay out of `DRIVE`, so that nothing waits on it.
struct Hand {
    running: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Hand {
    /// The hand started on `registry`.
    fn start(registry: Arc<Registry>) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let thread = {
            let running = Arc::clone(&running);
            std::thread::spawn(move || {
                let started = Instant::now();
                while running.load(Ordering::Acquire) {
                    hand_look(&registry, started);
                    std::thread::sleep(HAND_PERIOD);
                }
            })
        };
        Self {
            running,
            thread: Some(thread),
        }
    }

    /// Stops the hand, then gives the replay of the run.
    fn finish(mut self) -> Option<Drive> {
        self.stop();
        DRIVE.locked().take()
    }

    /// Stops the thread and waits for it; its panic fails the test, unless one is unwinding.
    fn stop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
            && !std::thread::panicking()
        {
            panic!("the hand of the host failed");
        }
    }
}

impl Drop for Hand {
    fn drop(&mut self) {
        self.stop();
        drop(DRIVE.locked().take());
    }
}

/// The first step at which the fingerprints of `first` and `second` differ, among those both
/// took; `None` when none does.
fn first_difference<'a>(
    first: &'a Replayed,
    second: &'a Replayed,
) -> Option<(u64, &'a str, &'a str)> {
    first
        .prints
        .iter()
        .zip(&second.prints)
        .find(|((at, one), (other_at, other))| at != other_at || one != other)
        .map(|((at, one), (_, other))| (*at, one.as_str(), other.as_str()))
}

#[test]
fn replay_is_exact_across_rates() {
    let _alone = ENGINES.locked();
    let realtime = replayed(REALTIME, Prints::Interval, None);
    let fastest = replayed(FASTEST, Prints::Interval, None);
    let expected = usize::try_from(STEPS / FINGERPRINT_EVERY + 1).unwrap_or(usize::MAX);
    let calls = script().lines.len();
    for (mode, run) in [(REALTIME, &realtime), (FASTEST, &fastest)] {
        let (first, last, gaps) = &run.steps;
        assert!(
            run.prints.len() >= expected,
            "{mode}: a fingerprint every {FINGERPRINT_EVERY} steps up to {STEPS}: {} taken, \
             from step {:?} to {:?}; steps seen from {first:?} to {last:?}, not seen: {gaps:?}",
            run.prints.len(),
            run.prints.first().map(|(at, _)| at),
            run.prints.last().map(|(at, _)| at),
        );
        assert_eq!(run.lines.len(), calls, "{mode}: every line answered");
        let held = run
            .lines
            .iter()
            .filter(|(_, status, _)| *status == Status::Pending);
        assert_eq!(
            held.count(),
            run.held.len(),
            "{mode}: every call held answered"
        );
        for (line, status, _) in &run.lines {
            assert!(
                matches!(status, Status::Done | Status::Pending),
                "{mode}: line {line} played"
            );
        }
        for (status, _) in &run.held {
            assert_eq!(*status, Status::Done, "{mode}: a call held played");
        }
    }
    assert_eq!(
        (&realtime.lines, &realtime.held),
        (&fastest.lines, &fastest.held),
        "each call applied at the same step in both runs"
    );
    let Some((at, one, other)) = first_difference(&realtime, &fastest) else {
        return;
    };
    // At the first fingerprint, no step before it to narrow from.
    assert_ne!(
        at, 0,
        "the worlds differ at their first fingerprint ({one} against {other})"
    );
    // The last fingerprints equal, and the first that differs: both runs played again with a
    // fingerprint at every step between, to name the first step that differs.
    let after = at.saturating_sub(FINGERPRINT_EVERY);
    let narrow = Prints::EachStepIn(after, at);
    let again = (
        replayed(REALTIME, narrow, None),
        replayed(FASTEST, narrow, None),
    );
    match first_difference(&again.0, &again.1) {
        Some((step, one_step, other_step)) => panic!(
            "the worlds differ from step {step} (real time {one_step}, as fast as possible \
             {other_step}): equal at step {after}, different at step {at} ({one} against {other})"
        ),
        None => panic!(
            "the worlds differ at step {at} ({one} against {other}), equal at step {after}; \
             played again step by step, no step differs: the difference does not come back"
        ),
    }
}

#[test]
fn the_script_of_the_example_is_dated() {
    let mut last = 0;
    for line in &script().lines {
        let ScriptLine::Call(call) = line else {
            panic!("the script holds calls only");
        };
        let tick = call
            .tick
            .unwrap_or_else(|| panic!("line {}: dated", call.line));
        assert!(
            tick >= last,
            "line {}: in the order of the steps",
            call.line
        );
        assert!(tick < STEPS, "line {}: within the run", call.line);
        last = tick;
    }
}

#[test]
fn a_pause_by_hand_during_a_replay_changes_nothing_of_the_world() {
    let _alone = ENGINES.locked();
    let reference = replayed(FASTEST, Prints::Interval, None);
    let paused = replayed(FASTEST, Prints::Interval, Some(HAND_PAUSE_FROM));
    assert!(
        paused.paused_by_hand,
        "the hand paused the main track and resumed it"
    );
    assert!(
        paused.steps.2.is_empty(),
        "no step skipped: {:?}",
        paused.steps.2
    );
    assert_eq!(
        (&paused.lines, &paused.held),
        (&reference.lines, &reference.held),
        "each call applied at the same step"
    );
    if let Some((at, one, other)) = first_difference(&reference, &paused) {
        panic!("the worlds differ at step {at} ({one} against {other} after a pause by hand)");
    }
    assert_eq!(paused.prints.len(), reference.prints.len());
}

/// The script of the mode « rest then resume » of the example, as its file holds it: the main
/// track paused at step 120, then 120 steps played at once (`frame.step`), then resumed. The
/// swarm of the example is born and moves at every step, so it never rests by itself: its rest
/// is this pause, which the host holds as long as the rest it measures.
const REST_SCRIPT: &str = include_str!("../scripts/frame-rest-then-resume.jsonl");

/// Fixed (test): the rest the host holds, the middle of those of the bench of the first step
/// after a rest (0.2, 1 and 5 s).
const REST: Duration = Duration::from_secs(1);

/// Fixed (test): the last step of the run: those of the script, then a second of steps.
const REST_RUN_LAST: u64 = 360;

#[test]
fn rest_then_resume_plays_its_steps() {
    let _alone = ENGINES.locked();
    let started_at = Instant::now();
    let run = replayed_script(
        REST_SCRIPT,
        (
            REALTIME,
            Prints::EachStepIn(REST_RUN_LAST - 1, REST_RUN_LAST),
        ),
        None,
        REST,
    );
    assert_eq!(run.rests_held, 1, "the host held the rest once");
    assert!(started_at.elapsed() >= REST, "the run rested");
    let (first, last, gaps) = &run.steps;
    assert!(gaps.is_empty(), "no step skipped: {gaps:?}");
    assert!(
        first.is_some_and(|first| first <= 1) && last.is_some_and(|last| last >= REST_RUN_LAST),
        "steps seen from {first:?} to {last:?}"
    );
    let lines = Script::parse(REST_SCRIPT).map_or(0, |script| script.lines.len());
    assert_eq!(run.lines.len(), lines, "every line answered");
    for (status, applied) in &run.held {
        assert_eq!(
            *status,
            Status::Done,
            "the steps after the rest played ({applied:?})"
        );
    }
}
