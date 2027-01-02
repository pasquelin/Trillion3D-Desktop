//! The background jobs (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/005-ordonnanceur-le-monde-pendant-une-etape-une-s.md §3.13, §3.23 point 5, §3.24 point 3;
//! lot L4): a job of a command never runs on a frame worker, and
//! its job goes with a registry gone; a job in steps is taken by the service while a run is
//! open, cancelled between two steps or before its first; only the jobs of priority
//! `Background` give way to energy; a blocking task never runs on a frame worker; a token a
//! full shelf refused comes back; a step that panics ends its job in fault, answered, and keeps
//! its worker.

mod bound;
mod held;
mod image_period;
mod journal_lines;
mod l4_common;
mod l4_holds;
mod poll;
mod stop_by_a_task;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex};
use t3dd_command::HostFacts;
use t3dd_command::test_support::local_person;

use demo::{BakeCommand, FallCommand, ImportCommand, IndexCommand, TripCommand, WatchCommand};
use journal_lines::journal_lines;
use l4_common::{one_level, until, within};
use l4_holds::{family_of_thread, hold};
use stop_by_a_task::stop_by_a_task;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Lift, held_until};
use t3dd_base::{HasErrorCode, HostSet, KnownModule, ModuleName, NanoDuration};
use t3dd_command::{
    CallRequest, CallSource, CommandSettingsValues, JobPriority, JobReport, JobStep, Registry,
    RegistryBuilder, Status, command_set,
};
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Count, Counter, FrameHelpsBackground, JobHandle, JobSpawner,
    JobTraits, Scheduler, SchedulerConfig, SettingNumber, SteppedJob, SteppedJobState, TaskContext,
    TaskError, TaskHandle, TaskSettings, TaskTraits,
};
use t3dd_topology::ThermalLevel;
use t3dd_topology::test_support::energy_state;

/// The families the steps of the jobs of the commands ran on, and the steps run.
static COMMAND_FAMILIES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static COMMAND_STEPS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// The steps of each job of a command.
const COMMAND_STEPS_EACH: u64 = 20;

/// Notes a step of the job of command `at`: its family; done after its own
/// `COMMAND_STEPS_EACH`.
fn command_step(at: usize) -> JobStep {
    COMMAND_FAMILIES.locked().push(family_of_thread());
    if COMMAND_STEPS[at].fetch_add(1, Ordering::AcqRel) % COMMAND_STEPS_EACH
        == COMMAND_STEPS_EACH - 1
    {
        JobStep::Done
    } else {
        JobStep::Continue
    }
}

/// The commands of the tests: a job of each priority.
#[command_set(module = "demo")]
pub mod demo {
    use t3dd_command::{CommandError, JobCtx, JobStep, NoResult};

    /// Bake, in the background band.
    #[command(name = "demo.bake.run", effect = observe, phase = background,
              priority = background, scope = global, example(args = "{}"))]
    pub fn bake(
        _args: &NoResult,
        _result: &mut NoResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        Ok(super::command_step(0))
    }

    /// Import, a person waiting.
    #[command(name = "demo.import.run", effect = observe, phase = background,
              priority = interactive, scope = global, example(args = "{}"))]
    pub fn import(
        _args: &NoResult,
        _result: &mut NoResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        Ok(super::command_step(1))
    }

    /// Index, at the default priority.
    #[command(name = "demo.index.run", effect = observe, phase = background,
              scope = global, example(args = "{}"))]
    pub fn index(
        _args: &NoResult,
        _result: &mut NoResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        Ok(super::command_step(2))
    }

    /// Watch, in the background band, until it is cancelled.
    #[command(name = "demo.watch.run", effect = observe, phase = background,
              priority = background, scope = global, example(args = "{}"))]
    pub fn watch(
        _args: &NoResult,
        _result: &mut NoResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        super::WATCH_STEPS.fetch_add(1, core::sync::atomic::Ordering::AcqRel);
        Ok(JobStep::Continue)
    }

    /// Fall, at the default priority: its first step panics.
    #[command(name = "demo.fall.run", effect = observe, phase = background,
              scope = global, example(args = "{}"))]
    pub fn fall(
        _args: &NoResult,
        _result: &mut NoResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        panic!("a step of a job of a command of the test falls")
    }

    /// Trip, at the default priority: each step panics.
    ///
    /// Its own name tells its lines in the journal from those of `demo.fall.run`.
    #[command(name = "demo.trip.run", effect = observe, phase = background,
              scope = global, example(args = "{}"))]
    pub fn trip(
        _args: &NoResult,
        _result: &mut NoResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        panic!("a step of a job of a command of the test trips")
    }
}

/// The steps the job of `demo.watch.run` ran.
static WATCH_STEPS: AtomicU64 = AtomicU64::new(0);

/// The directory of the modules of the tests.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("demo"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// A registry of the foundation and of `demo`, run by the jobs of `scheduler`.
fn registry(
    scheduler: &Scheduler,
) -> Result<Arc<Registry>, Box<dyn std::error::Error + Send + Sync>> {
    registry_of(
        scheduler,
        &t3dd_command::test_support::test_command_settings(),
    )
}

/// A registry of the foundation and of `demo` with `settings`, run by the jobs of
/// `scheduler`.
fn registry_of(
    scheduler: &Scheduler,
    settings: &CommandSettingsValues,
) -> Result<Arc<Registry>, Box<dyn std::error::Error + Send + Sync>> {
    let host = HostFacts::for_tests();
    let mut builder = RegistryBuilder::new(DIRECTORY, settings, host);
    builder.add_set(&t3dd_command::CORE_SET)?;
    builder.add_set(&demo::SET)?;
    let registry = Arc::new(builder.freeze()?);
    assert!(registry.set_runner(Box::new(scheduler.job_runner(Arc::downgrade(&registry)))));
    Ok(registry)
}

/// Starts the job of `command`: its envelope says it is pending.
fn start(registry: &Registry, source: &mut CallSource, command: &str) -> bool {
    registry
        .call(source, CallRequest::json(command, "{}"))
        .ready()
        .is_some_and(|envelope| envelope.status == Status::Pending)
}

/// Holds the worker of service of `scheduler` with a task let go at `release`, and the guard
/// that lets it go when it falls (`Lift`), even when the hold is refused: the guard, then the
/// handle of the task held.
///
/// # Errors
///
/// What the post of the hold refused.
fn service_held<'a>(
    scheduler: &Scheduler,
    release: &'a Arc<AtomicBool>,
) -> Result<(Lift<'a>, TaskHandle), TaskError> {
    let released = Lift::releasing(release);
    let held = hold(scheduler, Band::Service, release)?;
    Ok((released, held))
}

