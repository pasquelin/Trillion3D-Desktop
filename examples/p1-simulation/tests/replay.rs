//! The exact replay (design `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/`, §3.11 and §12;
//! spec 092): the script of the example
//! (`scripts/frame-replay.jsonl`) played over 10 000 steps of the module of the game, once in
//! real time at 120 steps a second, once as fast as possible, on one worker of frame, the sleep
//! off, gives the same world: the same fingerprint every 100 steps, and every call applied at the
//! same step.
//!
//! The replay is driven by its host at each step, as `ScriptRun` asks: a system of the tests,
//! exclusive, after the systems of the game, gives the calls due at the next step to the queue of
//! the main track (applied at the boundary of that step, whatever the lots the clock makes; a game
//! action dated at it) and, every `FINGERPRINT_EVERY` steps, takes the fingerprint of the world
//! (`layout`: every entity, its generation and its values). The module of the tests served at each
//! lot hands the answers back to the replay and asks the stop once the last step is played. The
//! script pauses the track twice, plays steps one call at a time and resumes it: while the track is
//! paused neither a step nor a lot of service runs, so the hand of the host, a thread of the test,
//! gives the lines due at the step the track counts next, as `script.run` reads it, whatever the
//! time the pause lasted. A pause the script records is replayed at its step, and changes nothing
//! of the world (spec 092, point 3). The game action of the example (`demo.move`) joins the script
//! once the main track of the host holds its table of players (spec 343, point 7). A game action
//! dated within steps played at once (`frame.step`) applies at its step, and the replay goes on:
//! the line of `frame.step` waits for its final answer, never its first, `pending`.
//!
//! A pause posed by hand during a replay, outside its script, changes the hour, never the
//! world: the hand pauses the main track between two lines, holds it, resumes it, and the run
//! gives the same answers and the same fingerprints as a run without it (spec 343, point 7).
//!
//! Image by image (design §3.16 point 2, plan of tests, « image par image »): the script
//! `scripts/frame-lockstep.jsonl` asks lockstep of the main track at step 120, once the stage of
//! trial is there; the track takes it once the version of the setting reached its world. Played on
//! one worker of frame, then on eight, each step turning for a time drawn at random, the
//! fingerprint of each image of the stage is the same, no image is skipped, lockstep drops no
//! time: the image is a function of its number alone. The way of offline rendering, where a frame
//! advances a fixed time whatever the real time and the duration of the frame, with one step more:
//! the mode is taken at a boundary while the game plays, and asks no restart.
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

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use p1_simulation::output_stage::{self, ShownPrint, TrialReadout};
use p1_simulation::world_demo;
use t3dd_base::mix::xorshift;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName};
use t3dd_command::{Grants, Registry, Script, ScriptLine, ScriptRun, Status};
use t3dd_ecs::{EcsError, FingerprintForm, World, system};
use t3dd_frame::clock::{ClockMode, SimClock};
use t3dd_frame::settings::FrameTimeSettings;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule, ServiceContext, StartOutput,
};

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Fixed (test): the steps each run plays, the count of the design (§12).
const STEPS: u64 = 10_000;

/// Fixed (test): the steps between two fingerprints of a run, the interval of the design (§12).
const FINGERPRINT_EVERY: u64 = 100;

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
    /// What a run image by image follows, when the run is one.
    images: Option<ImageByImage>,
}

impl Drive {
    /// The last step the run plays before its stop is asked.
    fn last(&self) -> u64 {
        self.images
            .as_ref()
            .map_or(self.prints.last(), ImageByImage::last)
    }
}

/// The run going on, if one is.
static DRIVE: Mutex<Option<Drive>> = Mutex::new(None);

/// Held by each test that runs an engine: the run of the replay, the stage the module of the
/// game deposits and the registry of the host are one per process.
static ENGINES: Mutex<()> = Mutex::new(());

