//! The settings of the example from end to end, in the engine it runs on (spec 107,
//! `reglages-L6`): the files the example ships, the value declared that is the one that runs on
//! every synthetic machine, the version each track takes at its own step, the copies an image keeps,
//! the rest while nothing is written, the demonstration script and the coverage (C-9).
//!
//! A system of the tests, placed after those of the game, notes what the copies of the main world
//! hold at each step; a thread of the test calls the commands while the engine runs, and asks its
//! stop at its end, a failure included.

mod common;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use p1_simulation::output_stage::demo_copy;
use p1_simulation::world_demo::{self, DemoSettings};
use serde_json::{Value, json};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
use t3dd_base::{
    EngineError, HostKind, HostSet, ModuleName, NS_PER_SECOND, NameKey, Nanos, Rate, TrackId,
};
use t3dd_command::test_support::{Heard, KeptAnswers, envelope_json};
use t3dd_command::{CallRequest, CallSource, CallTicket, Registry, Status};
use t3dd_ecs::{EcsError, World, system};
use t3dd_engine::Engine;
use t3dd_frame::clock::SimClock;
use t3dd_frame::conductor::{
    ImageInput, ImageReport, ImageRequest, OutputBoard, OutputStage, StageLease, StageRequest,
};
use t3dd_frame::interp::InterpolationMode;
use t3dd_frame::settings::{FrameInterpolationSettings, FrameSimSettings};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule, ServiceContext,
};
use t3dd_settings::commands::{FILE_CHANGED, ORIGIN_CHANGED, PENDING_CHANGED, SETTING_CHANGED};
use t3dd_settings::{FactValue, PublishedCopies, synthetic_machines};
use t3dd_tasks::{
    ExclusiveOutcome, ExclusiveTask, GraphSpec, NodeKind, NodeSpec, RunInput, TaskContext,
    TaskFault,
};

use self::common::{
    Folder, PASSED, Served, answer, ask_stop, nothing_at_stop, person, present, run_to_its_stop,
    started,
};

/// Fixed (test): the pause between two looks at what must come.
const LOOK: Duration = Duration::from_millis(1);

/// Fixed (test): two workers of frame at least: one stays in the step or the image a test holds,
/// the other plays the rest.
const FOUR_WORKERS: &str = "--set=task.frame_workers=4";

/// Fixed (test): a track whose world runs no system plays its steps all the same.
const SLEEP_OFF: &str = "--set=frame.idle.sleep=false";

/// Fixed (test): the clock as fast as possible.
const FASTEST: &str = "--set=frame.clock_mode=as_fast_as_possible";

/// Fixed (test): the seed of the session, the same for the run recorded and the one replayed.
const SESSION_SEED: &str = "--set=id.session_seed=42";

/// Fixed (format): the setting of the player the demonstration writes, saved in the file of the
/// user.
const MODE: &str = "frame.interpolation.mode";

/// Fixed (format): the setting of the class `simulation` of the game the tests write.
const SPAWN: &str = "demo.spawn_per_step";

/// The script of the demonstration, as its file holds it.
const DEMO_SCRIPT: &str = include_str!("../scripts/reglages-demo.jsonl");

/// Held by each test that runs an engine: what the module of the tests notes is one per process.
static ENGINES: Mutex<()> = Mutex::new(());

/// What the copies of the main world hold at a step.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Sight {
    spawn: u32,
    mode: Option<InterpolationMode>,
    sim_rate: Option<Rate>,
}

/// What an image of the stage of the tests read in the copies of its scope: after it applied the
/// versions that waited for it, then at the end of its preparation.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Shot {
    image: u64,
    applied: Option<InterpolationMode>,
    kept: Option<InterpolationMode>,
}

/// What the module of the tests notes, and what a test asks of it.
#[derive(Default)]
struct Notes {
    /// Each step where the copies of the world changed, with what they hold from it.
    sights: Vec<(u64, Sight)>,
    /// Each step where the world held copies a version had written since the step before.
    moved: Vec<u64>,
    /// The version of the world its copies were last written at.
    written_at: Option<u64>,
    /// The images of the stage of the tests.
    shots: Vec<Shot>,
    /// The births whose arrival in the copies holds the main track within its step.
    hold_step_at: Option<u32>,
    /// The mode the next image of the stage waits to see in the copies of the world before it ends.
    hold_image_until: Option<InterpolationMode>,
    /// Whether the held image saw it, once it ended.
    image_saw_it: Option<bool>,
}

/// The notes of the run going on.
static NOTES: Mutex<Notes> = Mutex::new(Notes {
    sights: Vec::new(),
    moved: Vec::new(),
    written_at: None,
    shots: Vec::new(),
    hold_step_at: None,
    hold_image_until: None,
    image_saw_it: None,
});