#[test]
fn command_job_never_on_frame_worker() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(3, 2), &one_level(8))?;
        let registry = registry(&scheduler)?;
        let mut source = local_person(false);
        let commands = [BakeCommand::NAME, ImportCommand::NAME, IndexCommand::NAME];
        for command in commands {
            assert!(
                start(&registry, &mut source, command),
                "{command} did not start"
            );
        }
        // The steps of each job: each command its own count.
        assert!(until(|| COMMAND_STEPS.iter().all(|steps| steps
            .load(Ordering::Acquire)
            >= COMMAND_STEPS_EACH)));
        let families = families_of(&COMMAND_FAMILIES);
        assert!(
            families.iter().all(|family| *family == "service"),
            "a step of a job of a command ran elsewhere: {families:?}"
        );
        assert!(until(|| scheduler.status().jobs.in_use == 0));
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn registry_gone_drops_its_jobs() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let release = Arc::new(AtomicBool::new(false));
        // The worker of service busy: the job of the command waits on its shelf.
        let (released, busy) = service_held(&scheduler, &release)?;
        let registry = registry(&scheduler)?;
        let mut source = local_person(false);
        assert!(start(&registry, &mut source, IndexCommand::NAME));
        assert_eq!(scheduler.status().jobs.in_use, 1);
        drop(source);
        drop(registry);
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        assert!(until(|| scheduler.status().jobs.registry_gone == 1));
        // Counted first, then its place given back.
        assert!(until(|| scheduler.status().jobs.in_use == 0));
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The job of a command still queued when the scheduler stops goes back to its registry, which
/// tells its end: its caller is answered that the scheduler stops. Fault posed: the job left in its
/// place → the answer never comes.
#[test]
fn a_command_job_left_by_the_stop_goes_back_to_its_registry() {
    within(|| {
        // No worker of service: the job stays queued.
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 0), &one_level(4))?;
        let registry = registry(&scheduler)?;
        let mut source = local_person(false);
        assert!(start(&registry, &mut source, IndexCommand::NAME));
        assert_eq!(scheduler.status().jobs.in_use, 1);
        let _report = scheduler.stop_here();
        assert_eq!(registry.end_jobs_left(), 1);
        let answer = registry
            .take_outbound()
            .ok_or("the end of the job is answered")?;
        assert_eq!(
            answer.error_code().map(|code| code.as_str()),
            Some("task.stopping")
        );
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job in steps of the tests: `steps` steps, each noting its family and counting in
/// `ran`.
struct Steps {
    left: u64,
    /// How long each step works.
    work: Duration,
    ran: Arc<AtomicU64>,
    families: Arc<Mutex<Vec<&'static str>>>,
}

impl SteppedJob for Steps {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        self.families.locked().push(family_of_thread());
        if !self.work.is_zero() {
            std::thread::sleep(self.work);
        }
        self.ran.fetch_add(1, Ordering::AcqRel);
        self.left = self.left.saturating_sub(1);
        ctx.publish_progress(0.5, "test.steps");
        if self.left == 0 || ctx.is_cancelled() {
            JobStep::Done
        } else {
            JobStep::Continue
        }
    }
}

/// What a job in steps of the tests counts: the steps it ran, the families that ran them.
type Counted = (Box<Steps>, Arc<AtomicU64>, Arc<Mutex<Vec<&'static str>>>);

/// A job of `steps` steps, and what it counts.
fn steps(steps: u64) -> Counted {
    working_steps(steps, Duration::ZERO)
}

/// A job of `steps` steps of `work` each, and what it counts.
fn working_steps(steps: u64, work: Duration) -> Counted {
    let ran = Arc::new(AtomicU64::new(0));
    let families = Arc::new(Mutex::new(Vec::new()));
    (
        Box::new(Steps {
            left: steps,
            work,
            ran: Arc::clone(&ran),
            families: Arc::clone(&families),
        }),
        ran,
        families,
    )
}

/// The traits of a job in steps of `priority`.
fn traits(priority: JobPriority) -> JobTraits {
    JobTraits {
        priority,
        blocking: false,
        indivisible: false,
        preparation: false,
    }
}

#[test]
fn stepped_job_taken_by_service_while_a_run_is_open() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(2, 1), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        scheduler.open_frame_run();
        let (job, ran, families) = steps(50);
        let handle = spawner.spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) == 50));
        assert!(until(
            || spawner.job_state(handle) == SteppedJobState::Finished
        ));
        let families = families_of(&families);
        assert!(
            families.iter().all(|family| *family == "service"),
            "a frame worker took a step while a run was open: {families:?}"
        );
        scheduler.close_frame_run();
        // Between two runs, the frame workers take steps too: the worker of service held,
        // they alone run this one.
        let release = Arc::new(AtomicBool::new(false));
        let (released, busy) = service_held(&scheduler, &release)?;
        let (job, ran, families) = steps(50);
        spawner.spawn_job(job, traits(JobPriority::Normal))?;
        let ended = until(|| ran.load(Ordering::Acquire) == 50);
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        let families = families_of(&families);
        assert!(ended, "the frame workers took no step between two runs");
        assert!(
            families.iter().all(|family| *family == "frame"),
            "{families:?}"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_job_cancelled_before_its_first_step_never_runs_and_one_cancelled_later_ends() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let release = Arc::new(AtomicBool::new(false));
        // Every worker busy: the job waits for its first step. The service first: on one
        // level it helps the frame, and would take the task of frame held.
        let (released, service) = service_held(&scheduler, &release)?;
        let frame = hold(&scheduler, Band::Frame, &release)?;
        let (job, ran, _) = steps(10);
        let handle = spawner.spawn_job(job, traits(JobPriority::Normal))?;
        assert!(spawner.cancel_job(handle));
        drop(released);
        assert!(until(
            || scheduler.is_finished(frame) && scheduler.is_finished(service)
        ));
        assert!(until(
            || spawner.job_state(handle) == SteppedJobState::Cancelled
        ));
        assert_eq!(ran.load(Ordering::Acquire), 0, "a cancelled job ran a step");
        // Cancelled while it runs: it reads so between two steps and ends.
        let (job, ran, _) = steps(1_000_000);
        let handle = spawner.spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) > 3));
        assert!(until(|| matches!(
            spawner.job_state(handle),
            SteppedJobState::Running {
                stage: Some("test.steps"),
                ..
            } | SteppedJobState::Queued {
                stage: Some("test.steps"),
                ..
            }
        )));
        assert!(spawner.cancel_job(handle));
        assert!(until(
            || spawner.job_state(handle) == SteppedJobState::Cancelled
        ));
        assert!(!spawner.cancel_job(handle));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job in steps of `traits`, `HOT_STEPS` steps of a millisecond, posted on `scheduler` and
/// under way — three steps ran — when the machine turns hot: its handle, and the steps it ran.
fn hot_under_way(
    scheduler: &Scheduler,
    spawner: &JobSpawner,
    traits: JobTraits,
) -> Result<(JobHandle, Arc<AtomicU64>), TaskError> {
    let (job, ran, _) = working_steps(HOT_STEPS, Duration::from_millis(1));
    let handle = spawner.spawn_job(job, traits)?;
    assert!(until(|| ran.load(Ordering::Acquire) >= 3));
    scheduler.set_energy_state(&energy_state(false, ThermalLevel::Hot));
    Ok((handle, ran))
}

/// A job in steps of `priority` started while hot, then the machine cooled: how many steps it
/// ran while hot, and whether it ended with all its steps once cool.
fn while_hot(priority: JobPriority) -> Result<(u64, bool), TaskError> {
    let scheduler = Scheduler::start(&SchedulerConfig::for_tests(2, 2), &one_level(4))?;
    let spawner = scheduler.job_spawner();
    let (handle, ran) = hot_under_way(&scheduler, &spawner, traits(priority))?;
    // The step that ran at the heat ends: a job that gives way is then paused, its place in
    // the list of the pauses; one that does not keeps stepping.
    let paused = priority == JobPriority::Background;
    if paused {
        assert!(
            until(|| scheduler.status().jobs.paused == 1),
            "the job never paused"
        );
    } else {
        std::thread::sleep(Duration::from_millis(30));
    }
    let at_heat = ran.load(Ordering::Acquire);
    std::thread::sleep(Duration::from_millis(100));
    let hot_steps = ran.load(Ordering::Acquire) - at_heat;
    scheduler.set_energy_state(&energy_state(false, ThermalLevel::Cool));
    let ended = until(|| spawner.job_state(handle) == SteppedJobState::Finished)
        && ran.load(Ordering::Acquire) == HOT_STEPS;
    Ok((hot_steps, ended))
}