/// The host of the replay, at each step, after the systems of the game: the calls due at the
/// next step given to the queue of the main track, the step the track plays next, as
/// `script.run` gives them, then the fingerprint of the world when the step asks one.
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
    if let Some(images) = drive.images.as_mut() {
        images.at_step(world, tick.0, &drive.registry);
    }
    let next = drive.run.step_now(&drive.registry);
    drive.run.at_step(next);
    // The script holds no checkpoint: the fingerprints are the host's.
    while drive.run.submit_due(&drive.registry, next).is_some() {}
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

/// The state of the draw of the durations of the steps of a run in lockstep: 0, no draw.
static JITTER: AtomicU64 = AtomicU64::new(0);

/// Fixed (test): the longest a step of a run in lockstep turns for, drawn at each step.
const JITTER_MOST_NS: u64 = 20_000;

/// Turns each step for a time drawn at random, when a run in lockstep draws one: each image, its
/// step then its drawing, lasts a time no run repeats.
#[system(module = "replay", exclusive, after = "replay.drive_replay")]
fn jitter_step(_world: &mut World) -> Result<(), EcsError> {
    let mut state = JITTER.load(Ordering::Acquire);
    if state == 0 {
        return Ok(());
    }
    let turn = u128::from(xorshift(&mut state) % JITTER_MOST_NS);
    JITTER.store(state, Ordering::Release);
    let started = Instant::now();
    while started.elapsed().as_nanos() < turn {
        core::hint::spin_loop();
    }
    Ok(())
}

/// The module of the host of the replay: its systems.
struct ReplayHost;

impl ModuleDefinition for ReplayHost {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.system(&DRIVE_REPLAY);
        declared.system(&JITTER_STEP);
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
/// track stands paused, the lines due at the step it counts next are given, as `script.run`
/// gives them. Past `RUN_DEADLINE`, or a paused track with no line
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
    // The step `script.run` gives its lines at, read where it reads it.
    let next = drive.run.step_now(commands);
    drive.run.at_step(next);
    while drive.run.submit_due(commands, next).is_some() {}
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
    main_track(commands).is_some_and(|track| track["state"] == "paused")
}

/// The main track, as `frame.status` says it at once.
fn main_track(commands: &Registry) -> Option<serde_json::Value> {
    answer(commands, "frame.status", "{}")?["result"]["tracks"]
        .as_array()?
        .iter()
        .find(|track| track["main"] == true)
        .cloned()
}

/// Whether the hand acts: an answer of the replay of `drive` is awaited, which may be that of a
/// line that pauses the track (no lot of service runs once it stands paused), or the final answer
/// of steps played one call at a time, which comes with the track paused; or the track stands
/// paused after a line. Whatever the order of the boundary and the lots of service, every answer
/// is taken by the hand at its next look, and every line due at a paused track given then.
fn pausing(drive: &Drive) -> bool {
    drive.run.answers_awaited() || leaves_paused(drive)
}

/// The answers of the replay of `drive` handed back to it; the stop asked once the last step is
/// played, or the run given up once the replay stopped.
fn look(drive: &mut Drive, commands: &Registry) {
    while let Some(envelope) = commands.take_outbound() {
        // Another answer than the replay's is no answer of a line.
        drive.run.collect(commands, &envelope);
    }
    if drive.stop_asked {
        return;
    }
    if let Some(stopped) = drive.run.stopped() {
        let reason = format!("the replay stopped: {stopped}");
        return give_up(drive, commands, reason);
    }
    if drive.seen >= drive.last() {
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
/// played, or steps played one call at a time (`frame.step`), its result their final answer.
fn leaves_paused(drive: &Drive) -> bool {
    let Some(last) = drive.run.results().last() else {
        return false;
    };
    (drive.pauses.contains(&last.line) || drive.steps.contains(&last.line))
        && last.status == Status::Done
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

/// Fixed (test): how long the slow module takes to install: many times the share of a lot of
/// service at any rate of the steps, so that the share is past whatever the machine.
const SLOW_INSTALL: Duration = Duration::from_millis(100);

/// A module whose installation lasts `SLOW_INSTALL`: what a loaded machine makes of any other.
struct SlowInstall;

impl ModuleDefinition for SlowInstall {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Self))
    }
}

