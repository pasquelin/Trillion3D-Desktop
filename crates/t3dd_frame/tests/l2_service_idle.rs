//! The service of the main track without lots for nothing (`docs/design/frame.md` amendment 30
//! point 6): a host that waits for a background job sleeps until its end, wakes for the one lot
//! of service that serves it, and answers; the work of node S2 wakes the service, never the steps
//! of the main track; a lot of service that did nothing is counted and said once per series,
//! without delaying the next demand and without an allocation; the entries the full queue of the
//! settings service refused and the calls a boundary cut ask for the next lot by themselves; a
//! slice of an end, a fact that matured, buffers given back and costs taken are something done;
//! a lot that failed is not idle, and an idle one says each of its reasons; without the state of
//! node S2, global work launches no lot.
//!
//! The waits of the conductor are those of its own loop (`FrameConductor::run`), counted by the
//! waiter of the test, the loop running on the test's thread while a driver on another acts and
//! watches: each stage is bounded in waits, never in time.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the bounds of time and the settings of the tests, not the probes of its test tracks"
)]
mod l2_common;

/// The settings service of the main track at home, shared with the cases of l3b.
#[path = "l3b_cases/home_settings.rs"]
mod home_settings;

/// The host and the commands of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests, shared whole: this program makes its own registry of commands"
)]
#[path = "l3_cases/commands.rs"]
mod commands;
/// The commands of the boundary of the tests, shared whole: this program plays the tally.
#[expect(
    dead_code,
    reason = "the commands of the boundary of the tests, shared whole: this program uses the tally, its reader and its digits, not its systems that send"
)]
#[path = "l3b_cases/tally.rs"]
mod tally;
/// The worlds, systems and tracks of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of the graph of a step, shared whole: this program adds its own track through them"
)]
#[path = "l3_cases/trial.rs"]
mod trial;

use t3dd_base::sync::MutexThroughPoison;
/// What the commands of the boundary of the tests name of the crate.
pub(crate) use t3dd_frame::clock::SimStep;
pub(crate) use t3dd_frame::step::{BoundarySettingsReader, STEP_RESOURCES};

use core::cell::Cell;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};

use t3dd_base::{HostSet, KnownModule, ModuleName, NanoDuration, Nanos, TrackId};
use t3dd_command::test_support::HeldJobs;
use t3dd_command::{
    CallRequest, CallSource, InvocationId, JobPoll, Registry, Status, command_args, command_result,
    command_set,
};
use t3dd_ecs::spatial::{PropagationCosts, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{TypeRegistry, World};
use t3dd_frame::conductor::{
    ConductorDrive, ConductorStop, ConductorWaiter, FrameSettings, LatenessReader, LotKind,
    ParkWaiter, ServiceBundle, ServiceDemand, ServiceSource, WaitPrecision, WakeCause, WakeHandle,
};
use t3dd_frame::service::{ServicePlace, ServiceTemplate};
use t3dd_frame::step::StepTemplate;
use t3dd_frame::track::TrackState;
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{FileSettings, SETTING_MODULE, SettingsService};
use t3dd_settings::{
    FactSet, FactValue, FactView, SettingSetDecl, SettingValue, Settings, SettingsEntry,
};
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::commands::{commands_on, test_settings_service};
use crate::l2_common::facts::{named_session_write, registry_of, test_rules};
use crate::l2_common::journal::journal_lines_after;
use crate::l2_common::settings::{TrialTrack, as_u32, world_value};
use crate::l2_common::{Rig, config, wait_for, wakes, within, within_alone, world_of};
use crate::tally::{
    SPENT_PERMILLE, TALLY_READER, Tally, TallyBoundarySettings, TallyPlaySettings, read_spent,
    tally_registry,
};
use crate::trial::{add_track_in, install_born, main_settings, service_graph};
use jobs::AddCommand;
use tally::calls::AddDigitCommand;

/// The arguments of the global job of the tests: the digit its end appends to the tally, and in
/// how many slices its end is applied.
#[command_args]
#[reflect(name = "idle.job_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JobArgs {
    /// The digit.
    #[reflect(range(0..=9))]
    pub digit: u32,
    /// The slices of its end, one at least.
    #[reflect(range(1..=8))]
    pub slices: u32,
}

/// What the end of the global job of the tests counted: its slices applied so far, kept by the
/// envelope from one slice to the next.
#[command_result]
#[reflect(name = "idle.job_slices", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JobSlices {
    /// The slices applied.
    pub slices: u32,
}

/// The global background job of the tests.
#[command_set(module = "idle")]
pub mod jobs {
    use t3dd_command::{
        CommandError, ControlCtx, EditCtx, JobCtx, JobStep, ObserveCtx, Plan, Prepared,
        with_resource_mut,
    };

    use super::{JobArgs, JobSlices, Tally};