/// The steps of a job played around a heat: long enough to outlast it.
const HOT_STEPS: u64 = 500;

#[test]
fn background_yields_when_hot() {
    within(|| {
        let (hot_steps, ended) = while_hot(JobPriority::Background)?;
        assert_eq!(hot_steps, 0, "a background job took steps while hot");
        assert!(ended, "a step of the background job was lost");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn normal_job_keeps_running_when_hot() {
    within(|| {
        let (hot_steps, ended) = while_hot(JobPriority::Normal)?;
        assert!(ended, "a job of priority normal waited for the cool");
        assert!(
            hot_steps > 0,
            "a job of priority normal paused for the heat"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The families blocking tasks and blocking steps ran on.
static BLOCKING_FAMILIES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// The steps of the frame played around the blocking writes.
const STEPS_OF_FRAME: u64 = 1_000;

/// The blocking tasks and steps running now, and the most at once.
static BLOCKING_NOW: AtomicU64 = AtomicU64::new(0);
static BLOCKING_MOST: AtomicU64 = AtomicU64::new(0);

/// A blocking piece of work: counted while it runs, long enough for two to meet if the
/// ceiling let them.
fn blocking_piece() {
    let now = BLOCKING_NOW.fetch_add(1, Ordering::AcqRel) + 1;
    BLOCKING_MOST.fetch_max(now, Ordering::AcqRel);
    std::thread::sleep(Duration::from_micros(200));
    BLOCKING_NOW.fetch_sub(1, Ordering::AcqRel);
}

/// A blocking job of `left` steps, each a blocking piece.
struct BlockingSteps {
    left: u64,
    ran: Arc<AtomicU64>,
}

impl SteppedJob for BlockingSteps {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        BLOCKING_FAMILIES.locked().push(family_of_thread());
        blocking_piece();
        self.ran.fetch_add(1, Ordering::AcqRel);
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            JobStep::Done
        } else {
            JobStep::Continue
        }
    }
}

#[test]
fn blocking_write_never_runs_on_a_frame_worker() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(3, 2);
        config.max_blocking = Count::Set(1);
        let scheduler = Scheduler::start(&config, &one_level(8))?;
        let spawner = scheduler.job_spawner();
        let blocking = TaskTraits {
            blocking: true,
            family: None,
            ..TaskTraits::default()
        };
        let mut handles = Vec::new();
        for _ in 0..STEPS_OF_FRAME {
            // A step of a frame: a run open, a write of a save posted, the run closed — the
            // frame workers idle between two runs.
            scheduler.open_frame_run();
            handles.push(scheduler.spawn_boxed(
                Band::Deferred,
                blocking,
                Box::new(|_| {
                    BLOCKING_FAMILIES.locked().push(family_of_thread());
                    blocking_piece();
                }),
            )?);
            scheduler.close_frame_run();
        }
        let ran = Arc::new(AtomicU64::new(0));
        spawner.spawn_job(
            Box::new(BlockingSteps {
                left: 100,
                ran: Arc::clone(&ran),
            }),
            JobTraits {
                priority: JobPriority::Normal,
                blocking: true,
                indivisible: false,
                preparation: false,
            },
        )?;
        assert!(until(|| handles
            .iter()
            .all(|handle| scheduler.is_finished(*handle))));
        assert!(until(|| ran.load(Ordering::Acquire) == 100));
        let all = families_of(&BLOCKING_FAMILIES);
        assert_eq!(all.len(), 1_100);
        assert!(
            all.iter().all(|family| *family == "service"),
            "a blocking write ran on a frame worker"
        );
        // `task.service.max_blocking` = 1 holds for the tasks and the steps together.
        assert_eq!(
            BLOCKING_MOST.load(Ordering::Acquire),
            1,
            "more blocking work at once than the ceiling"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn overflowed_token_comes_back() {
    /// The jobs past the room of the shelf.
    const OVERFLOWED: u32 = 8;
    within(|| {
        let mut config = SchedulerConfig::for_tests(0, 1);
        // The fewest places the setting admits for the shelf, and eight jobs more.
        let shelf = *TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start();
        config.global_queue_slots = Count::Set(shelf);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let release = Arc::new(AtomicBool::new(false));
        // The one worker of service busy: the steps wait on the shelf.
        let (released, busy) = service_held(&scheduler, &release)?;
        let mut counts = Vec::new();
        for _ in 0..shelf + OVERFLOWED {
            let (job, ran, _) = steps(3);
            spawner.spawn_job(job, traits(JobPriority::Normal))?;
            counts.push(ran);
        }
        assert!(
            scheduler.status().jobs.overflowed >= u64::from(OVERFLOWED),
            "no token was refused"
        );
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        assert!(
            until(|| counts.iter().all(|ran| ran.load(Ordering::Acquire) == 3)),
            "a token refused by a full shelf was lost"
        );
        assert!(until(|| scheduler.status().jobs.in_use == 0));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn the_reserve_of_the_jobs_refuses_when_full() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(0, 1);
        let least = *TaskSettings::JOB_SLOTS_RANGE.start();
        config.jobs.job_slots = Count::Set(least);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        assert_eq!(scheduler.status().jobs.stepped_places, least);
        let spawner = scheduler.job_spawner();
        let release = Arc::new(AtomicBool::new(false));
        let (released, busy) = service_held(&scheduler, &release)?;
        for _ in 0..least {
            spawner.spawn_job(steps(1).0, traits(JobPriority::Normal))?;
        }
        assert_eq!(
            spawner
                .spawn_job(steps(1).0, traits(JobPriority::Normal))
                .map(drop),
            Err(TaskError::JobTableFull)
        );
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        assert!(until(|| scheduler.status().jobs.in_use == 0));
        spawner.spawn_job(steps(1).0, traits(JobPriority::Normal))?;
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A long job in steps played by the service alone wakes nobody between its steps:
/// the worker of service that posts the next step takes it itself.
#[test]
fn a_long_job_in_steps_wakes_nobody_between_its_steps() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 2);
        config.frame_helps_background = FrameHelpsBackground::Never;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        std::thread::sleep(Duration::from_millis(100));
        let wakes = scheduler.status().counter(Counter::WakesReceived);
        const LONG: u64 = 2_000;
        let (job, ran, _) = steps(LONG);
        let handle = scheduler
            .job_spawner()
            .spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) == LONG));
        assert!(until(
            || scheduler.job_spawner().job_state(handle) == SteppedJobState::Finished
        ));
        let woken = scheduler.status().counter(Counter::WakesReceived) - wakes;
        // The spawn wakes one; a handful for the edges, never one per step.
        assert!(woken <= 8, "{woken} wakes for {LONG} steps");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job of the background band paused for energy, then cancelled while still paused, ends
/// at once.
#[test]
fn a_job_paused_for_energy_is_reached_by_its_cancel() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(2, 2), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let (handle, ran) = hot_under_way(&scheduler, &spawner, traits(JobPriority::Background))?;
        assert!(until(|| scheduler.status().jobs.paused == 1));
        let status = scheduler.status().jobs;
        assert!(status.paused_for_heat && !status.paused_for_low_power);
        assert!(spawner.cancel_job(handle));
        assert!(
            until(|| spawner.job_state(handle) == SteppedJobState::Cancelled),
            "the cancel never reached the job paused"
        );
        assert!(ran.load(Ordering::Acquire) < HOT_STEPS);
        assert!(
            until(|| scheduler.status().jobs.paused == 0),
            "a job cancelled is still counted paused"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job of a command paused for energy, then cancelled by its registry, gives its place
/// back: the registry tells its runner, which queues it again so that its last step sees the
/// cancel (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md, §5).
#[test]
fn a_command_job_paused_for_energy_and_cancelled_by_its_registry_gives_its_place_back() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(2, 2), &one_level(4))?;
        let registry = registry(&scheduler)?;
        let mut source = local_person(false);
        let envelope = registry
            .call(&mut source, CallRequest::json(WatchCommand::NAME, "{}"))
            .ready()
            .ok_or("the job answers pending at once")?;
        assert_eq!(envelope.status, Status::Pending);
        let job = envelope.job.ok_or("a job")?;
        assert!(until(|| WATCH_STEPS.load(Ordering::Acquire) >= 3));
        scheduler.set_energy_state(&energy_state(false, ThermalLevel::Hot));
        assert!(
            until(|| scheduler.status().jobs.paused == 1),
            "the job never paused"
        );
        assert_eq!(scheduler.status().jobs.in_use, 1);
        assert!(registry.cancel_job(job)?);
        assert!(
            until(|| scheduler.status().jobs.in_use == 0),
            "the job cancelled while paused kept its place"
        );
        assert_eq!(scheduler.status().jobs.paused, 0);
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The places of the jobs of the commands: `job.max_running` plus one per participant that
/// may play a step at once — never a helper of preparation, which takes the steps of preparation
/// alone.
#[test]
fn the_places_of_the_commands_hold_one_more_per_participant() {
    /// The places of the helpers on the machine of the test: two sets of its four threads.
    const HELPER_PLACES: usize = 2 * 4;
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 2);
        config.jobs.command_places = 1;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let status = scheduler.status();
        assert_eq!(
            status.jobs.command_places as usize,
            1 + status.participant_places - HELPER_PLACES
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A blocking job whose first step holds until it is let go, then steps that note their
/// family.
struct GatedSteps {
    left: u64,
    inside: Arc<AtomicBool>,
    gate: Arc<AtomicBool>,
    ran: Arc<AtomicU64>,
    families: Arc<Mutex<Vec<&'static str>>>,
}

impl SteppedJob for GatedSteps {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        if !self.inside.swap(true, Ordering::AcqRel) {
            // Opened by the guard of the test (`Lift`), whatever way it ends; at most the
            // bound of a whole test, as a last resort: never by itself before the test saw what
            // it must.
            held_until(&self.gate);
        }
        self.families.locked().push(family_of_thread());
        self.ran.fetch_add(1, Ordering::AcqRel);
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            JobStep::Done
        } else {
            JobStep::Continue
        }
    }
}

/// A blocking job whose family of service goes to zero during a step never runs a step on a
/// frame worker: the steps after go to the band `Deferred`, which the
/// attached participant takes once it comes, never the idle frame worker.
#[test]
fn a_blocking_step_without_workers_of_service_never_runs_on_a_frame_worker() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        let topology = one_level(4);
        let scheduler = Scheduler::start(&config, &topology)?;
        const BLOCKING_STEPS: u64 = 50;
        let (inside, gate) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let opened = Lift::releasing(&gate);
        let ran = Arc::new(AtomicU64::new(0));
        let families = Arc::new(Mutex::new(Vec::new()));
        scheduler.job_spawner().spawn_job(
            Box::new(GatedSteps {
                left: BLOCKING_STEPS,
                inside: Arc::clone(&inside),
                gate: Arc::clone(&gate),
                ran: Arc::clone(&ran),
                families: Arc::clone(&families),
            }),
            JobTraits {
                priority: JobPriority::Normal,
                blocking: true,
                indivisible: false,
                preparation: false,
            },
        )?;
        assert!(until(|| inside.load(Ordering::Acquire)));
        // The family of service goes to zero while the first step runs: the next is posted
        // after.
        config.service_workers = Count::Set(0);
        scheduler.apply(&config, &topology)?;
        drop(opened);
        assert!(until(|| ran.load(Ordering::Acquire) >= 1));
        // The frame worker woken by work of its own looks at what it may take after.
        let frame_task =
            scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_| {}))?;
        assert!(until(|| scheduler.is_finished(frame_task)));
        std::thread::sleep(Duration::from_millis(200));
        let on_frame = |families: &Mutex<Vec<&'static str>>| {
            families
                .locked()
                .iter()
                .filter(|family| **family == "frame")
                .count()
        };
        assert_eq!(
            on_frame(&families),
            0,
            "a blocking step ran on a frame worker"
        );
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let ended = until(|| {
            assert!(me.pump(NanoDuration(5_000_000)).is_ok());
            ran.load(Ordering::Acquire) == BLOCKING_STEPS
        });
        drop(me);
        assert!(ended, "the blocking job never ended");
        assert_eq!(
            on_frame(&families),
            0,
            "a blocking step ran on a frame worker"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// On a machine of one core, a worker of frame and one of service: a job in steps ends
/// (§12, "one core").
#[test]
fn a_job_in_steps_ends_on_one_core() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(1))?;
        let spawner = scheduler.job_spawner();
        let (job, ran, _) = steps(200);
        let handle = spawner.spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) == 200));
        assert!(until(
            || spawner.job_state(handle) == SteppedJobState::Finished
        ));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Jobs of the background band paused, then cancelled while the pause lasts, round after