/// The step the main track plays, and one: 0 before its first.
static STEPS_BEGUN: AtomicU64 = AtomicU64::new(0);

/// Whether the main track is held within a step, and whether the test lets it go.
static STEP_HELD: AtomicBool = AtomicBool::new(false);
static STEP_RELEASED: AtomicBool = AtomicBool::new(false);

/// Whether an image of the stage of the tests is held.
static IMAGE_HELD: AtomicBool = AtomicBool::new(false);

/// Whether the module of the tests deposits its stage.
static STAGE_WANTED: AtomicBool = AtomicBool::new(false);

/// The engines of the process for this test alone, and the notes empty.
fn alone() -> MutexGuard<'static, ()> {
    let held = ENGINES.locked();
    *NOTES.locked() = Notes::default();
    STEPS_BEGUN.store(0, Ordering::Release);
    for flag in [&STEP_HELD, &STEP_RELEASED, &IMAGE_HELD, &STAGE_WANTED] {
        flag.store(false, Ordering::Release);
    }
    held
}

/// Notes what the copies of the main world hold, after the systems of the game; holds the step when
/// a test asked it.
#[system(
    module = "watch",
    exclusive,
    after = "demo.take_rules",
    after = "demo.spawn",
    after = "demo.advance",
    after = "demo.expire"
)]
fn note_step(world: &mut World) -> Result<(), EcsError> {
    let tick = world.resource::<SimClock>()?.tick.0;
    let mut mode = None;
    world.with_settings(FrameInterpolationSettings::DECL, &mut |copy, _| {
        mode = t3dd_reflect::value_as::<FrameInterpolationSettings>(copy).map(|set| set.mode);
    })?;
    let mut sim_rate = None;
    world.with_settings(FrameSimSettings::DECL, &mut |copy, _| {
        sim_rate = t3dd_reflect::value_as::<FrameSimSettings>(copy).map(|set| set.rate_hz);
    })?;
    let sight = Sight {
        spawn: demo_copy(world).spawn_per_step,
        mode,
        sim_rate,
    };
    let written_at = Some(world.settings_changed_at().0);
    let hold = {
        let mut notes = NOTES.locked();
        if notes.written_at != written_at {
            notes.written_at = written_at;
            notes.moved.push(tick);
        }
        if notes.sights.last().is_none_or(|(_, last)| *last != sight) {
            notes.sights.push((tick, sight));
        }
        let held = notes.hold_step_at.take_if(|spawn| *spawn == sight.spawn);
        held.is_some()
    };
    STEPS_BEGUN.store(tick + 1, Ordering::Release);
    if hold {
        STEP_HELD.store(true, Ordering::Release);
        // Past the bound the step goes on, and the test, which never let it go, fails.
        until_within(TEST_WAIT_LIMIT, LOOK, &mut || {
            STEP_RELEASED.load(Ordering::Acquire)
        });
        STEP_HELD.store(false, Ordering::Release);
    }
    Ok(())
}

/// The mode the copies of a stage hold.
fn mode_of(copies: &PublishedCopies) -> Option<InterpolationMode> {
    copies
        .get(FrameInterpolationSettings::DECL)
        .and_then(|copy| t3dd_reflect::value_as::<FrameInterpolationSettings>(copy))
        .map(|set| set.mode)
}

/// The one node of the image of the stage of the tests: the settings applied and read; when a test
/// asked it, the image held until the world has the new version, then the copies read again.
struct Preparation;

impl ExclusiveTask for Preparation {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let Some(input) = input.as_any_mut().downcast_mut::<ImageInput>() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        input.apply_settings();
        let applied = mode_of(&input.copies);
        let until = NOTES.locked().hold_image_until.take();
        if let Some(until) = until {
            IMAGE_HELD.store(true, Ordering::Release);
            let saw = until_within(TEST_WAIT_LIMIT, LOOK, &mut || {
                NOTES
                    .locked()
                    .sights
                    .last()
                    .is_some_and(|(_, sight)| sight.mode == Some(until))
            });
            NOTES.locked().image_saw_it = Some(saw);
        }
        NOTES.locked().shots.push(Shot {
            image: input.image.0,
            applied,
            kept: mode_of(&input.copies),
        });
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Fixed (test): the cadence of the stage of the tests, that of the steps.
const STAGE_RATE: Rate = Rate::whole(120);

/// The output stage of the tests, beside the one of the game, which stays the phase master.
#[derive(Default)]
struct WatchedStage {
    next: Option<Nanos>,
}

impl OutputStage for WatchedStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if self.next.is_some_and(|next| now < next) {
            return None;
        }
        let period = NS_PER_SECOND / u64::from(STAGE_RATE.num());
        self.next = Some(Nanos(now.0.saturating_add(period)));
        Some(ImageRequest::at(now))
    }

    fn next_due(&self) -> Option<Nanos> {
        Some(self.next.unwrap_or(PASSED))
    }

    fn rate(&self) -> Option<Rate> {
        Some(STAGE_RATE)
    }

    fn image_done(&mut self, _report: &ImageReport, _copies: &PublishedCopies) {}
}