    /// Append a digit to the tally of the main track by a global background job.
    ///
    /// Prepared at node S2, run by the runner of the test, its end applied at node S2 in as many
    /// slices as asked, the last one appending the digit.
    #[command(name = "idle.digit.add", effect = control, phase = background, scope = global,
              priority = interactive, prepared_at_boundary = add_prepare,
              applied_at_boundary = add_apply, example(args = r#"{"digit": 1, "slices": 1}"#))]
    pub fn add(
        _args: &JobArgs,
        _result: &mut JobSlices,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        Ok(JobStep::Done)
    }

    /// What `idle.digit.add` would change.
    #[plan]
    pub fn add_plan(_args: &JobArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    fn add_prepare(
        _args: &JobArgs,
        _result: &mut JobSlices,
        _ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        Ok(Prepared::Job(Box::new(())))
    }

    fn add_apply(
        args: &JobArgs,
        result: &mut JobSlices,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let _handed = ctx.take_handed();
        result.slices += 1;
        if result.slices < args.slices {
            return Ok(JobStep::Continue);
        }
        with_resource_mut::<Tally, _>(ctx.world(), |tally| tally.append(args.digit))?;
        Ok(JobStep::Done)
    }
}

/// The modules the registry of this program knows.
static DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("tally"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
    KnownModule {
        name: ModuleName("idle"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
];

/// What the waits of the conductor's loop did, read from the driver's thread.
#[derive(Default)]
struct Waits {
    /// The waits begun.
    begun: AtomicU64,
    /// Inside a wait without a deadline.
    open: AtomicBool,
}

/// A park of the conductor's thread that counts its waits.
struct CountingWaiter {
    inner: ParkWaiter,
    waits: Arc<Waits>,
}

impl ConductorWaiter for CountingWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        self.waits.begun.fetch_add(1, Ordering::SeqCst);
        self.waits.open.store(deadline.is_none(), Ordering::SeqCst);
        let cause = self.inner.wait_until(deadline);
        self.waits.open.store(false, Ordering::SeqCst);
        cause
    }

    fn wake_handle(&self) -> WakeHandle {
        self.inner.wake_handle()
    }

    fn precision(&self) -> WaitPrecision {
        self.inner.precision()
    }

    fn lateness(&self) -> LatenessReader {
        self.inner.lateness()
    }
}

/// How long the conductor stays in one wait without a deadline, no other begun, before a driver
/// takes it for at rest: long past a lot of the tests on a loaded machine, so that a lot in
/// flight is never taken for the rest.
const QUIET: Duration = Duration::from_millis(150);

/// What a driver reaches from its own thread while the conductor's loop runs on the test's.
#[derive(Clone)]
struct Outside {
    registry: Arc<Registry>,
    waits: Arc<Waits>,
    jobs: Arc<HeldJobs>,
    source: Arc<Mutex<CallSource>>,
    answers: Arc<Mutex<Vec<(InvocationId, Status)>>>,
    wake: WakeHandle,
}

impl Outside {
    /// The waits begun once the conductor is at rest: inside one wait without a deadline for
    /// `QUIET`, past `after` waits begun, and `until` holds. Fails past `TEST_WAIT_LIMIT` with
    /// `what`.
    fn settled(&self, what: &str, after: u64, until: &dyn Fn(&Self) -> bool) -> u64 {
        let mut seen = self.waits.begun.load(Ordering::SeqCst);
        let mut since = Instant::now();
        let came = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            let begun = self.waits.begun.load(Ordering::SeqCst);
            if begun != seen || !self.waits.open.load(Ordering::SeqCst) || begun <= after {
                seen = begun;
                since = Instant::now();
                false
            } else {
                since.elapsed() >= QUIET && until(self)
            }
        });
        assert!(came, "never came: {what}");
        seen
    }

    /// The waits the conductor took for `act` and what follows it, up to its rest once `until`
    /// holds: the wait it rested in before counted, the one it rests in after too.
    fn stage(&self, what: &str, act: impl FnOnce(&Self), until: impl Fn(&Self) -> bool) -> u64 {
        let before = self.settled("the rest before the stage", 0, &|_| true);
        act(self);
        let after = self.settled(what, before, &until);
        after - before
    }

    /// The waits the conductor took for a call of `name` with `args` on `track`, up to its rest
    /// once the call is answered `Done`.
    fn stage_call(&self, what: &str, track: Option<TrackId>, name: &str, args: &str) -> u64 {
        let call = Cell::new(None);
        self.stage(
            what,
            |outside| call.set(Some(outside.call(track, name, args))),
            |outside| call.get().is_some_and(|call| outside.done(call)),
        )
    }

    /// Calls `name` with `args` on `track`, or for the boundary of the main track.
    fn call(&self, track: Option<TrackId>, name: &str, args: &str) -> InvocationId {
        let request = CallRequest {
            track,
            ..CallRequest::json(name, args)
        };
        t3dd_command::test_support::queued(self.registry.call(&mut self.source.locked(), request))
    }

    /// The last status given back to `invocation`, if any.
    fn status(&self, invocation: InvocationId) -> Option<Status> {
        let mut answers = self.answers.locked();
        while let Some(envelope) = self.registry.take_outbound() {
            answers.push((envelope.invocation, envelope.status));
        }
        answers
            .iter()
            .rev()
            .find(|(answered, _)| *answered == invocation)
            .map(|&(_, status)| status)
    }

    /// Whether `invocation` was answered `Done`.
    fn done(&self, invocation: InvocationId) -> bool {
        self.status(invocation) == Some(Status::Done)
    }

    /// The jobs the runner holds.
    fn held(&self) -> usize {
        self.jobs.held()
    }

    /// Ends the oldest job held, as a worker would: its end enters the global queue.
    fn end_a_job(&self) {
        let Some(task) = self.jobs.take_first() else {
            panic!("no job held");
        };
        if let JobPoll::Continue(task) = self.registry.step_job(task) {
            self.jobs.hold(task);
        }
    }
}

/// Asks the conductor's loop to stop when dropped: a driver that fails stops the loop too.
struct StopAtEnd(ConductorStop);

impl Drop for StopAtEnd {
    fn drop(&mut self) {
        self.0.request();
    }
}

/// A conductor whose main track, the first and only one, of a world of the tally, plays the
/// commands of the tally and of the global job at its boundary and carries the settings service,
/// and whose waits are counted.
struct Bench {
    rig: Rig,
    main: TrackId,
    outside: Outside,
}