/// round, more than the list of the pauses has places: a place is
/// inscribed once, the list never fills, the jobs paused after are resumed when it lifts.
#[test]
fn cancels_during_a_long_pause_never_fill_the_list_of_the_pauses() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.jobs.job_slots = Count::Set(*TaskSettings::JOB_SLOTS_RANGE.start());
        config.jobs.command_places = 1;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let places = scheduler.status().jobs;
        let rounds = (places.command_places + places.stepped_places) as usize;
        scheduler.set_energy_state(&energy_state(false, ThermalLevel::Hot));
        for _ in 0..rounds {
            let mut handles = Vec::new();
            for _ in 0..4 {
                let (job, _, _) = steps(10);
                handles.push(spawner.spawn_job(job, traits(JobPriority::Background))?);
            }
            assert!(until(|| scheduler.status().jobs.paused == 4));
            for handle in &handles {
                assert!(spawner.cancel_job(*handle));
            }
            assert!(until(|| handles.iter().all(|handle| spawner
                .job_state(*handle)
                == SteppedJobState::Cancelled)));
        }
        // Still hot: four more pause, then the cool resumes them all.
        let mut counted = Vec::new();
        for _ in 0..4 {
            let (job, ran, _) = steps(10);
            counted.push((
                spawner.spawn_job(job, traits(JobPriority::Background))?,
                ran,
            ));
        }
        assert!(until(|| scheduler.status().jobs.paused == 4));
        scheduler.set_energy_state(&energy_state(false, ThermalLevel::Cool));
        assert!(
            until(|| counted.iter().all(|(handle, ran)| {
                spawner.job_state(*handle) == SteppedJobState::Finished
                    && ran.load(Ordering::Acquire) == 10
            })),
            "a job paused after the cancels was never resumed"
        );
        assert_eq!(scheduler.status().jobs.paused, 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A blocking step posted for the workers of service before their family goes to zero is
/// taken by the attached participant, never left waiting.
#[test]
fn a_blocking_step_posted_before_the_service_goes_is_never_left_waiting() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        let topology = one_level(4);
        let scheduler = Scheduler::start(&config, &topology)?;
        let release = Arc::new(AtomicBool::new(false));
        // The worker of service busy: the first step of the job waits on its shelf.
        let (released, busy) = service_held(&scheduler, &release)?;
        let (job, ran, families) = steps(5);
        scheduler.job_spawner().spawn_job(
            job,
            JobTraits {
                priority: JobPriority::Normal,
                blocking: true,
                indivisible: false,
                preparation: false,
            },
        )?;
        config.service_workers = Count::Set(0);
        scheduler.apply(&config, &topology)?;
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let ended = until(|| {
            assert!(me.pump(NanoDuration(5_000_000)).is_ok());
            ran.load(Ordering::Acquire) == 5
        });
        drop(me);
        assert!(
            ended,
            "a blocking step was left for the workers of service gone"
        );
        // Every step ran on the attached participant: none was taken before the service went.
        let families = families_of(&families);
        assert!(
            families.len() == 5 && families.iter().all(|family| *family == "other"),
            "{families:?}"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The table of the lanes at the most its setting admits, and the lists of the jobs sized on
/// it: the scheduler starts.
#[test]
fn the_largest_number_of_lanes_starts() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.lanes.max_lanes = *TaskSettings::MAX_LANES_RANGE.end();
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        assert!(scheduler.status().jobs.stepped_places > 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A setting outside its range is refused whole, by its name, its value and its range:
/// never brought back within it.
#[test]
fn a_setting_outside_its_range_is_refused_with_it() {
    let range = TaskSettings::JOB_SLOTS_RANGE;
    let below = *range.start() - 1;
    let mut config = SchedulerConfig::for_tests(1, 1);
    config.jobs.job_slots = Count::Set(below);
    let refused = Scheduler::start(&config, &one_level(4)).map(drop);
    assert_eq!(
        refused,
        Err(TaskError::SettingOutOfRange {
            setting: TaskSettings::JOB_SLOTS_NAME,
            value: SettingNumber::Whole(u64::from(below)),
            lowest: SettingNumber::Whole(u64::from(*range.start())),
            highest: SettingNumber::Whole(u64::from(*range.end())),
        })
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(t3dd_tasks::codes::SETTING_OUT_OF_RANGE)
    );
}

/// `task.step_overruns_before_demotion`: a job whose steps overrun
/// the budget of a step is demoted after that many in a row, not before; a value other than
/// the default rules it.
#[test]
fn a_job_is_demoted_after_its_count_of_overruns() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        // A period known: the budget of a step is a part of it.
        config.initial_frame_period = Some(image_period::IMAGE_PERIOD);
        let row = TaskSettings::STEP_OVERRUNS_BEFORE_DEMOTION_DEFAULT + 2;
        config.jobs.step_overruns_before_demotion = row;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let spawner = scheduler.job_spawner();
        // Each step lasts longer than a whole period: past any budget of a step.
        let work = Duration::from_millis(10);
        for (steps, demoted) in [(row - 1, 0), (row, 1)] {
            let (job, ran, _) = working_steps(u64::from(steps), work);
            spawner.spawn_job(job, traits(JobPriority::Normal))?;
            assert!(until(|| ran.load(Ordering::Acquire) == u64::from(steps)));
            assert!(until(|| scheduler.status().jobs.in_use == 0));
            assert_eq!(scheduler.status().jobs.demotions, demoted, "{steps} steps");
        }
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job in steps whose first step panics; its drop is noted, then panics too when `again`.
struct Falls {
    dropped: Arc<AtomicBool>,
    again: bool,
}

impl SteppedJob for Falls {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        panic!("a step of a job in steps of the test falls")
    }
}

impl Drop for Falls {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Release);
        assert!(
            !self.again,
            "a job of the test falls again as it is dropped"
        );
    }
}