/// The request of the stage of the tests; none while `board` lends no compiler.
fn stage_request(board: &OutputBoard) -> Option<StageRequest> {
    let compiler = board.graph_compiler()?;
    let node = NodeSpec::new(
        "watch.preparation",
        WATCH_NAME,
        NodeKind::Exclusive(Box::new(Preparation)),
    );
    let graph = compiler
        .compile_graph(GraphSpec::new("watch.image", vec![node]))
        .unwrap_or_else(|error| panic!("the image of the tests compiles: {error}"))
        .bind(&mut ())
        .unwrap_or_else(|error| panic!("the image of the tests binds: {}", error.error.code));
    Some(StageRequest {
        name: NameKey::new("watched").unwrap_or_else(|error| panic!("a name key: {error:?}")),
        stage: Box::new(WatchedStage::default()),
        graph,
    })
}

/// The name of the module of the tests.
const WATCH_NAME: ModuleName = ModuleName("watch");

/// The module of the tests: its system, and its stage when a test wants it.
struct Watch;

impl ModuleDefinition for Watch {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.system(&NOTE_STEP);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(Watching { lease: None }))
    }
}

/// The module of the tests, installed: the lease of its stage, once deposited.
struct Watching {
    lease: Option<StageLease>,
}

impl PreparedModule for Watching {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Watching {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if self.service_due().is_some()
            && let Some(board) = ctx.output
            && let Some(request) = stage_request(board)
        {
            // The board full: made again at the next service.
            self.lease = board.add_stage(request).ok();
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        (self.lease.is_none() && STAGE_WANTED.load(Ordering::Acquire)).then_some(PASSED)
    }

    t3dd_module::stops_nothing!();
}

/// The entry of the module of the tests.
static WATCH_ENTRY: PresentModule =
    PresentModule::new(WATCH_NAME, &[], HostSet::of(&[HostKind::Game]), &Watch);

/// The module that lends the registry of commands, and does nothing at its services.
static LENDER: Served = Served(|_| {}, nothing_at_stop);

/// Its entry.
static LENDER_ENTRY: PresentModule = present(&LENDER);

/// The module of the game.
static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

/// The modules of the engine of the tests.
static PRESENT: [&PresentModule; 3] = [&GAME, &WATCH_ENTRY, &LENDER_ENTRY];

/// A person who calls the commands while the engine runs: one source for the whole run, since an
/// export reads the arguments of a call in the source that made it. Dropped, it lets a held step go
/// and asks the stop of the engine: the run ends whatever ends the thread that calls.
struct Caller {
    registry: Arc<Registry>,
    source: CallSource,
    answers: KeptAnswers,
}

impl Drop for Caller {
    fn drop(&mut self) {
        STEP_RELEASED.store(true, Ordering::Release);
        ask_stop(&self.registry);
    }
}

/// Runs the engine `started` gave while a thread calls `calls` on its registry, then stops it: what
/// `calls` gave. A failure of `calls` is the failure of the test.
fn during_run<T: Send + 'static>(
    (engine, registry): (Engine, Arc<Registry>),
    calls: impl FnOnce(&mut Caller) -> T + Send + 'static,
) -> T {
    let caller = std::thread::spawn(move || {
        calls(&mut Caller {
            registry,
            source: person(),
            answers: KeptAnswers::default(),
        })
    });
    run_to_its_stop(engine);
    caller
        .join()
        .unwrap_or_else(|failure| std::panic::resume_unwind(failure))
}

/// Waits for `what`, which `done` says; fails past the bound of a wait of the tests.
fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    assert!(
        until_within(TEST_WAIT_LIMIT, LOOK, &mut done),
        "{what} does not come"
    );
}

impl Caller {
    /// The result of `name` called with `args`, its final answer waited for; a call refused or
    /// failed fails the test.
    fn done(&mut self, name: &str, args: &Value) -> Value {
        let args = args.to_string();
        self.done_by(CallRequest::json(name, &args))
    }

    /// The result of `request`, as [`Caller::done`] gives it: an answer that says the work begun
    /// (`pending`) is followed by its final one.
    fn done_by(&mut self, request: CallRequest<'_>) -> Value {
        let name = request.name.to_owned();
        let ticket = self.registry.call(&mut self.source, request);
        self.ended(&name, ticket)
    }