/// A value the facts give: what changes when a fact matures.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "idle.ripe_settings", version = 1, default)]
#[settings(domain = "idle.ripe", group = none)]
pub struct RipeSettings {
    /// The units the process may use, as the facts say.
    #[reflect(range(0..=4096), unit = "count(units)")]
    #[setting(default = derived(units_of, reads = [t3dd_settings::fact_names::CPU_AVAILABLE_TOTAL]),
              origin = "fact: cpu.available_total", sources = "project, session",
              writer = author)]
    pub units: u32,
}

/// The units of `idle.ripe`: the fact, none while it is unknown.
fn units_of(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(
        view.unsigned(t3dd_settings::fact_names::CPU_AVAILABLE_TOTAL)
            .unwrap_or(0),
    )
}

/// The sets of the settings of the tests: the boundary of the tally, the files of the settings
/// service (its queue, the settle of the facts), a set of a track and a value of the facts.
const SETS: [(&str, &SettingSetDecl); 5] = [
    ("tally", TallyBoundarySettings::DECL),
    ("tally", TallyPlaySettings::DECL),
    ("trial", TrialTrack::DECL),
    (SETTING_MODULE.0, FileSettings::DECL),
    ("idle", RipeSettings::DECL),
];

/// A node of service that fails while its flag is set.
struct FailWhile(Arc<AtomicBool>);

impl ExclusiveTask for FailWhile {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if self.0.load(Ordering::Acquire) {
            return Err(TaskFault {
                code: t3dd_frame::track::codes::UNKNOWN_TRACK,
            });
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

impl Bench {
    /// The bench, its main track paused or not, its boundary read by `reader`, its settings
    /// service made by `prepare`.
    fn new(
        paused: bool,
        reader: BoundarySettingsReader,
        prepare: impl FnOnce(&mut SettingsService),
    ) -> Self {
        Self::made(paused, reader, prepare, None, tally_world())
    }

    /// The bench of a paused main track whose lot of service fails while `fails` is set.
    fn failing(fails: &Arc<AtomicBool>) -> Self {
        Self::made(
            true,
            TALLY_READER,
            |_| {},
            Some(Arc::clone(fails)),
            tally_world(),
        )
    }

    /// The bench of a paused main track whose world keeps a hierarchy: a world that takes the
    /// costs of the propagation.
    fn spatial() -> Self {
        let mut types = tally_registry();
        types.declare(&SPATIAL_TYPES);
        types.declare_resources(&SPATIAL_RESOURCES);
        let world = tally_world_of(&types);
        Self::made(true, TALLY_READER, |_| {}, None, world)
    }

    /// The bench, its main track paused or not, its boundary read by `reader`, its settings
    /// service made by `prepare`; a node of service that fails while `fails` is set, or none;
    /// the world of its main track, `world`.
    fn made(
        paused: bool,
        reader: BoundarySettingsReader,
        prepare: impl FnOnce(&mut SettingsService),
        fails: Option<Arc<AtomicBool>>,
        world: World,
    ) -> Self {
        let waits = Arc::new(Waits::default());
        let settings = FrameSettings::default();
        let window = wakes(settings.wait_precision_window);
        let counted = Arc::clone(&waits);
        let mut rig = Rig::with_waiter(
            &config(2, None),
            &settings,
            ConductorDrive::Owned,
            move |scheduler| {
                Box::new(CountingWaiter {
                    inner: ParkWaiter::new(scheduler.clock(), NanoDuration(0), window),
                    waits: counted,
                })
            },
        );
        // The registry on the clock of the scheduler, as the facade builds it: the lot dates
        // its passes, and the facts their maturity, on the clock the conductor reads.
        let registry = Arc::new(commands_on(
            Some(rig.scheduler.clock()),
            DIRECTORY,
            &[&tally::calls::SET, &jobs::SET],
        ));
        let jobs = Arc::new(HeldJobs::default());
        assert!(registry.set_runner(Box::new(Arc::clone(&jobs))));
        let wake = rig.conductor.wake_handle();
        assert!(rig.wake_for_calls_of(&registry));
        let template = StepTemplate::ordinary().with_commands(Arc::clone(&registry), reader);
        let mut service = ServiceTemplate::main(Arc::clone(&registry));
        if let Some(fails) = fails {
            service = service.with_node(
                ServicePlace::BeforeTrim(0),
                "idle.fails",
                ModuleName("idle"),
                Box::new(FailWhile(fails)),
            );
        }
        let service = service_graph(&rig, service);
        // No system: a step that writes nothing lets the track fall asleep.
        let (main, _) = add_track_in(&mut rig, "idle.main", template, &[], paused, service, world);
        if let Err(error) = rig.conductor.open_boundary(main) {
            panic!("the boundary opens: {error}");
        }
        let mut service = Box::new(test_settings_service(registry_of(&SETS)));
        install_born(&mut rig, &mut service, main, "main");
        prepare(&mut service);
        rig.conductor
            .set_settings_service(main_settings(&registry, service));
        Self {
            rig,
            main,
            outside: Outside {
                registry,
                waits,
                jobs,
                source: Arc::new(Mutex::new(CallSource::interface(9))),
                answers: Arc::new(Mutex::new(Vec::new())),
                wake,
            },
        }
    }

    /// The bench of a main track that plays, read by the reader of the tally.
    fn playing() -> Self {
        Self::new(false, TALLY_READER, |_| {})
    }