/// A job in steps that goes on until it reads its cancel, then panics in that step.
struct FallsOnCancel {
    ran: Arc<AtomicU64>,
}

impl SteppedJob for FallsOnCancel {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        self.ran.fetch_add(1, Ordering::AcqRel);
        assert!(!ctx.is_cancelled(), "a cancelled job of the test falls");
        JobStep::Continue
    }
}

/// What the handle of a job whose step panicked reads (§3.13).
const PANICKED: SteppedJobState = SteppedJobState::Failed {
    code: t3dd_tasks::codes::JOB_PANICKED,
};

/// The end of the job of `handle`, once it reads other than `Queued`, `Running` or `Paused`;
/// `None` when it never did within the wait.
fn end_of(spawner: &JobSpawner, handle: JobHandle) -> Option<SteppedJobState> {
    let mut seen = None;
    let ended = until(|| {
        let now = spawner.job_state(handle);
        seen = Some(now);
        !matches!(
            now,
            SteppedJobState::Queued { .. }
                | SteppedJobState::Running { .. }
                | SteppedJobState::Paused { .. }
        )
    });
    seen.filter(|_| ended)
}

/// A step that panics, of a job in steps or of a job of a command, ends its job in fault and
/// keeps its worker (§3.13): the job is dropped — a panic of its drop caught too —, its place
/// ends, its handle reads `Failed { code: task.job_panicked }` — cancelled too, the panic
/// winning over the cancel —, and the one worker of the scheduler — of service, then of frame
/// — takes the next job and is still there at the stop.
#[test]
fn a_panicking_job_step_keeps_its_worker() {
    within(|| {
        for (frame, service) in [(0, 1), (1, 0)] {
            let scheduler =
                Scheduler::start(&SchedulerConfig::for_tests(frame, service), &one_level(4))?;
            let live = scheduler.status().live_workers;
            assert_eq!(live, 1, "{frame} of frame, {service} of service");
            let spawner = scheduler.job_spawner();
            for again in [false, true] {
                let dropped = Arc::new(AtomicBool::new(false));
                let falls = Box::new(Falls {
                    dropped: Arc::clone(&dropped),
                    again,
                });
                let handle = spawner.spawn_job(falls, traits(JobPriority::Normal))?;
                assert_eq!(
                    end_of(&spawner, handle),
                    Some(PANICKED),
                    "the end of the job whose step panicked (its drop panics: {again})"
                );
                assert!(
                    dropped.load(Ordering::Acquire),
                    "the job whose step panicked was not dropped"
                );
                // The place goes back to its free list just after its end is written.
                assert!(
                    until(|| scheduler.status().jobs.in_use == 0),
                    "the job whose step panicked kept its place"
                );
            }
            // Cancelled once begun, its next step panics: the panic wins over the cancel.
            let ran = Arc::new(AtomicU64::new(0));
            let handle = spawner.spawn_job(
                Box::new(FallsOnCancel {
                    ran: Arc::clone(&ran),
                }),
                traits(JobPriority::Normal),
            )?;
            assert!(until(|| ran.load(Ordering::Acquire) > 0));
            assert!(spawner.cancel_job(handle));
            assert_eq!(
                end_of(&spawner, handle),
                Some(PANICKED),
                "the end of the job cancelled whose step panicked"
            );
            // A job of a command never runs on a frame worker: the worker of service alone.
            let registry = (service > 0).then(|| registry(&scheduler)).transpose()?;
            if let Some(registry) = &registry {
                let mut source = local_person(false);
                assert!(start(registry, &mut source, FallCommand::NAME));
                assert!(
                    until(|| scheduler.status().jobs.in_use == 0),
                    "the job of the command whose step panicked kept its place"
                );
            }
            // The one worker took the panics: it takes the next job, and the stop finds it.
            let (job, ran, _) = steps(5);
            let handle = spawner.spawn_job(job, traits(JobPriority::Normal))?;
            assert!(
                until(|| spawner.job_state(handle) == SteppedJobState::Finished),
                "the worker died with the step that panicked"
            );
            assert_eq!(ran.load(Ordering::Acquire), 5);
            assert_eq!(scheduler.status().live_workers, live);
            drop(registry);
            drop(spawner);
            scheduler.stop();
        }
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The handler of a job of a command that panics (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.7): the
/// registry closes the job in failure — its caller answered `command.internal`, `job.status`
/// reading it failed, the panic written once to the journal —, and gives its place back: with
/// `job.max_running` at one, a second job of the same command runs and answers too.
#[test]
fn a_panicking_command_job_answers_its_caller() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.jobs.command_places = 1;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let mut settings = t3dd_command::test_support::test_command_settings();
        settings.job_max_running = 1;
        let registry = registry_of(&scheduler, &settings)?;
        let mut source = local_person(false);
        // Each job that ended adds one line naming the command, and one only.
        for (jobs_done, round) in (1_usize..).zip(["first", "second"]) {
            let pending = registry
                .call(&mut source, CallRequest::json(TripCommand::NAME, "{}"))
                .ready()
                .ok_or("the call answers at once")?;
            assert_eq!(
                (pending.status, pending.error_code()),
                (Status::Pending, None),
                "the {round} job was refused"
            );
            let job = pending.job.ok_or("a job")?;
            let mut answer = None;
            assert!(
                until(|| {
                    while let Some(envelope) = registry.take_outbound() {
                        if envelope.job == Some(job) {
                            answer = Some(envelope);
                        }
                    }
                    answer.is_some()
                }),
                "the caller of the {round} job whose handler panicked had no answer"
            );
            let answer = answer.ok_or("an answer")?;
            assert_eq!(
                (answer.status, answer.error_code()),
                (Status::Failed, Some(t3dd_command::codes::INTERNAL)),
                "the answer of the {round} job"
            );
            let status = registry
                .call(
                    &mut source,
                    CallRequest::json("job.status", &format!("{{\"id\":\"{job}\"}}")),
                )
                .ready()
                .ok_or("job.status answers at once")?;
            let report = status
                .result_as::<JobReport>()
                .ok_or("job.status gives a report")?;
            assert_eq!(
                (report.state.as_str(), report.error.as_str()),
                ("failed", "command.internal"),
                "job.status of the {round} job"
            );
            assert!(
                until(|| scheduler.status().jobs.in_use == 0),
                "the {round} job kept its place in the scheduler"
            );
            // The registry wrote the panic to the journal, once, on the channel `command`;
            // the protection of the step of the scheduler never saw it.
            let line =
                format!("the handler of the command demo.trip.run panicked in the job {job}:");
            assert!(
                until(|| journal_lines(Some(t3dd_command::codes::CHANNEL), &line) > 0),
                "the panic of the {round} job is not in the journal"
            );
            assert_eq!(
                journal_lines(None, &line),
                1,
                "the panic of the {round} job in the journal"
            );
            assert_eq!(
                journal_lines(Some(t3dd_tasks::CHANNEL), TripCommand::NAME),
                0,
                "the scheduler wrote the panic of the {round} job to the journal too"
            );
            assert_eq!(
                journal_lines(None, TripCommand::NAME),
                jobs_done,
                "the lines of the journal that name the command, at the {round} job"
            );
        }
        assert_eq!(scheduler.status().live_workers, 1);
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The traits of an indivisible job in steps of `priority` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
fn indivisible(priority: JobPriority) -> JobTraits {
    JobTraits {
        indivisible: true,
        ..traits(priority)
    }
}

/// The families that ran the steps of a job of the tests.
fn families_of(families: &Mutex<Vec<&'static str>>) -> Vec<&'static str> {
    families.locked().clone()
}

/// An indivisible job of `priority`, posted between two runs while the one worker of service is
/// held: the frame workers take the steps of a job that gives way — the proof they look at the
/// shelf of steps —, never its own; let go, the worker of service plays it.
fn indivisible_waits_for_the_service(priority: JobPriority) -> Result<(), TaskError> {
    let scheduler = Scheduler::start(&SchedulerConfig::for_tests(2, 1), &one_level(4))?;
    let spawner = scheduler.job_spawner();
    let release = Arc::new(AtomicBool::new(false));
    let (released, busy) = service_held(&scheduler, &release)?;
    let (whole, whole_ran, whole_families) = steps(1);
    let whole_handle = spawner.spawn_job(whole, indivisible(priority))?;
    // A job that gives way, posted after it: the frame workers play it between two runs.
    let (cut, cut_ran, cut_families) = steps(20);
    spawner.spawn_job(cut, traits(JobPriority::Normal))?;
    assert!(until(|| cut_ran.load(Ordering::Acquire) == 20));
    assert!(
        families_of(&cut_families)
            .iter()
            .all(|family| *family == "frame"),
        "the frame workers did not take the shelf of steps"
    );
    assert_eq!(
        whole_ran.load(Ordering::Acquire),
        0,
        "an indivisible step ran on a frame worker"
    );
    drop(released);
    assert!(until(|| scheduler.is_finished(busy)));
    assert!(until(
        || spawner.job_state(whole_handle) == SteppedJobState::Finished
    ));
    assert_eq!(families_of(&whole_families), ["service"]);
    Ok(())
}

/// An indivisible job never runs on a frame worker: its step goes to the shelf of the indivisible
/// steps of the band `Deferred`, never to the shelf of steps the frame workers take between two
/// runs.
#[test]
fn an_indivisible_job_never_runs_on_a_frame_worker() {
    within(|| indivisible_waits_for_the_service(JobPriority::Normal))
        .unwrap_or_else(|error| panic!("{error}"));
}

/// An indivisible job of priority `Interactive` without a waited worker goes to the shelf of the
/// indivisible steps of the band `Deferred`, never back to the shelf of steps.
#[test]
fn an_indivisible_interactive_job_without_waited_worker_goes_to_the_deferred_band() {
    within(|| indivisible_waits_for_the_service(JobPriority::Interactive))
        .unwrap_or_else(|error| panic!("{error}"));
}

/// What a step of `AsksForLongSteps` saw: the family that ran it, and whether a long step is left
/// to the workers of service.
type Asked = Arc<Mutex<Vec<(&'static str, bool)>>>;

/// A job of one step that notes what the context says of long steps.
struct AsksForLongSteps(Asked);

impl SteppedJob for AsksForLongSteps {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        self.0
            .locked()
            .push((family_of_thread(), ctx.leaves_long_steps()));
        JobStep::Done
    }
}

/// A long step is left to the workers of service by a frame worker alone, and only when there is
/// one: a worker of service that left it would hold back the step its job waits for.
#[test]
fn only_a_frame_worker_leaves_long_steps_to_the_service() {
    within(|| {
        let asked = Asked::default();
        let ask = || Box::new(AsksForLongSteps(Arc::clone(&asked)));
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(2, 1), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let release = Arc::new(AtomicBool::new(false));
        // The one worker of service held: a frame worker takes the first.
        let (released, busy) = service_held(&scheduler, &release)?;
        spawner.spawn_job(ask(), traits(JobPriority::Normal))?;
        assert!(until(|| asked.locked().len() == 1));
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        spawner.spawn_job(ask(), indivisible(JobPriority::Normal))?;
        assert!(until(|| asked.locked().len() == 2));
        // No worker of service: nobody else would play it.
        let alone = Scheduler::start(&SchedulerConfig::for_tests(2, 0), &one_level(4))?;
        alone
            .job_spawner()
            .spawn_job(ask(), traits(JobPriority::Normal))?;
        assert!(until(|| asked.locked().len() == 3));
        assert_eq!(
            *asked.locked(),
            [("frame", true), ("service", false), ("frame", false)]
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Without a worker of service, the attached participant takes an indivisible step only while
/// no run of a frame band is open: during a run its pump leaves it — and
/// takes the rest of the band `Deferred` —; the run closed, the pump plays it.
#[test]
fn an_indivisible_job_without_service_worker_waits_for_no_open_run() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 0), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        scheduler.open_frame_run();
        let (job, ran, families) = steps(1);
        let handle = spawner.spawn_job(job, indivisible(JobPriority::Normal))?;
        // The rest of the band `Deferred` is never held back by it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): a
        // task posted on its global shelf by a thread outside runs during the run.
        let deferred = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    scheduler.spawn_boxed(Band::Deferred, TaskTraits::default(), Box::new(|_| {}))
                })
                .join()
        })
        .map_err(|_| TaskError::Stopping)??;
        for _ in 0..20 {
            assert!(me.pump(NanoDuration(1_000_000)).is_ok());
        }
        assert!(
            scheduler.is_finished(deferred),
            "a task of the band Deferred waited behind an indivisible step"
        );
        assert_eq!(
            ran.load(Ordering::Acquire),
            0,
            "the attached participant took an indivisible step during an open run"
        );
        scheduler.close_frame_run();
        let ended = until(|| {
            assert!(me.pump(NanoDuration(5_000_000)).is_ok());
            spawner.job_state(handle) == SteppedJobState::Finished
        });
        drop(me);
        assert!(ended, "the indivisible job never ended once the run closed");
        assert_eq!(families_of(&families), ["other"]);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// An indivisible step is not counted against the budget of a step: it
/// never runs on a frame worker, whose start of stages the budget guards. A job that gives way
/// with the same step is counted.
#[test]
fn an_indivisible_step_is_not_counted_as_overrun() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        // A period known: the budget of a step is a part of it.
        config.initial_frame_period = Some(image_period::IMAGE_PERIOD);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let spawner = scheduler.job_spawner();
        // A step longer than a whole period: past any budget of a step.
        let work = Duration::from_millis(10);
        let (job, ran, _) = working_steps(1, work);
        spawner.spawn_job(job, indivisible(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) == 1));
        assert!(until(|| scheduler.status().jobs.in_use == 0));
        assert_eq!(scheduler.status().jobs.step_overruns, 0);
        let (job, ran, _) = working_steps(1, work);
        spawner.spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) == 1));
        assert!(until(|| scheduler.status().jobs.in_use == 0));
        assert_eq!(scheduler.status().jobs.step_overruns, 1);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// `TaskOpener` posts, cancels and reads a job in steps as `JobSpawner` does:
/// the same function, the same errors; once its stop is written, the post is refused
/// `task.stopping`, the cancel answers false and the state reads the end written — `Finished`
/// when none is; a step under way would still read `Running`.
#[test]
fn task_opener_spawns_jobs_like_the_spawner() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let (job, ran, _) = steps(5);
        let handle = opener.spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) == 5));
        assert!(until(
            || opener.job_state(handle) == SteppedJobState::Finished
        ));
        assert_eq!(
            scheduler.job_spawner().job_state(handle),
            SteppedJobState::Finished
        );
        // Cancelled while it runs, as by the spawner.
        let (job, ran, _) = steps(1_000_000);
        let handle = opener.spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) > 3));
        assert!(opener.cancel_job(handle));
        assert!(until(
            || opener.job_state(handle) == SteppedJobState::Cancelled
        ));
        assert!(!opener.cancel_job(handle));
        // A spawner keeps the shared state alive past the stop, so the reads below meet the
        // stop written, not the state gone: the end written reads as written, by both.
        let spawner = scheduler.job_spawner();
        drop(scheduler);
        let (job, _, _) = steps(1);
        assert_eq!(
            opener
                .spawn_job(job, traits(JobPriority::Normal))
                .map(drop)
                .map_err(|error| error.code()),
            Err(t3dd_tasks::codes::STOPPING)
        );
        assert!(!opener.cancel_job(handle));
        assert_eq!(opener.job_state(handle), SteppedJobState::Cancelled);
        assert_eq!(spawner.job_state(handle), SteppedJobState::Cancelled);
        drop(spawner);
        // Without a worker of service, a blocking job is refused as by the spawner.
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 0), &one_level(4))?;
        let (job, _, _) = steps(1);
        let blocking = JobTraits {
            blocking: true,
            ..traits(JobPriority::Normal)
        };
        assert_eq!(
            scheduler
                .task_opener()
                .spawn_job(job, blocking)
                .map(drop)
                .map_err(|error| error.code()),
            Err(t3dd_tasks::codes::BLOCKING_WITHOUT_WORKER)
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Once the stop is written, a job the stop let go — still running when it came — reads
/// `Finished` by the spawner and by the opener, never its last phase for ever; a cancel answers
/// false.
#[test]
fn a_job_let_go_by_the_stop_reads_finished() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let opener = scheduler.task_opener();
        let (job, ran, _) = steps(1_000_000);
        let handle = spawner.spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) > 3));
        drop(scheduler);
        assert_eq!(spawner.job_state(handle), SteppedJobState::Finished);
        assert_eq!(opener.job_state(handle), SteppedJobState::Finished);
        assert!(!spawner.cancel_job(handle));
        assert!(!opener.cancel_job(handle));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job in steps that keeps the spawner of its scheduler, goes on for ever, and says when it