    /// The result of the call of `name` that gave `ticket`, as [`Caller::done_by`] gives it.
    fn ended(&mut self, name: &str, ticket: CallTicket) -> Value {
        let envelope = match ticket {
            CallTicket::Ready(envelope) if envelope.status != Status::Pending => envelope,
            ticket => {
                let invocation = match ticket {
                    CallTicket::Ready(envelope) => envelope.invocation,
                    CallTicket::Queued(invocation) => invocation,
                };
                let mut came = None;
                until_within(TEST_WAIT_LIMIT, LOOK, &mut || {
                    came = self.answers.take_final(&self.registry, invocation);
                    came.is_some()
                });
                // What the engine does then, and the calls it applied: why no answer comes.
                let now = |name| answer(&self.registry, name, "{}").unwrap_or_default();
                came.unwrap_or_else(|| {
                    let (status, calls) = (now("frame.status"), now("session.list_calls"));
                    panic!(
                        "{name} does not answer: {} {}",
                        status["result"]["tracks"], calls["result"]["calls"]
                    )
                })
            }
        };
        let mut said = envelope_json(&self.registry, &envelope);
        assert!(
            matches!(envelope.status, Status::Done | Status::Unchanged),
            "{name}: {said}"
        );
        said["result"].take()
    }

    /// Writes `value` in the session for the setting `name`: the version it goes out in.
    fn write(&mut self, name: &str, value: &str) -> u64 {
        let written = self.done("setting.set", &json!({"name": name, "value": value}));
        count(&written["version"])
    }
}

/// The number `value` holds, written as a number or as a text.
fn count(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or_else(|| panic!("a count: {value}"))
}

/// The names of the settings `setting.list` gives for `args`, every page read.
fn listed(caller: &mut Caller, mut args: Value) -> Vec<String> {
    let mut names = Vec::new();
    loop {
        let page = caller.done("setting.list", &args);
        let rows = page["rows"].as_array().into_iter().flatten();
        names.extend(rows.filter_map(|row| row["name"].as_str().map(str::to_owned)));
        if page["next"].is_null() {
            return names;
        }
        args["cursor"] = page["next"].clone();
    }
}

/// The value `text` writes in JSON, as the commands of the settings give it.
fn plain(text: &Value) -> Value {
    let text = text.as_str().unwrap_or_default();
    serde_json::from_str(text).unwrap_or_else(|error| panic!("a value in JSON: {text}: {error}"))
}

/// The value of `name` and what gives it, as `setting.source.list` says of the common value.
fn provenance(caller: &mut Caller, name: &str) -> (Value, Value) {
    let said = caller.done("setting.source.list", &json!({"name": name}));
    origin_in(&said)
}

/// The value and what gives it in `said`, an answer of `setting.source.list`.
fn origin_in(said: &Value) -> (Value, Value) {
    let state = &said["rows"][0]["state"];
    (plain(&state["value"]), state["position"].clone())
}

/// The steps of `track` at whose boundary a version of the settings was applied.
fn applied_steps(caller: &mut Caller, track: &str) -> Vec<u64> {
    let page = caller.done(
        "frame.history.read",
        &json!({"track": track, "limit": 16_000}),
    );
    let records = page["records"].as_array().into_iter().flatten();
    records
        .filter(|record| record["settings_applied"] == true)
        .map(|record| count(&record["tick"]))
        .collect()
}

/// The entry of the track `name` in `frame.status`, once it lives.
fn track(caller: &mut Caller, name: &str) -> Option<Value> {
    caller.done("frame.status", &json!({}))["tracks"]
        .as_array()?
        .iter()
        .find(|track| track["name"] == name)
        .cloned()
}

/// The step the track `second` plays next.
fn next_step(caller: &mut Caller) -> u64 {
    track(caller, "second").map_or(0, |track| count(&track["next_tick"]))
}

/// Waits until the main track began `steps` steps more.
fn play(steps: u64) {
    let until = STEPS_BEGUN.load(Ordering::Acquire) + steps;
    wait_for("the steps of the main track", || {
        STEPS_BEGUN.load(Ordering::Acquire) >= until
    });
}

/// The first step from which the copies of the main world hold `spawn` births; none yet.
fn seen_from(spawn: u32) -> Option<u64> {
    let notes = NOTES.locked();
    let mut sights = notes.sights.iter();
    sights
        .find(|(_, sight)| sight.spawn == spawn)
        .map(|(tick, _)| *tick)
}

/// The arguments that give every fact of a machine (`FactValue`).
fn fact_argument((name, value): (&str, &FactValue)) -> String {
    match value {
        FactValue::Absent => format!("--fact={name}=null"),
        FactValue::Text(text) => format!("--fact={name}={text}"),
        FactValue::Levels(levels) => {
            let levels: Vec<Value> = levels
                .iter()
                .map(|level| {
                    json!({
                        "name": level.name.as_str(),
                        "available": level.available,
                        "max": level.max,
                        "l1d_bytes": level.l1d_bytes,
                        "l2_bytes": level.l2_bytes,
                        "cores_per_l2": level.cores_per_l2,
                        "threads_per_core": level.threads_per_core,
                        "available_cores": level.available_cores,
                        "frame_workers": level.frame_workers,
                    })
                })
                .collect();
            format!("--fact={name}={}", Value::from(levels))
        }
        value => format!("--fact={name}={value}"),
    }
}