    /// Runs the conductor's own loop on this thread, the lots of service lent by `services`,
    /// while `script` acts and watches from another thread: the loop stops when the script
    /// ends, its result given back, a failure of the script raised here.
    fn drive<T: Send + 'static>(
        &mut self,
        services: &mut dyn ServiceSource,
        script: impl FnOnce(&Outside) -> T + Send + 'static,
    ) -> T {
        let stop = StopAtEnd(self.rig.conductor.stop_handle());
        let outside = self.outside.clone();
        let driver = std::thread::spawn(move || {
            let _stop = stop;
            script(&outside)
        });
        let ran = self.rig.conductor.run(&self.rig.scheduler, services);
        let result = driver.join();
        if let Err(error) = ran {
            panic!("the loop failed: {error}");
        }
        match result {
            Ok(value) => value,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }

    /// Lets the main track play until it falls asleep, the loop at rest.
    fn asleep(&mut self) {
        // A drive to the rest between two looks, kept in the fact waited for.
        let slept = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            let asleep = self.state_is(|state| matches!(state, TrackState::Asleep { .. }));
            if !asleep {
                self.drive(&mut Lent::default(), |outside| {
                    outside.settled("the rest", 0, &|_| true);
                });
            }
            asleep
        });
        assert!(slept, "the main track never slept");
    }

    /// Whether the state of the main track passes `test`.
    fn state_is(&self, test: impl Fn(&TrackState) -> bool) -> bool {
        self.rig
            .conductor
            .tracks()
            .get(self.main)
            .is_some_and(|sim| test(&sim.state))
    }