/// falls.
struct KeepsItsSpawner {
    _spawner: JobSpawner,
    ran: Arc<AtomicU64>,
    fell: Arc<AtomicBool>,
}

impl SteppedJob for KeepsItsSpawner {
    fn step(&mut self, _: &TaskContext<'_>) -> JobStep {
        self.ran.fetch_add(1, Ordering::AcqRel);
        JobStep::Continue
    }
}

impl Drop for KeepsItsSpawner {
    fn drop(&mut self) {
        self.fell.store(true, Ordering::Release);
    }
}

/// A job that keeps the spawner of its scheduler — the shared state of the scheduler, which
/// holds the job — falls at the stop: the stop lets go every job left, and the two never keep
/// each other alive.
#[test]
fn a_job_that_keeps_its_spawner_falls_at_the_stop() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let (ran, fell) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let job = Box::new(KeepsItsSpawner {
            _spawner: scheduler.job_spawner(),
            ran: Arc::clone(&ran),
            fell: Arc::clone(&fell),
        });
        let _handle = scheduler
            .job_spawner()
            .spawn_job(job, traits(JobPriority::Normal))?;
        assert!(until(|| ran.load(Ordering::Acquire) > 0));
        drop(scheduler);
        assert!(fell.load(Ordering::Acquire), "the job outlived the stop");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job in steps whose one step holds until `gate` opens, then notes whether it reads its cancel