/// The settings the files of the example write, whatever the machine.
const WRITTEN_BY_THE_PROJECT: [&str; 2] = ["frame.output.rate_hz", "frame.sim.rate_hz"];

/// On each synthetic machine, the value declared is the one that runs, from the first step: the
/// only settings whose value is not their default are those of the files of the example, none
/// waits, and the copies the systems read hold them. The platform files of the example apply on
/// their machines alone. Faults to see failing: a start that leaves a set out of the copies, or a
/// platform file that matches another machine.
#[test]
fn declared_default_is_running_value() {
    let _alone = alone();
    let machines = synthetic_machines();
    assert!(!machines.is_empty(), "the table of the machines reads");
    let mut lowered = Vec::new();
    for machine in machines {
        *NOTES.locked() = Notes::default();
        STEPS_BEGUN.store(0, Ordering::Release);
        let mut arguments: Vec<String> = machine.facts.iter().map(fact_argument).collect();
        // The cores of a machine are its facts; the threads the test starts, those of a small one.
        arguments.extend([
            String::from("--set=task.frame_workers=2"),
            String::from("--set=task.service_workers=1"),
        ]);
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let folder = Folder::new();
        let engine = started(&folder, &PRESENT, &arguments);
        let name = machine.name;
        let (project, platform, waiting, rate) = during_run(engine, |caller| {
            play(2);
            let mut of = |source: &str| {
                listed(
                    caller,
                    json!({"changed_only": true, "winning_source": source}),
                )
            };
            (
                of("project"),
                of("platform"),
                listed(caller, json!({"pending_only": true})),
                provenance(caller, "frame.sim.rate_hz").0,
            )
        });
        let on_battery = !platform.is_empty();
        assert_eq!(waiting, Vec::<String>::new(), "{name}: nothing waits");
        // 120 is the default of `frame.sim.rate_hz` too: the project writes it, it changes nothing.
        assert_eq!(project, [WRITTEN_BY_THE_PROJECT[0]], "{name}");
        if on_battery {
            assert_eq!(platform, [WRITTEN_BY_THE_PROJECT[1]], "{name}");
            lowered.push(name);
        }
        let steps = if on_battery { 60 } else { 120 };
        assert_eq!(rate, json!(steps.to_string()), "{name}");
        let first = NOTES.locked().sights.clone();
        let sight = Sight {
            spawn: DemoSettings::default().spawn_per_step,
            mode: Some(FrameInterpolationSettings::default().mode),
            sim_rate: Some(Rate::whole(steps)),
        };
        assert_eq!(
            first,
            [(0, sight)],
            "{name}: the copies, from the first step"
        );
    }
    assert_eq!(
        lowered,
        ["three levels", "little memory"],
        "phone, handheld"
    );
}

/// Opens the track `second` and lets it play.
fn open_second(caller: &mut Caller) {
    caller.done("world.track.open", &json!({"name": "second"}));
    resume_second(caller);
}

/// The track `second`, once it is born.
fn second_born(caller: &mut Caller) -> TrackId {
    let mut second = None;
    wait_for("the birth of the second track", || {
        second = track(caller, "second");
        second.is_some()
    });
    let second = second.unwrap_or_default();
    let number = u16::try_from(count(&second["track"]))
        .unwrap_or_else(|error| panic!("the number of a track: {error}"));
    TrackId::from_raw(number)
}

/// Lets the track `second`, which is born paused, play, until it began steps.
fn resume_second(caller: &mut Caller) {
    let second = second_born(caller);
    caller.done_by(CallRequest::json("frame.resume", "{}").on(second));
    wait_for("the steps of the second track", || next_step(caller) > 2);
}

/// Two tracks take the same version each at a boundary of its own, and neither waits for the other:
/// the main one, held in the very step that applied it, lets the second apply it and play on. The
/// numbers of the two steps are not compared: each track counts from its birth, and both numbers can
/// be equal by chance. Fault to see failing: a version applied to the second track only once the
/// main one is home.
#[test]
fn tracks_apply_version_concurrently() {
    let _alone = alone();
    let folder = Folder::new();
    let engine = started(&folder, &PRESENT, &[FOUR_WORKERS, SLEEP_OFF]);
    during_run(engine, |caller| {
        play(2);
        open_second(caller);
        let before = applied_steps(caller, "second").len();

        NOTES.locked().hold_step_at = Some(7);
        caller.write(SPAWN, "7");
        wait_for("the version in the main world", || {
            STEP_HELD.load(Ordering::Acquire)
        });
        let mut applied = Vec::new();
        wait_for("the version on the second track, the main one held", || {
            applied = applied_steps(caller, "second");
            applied.len() > before
        });
        assert_eq!(applied.len(), before + 1, "the version applied once");
        let step = applied.last().copied().unwrap_or_default();
        wait_for("the second track past its step, the main one held", || {
            next_step(caller) > step + 2
        });
        assert!(
            STEP_HELD.load(Ordering::Acquire),
            "the main track is still in the step that applied the version"
        );
        STEP_RELEASED.store(true, Ordering::Release);
        play(2);
        let main = seen_from(7);
        assert_eq!(
            applied_steps(caller, "main").last().copied(),
            main,
            "the main track applied it at the step its systems saw it"
        );
    });
}