    /// Starts the global job of the tests, `slices` slices to its end: its call is accepted by
    /// the boundary of the main track, prepared at node S2, its job held; the loop back at
    /// rest. Its invocation.
    fn start_job(&mut self, digit: u32, slices: u32) -> InvocationId {
        let args = format!(r#"{{"digit": {digit}, "slices": {slices}}}"#);
        self.drive(&mut Lent::default(), move |outside| {
            let held = outside.held();
            let call = Cell::new(None);
            outside.stage(
                "the job started",
                |outside| call.set(Some(outside.call(None, AddCommand::NAME, &args))),
                |outside| outside.held() > held,
            );
            call.get().unwrap_or_else(|| panic!("the call"))
        })
    }

    /// The lots of `kind` the main track launched.
    fn lots(&self, kind: LotKind) -> u64 {
        self.rig
            .conductor
            .track_lots(self.main)
            .map_or(0, |(lots, _)| lots[kind.rank()])
    }

    /// The digits of the tally of the main track, at home.
    fn tally(&mut self) -> u64 {
        match self.rig.home_lot(self.main).world.resource::<Tally>() {
            Ok(tally) => tally.digits,
            Err(error) => panic!("the tally: {error}"),
        }
    }

    /// The settings service of the main track, at home.
    fn service(&mut self) -> &mut SettingsService {
        home_settings::home_settings(&mut self.rig)
    }

    /// The lots of service of the main track that came back having done nothing.
    fn idle_lots(&self) -> u64 {
        self.rig.conductor.status().events.service_lots_idle
    }
}

/// A world of the tally that declares the resources of the step.
fn tally_world() -> World {
    tally_world_of(&tally_registry())
}

/// A world of the types `types`, those of the tally among them, that holds the tally.
fn tally_world_of(types: &TypeRegistry) -> World {
    let mut world = world_of(types, &test_rules());
    if let Err(error) = world.insert_resource(Tally::default()) {
        panic!("the tally: {error}");
    }
    world
}

/// The facade of the tests: it asks for lots of service that do nothing, and lends entries of
/// the settings service that come from no command.
#[derive(Default)]
struct Lent {
    /// The lots of nothing still asked.
    asks: Arc<AtomicU32>,
    /// While set, the entries are lent to the next lot of service.
    armed: Arc<AtomicBool>,
    /// The entries lent once armed.
    entries: Vec<SettingsEntry>,
}

impl ServiceSource for Lent {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        if self.armed.load(Ordering::Acquire) {
            ServiceDemand::FACTS
        } else if self.asks.load(Ordering::Acquire) > 0 {
            ServiceDemand::SCENE
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        // Only the conductor takes: a look then a subtraction never go below zero.
        if demand.contains(ServiceDemand::SCENE) && self.asks.load(Ordering::Acquire) > 0 {
            self.asks.fetch_sub(1, Ordering::AcqRel);
        }
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn settings_entries(&mut self, _track: TrackId, entries: &mut Vec<SettingsEntry>) {
        if self.armed.swap(false, Ordering::AcqRel) {
            entries.append(&mut self.entries);
        }
    }
}

#[test]
fn global_work_asks_the_service_lot() {
    within_alone(|| {
        let mut bench = Bench::playing();
        bench.asleep();
        let call = bench.start_job(4, 1);
        bench.asleep();
        let (steps, services) = (bench.lots(LotKind::Step), bench.lots(LotKind::Service));
        // The end of the job enters the global queue: the lot of service that applies it, and
        // the sleep after; no lot of steps.
        let waits = bench.drive(&mut Lent::default(), move |outside| {
            outside.stage("the end served", Outside::end_a_job, |outside| {
                outside.done(call)
            })
        });
        assert!(waits <= 2, "{waits} waits");
        assert_eq!(bench.lots(LotKind::Service), services + 1);
        assert_eq!(bench.lots(LotKind::Step), steps);
        assert_eq!(bench.tally(), 4);
    });
}

#[test]
fn a_global_end_wakes_the_service_not_the_steps() {
    within_alone(|| {
        let mut bench = Bench::playing();
        bench.asleep();
        let call = bench.start_job(3, 1);
        bench.asleep();
        let steps = bench.lots(LotKind::Step);
        let slept = bench.rig.conductor.steps_slept(bench.main);
        bench.drive(&mut Lent::default(), move |outside| {
            outside.stage("the end served", Outside::end_a_job, |outside| {
                outside.done(call)
            });
        });
        // The track stays asleep: no lot of steps, no step slept through.
        assert_eq!(bench.lots(LotKind::Step), steps);
        assert_eq!(bench.rig.conductor.steps_slept(bench.main), slept);
        assert!(bench.state_is(|state| matches!(state, TrackState::Asleep { .. })));
        // A call in its own queue still wakes it.
        let main = bench.main;
        bench.drive(&mut Lent::default(), move |outside| {
            outside.stage_call(
                "the call played",
                Some(main),
                AddDigitCommand::NAME,
                r#"{"digit": 5}"#,
            );
        });
        assert!(bench.lots(LotKind::Step) > steps);
        assert_eq!(bench.tally(), 35);
    });
}

/// The waits of a call that wakes an asleep track: the lot of steps that plays it, the wait for
/// the next step (a step whose boundary played a command keeps its track awake, §3.10), the lot
/// of that step, which writes nothing, and the sleep after.
const CALL_WAITS: u64 = 4;

#[test]
fn a_global_end_never_swallows_the_next_wake() {
    within_alone(|| {
        let mut bench = Bench::playing();
        bench.asleep();
        let first = bench.start_job(1, 1);
        let second = bench.start_job(2, 1);
        bench.asleep();
        let main = bench.main;
        let waits = bench.drive(&mut Lent::default(), move |outside| {
            let ends = [first, second].map(|call| {
                outside.stage("an end served", Outside::end_a_job, |outside| {
                    outside.done(call)
                })
            });
            let played = outside.stage_call(
                "the call played",
                Some(main),
                AddDigitCommand::NAME,
                r#"{"digit": 3}"#,
            );
            (ends, played)
        });
        // Each end: the lot of service that applies it, the sleep after. The first end leaves
        // the mark of the global work down (node S2 lowers it, or the conductor finding it raised
        // without work): the second one wakes again.
        let ([first, second], played) = waits;
        assert!(first <= 2, "{first} waits for the first end");
        assert!(second <= 2, "{second} waits for the second end");
        assert!(played <= CALL_WAITS, "{played} waits for the call");
        assert_eq!(bench.tally(), 123);
    });
}

/// What the conductor says of the first lot of service of a series that did nothing.
const IDLE_LINE: &str = "a lot of service of the main track did nothing";

/// The bench of a paused main track: it plays no step, so that it is home at every cycle.
fn paused() -> Bench {
    Bench::new(true, TALLY_READER, |_| {})
}

/// An entry that sets the page of the lists of the settings service, `value`.
fn page_write(value: u64) -> SettingsEntry {
    named_session_write(
        FileSettings::LIST_PAGE_SIZE_NAME,
        SettingValue::Unsigned(value),
    )
}

/// The clock of the engine, now.
fn now(bench: &Bench) -> Nanos {
    bench.rig.scheduler.clock().now()
}

/// One lot of service of the main track that applies an entry, `value`, lent by `lent`: a lot
/// that does something.
fn lot_with_an_entry(bench: &mut Bench, lent: &mut Lent, value: u64) {
    lent.entries.push(page_write(value));
    lent.armed.store(true, Ordering::Release);
    let at = now(bench);
    bench.rig.settle_with(lent, at);
}

/// `count` lots of service of the main track that do nothing, asked by `lent`.
fn lots_of_nothing(bench: &mut Bench, lent: &mut Lent, count: u32) {
    lent.asks.store(count, Ordering::Release);
    let at = now(bench);
    bench.rig.settle_with(lent, at);
}

#[test]
fn an_idle_service_lot_is_counted_and_said_once() {
    within_alone(|| {
        let said = journal_lines_after(0, t3dd_frame::CHANNEL, IDLE_LINE);
        let mut bench = paused();
        let mut lent = Lent::default();
        // A lot that does something first: no series is open. The next lot gives back the
        // buffers of its version, which the track applied: something done too.
        lot_with_an_entry(&mut bench, &mut lent, 5);
        let idle = bench.idle_lots();
        lots_of_nothing(&mut bench, &mut lent, 1);
        assert_eq!(bench.idle_lots(), idle, "the buffers given back");
        // Three lots of nothing: each counted, the series said once.
        lots_of_nothing(&mut bench, &mut lent, 3);
        assert_eq!(bench.idle_lots(), idle + 3);
        // A lot that applies an entry ends the series, and is not counted; nor is the one that
        // gives back the buffers of its version.
        lot_with_an_entry(&mut bench, &mut lent, 6);
        lots_of_nothing(&mut bench, &mut lent, 1);
        assert_eq!(bench.idle_lots(), idle + 3);
        // Two more of nothing: a second series, said once more.
        lots_of_nothing(&mut bench, &mut lent, 2);
        assert_eq!(bench.idle_lots(), idle + 5);
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, IDLE_LINE) - said,
            2
        );
    });
}