impl PreparedModule for SlowInstall {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        std::thread::sleep(SLOW_INSTALL);
        Ok(self)
    }
}

impl RunningModule for SlowInstall {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();
}

/// The slow module.
static SLOW_INSTALL_MODULE: SlowInstall = SlowInstall;

/// Its entry, under a name that installs it first: the modules of a rank go by name.
static SLOW_INSTALL_ENTRY: PresentModule = PresentModule::new(
    ModuleName("a_slow_install"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &SLOW_INSTALL_MODULE,
);

/// The modules of the engine of the test, the slow one installed before the others.
static PRESENT_AFTER_SLOW: [&PresentModule; 4] =
    [&SLOW_INSTALL_ENTRY, &GAME, &REPLAY_ENTRY, &SERVED_ENTRY];

/// A line of the script as a run answered it: its line, its status, the step it was applied at.
type LineAnswer = (usize, Status, serde_json::Value);

/// What a run gave: its fingerprints and the answer of each line of the script.
struct Replayed {
    /// The first step and the last its system saw, and the steps it did not see.
    steps: (Option<u64>, Option<u64>, Vec<(u64, u64)>),
    prints: Vec<(u64, String)>,
    lines: Vec<LineAnswer>,
    /// Whether the hand held its pause by hand and resumed the track.
    paused_by_hand: bool,
    /// The rests the hand held whole after a pause of the script.
    rests_held: u32,
}

/// The script of the example, read.
fn script() -> Script {
    Script::parse(SCRIPT).unwrap_or_else(|error| panic!("the script of the example reads: {error}"))
}

/// The number of a replay the test drives, the registry's to give: never 0, nor that of a source
/// or of a replay of `script.run`, so that the answers of its calls come back to the test.
fn replay_number(registry: &Registry) -> u32 {
    registry
        .take_source_number()
        .unwrap_or_else(|| panic!("the registry has a number left for the replay"))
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
    run: (&str, Prints),
    by_hand: Option<u64>,
    rest: Duration,
) -> Replayed {
    replayed_among(&PRESENT, text, run, by_hand, rest)
}

/// `replayed_script`, the engine started with the modules `present`.
fn replayed_among(
    present: &'static [&'static PresentModule],
    text: &str,
    (mode, prints): (&str, Prints),
    by_hand: Option<u64>,
    rest: Duration,
) -> Replayed {
    let folder = Folder::new();
    let clock = format!("{CLOCK_MODE}{mode}");
    let (engine, registry) = started(
        &folder,
        present,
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
            replay_number(&registry),
            Grants::interface().grant_all(),
            STOP_ON_ERROR,
        ),
        prints,
        taken: Vec::new(),
        seen: 0,
        stop_asked: false,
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
        images: None,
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
    assert_eq!(
        (drive.first_step, drive.gaps.as_slice()),
        (Some(0), [].as_slice()),
        "{mode}: the systems of the modules see every step, from the first"
    );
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

/// A pause by hand during the replay changes nothing of the world of `reference`, the same run
/// without it.
fn assert_a_pause_by_hand_changes_nothing(reference: &Replayed) {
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
        paused.lines, reference.lines,
        "each call applied at the same step after a pause by hand"
    );
    if let Some((at, one, other)) = first_difference(reference, &paused) {
        panic!("the worlds differ at step {at} ({one} against {other} after a pause by hand)");
    }
    assert_eq!(
        paused.prints.len(),
        reference.prints.len(),
        "as many fingerprints after a pause by hand"
    );
}