/// How far after the step `paused` of the first pause the copies of the main world took each of the
/// births a session writes.
fn taken_after(paused: u64) -> [u64; 3] {
    [7, 8, 9].map(|spawn| {
        let step = seen_from(spawn);
        step.unwrap_or_else(|| panic!("{spawn} births reach the world")) - paused
    })
}

/// Waits until the main track stands paused: that step. The answer of a control says it asked; the
/// next one is refused until the conductor took it.
fn stands_paused(caller: &mut Caller) -> u64 {
    let mut paused = None;
    wait_for("the pause of the main track", || {
        paused = track(caller, "main")
            .filter(|track| track["state"] == "paused")
            .map(|track| count(&track["state_tick"]));
        paused.is_some()
    });
    paused.unwrap_or_default()
}

/// The main track paused, `value` written in that pause, the track resumed: the step of the pause.
fn write_in_a_pause(caller: &mut Caller, value: &str) -> u64 {
    caller.done("frame.pause", &json!({}));
    let paused = stands_paused(caller);
    caller.write(SPAWN, value);
    caller.done("frame.resume", &json!({}));
    paused
}

/// Starts an engine with `more`, its notes empty, and gives `calls` its caller once the main track
/// began `before` steps.
fn after_steps<T: Send + 'static>(
    before: u64,
    more: &[&str],
    calls: impl FnOnce(&mut Caller) -> T + Send + 'static,
) -> T {
    *NOTES.locked() = Notes::default();
    STEPS_BEGUN.store(0, Ordering::Release);
    let folder = Folder::new();
    during_run(started(&folder, &PRESENT, more), move |caller| {
        play(before);
        calls(caller)
    })
}

/// Fixed (test): the steps a session plays between two of its writes.
const BETWEEN_WRITES: u64 = 30;

/// The steps at which the versions of a session were applied: on the main track, how far after the
/// step of the first pause each reached the world; on the second one, the steps of its own.
type Applied = ([u64; 3], Vec<u64>);

/// The steps the second track applied its `WRITES` versions at, once it applied them all.
fn taken_by_second(caller: &mut Caller) -> Vec<u64> {
    let mut steps = Vec::new();
    wait_for("the versions on the second track", || {
        steps = applied_steps(caller, "second");
        steps.len() >= WRITES
    });
    assert_eq!(steps.len(), WRITES, "each version once: {steps:?}");
    steps
}

/// Fixed (test): the writes of a session.
const WRITES: usize = 3;

/// The session of a person beside whose main track a second one plays: a write in a pause of the
/// main track, `BETWEEN_WRITES` steps, a write in another pause, as many steps, a write while both
/// play. The export of its main track, and the steps the versions were applied at.
fn recorded_session() -> (String, Applied) {
    after_steps(2, &[SESSION_SEED, SLEEP_OFF], |caller| {
        open_second(caller);
        let first = write_in_a_pause(caller, "7");
        play(BETWEEN_WRITES);
        let second = write_in_a_pause(caller, "8");
        play(BETWEEN_WRITES);
        caller.write(SPAWN, "9");
        play(2);
        let taken = taken_after(first);
        assert_eq!(
            taken[..2],
            [0, second - first],
            "a write made in a pause takes effect at the step the track plays next"
        );
        let beside = taken_by_second(caller);
        let export = caller.done("session.export_script", &json!({}));
        let script = export["script"].as_str().unwrap_or_default().to_owned();
        (script, (taken, beside))
    })
}