#[test]
fn a_new_demand_after_an_idle_lot_is_not_delayed() {
    within(|| {
        let mut bench = paused();
        let mut lent = Lent::default();
        lot_with_an_entry(&mut bench, &mut lent, 5);
        // The first lot after gives back the buffers of the version, something done; the
        // second does nothing: the series of idle lots is open.
        let idle = bench.idle_lots();
        lots_of_nothing(&mut bench, &mut lent, 2);
        assert_eq!(bench.idle_lots(), idle + 1);
        let lots = bench.lots(LotKind::Service);
        // A demand at the same instant: its lot leaves at the next cycle.
        lent.asks.store(1, Ordering::Release);
        let at = bench.rig.conductor.time();
        let report = crate::l2_common::cycle_with(
            &mut bench.rig.conductor,
            &bench.rig.scheduler,
            &mut lent,
            at,
        );
        assert_eq!(report.launched, 1);
        assert_eq!(bench.lots(LotKind::Service), lots + 1);
        bench.rig.settle_with(&mut lent, at);
    });
}

/// The fact of the test of the full queue: one no setting of the tests reads, so that its
/// versions wake no track.
const RANK_FACT: &str = t3dd_settings::fact_names::GPU_ADAPTER_COUNT;

#[test]
fn entries_refused_by_the_queue_ask_the_next_lot() {
    within_alone(|| {
        let mut bench = Bench::playing();
        bench.asleep();
        let capacity = FileSettings::default().queue_capacity;
        // Two queues full and a few more: three lots.
        let count = 2 * capacity + 5;
        let mut lent = Lent {
            entries: (0..count)
                .map(|rank| {
                    SettingsEntry::Facts(
                        FactSet::new().with(RANK_FACT, FactValue::Unsigned(rank.into())),
                    )
                })
                .collect(),
            ..Lent::default()
        };
        let armed = Arc::clone(&lent.armed);
        let steps = bench.lots(LotKind::Step);
        let waits = bench.drive(&mut lent, move |outside| {
            outside.stage(
                "the entries lent",
                |outside| {
                    armed.store(true, Ordering::Release);
                    outside.wake.wake();
                },
                |_| true,
            )
        });
        assert!(
            waits <= u64::from(count / capacity) + 2,
            "{waits} waits for {count} entries"
        );
        assert_eq!(bench.lots(LotKind::Step), steps);
        // Each one applied, in its order: the last one holds.
        let rank = bench.service().registry().facts().get(RANK_FACT).clone();
        assert_eq!(rank, FactValue::Unsigned((count - 1).into()));
    });
}

#[test]
fn the_service_reasons_allocate_nothing() {
    within(|| {
        let mut bench = paused();
        let jobs = 3;
        for digit in 0..jobs {
            bench.start_job(digit, 1);
        }
        let mut lent = Lent::default();
        // The first line of the journal of a thread makes its ring, as at the first write of
        // any thread: before.
        t3dd_journal::journal!(
            info,
            t3dd_frame::CHANNEL,
            "the journal of the conductor of the test opens"
        );
        let idle = bench.idle_lots();
        // A lot of nothing, said in the journal at the first of its series, then a lot that
        // applies the end of a job: the first round warms what a lot takes once.
        let mut round = |bench: &mut Bench| {
            lent.asks.store(1, Ordering::Release);
            let at = now(bench);
            let idle = allocation_counter::measure(|| bench.rig.settle_with(&mut lent, at));
            bench.outside.end_a_job();
            let at = now(bench);
            let done = allocation_counter::measure(|| bench.rig.settle_with(&mut lent, at));
            idle.count_total + done.count_total
        };
        round(&mut bench);
        let counted: u64 = (1..jobs).map(|_| round(&mut bench)).sum();
        assert_eq!(counted, 0, "the return of a lot of service allocates");
        assert_eq!(bench.idle_lots(), idle + u64::from(jobs));
        assert_eq!(bench.tally(), 12);
    });
}

/// The calls of the test of the track in pause, more than its boundary takes in one lot.
const PAUSED_CALLS: u32 = 4;