/// The script gives the same world in real time, as fast as possible, and as fast as possible with
/// a pause by hand. One test: the three are compared to the same run as fast as possible, which
/// is long.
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
        for (line, status, _) in &run.lines {
            assert_eq!(*status, Status::Done, "{mode}: line {line} played");
        }
    }
    assert_eq!(
        realtime.lines, fastest.lines,
        "each call applied at the same step in both runs"
    );
    let Some((at, one, other)) = first_difference(&realtime, &fastest) else {
        assert_a_pause_by_hand_changes_nothing(&fastest);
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

/// Fixed (test): the last step of the run with a slow module: a few lots of steps.
const SLOW_INSTALL_LAST: u64 = 40;

/// A module slow to install takes no step from the modules installed after it: no step plays
/// until every module of the launch is installed (`004-point-de-service-et-publication.md`,
/// §3.8), in both modes of the clock. The fingerprints are those of a run without it.
#[test]
fn a_module_slow_to_install_takes_no_step_from_the_others() {
    let _alone = ENGINES.locked();
    let prints = Prints::EachStepIn(0, SLOW_INSTALL_LAST);
    let reference = replayed(FASTEST, prints, None);
    for mode in [REALTIME, FASTEST] {
        let run = (mode, prints);
        let slow = replayed_among(&PRESENT_AFTER_SLOW, SCRIPT, run, None, Duration::ZERO);
        if let Some((at, one, other)) = first_difference(&reference, &slow) {
            panic!("{mode}: the worlds differ at step {at} ({one} against {other})");
        }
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

/// Fixed (test): the step of a game action of the script played while a `frame.step` of the
/// script plays its steps at once (from step 3 001 to 3 030).
const MOVE_DURING_STEPS_AT: u64 = 3_010;

/// That game action, dated at `MOVE_DURING_STEPS_AT`, on a mover alive at its step (4 births a
/// step, each living 3 600 steps).
fn move_during_steps() -> String {
    format!(
        r#"{{"call":"demo.move","args":{{"entity":"200v1","metres_per_second":[0.0,0.0,1.5]}},"track":0,"tick":{MOVE_DURING_STEPS_AT}}}"#
    )
}

/// Fixed (test): the last step of the run with it: the line that resumes the track played, and a
/// few steps after it.
const MOVE_DURING_STEPS_LAST: u64 = 3_040;

/// `text`, with `line` after each line that calls `name`.
fn with_line_after(text: &str, name: &str, line: &str) -> String {
    let call = format!("\"call\":\"{name}\"");
    let mut out = String::new();
    for each in text.lines() {
        out.push_str(each);
        out.push('\n');
        if each.contains(&call) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[test]
fn a_game_action_during_steps_played_at_once_lets_the_replay_go_on() {
    let _alone = ENGINES.locked();
    let text = with_line_after(SCRIPT, STEP, &move_during_steps());
    let last = MOVE_DURING_STEPS_LAST;
    let run = replayed_script(
        &text,
        (FASTEST, Prints::EachStepIn(last - 1, last)),
        None,
        Duration::ZERO,
    );
    let (first, seen, gaps) = &run.steps;
    assert!(gaps.is_empty(), "no step skipped: {gaps:?}");
    assert!(
        seen.is_some_and(|seen| seen >= last),
        "the track resumed after its steps: steps seen up to {seen:?}"
    );
    for (line, status, applied) in &run.lines {
        assert_eq!(*status, Status::Done, "line {line} played ({applied})");
    }
    let script = Script::parse(&text).unwrap_or_else(|error| panic!("the script reads: {error}"));
    let moved = script
        .lines
        .iter()
        .find_map(|line| match line {
            ScriptLine::Call(call) if call.tick == Some(MOVE_DURING_STEPS_AT) => Some(call.line),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the script holds the game action"));
    // The replay starts at the step after the first its system saw: the action applied at its
    // recorded step from there, within the steps played at once.
    let start = first.map(|first| first + 1);
    let applied = run
        .lines
        .iter()
        .find(|(line, _, _)| *line == moved)
        .and_then(|(_, _, applied)| applied.as_u64());
    assert_eq!(
        applied,
        start.map(|start| start + MOVE_DURING_STEPS_AT),
        "the game action applied at its step"
    );
    let resumes = lines_calling(&script, RESUME);
    assert!(
        run.lines.iter().any(|(line, _, _)| resumes.contains(line)),
        "the line that resumes the track played"
    );
}

/// Fixed (test): the images in lockstep the design counts (plan of tests,
/// `002-boucle-d-image/011-plan-de-tests-et-mesures.md`, its row « image par image »), played at
/// each run, some 55 seconds for each of the two runs in a build for development (spec 343,
/// precision 18, choice of the maintainer of 2026-12-18).
const LOCKSTEP_IMAGES: u64 = 100_000;

/// The script image by image of the example, as its file holds it: the main track is asked
/// lockstep at step 120, once the module of the game has deposited the stage of trial (a start
/// in lockstep with no stage yet is refused, `frame.lockstep_needs_output`).
const LOCKSTEP_SCRIPT: &str = include_str!("../scripts/frame-lockstep.jsonl");

/// Fixed (test): the step at which the script image by image asks lockstep, as it says it.
const LOCKSTEP_FROM: u64 = 120;

/// Fixed (test): the most steps between the line that asks lockstep and the last one that may play in
/// real time. A few steps on a machine at rest, some tens under load: a version of the settings
/// that comes thousands of steps late is a fault of the engine, not of the load.
const SWITCH_MOST: u64 = 5_000;

/// Fixed (test): the steps of an image in lockstep: the stage of trial draws at the cadence of the
/// project, the rate of the steps, so the rule `auto` gives one step per image.
const STEPS_PER_IMAGE: u64 = 1;

/// Fixed (test): eight workers of frame, the second run of the design (§12).
const EIGHT_WORKERS: &str = "--set=task.frame_workers=8";

/// Fixed (test): one mover born at each step, living five seconds of steps: a swarm that moves at
/// every image and stays small enough for 10⁵ images.
const SMALL_SWARM: [&str; 2] = [
    "--set=demo.spawn_per_step=1",
    "--set=demo.lifespan_steps=600",
];

/// Fixed (test): the seeds of the durations drawn for the steps of the two runs.
const JITTER_SEEDS: [u64; 2] = [0x9E37_79B9_7F4A_7C15, 0xD1B5_4A32_D192_ED03];

/// Fixed (test): how long the host is held from its processor in lockstep, some thousands of images
/// of this swarm; and the images it plays, more than the sixteen thousand the ring of the
/// fingerprints holds by default.
const HOST_HELD: Duration = Duration::from_secs(1);
const HELD_IMAGES: u64 = 20_000;

/// What the host follows of a run image by image, at each of its steps.
struct ImageByImage {
    /// The images in lockstep it shows at least before its stop.
    asked: u64,
    /// The stage of the run before, if any: never read for this run.
    before: Option<Arc<TrialReadout>>,
    /// The fingerprints of its images, the oldest first.
    prints: Vec<ShownPrint>,
    /// The last step that may have played in real time, once lockstep reached the copies of the
    /// world. A call that sets a value is answered at its step, but the version it makes reaches
    /// the world by the lots of service, at a later boundary: how many steps later depends on the
    /// load of the machine, so that boundary is read, never supposed. The conductor reads the mode
    /// when the lot that applied it comes back, and the track takes it before its next lot: the
    /// steps left of that lot, `max_ticks_per_job` at most with the step of the boundary, still
    /// play in real time.
    settled: Option<u64>,
    /// The main track as `frame.status` says it at the first step past `settled`. Real time drops
    /// the lag of a loaded machine, as designed: what it dropped before the switch is told apart
    /// from what lockstep would drop. What would be dropped at the switch itself, before the first
    /// step past `settled`, is not seen.
    entered: Option<serde_json::Value>,
    /// How long it is held from its processor, once, at its first step past `settled`.
    held: Option<Duration>,
}

impl ImageByImage {
    /// At the step `tick`, in the graph of the step: the fingerprints shown since the step
    /// before, then the boundary of the switch. No image runs ahead of the steps, so the ring of
    /// the stage never holds more than the images between two steps: a thread apart, which the
    /// workers of the engine pass by their priority, may be kept from its processor for more
    /// images than the ring holds.
    fn at_step(&mut self, world: &World, tick: u64, registry: &Registry) {
        if self.settled.is_some_and(|settled| tick > settled)
            && let Some(held) = self.held.take()
        {
            std::thread::sleep(held);
        }
        self.take_prints();
        match self.settled {
            None if lockstep_applied(world) => {
                self.settled = main_track(registry)
                    .and_then(|track| count_of(&track["max_ticks_per_job"]))
                    .map(|lot| tick + lot - 1);
            }
            Some(settled) if tick > settled && self.entered.is_none() => {
                self.entered = main_track(registry);
            }
            _ => {}
        }
    }

    /// The fingerprints the stage of this run holds, taken out of its ring.
    fn take_prints(&mut self) {
        if let Some(shared) = served_since(self.before.as_ref()) {
            while let Some(print) = shared.next_print() {
                self.prints.push(print);
            }
        }
    }

    /// The last step it plays before its stop is asked: the images asked, and one more step,
    /// since the image of a step is shown before the next step plays.
    fn last(&self) -> u64 {
        self.settled.unwrap_or(LOCKSTEP_FROM) + self.asked * STEPS_PER_IMAGE + 1
    }
}

/// Whether the copies of `world` hold lockstep, the mode its next lot is played in.
fn lockstep_applied(world: &World) -> bool {
    let mut applied = false;
    let _busy = world.with_settings(FrameTimeSettings::DECL, &mut |copy, _| {
        applied = t3dd_reflect::value_as::<FrameTimeSettings>(copy)
            .is_some_and(|time| time.clock_mode == ClockMode::Lockstep);
    });
    applied
}

/// What a run in lockstep showed: the fingerprint of each image, the fingerprints the ring of
/// the stage let go, the last step that may have played in real time, and the main track as
/// `frame.status` said it once in lockstep, then after the run.
struct LockstepRun {
    prints: Vec<ShownPrint>,
    lost: u64,
    settled: Option<u64>,
    entered: Option<serde_json::Value>,
    track: serde_json::Value,
}

/// The durations drawn for the steps of a run in lockstep, ended when it drops, a failure
/// included.
struct Jitter;

impl Drop for Jitter {
    fn drop(&mut self) {
        JITTER.store(0, Ordering::Release);
    }
}

/// A run of the script image by image, in real time until it passes to lockstep (a clock mode
/// given on the command line would hold over the script), then `images` images in lockstep, on
/// `workers`, its steps turning for times drawn from `seed`. The host asks the stop once
/// `images` images are shown in lockstep, whatever the step of the switch, and is held from its
/// processor for `held` once in lockstep. `more`: arguments given after the others.
fn lockstep_run(
    images: u64,
    workers: &str,
    seed: u64,
    held: Option<Duration>,
    more: &[&str],
) -> LockstepRun {
    let folder = Folder::new();
    let [spawn, lifespan] = SMALL_SWARM;
    JITTER.store(seed, Ordering::Release);
    let jitter = Jitter;
    let before = output_stage::last_served();
    let mut arguments = vec![spawn, lifespan, SESSION_SEED, workers, SLEEP_OFF];
    arguments.extend_from_slice(more);
    let (engine, registry) = started(&folder, &PRESENT, &arguments);
    let script = Script::parse(LOCKSTEP_SCRIPT)
        .unwrap_or_else(|error| panic!("the script image by image reads: {error}"));
    // The host gives the line of the script at its step; no fingerprint of the world.
    *DRIVE.locked() = Some(Drive {
        registry: Arc::clone(&registry),
        run: ScriptRun::new(
            script,
            replay_number(&registry),
            Grants::interface().grant_all(),
            STOP_ON_ERROR,
        ),
        prints: Prints::EachStepIn(u64::MAX, u64::MAX),
        taken: Vec::new(),
        seen: 0,
        stop_asked: false,
        refused: None,
        first_step: None,
        gaps: Vec::new(),
        given_up: None,
        pauses: Vec::new(),
        steps: Vec::new(),
        by_hand: None,
        rest: Duration::ZERO,
        rested_since: None,
        rests_held: 0,
        images: Some(ImageByImage {
            asked: images,
            before: before.clone(),
            prints: Vec::new(),
            settled: None,
            entered: None,
            held,
        }),
    });
    run_to_its_stop(engine);
    drop(jitter);
    let mut drive = DRIVE
        .locked()
        .take()
        .unwrap_or_else(|| panic!("the run kept its script"));
    assert_eq!(drive.given_up, None, "the run went to its stop");
    assert!(drive.run.is_done(), "the script image by image played");
    assert!(
        drive
            .run
            .results()
            .iter()
            .all(|line| line.status == Status::Done),
        "the main track was asked to pass to lockstep"
    );
    assert_eq!(drive.first_step, Some(0), "its system saw the first step");
    assert!(drive.gaps.is_empty(), "no step skipped: {:?}", drive.gaps);
    let mut images = drive
        .images
        .take()
        .unwrap_or_else(|| panic!("the run kept its images"));
    // The images of its last steps.
    images.take_prints();
    let lost = served_since(before.as_ref()).map_or(0, |shared| shared.prints_lost());
    let track = main_track(&registry).unwrap_or_else(|| panic!("the main track is said"));
    LockstepRun {
        prints: images.prints,
        lost,
        settled: images.settled,
        entered: images.entered,
        track,
    }
}

/// The stage the module of the game deposited last, unless it is `before`, the stage of a run
/// before this one.
fn served_since(before: Option<&Arc<TrialReadout>>) -> Option<Arc<TrialReadout>> {
    output_stage::last_served()
        .filter(|shared| before.is_none_or(|before| !Arc::ptr_eq(shared, before)))
}

/// A count of an answer: a JSON number, or the decimal text of a count of 64 bits.
fn count_of(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// The images whose steps all played in lockstep in `run`, those that show a step past its
/// `settled`: each with the newest step it shows and its fingerprint.
fn in_lockstep(run: &LockstepRun) -> Vec<(u64, u64, String)> {
    let settled = run
        .settled
        .unwrap_or_else(|| panic!("lockstep reached the world: {}", run.track));
    run.prints
        .iter()
        .skip_while(|print| print.newest_step.is_none_or(|step| step <= settled))
        .filter_map(|print| Some((print.image, print.newest_step?, print.hash.to_string())))
        .collect()
}

/// The script image by image played twice, `images` images in lockstep each, on one worker of
/// frame then on eight, the durations of the steps drawn at random from another seed: the
/// fingerprints of the images shown are the same to the bit, no image is skipped, each shows
/// the end of its own steps, and lockstep drops no time (plan of tests, « image par
/// image »). At 10⁵ images, each run takes some 55 seconds in a build for development, two runs:
/// about two minutes.
fn lockstep_output_is_a_function_of(images: u64) {
    let _alone = ENGINES.locked();
    let runs = [
        lockstep_run(images, ONE_WORKER, JITTER_SEEDS[0], None, &[]),
        lockstep_run(images, EIGHT_WORKERS, JITTER_SEEDS[1], None, &[]),
    ];
    for (run, workers) in runs.iter().zip([1, 8]) {
        assert_eq!(run.track["clock_mode"], "lockstep", "{workers} workers");
        assert_eq!(run.lost, 0, "{workers} workers: no fingerprint lost");
        let count = |name: &str| count_of(&run.track[name]);
        let entered = run
            .entered
            .as_ref()
            .unwrap_or_else(|| panic!("{workers} workers: the main track read in lockstep"));
        for dropped in ["drops", "dropped_ticks"] {
            let before = count_of(&entered[dropped]);
            assert!(before.is_some(), "{workers} workers: {dropped} said");
            assert_eq!(
                count(dropped),
                before,
                "{workers} workers: {dropped}: nothing dropped in lockstep"
            );
        }
        assert_eq!(
            count("lockstep_substeps"),
            Some(STEPS_PER_IMAGE),
            "{workers} workers: one step per image"
        );
        let shown = in_lockstep(run);
        assert!(
            shown.len() as u64 >= images,
            "{workers} workers: {} images in lockstep of {images}, of {} images; past step {:?}, \
             first {:?}, last {:?}; the track {}",
            shown.len(),
            run.prints.len(),
            run.settled,
            shown.first(),
            shown.last(),
            run.track
        );
        assert!(
            run.settled
                .is_some_and(|settled| settled <= LOCKSTEP_FROM + SWITCH_MOST),
            "{workers} workers: lockstep came late, past step {:?}",
            run.settled
        );
        // The first shows the first step past the switch.
        assert_eq!(
            shown.first().map(|first| first.1),
            run.settled.map(|settled| settled + STEPS_PER_IMAGE),
            "{workers} workers: the first image in lockstep shows its own steps"
        );
        // No image skipped, and each shows the end of its own steps.
        for pair in shown.windows(2) {
            let [before, after] = pair else {
                continue;
            };
            assert_eq!(after.0, before.0 + 1, "{workers} workers: no image skipped");
            assert_eq!(
                after.1,
                before.1 + STEPS_PER_IMAGE,
                "{workers} workers: image {} shows the end of its steps",
                after.0
            );
        }
    }
    let [one, eight] = &runs.map(|run| {
        in_lockstep(&run)
            .into_iter()
            .map(|(_, step, hash)| (step, hash))
            .collect::<Vec<_>>()
    });
    // Each run switched at its own boundary: compared from the first step both show.
    let from = one
        .first()
        .zip(eight.first())
        .map_or(0, |(one, eight)| one.0.max(eight.0));
    let (one, eight) = (
        one.iter()
            .skip_while(|(step, _)| *step < from)
            .collect::<Vec<_>>(),
        eight
            .iter()
            .skip_while(|(step, _)| *step < from)
            .collect::<Vec<_>>(),
    );
    let common = one.len().min(eight.len());
    assert!(
        common as u64 + SWITCH_MOST >= images,
        "only {common} images of {images} compared between the two runs"
    );
    if let Some(at) = (0..common).find(|&at| one.get(at) != eight.get(at)) {
        panic!(
            "the images differ from the {at}th in lockstep: {:?} on one worker, {:?} on eight",
            one.get(at),
            eight.get(at)
        );
    }
}

#[test]
fn lockstep_output_is_a_function_of_image_number() {
    lockstep_output_is_a_function_of(LOCKSTEP_IMAGES);
}

/// A loaded machine may keep the reader of the fingerprints from its processor for more images than
/// their ring holds: the images wait for it, none is lost. Fault posed: the ring not read at each
/// step → it overflows, as it did under a reader on a thread of its own.
#[test]
fn a_host_held_from_its_processor_loses_no_fingerprint() {
    let _alone = ENGINES.locked();
    let run = lockstep_run(
        HELD_IMAGES,
        EIGHT_WORKERS,
        JITTER_SEEDS[0],
        Some(HOST_HELD),
        &[],
    );
    assert_eq!(run.lost, 0, "no fingerprint lost");
    let shown = in_lockstep(&run);
    assert!(shown.len() as u64 >= HELD_IMAGES, "{} images", shown.len());
    for pair in shown.windows(2) {
        if let [before, after] = pair {
            assert_eq!(after.0, before.0 + 1, "no image skipped");
        }
    }
}

/// Fixed (test): the cadence of the output left empty: no output, so no stage of trial.
const NO_CADENCE: &str = "--set=frame.output.rate_hz=null";

/// Fixed (test): the steps played after the line of the script when lockstep is refused.
const REFUSED_STEPS: u64 = 120;

#[test]
fn lockstep_without_an_output_is_refused_and_the_run_goes_on() {
    let _alone = ENGINES.locked();
    let run = lockstep_run(
        REFUSED_STEPS,
        ONE_WORKER,
        JITTER_SEEDS[0],
        None,
        &[NO_CADENCE],
    );
    // The line was taken, the run reached its last step in real time, and no stage drew.
    assert_eq!(run.track["clock_mode"], "realtime", "{}", run.track);
    assert!(
        count_of(&run.track["steps_played"])
            .is_some_and(|played| played >= LOCKSTEP_FROM + REFUSED_STEPS),
        "the run went on: {}",
        run.track
    );
    assert!(run.prints.is_empty(), "no stage of trial drew");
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
    for (line, status, applied) in &run.lines {
        assert_eq!(
            *status,
            Status::Done,
            "line {line} played, the steps after the rest too ({applied})"
        );
    }
}