/// Replays `script` in an engine started with `more`, once it played `before` steps: the steps the
/// versions were applied at. The script opens the second track; the person has it play by hand, at any
/// step of the main one, up to the step after `last`. It stands still from there: left to play as fast
/// as possible, it would soon write over the records of its history that the test reads.
fn replay(script: &str, last: u64, before: u64, more: &[&str]) -> Applied {
    let call = json!({"script": script, "stop_on_error": true});
    after_steps(before, more, move |caller| {
        let args = call.to_string();
        let request = CallRequest::json("script.run", &args);
        let running = caller.registry.call(&mut caller.source, request);
        let second = second_born(caller);
        let steps = json!({"steps": last + 2}).to_string();
        let request = CallRequest::json("frame.step", &steps).on(second);
        let stepping = caller.registry.call(&mut caller.source, request);
        let report = caller.ended("script.run", running);
        assert_eq!(report["status"], "done", "{report}");
        let lines = report["lines"].as_array().into_iter().flatten();
        let paused = lines
            .filter_map(|line| serde_json::from_str::<Value>(line.as_str()?).ok())
            .map(|line| line["result"]["paused_at"].clone())
            .find(|tick| !tick.is_null())
            .map_or_else(
                || panic!("the pause is replayed: {report}"),
                |tick| count(&tick),
            );
        play(2);
        caller.ended("frame.step", stepping);
        (taken_after(paused), taken_by_second(caller))
    })
}

/// Each version of a session exported, then replayed, is applied by each track at the step it was
/// applied at when recorded, written in a pause or while the tracks play: in real time on one worker
/// as well as fast as possible on four, from another step of another engine. Faults to see failing: a
/// version dated a step later than the first step not planned; an export that does not say where the
/// second track applied a version; a replay that lets the main track run past the step of a write not
/// applied yet.
#[test]
fn version_applied_at_recorded_tick_on_replay() {
    let _alone = alone();
    let (script, recorded) = recorded_session();
    let one_worker = [SESSION_SEED, SLEEP_OFF, "--set=task.frame_workers=1"];
    let last = recorded.1.last().copied().unwrap_or_default();
    let in_real_time = replay(&script, last, 2, &one_worker);
    assert_eq!(in_real_time, recorded, "in real time: {script}");
    let fastest = replay(
        &script,
        last,
        300,
        &[SESSION_SEED, SLEEP_OFF, FASTEST, FOUR_WORKERS],
    );
    assert_eq!(fastest, recorded, "as fast as possible: {script}");
}

/// An image keeps the settings it extracted: a version that reaches the world while the image N is
/// prepared shows from the image N+1. Fault to see failing: an image that applies the versions that
/// wait for it a second time, or copies read from the world.
#[test]
fn render_slot_keeps_its_settings() {
    let _alone = alone();
    STAGE_WANTED.store(true, Ordering::Release);
    let folder = Folder::new();
    let engine = started(&folder, &PRESENT, &[FOUR_WORKERS]);
    let (before, after) = (InterpolationMode::Auto, InterpolationMode::Latest);
    during_run(engine, move |caller| {
        wait_for("the first image of the stage", || {
            !NOTES.locked().shots.is_empty()
        });
        NOTES.locked().hold_image_until = Some(after);
        wait_for("the image held", || IMAGE_HELD.load(Ordering::Acquire));
        let held_at = NOTES.locked().shots.len();
        caller.write(MODE, "latest");
        wait_for("the image after the one held", || {
            NOTES.locked().shots.len() > held_at + 1
        });
        let notes = NOTES.locked();
        assert_eq!(
            notes.image_saw_it,
            Some(true),
            "the version reached the world while the image was held"
        );
        let shots: Vec<Shot> = notes.shots.iter().skip(held_at).take(2).copied().collect();
        let image = shots.first().map_or(0, |shot| shot.image);
        let shot = |image, mode| Shot {
            image,
            applied: Some(mode),
            kept: Some(mode),
        };
        assert_eq!(shots, [shot(image, before), shot(image + 1, after)]);
    });
}

/// Fixed (test): the steps played without a write, the thousand frames of the spec.
const QUIET_STEPS: u64 = 1_000;

/// Fixed (test): the machine whose facts are given: no fact read again on the machine of the test
/// changes a rule during the run.
const STEADY_MACHINE: &str = "four cores, one level";