#[test]
fn a_paused_track_cut_by_its_budget_gets_its_next_lot() {
    within_alone(|| {
        let reader = BoundarySettingsReader {
            read: read_spent,
            ..TALLY_READER
        };
        let mut bench = Bench::new(true, reader, |service| {
            let entry = named_session_write(
                "tally.boundary.budget_permille@main",
                SettingValue::Unsigned(SPENT_PERMILLE.into()),
            );
            assert!(service.push(entry).is_ok());
        });
        // The budget spent reaches the track: a lot of service, then a lot of no step.
        bench.rig.ask_service(bench.main);
        bench.drive(&mut Lent::default(), |outside| {
            outside.settled("the rest", 0, &|_| true);
        });
        let main = bench.main;
        let steps = bench.lots(LotKind::Step);
        bench.drive(&mut Lent::default(), move |outside| {
            let calls = Mutex::new(Vec::new());
            outside.stage(
                "every call played",
                |outside| {
                    for digit in 1..=PAUSED_CALLS {
                        let args = format!(r#"{{"digit": {digit}}}"#);
                        calls
                            .locked()
                            .push(outside.call(Some(main), AddDigitCommand::NAME, &args));
                    }
                },
                |outside| calls.locked().iter().all(|&call| outside.done(call)),
            );
        });
        // One call a lot: a lot of no step for each, no call made since.
        assert!(bench.lots(LotKind::Step) >= steps + u64::from(PAUSED_CALLS));
        assert_eq!(bench.rig.conductor.track_steps(main), Some(0));
        assert_eq!(bench.tally(), 1234);
    });
}

#[test]
fn a_lot_that_applies_one_slice_is_not_idle() {
    within(|| {
        let mut bench = paused();
        let slices = 3;
        let call = bench.start_job(7, slices);
        let idle = bench.idle_lots();
        let lots = bench.lots(LotKind::Service);
        bench.outside.end_a_job();
        let mut lent = Lent::default();
        let at = now(&bench);
        bench.rig.settle_with(&mut lent, at);
        // A lot for each slice, each doing something; the last ends the call.
        assert_eq!(bench.lots(LotKind::Service), lots + u64::from(slices));
        assert_eq!(bench.idle_lots(), idle);
        assert!(bench.outside.done(call));
        assert_eq!(bench.tally(), 7);
    });
}

#[test]
fn a_fact_that_matured_is_not_idle() {
    within(|| {
        // The facts that give means back settle a short time, which the test waits for.
        let mut bench = Bench::new(true, TALLY_READER, |service| {
            let entry = named_session_write(
                t3dd_settings::RegistrySettings::FACT_SETTLE_MS_NAME,
                SettingValue::Unsigned(1),
            );
            assert!(service.push(entry).is_ok());
            let cores = FactSet::new().with(
                t3dd_settings::fact_names::CPU_AVAILABLE_TOTAL,
                FactValue::Unsigned(4),
            );
            assert!(service.push(SettingsEntry::Facts(cores)).is_ok());
        });
        let mut lent = Lent::default();
        lot_with_an_entry(&mut bench, &mut lent, 5);
        // A fact that gives cores back: it matures at a later lot, which only its version
        // makes something.
        let more = FactSet::new().with(
            t3dd_settings::fact_names::CPU_AVAILABLE_TOTAL,
            FactValue::Unsigned(8),
        );
        lent.entries.push(SettingsEntry::Facts(more));
        lent.armed.store(true, Ordering::Release);
        let at = now(&bench);
        bench.rig.settle_with(&mut lent, at);
        let Some(due) = bench.service().registry().next_fact_due() else {
            panic!("the fact settles");
        };
        let generation = bench.service().registry().facts_generation();
        let idle = bench.idle_lots();
        // The lot of the deadline, once the clock of the service reached it.
        assert!(
            until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || now(&bench) >= due),
            "the deadline never came"
        );
        let at = now(&bench);
        bench.rig.settle_with(&mut lent, at);
        assert!(bench.service().registry().facts_generation() > generation);
        assert_eq!(bench.idle_lots(), idle);
    });
}

#[test]
fn a_lot_that_gives_the_costs_is_not_idle() {
    within(|| {
        let mut bench = Bench::spatial();
        let mut lent = Lent::default();
        lot_with_an_entry(&mut bench, &mut lent, 5);
        lots_of_nothing(&mut bench, &mut lent, 1);
        wait_for("the calibrated wake", || {
            bench.rig.scheduler.wake_cost().is_some()
        });
        let idle = bench.idle_lots();
        let lots = bench.lots(LotKind::Service);
        // A measure of the costs of the propagation: one lot of service gives it to the world.
        bench.rig.conductor.set_propagation_costs(PropagationCosts {
            dirty_trees_ns: 1.0,
            levels_ns: 1.0,
            workers: 0,
            wake_ns: 0.0,
        });
        let at = now(&bench);
        bench.rig.settle_with(&mut lent, at);
        assert_eq!(bench.lots(LotKind::Service), lots + 1);
        assert_eq!(bench.idle_lots(), idle);
    });
}

#[test]
fn costs_a_world_cannot_take_are_nothing_done() {
    within(|| {
        // Every world keeps its hierarchy (ecs.md amendment 27 point 6): the world of the tally
        // refuses these costs for another reason, a cost of a node that is not strictly
        // positive.
        let mut bench = paused();
        let mut lent = Lent::default();
        lot_with_an_entry(&mut bench, &mut lent, 5);
        lots_of_nothing(&mut bench, &mut lent, 1);
        wait_for("the calibrated wake", || {
            bench.rig.scheduler.wake_cost().is_some()
        });
        let idle = bench.idle_lots();
        let lots = bench.lots(LotKind::Service);
        bench.rig.conductor.set_propagation_costs(PropagationCosts {
            dirty_trees_ns: 0.0,
            levels_ns: 1.0,
            workers: 0,
            wake_ns: 0.0,
        });
        let at = now(&bench);
        bench.rig.settle_with(&mut lent, at);
        assert_eq!(bench.lots(LotKind::Service), lots + 1);
        assert_eq!(
            bench.idle_lots(),
            idle + 1,
            "costs refused are nothing done"
        );
    });
}

#[test]
fn a_failed_lot_is_not_counted_idle() {
    within(|| {
        let fails = Arc::new(AtomicBool::new(false));
        let mut bench = Bench::failing(&fails);
        let mut lent = Lent::default();
        lot_with_an_entry(&mut bench, &mut lent, 5);
        lots_of_nothing(&mut bench, &mut lent, 1);
        let idle = bench.idle_lots();
        let failed = bench.rig.conductor.status().stage_failed[LotKind::Service.rank()];
        // A lot of nothing that fails: it did not run to its end, it is counted failed only.
        fails.store(true, Ordering::Release);
        lots_of_nothing(&mut bench, &mut lent, 1);
        assert_eq!(
            bench.rig.conductor.status().stage_failed[LotKind::Service.rank()],
            failed + 1
        );
        assert_eq!(bench.idle_lots(), idle);
    });
}

#[test]
fn global_work_without_the_state_of_node_s2_launches_no_lot() {
    within(|| {
        let mut bench = paused();
        let call = bench.start_job(1, 1);
        // The state of node S2 taken from the service of the main track, as on a host that
        // never placed its settings: no pass serves the global work.
        let taken = bench
            .rig
            .conductor
            .main_service_load()
            .and_then(|load| load.global.take());
        assert!(taken.is_some());
        let lots = bench.lots(LotKind::Service);
        // The end of the job raises the mark of the global work: no lot for it.
        bench.outside.end_a_job();
        assert!(bench.outside.registry.global_work());
        let mut lent = Lent::default();
        for _ in 0..4 {
            let at = now(&bench);
            bench.rig.settle_with(&mut lent, at);
        }
        assert_eq!(bench.lots(LotKind::Service), lots);
        assert!(!bench.outside.done(call));
    });
}