/// and answers `Done` if `done`, `Continue` otherwise.
struct StepThroughTheStop {
    inside: Arc<AtomicBool>,
    gate: Arc<AtomicBool>,
    saw_cancel: Arc<AtomicBool>,
    done: bool,
}

impl SteppedJob for StepThroughTheStop {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        self.inside.store(true, Ordering::Release);
        held_until(&self.gate);
        self.saw_cancel.store(ctx.is_cancelled(), Ordering::Release);
        if self.done {
            JobStep::Done
        } else {
            JobStep::Continue
        }
    }
}

/// A stop written by a task, which waits for no worker, while a step runs: the job still reads
/// `Running` until its step ends; a cancel then answers false yet is told, and the step reads
/// it; the job ends `Cancelled` if its step answers `Done`, and reads `Finished` if it answers
/// `Continue`, let go by the stop.
fn a_step_under_way_through_a_stop_written_by_a_task(done: bool) {
    within(move || {
        let scheduler = Arc::new(Scheduler::start(
            &SchedulerConfig::for_tests(1, 1),
            &one_level(4),
        )?);
        let spawner = scheduler.job_spawner();
        let opener = scheduler.task_opener();
        let (inside, gate, saw_cancel) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let opened = Lift::releasing(&gate);
        let handle = spawner.spawn_job(
            Box::new(StepThroughTheStop {
                inside: Arc::clone(&inside),
                gate: Arc::clone(&gate),
                saw_cancel: Arc::clone(&saw_cancel),
                done,
            }),
            traits(JobPriority::Normal),
        )?;
        assert!(until(|| inside.load(Ordering::Acquire)));
        // The stop by a task, which the test thread or the worker of frame runs, whichever
        // takes it first.
        stop_by_a_task(&scheduler, |done| until(done))?;
        assert!(matches!(
            spawner.job_state(handle),
            SteppedJobState::Running { .. }
        ));
        assert!(matches!(
            opener.job_state(handle),
            SteppedJobState::Running { .. }
        ));
        assert!(!spawner.cancel_job(handle), "the stop let every job go");
        drop(opened);
        let end = if done {
            SteppedJobState::Cancelled
        } else {
            SteppedJobState::Finished
        };
        assert!(
            until(|| spawner.job_state(handle) == end),
            "{:?}",
            spawner.job_state(handle)
        );
        assert_eq!(opener.job_state(handle), end);
        assert!(
            saw_cancel.load(Ordering::Acquire),
            "the step never read its cancel"
        );
        drop(scheduler);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_step_that_ends_through_a_stop_written_by_a_task_ends_cancelled() {
    a_step_under_way_through_a_stop_written_by_a_task(true);
}

#[test]
fn a_step_that_goes_on_through_a_stop_written_by_a_task_reads_finished() {
    a_step_under_way_through_a_stop_written_by_a_task(false);
}

/// A job in steps that holds its step until `gate` opens, noting it entered.
struct HeldStep {
    inside: Arc<AtomicBool>,
    gate: Arc<AtomicBool>,
}

impl SteppedJob for HeldStep {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        ctx.publish_progress(0.25, "test.held");
        self.inside.store(true, Ordering::Release);
        held_until(&self.gate);
        JobStep::Done
    }
}

/// `job_state` says where a job is: `Queued` while its token waits,
/// `Running` while its step runs, `Paused` while energy holds it, with its progress.
#[test]
fn job_state_says_queued_and_paused() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        // Queued: the worker of service held and a run open, nobody takes its step.
        let release = Arc::new(AtomicBool::new(false));
        let (released, busy) = service_held(&scheduler, &release)?;
        scheduler.open_frame_run();
        let (inside, gate) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let opened = Lift::releasing(&gate);
        let handle = spawner.spawn_job(
            Box::new(HeldStep {
                inside: Arc::clone(&inside),
                gate: Arc::clone(&gate),
            }),
            traits(JobPriority::Normal),
        )?;
        assert_eq!(
            spawner.job_state(handle),
            SteppedJobState::Queued {
                permille: 0,
                stage: None
            }
        );
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        // Running: its step holds the worker of service.
        assert!(until(|| inside.load(Ordering::Acquire)));
        assert_eq!(
            spawner.job_state(handle),
            SteppedJobState::Running {
                permille: 250,
                stage: Some("test.held")
            }
        );
        drop(opened);
        assert!(until(
            || spawner.job_state(handle) == SteppedJobState::Finished
        ));
        scheduler.close_frame_run();
        // Paused: a job of priority `Background` while hot.
        let (handle, _) = hot_under_way(&scheduler, &spawner, traits(JobPriority::Background))?;
        assert!(until(|| matches!(
            spawner.job_state(handle),
            SteppedJobState::Paused {
                permille: 500,
                stage: Some("test.steps")
            }
        )));
        assert!(spawner.cancel_job(handle));
        scheduler.set_energy_state(&energy_state(false, ThermalLevel::Cool));
        assert!(until(
            || spawner.job_state(handle) == SteppedJobState::Cancelled
        ));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job paused for energy when the stop comes reads `Finished` after it — no end is written
/// for it, and the stop let it go —; a cancel after the stop answers false, takes it out of its
/// pause without posting it, and the count of the paused jobs reads it gone.
#[test]
fn a_job_paused_at_the_stop_reads_finished_and_leaves_the_paused_count() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let (handle, _) = hot_under_way(&scheduler, &spawner, traits(JobPriority::Background))?;
        assert!(until(|| matches!(
            spawner.job_state(handle),
            SteppedJobState::Paused { .. }
        )));
        assert_eq!(scheduler.status().jobs.paused, 1);
        let _ = scheduler.stop_here();
        assert_eq!(spawner.job_state(handle), SteppedJobState::Finished);
        assert!(!spawner.cancel_job(handle), "the stop let every job go");
        assert_eq!(
            scheduler.status().jobs.paused,
            0,
            "the cancel left it counted"
        );
        assert_eq!(spawner.job_state(handle), SteppedJobState::Finished);
        assert!(!spawner.cancel_job(handle));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Without a worker of service no waited worker starts, however many are asked
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): the promise « `Interactive`: the waited workers first » has
/// no waited worker to keep there, and an indivisible step a person waits for goes to the shelf of
/// the indivisible steps, which an attached participant takes between two runs (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
/// The premise the routing stands on, kept.
#[test]
fn no_waited_worker_lives_without_a_worker_of_service() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.waited_workers = 1;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let counts = scheduler.worker_counts();
        assert_eq!((counts.service, counts.waited), (0, 0));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