/// While nothing is written, nothing is done: over a thousand steps, then a pause, no version is
/// closed (the next write takes the number that follows the last), none is applied, no event of
/// the settings goes out, and the service reads its budget no more. Fault to see failing: a write
/// of the same value counted as a change, a version closed at each lot of service.
#[test]
fn no_work_when_nothing_changes() {
    let _alone = alone();
    let folder = Folder::new();
    let machine = synthetic_machines()
        .into_iter()
        .find(|machine| machine.name == STEADY_MACHINE)
        .unwrap_or_else(|| panic!("the table holds {STEADY_MACHINE}"));
    let mut arguments: Vec<String> = machine.facts.iter().map(fact_argument).collect();
    arguments.push(String::from(FASTEST));
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let engine = started(&folder, &PRESENT, &arguments);
    during_run(engine, |caller| {
        // The topic of the facts is left out: the machine may say one again, no write does.
        let topics = [
            &SETTING_CHANGED,
            &ORIGIN_CHANGED,
            &PENDING_CHANGED,
            &FILE_CHANGED,
        ]
        .map(|topic| topic.name);
        let budget_reads = |caller: &mut Caller| {
            let status = caller.done("frame.status", &json!({}));
            count(&status["conductor"]["budget_reads"])
        };
        play(10);
        let at_the_start = budget_reads(caller);
        assert!(at_the_start > 0, "the first lot of service read it");
        let version = caller.write(SPAWN, "7");
        wait_for("the version in the world", || seen_from(7).is_some());
        // The service reads its budget once more for that version, in a lot after the one that
        // applied it, and says it in the status of a lot later still.
        wait_for("the budget read again for the version", || {
            budget_reads(caller) > at_the_start
        });
        // The events of the write come out with its lot of service, before those that follow.
        play(10);
        let mut heard = Heard::sorted_by_the_host(&caller.registry, &topics)
            .unwrap_or_else(|refused| panic!("the topics are heard: {refused}"));
        let moved = NOTES.locked().moved.clone();
        let reads = budget_reads(caller);

        play(QUIET_STEPS);
        // The same value again: nobody is told.
        let same = caller.done("setting.set", &json!({"name": SPAWN, "value": "7"}));
        assert!(same["version"].is_null(), "an identical write: {same}");
        caller.done("frame.pause", &json!({}));
        stands_paused(caller);
        assert_eq!(heard.since(&caller.registry, 1), [], "no event");
        assert_eq!(NOTES.locked().moved, moved, "none applied");
        assert_eq!(budget_reads(caller), reads, "no copy read again");
        assert_eq!(
            caller.write(SPAWN, "8"),
            version + 1,
            "no version closed between the two writes"
        );
        caller.done("frame.resume", &json!({}));
    });
}

/// The demonstration, from end to end: a person gives the calls of its script, as the terminal
/// does (a replay by `script.run` writes no file of the player). It changes a setting for the
/// session, reads where its value comes from, saves the session in the file of the player; the
/// game started again finds the value there. Faults to see failing: a save that writes no file, a
/// file of the player not read at the start.
#[test]
fn a_setting_saved_by_the_demonstration_comes_back_at_the_next_launch() {
    let _alone = alone();
    let folder = Folder::new();
    let engine = started(&folder, &PRESENT, &[]);
    let (before, said) = during_run(engine, |caller| {
        let before = provenance(caller, MODE);
        let mut said = Vec::new();
        // The header first, then a call per line.
        for line in DEMO_SCRIPT.lines().skip(1) {
            let line: Value = serde_json::from_str(line)
                .unwrap_or_else(|error| panic!("a line of the script: {line}: {error}"));
            let name = line["call"].as_str().unwrap_or_default();
            let result = caller.done(name, &line["args"]);
            if name == "setting.source.list" {
                said.push(origin_in(&result));
            }
        }
        (before, said)
    });
    assert_eq!(before.0, "auto", "the default, before the demonstration");
    assert_eq!(
        said,
        [
            (json!("latest"), json!("session")),
            (json!("latest"), json!("user"))
        ],
        "the session, then the file of the player once saved"
    );

    let engine = started(&folder, &PRESENT, &[]);
    let (again, files) = during_run(engine, |caller| {
        let again = provenance(caller, MODE);
        (again, caller.done("setting.file.list", &json!({})))
    });
    assert_eq!(again, (json!("latest"), json!("user")), "{files}");
}

/// The files of the example read whole, and every setting of the running game is complete (C-9):
/// `setting.file.check` finds no error, `setting.coverage.check` no lack. Faults to see failing: a
/// name misspelt in a file; a setting declared without its bounds.
#[test]
fn the_files_of_the_example_read_and_its_settings_are_complete() {
    let _alone = alone();
    let folder = Folder::new();
    let engine = started(&folder, &PRESENT, &[]);
    let (checked, coverage) = during_run(engine, |caller| {
        let files = caller.done("setting.file.list", &json!({}));
        let paths = files["files"].as_array().cloned().unwrap_or_default();
        // The faults of a file are said to a call that names it.
        let checked: Vec<(Value, Value)> = paths
            .iter()
            .map(|file| &file["path"])
            .map(|path| {
                let found = caller.done("setting.file.check", &json!({"path": path}));
                (path.clone(), found["findings"].clone())
            })
            .collect();
        let coverage = caller.done("setting.coverage.check", &json!({}));
        (checked, coverage)
    });
    let clean = |path: &str| (json!(path), json!([]));
    assert_eq!(
        checked,
        [
            clean("project:settings/project.toml"),
            clean("project:settings/platforms/handheld.toml"),
            clean("project:settings/platforms/phone.toml"),
        ],
        "each file of the example, without a finding"
    );
    let settings = count(&coverage["settings"]);
    assert!(settings > 0, "the settings of the game are covered");
    assert_eq!(
        coverage["incomplete"],
        json!([]),
        "none of {settings} settings lacks a thing"
    );
}