/// What the conductor says of a lot of nothing that a node of a lot of steps asked for, its
/// reasons each apart.
const ASKED_LINE: &str = "the deadline of none, rings or clocks reloaded false, asked by a lot true, a retry due false, costs to give false, entries refused false, returns over half false";

#[test]
fn an_idle_lot_says_each_of_its_reasons() {
    within_alone(|| {
        let said = journal_lines_after(0, t3dd_frame::CHANNEL, ASKED_LINE);
        let mut bench = paused();
        let mut lent = Lent::default();
        lot_with_an_entry(&mut bench, &mut lent, 5);
        lots_of_nothing(&mut bench, &mut lent, 1);
        let idle = bench.idle_lots();
        // A lot asked by the track, which finds nothing to do: said with that reason alone.
        bench.rig.ask_service(bench.main);
        let at = now(&bench);
        bench.rig.settle_with(&mut lent, at);
        assert_eq!(bench.idle_lots(), idle + 1);
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, ASKED_LINE) - said,
            1
        );
    });
}

/// Fixed (test): how far after the instant of the cycle the facade of a test wants the next one.
const FACADE_DUE_AFTER: NanoDuration = NanoDuration::from_millis(1);

/// The facade of a test that wants the next cycle by a due of its own: it counts the ends of
/// cycle it is told of.
struct DueAtCycleEnd {
    /// The instant it wants the next cycle by.
    due: Nanos,
    /// The ends of cycle it was told of.
    told: u32,
}

impl ServiceSource for DueAtCycleEnd {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        ServiceDemand::NONE
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn at_cycle_end(&mut self, _now: Nanos) -> Option<Nanos> {
        self.told += 1;
        Some(self.due)
    }
}

/// The end of each cycle is told to the facade, on the conductor's thread, and the deadline of
/// the cycle takes the instant the facade gives back when it is nearer (`core.md` amendment 66):
/// what sorts the events of a host with a conductor at rest. Fault posed: the end of the cycle
/// not told → a paused track gives the cycle no deadline.
#[test]
fn the_end_of_a_cycle_takes_the_due_of_the_facade() {
    within_alone(|| {
        let mut bench = paused();
        let at = now(&bench);
        let due = at.saturating_add(FACADE_DUE_AFTER);
        let mut facade = DueAtCycleEnd { due, told: 0 };
        let report = bench
            .rig
            .conductor
            .cycle(&bench.rig.scheduler, &mut facade, at)
            .unwrap_or_else(|error| panic!("the cycle: {error}"));
        assert_eq!(facade.told, 1, "the end of the cycle told once");
        assert!(
            report.deadline.is_some_and(|deadline| deadline <= due),
            "the deadline of the cycle {:?} past the due of the facade {due:?}",
            report.deadline
        );
    });
}

/// Fixed (test): the looks before the wait at which the facade of a test says its work due.
const DUE_LOOKS: u32 = 2;

/// The facade of a test whose work is due at its first `DUE_LOOKS` looks before the wait, then
/// never: it counts the looks and the ends of the waits it is told of.
struct DueBeforeWait {
    /// The looks before the wait.
    looks: Arc<AtomicU32>,
    /// The waits said ended.
    ended: Arc<AtomicU32>,
}

impl ServiceSource for DueBeforeWait {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        ServiceDemand::NONE
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn before_wait(&mut self, _until: Option<Nanos>, _a_return_wakes: bool) -> Option<Nanos> {
        let looked = self.looks.fetch_add(1, Ordering::AcqRel);
        // The origin of the clock: an instant always past.
        (looked < DUE_LOOKS).then(Nanos::default)
    }

    fn after_wait(&mut self) {
        self.ended.fetch_add(1, Ordering::AcqRel);
    }
}

/// The facade is told each wait last, after every other look of the conductor, and work it
/// says due then skips the wait, counted as a sleep skipped; every look is followed by the end
/// of its wait (`core.md` amendment 66): what keeps an event a task played by the conductor on
/// its thread emitted from waiting for a wake that never comes. Fault posed: the wait not told
/// to the facade → no look, the script's wait for them fails.
#[test]
fn a_due_of_the_facade_before_the_wait_skips_it() {
    within_alone(|| {
        let mut bench = paused();
        let skipped = bench.rig.conductor.status().tally.sleeps_skipped;
        let looks = Arc::new(AtomicU32::new(0));
        let ended = Arc::new(AtomicU32::new(0));
        let mut facade = DueBeforeWait {
            looks: Arc::clone(&looks),
            ended: Arc::clone(&ended),
        };
        let seen = Arc::clone(&looks);
        bench.drive(&mut facade, move |_outside| {
            assert!(
                until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                    seen.load(Ordering::Acquire) > DUE_LOOKS
                }),
                "the conductor never told the facade its waits"
            );
        });
        let status = bench.rig.conductor.status();
        assert!(
            status.tally.sleeps_skipped >= skipped + u64::from(DUE_LOOKS),
            "the waits the facade's work skipped are counted"
        );
        assert_eq!(
            ended.load(Ordering::Acquire),
            looks.load(Ordering::Acquire),
            "every look followed by the end of its wait"
        );
    });
}
