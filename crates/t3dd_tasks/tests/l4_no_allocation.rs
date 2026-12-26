//! No allocation in steady state for what lot L4 adds (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md §6;
//! amendment 21 points 3, 4, 10, 12; amendment 24 point 8), in two phases of one program:
//! first a keeper of time that only fires a periodic timer of 1 ms, with no frame, no change of
//! stage and no other work, on an arena of 4 KiB; then jobs in steps started, stepped, paused
//! for energy and resumed, a lane fed and drained, timers armed, fired and disarmed — the
//! stage advanced only before the window. Nothing allocates on any thread of the process once
//! warm. The boxes of the jobs are made before the window, as their owners make them off the
//! frame. One test in this program, so that no other test allocates while its window is open.
//! The change of stage itself (the reset of the arenas by stage) is measured by the programs
//! `l2_no_allocation` and `l3_no_allocation`. A third phase posts the steps of jobs a person
//! waits for (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, test (k); amendment 51 point 12), blocking and not
//! mixed, with tasks a person waits for (`TaskTraits::waited`), blocking and not: their post on
//! the two shelves of the waited steps, their takes in turn, the wake of the waited worker, the
//! count of their time against their budget and their return to the workers of service past it
//! allocate nothing either.

mod born;
mod bound;
mod l4_common;
mod poll;

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::process::ExitCode;

use l4_common::{one_level, until, within};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::{NanoDuration, Nanos};
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::test_support::spawn_command_steps;
use t3dd_tasks::{
    Band, JobTraits, LaneSpec, Scheduler, SchedulerConfig, SteppedJob, SteppedJobState,
    TaskContext, TaskError, TaskKind, TaskPayload, TaskTraits, TimerSpec,
};
use t3dd_topology::test_support::energy_state;
use t3dd_topology::{ThermalLevel, ThreadClass};

/// The `main` of the programs whose windows count every allocation, shared by them, included by
/// path: the standard harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

t3dd_alloc::install_counting_allocator!();

/// Runs the test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[("job_steps_allocate_nothing", job_steps_allocate_nothing)])
}

/// The steps run, the elements of the lane run, the timers fired, the departures of the timer
/// of the first phase.
static STEPS: AtomicU64 = AtomicU64::new(0);
static ELEMENTS: AtomicU64 = AtomicU64::new(0);
static FIRED: AtomicU64 = AtomicU64::new(0);
static TICKS: AtomicU64 = AtomicU64::new(0);
/// The tasks a person waits for run, of the third phase.
static MARKED: AtomicU64 = AtomicU64::new(0);

/// A job of a few steps, each writing in the arena it is lent.
struct Steps(u32);

impl SteppedJob for Steps {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        let scratch = ctx.scratch().alloc_slice_fill_copy(8, self.0);
        if scratch.iter().all(|value| *value == self.0) {
            STEPS.fetch_add(1, Ordering::AcqRel);
        }
        ctx.publish_progress(0.5, "test.steps");
        self.0 = self.0.saturating_sub(1);
        if self.0 == 0 {
            JobStep::Done
        } else {
            JobStep::Continue
        }
    }
}

/// The steps of each job.
const STEPS_EACH: u32 = 4;

fn element(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    // Each element writes in the arena too.
    let _written = ctx.scratch().alloc_slice_fill_copy(8, 1_u32);
    ELEMENTS.fetch_add(1, Ordering::AcqRel);
}

static ELEMENT: TaskKind = TaskKind {
    name: "test.element",
    run: element,
};

fn fired(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    FIRED.fetch_add(1, Ordering::AcqRel);
}

static FIRED_KIND: TaskKind = TaskKind {
    name: "test.fired",
    run: fired,
};

fn tick(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    TICKS.fetch_add(1, Ordering::AcqRel);
}

static TICK: TaskKind = TaskKind {
    name: "test.tick",
    run: tick,
};

/// The first phase: the period of its timer, its warm-up, its window, the departures it asks.
const TICK_PERIOD: NanoDuration = NanoDuration(1_000_000);
const TICK_WARM: Duration = Duration::from_millis(100);
const TICK_WINDOW: Duration = Duration::from_millis(1_000);
const TICKS_AT_LEAST: u64 = 500;
/// The arena of a participant in the first phase: small, so that one that grows allocates.
const SMALL_ARENA: usize = 4 << 10;

/// Rounds of warm-up, then counted; jobs and elements per round.
const WARM_ROUNDS: u64 = 50;
const COUNTED_ROUNDS: u64 = 200;
const JOBS: u64 = 8;
const ELEMENTS_EACH: u64 = 16;

/// A step that lasts `WAITED_STEP_LASTS`, past the budget of the third phase: the steps of a
/// job of `WAITED_STEPS` steps after the first go back to the workers of service.
struct Lasting(u32);

impl SteppedJob for Lasting {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        // Spun, not slept: a sleep may allocate on some systems.
        let began = std::time::Instant::now();
        while began.elapsed() < WAITED_STEP_LASTS {
            core::hint::spin_loop();
        }
        STEPS.fetch_add(1, Ordering::AcqRel);
        self.0 = self.0.saturating_sub(1);
        if self.0 == 0 {
            JobStep::Done
        } else {
            JobStep::Continue
        }
    }
}

/// A task a person waits for, of the third phase: a function item, whose box has no size and
/// allocates nothing — the box an owner makes off the frame, made before the window.
fn marked(_ctx: &TaskContext<'_>) {
    MARKED.fetch_add(1, Ordering::AcqRel);
}

/// The traits of the jobs in steps a person waits for that do not block, of the third phase: on
/// the shelf of the waited steps out of the cap (amendment 51 point 4).
const WAITED_UNBLOCKING: JobTraits = JobTraits {
    priority: JobPriority::Interactive,
    blocking: false,
    indivisible: false,
    preparation: false,
};

/// The third phase: rounds of warm-up then counted, jobs per round of each kind (blocking, not
/// blocking) and tasks a person waits for of each kind, steps of each job, the time of each step
/// and the budget of a job on the waited workers it passes.
const WAITED_WARM_ROUNDS: u64 = 10;
const WAITED_COUNTED_ROUNDS: u64 = 40;
const WAITED_JOBS: u64 = 2;
const WAITED_STEPS: u32 = 3;
const WAITED_STEP_LASTS: Duration = Duration::from_millis(2);
const WAITED_BUDGET_MS: u32 = 1;
/// The most rounds of warm-up the third phase plays waiting for its waited worker to play.
const WAITED_WARM_ROUNDS_MOST: u64 = 1_000;

/// Starts a scheduler of `config` and waits until each worker of the two families was born
/// (`born`). A waited worker sleeps apart: each phase that has one warms until it played (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13 (f)).
fn started(config: &SchedulerConfig) -> Result<Scheduler, TaskError> {
    let scheduler = Scheduler::start(config, &one_level(4))?;
    born::wait_until_born(&scheduler);
    Ok(scheduler)
}

/// Stops `scheduler` and waits until each of its workers left: a worker of service at rest,
/// which the stop does not wait for, leaves at the first core it gets — never inside the window
/// of the phase that follows.
fn stopped(scheduler: Scheduler) {
    let _report = scheduler.stop_here();
    assert!(
        until(|| scheduler.status().live_workers == 0),
        "a worker of the scheduler never left"
    );
}

fn job_steps_allocate_nothing() {
    let (ticks, timers_only, steps, waited) =
        within(|| Ok::<_, TaskError>((timers_only()?, steps_and_lanes()?, waited_steps()?)))
            .map(|((ticks, timers_only), steps, waited)| (ticks, timers_only, steps, waited))
            .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        ticks >= TICKS_AT_LEAST,
        "the timer of 1 ms passed {ticks} periods in the window: the phase played nothing"
    );
    assert_eq!(
        timers_only, 0,
        "bytes allocated by a keeper that only fires a timer"
    );
    assert_eq!(
        steps, 0,
        "bytes allocated by the steps, the lanes and the timers"
    );
    assert_eq!(
        waited, 0,
        "bytes allocated by the post, the takes in turn, the wake, the budget and the return to the service of the waited steps and tasks"
    );
}

/// The third phase (test (k)): jobs a person waits for, blocking and not, each passing its budget
/// at its first step, posted, woken, counted and sent back to the service, mixed with tasks a
/// person waits for, blocking and not: both shelves of the waited steps, taken in turn; the bytes
/// allocated by the process during the counted rounds.
fn waited_steps() -> Result<usize, TaskError> {
    let mut config = SchedulerConfig::for_tests(1, 1);
    // Never `idle`: a busy system may keep that class off the cores, and the steps sent back
    // run on the worker of service (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    config.service_class = Some(ThreadClass::Economy);
    config.waited_workers = 1;
    config.waited_job_budget_ms = WAITED_BUDGET_MS;
    let scheduler = started(&config)?;
    let spawner = scheduler.job_spawner();
    // The boxes, made before: their owners make them off the frame.
    let boxes_of = |rounds: u64| -> Vec<Box<dyn SteppedJob>> {
        (0..rounds * WAITED_JOBS * 2)
            .map(|_| Box::new(Lasting(WAITED_STEPS)) as Box<dyn SteppedJob>)
            .collect()
    };
    let mut boxes = boxes_of(WAITED_COUNTED_ROUNDS);
    let mut handles = Vec::with_capacity(usize::try_from(WAITED_JOBS * 2).unwrap_or(0));
    scheduler.advance_stage();
    let mut round = |boxes: &mut Vec<Box<dyn SteppedJob>>| -> Result<(), TaskError> {
        handles.clear();
        let marked_before = MARKED.load(Ordering::Acquire);
        for _ in 0..WAITED_JOBS {
            let job = boxes.pop().ok_or(TaskError::Stopping)?;
            handles.push(spawn_command_steps(
                &scheduler,
                job,
                JobPriority::Interactive,
            )?);
            let job = boxes.pop().ok_or(TaskError::Stopping)?;
            handles.push(spawner.spawn_job(job, WAITED_UNBLOCKING)?);
            for blocking in [true, false] {
                let traits = TaskTraits {
                    blocking,
                    family: None,
                    waited: true,
                };
                let _posted = scheduler.spawn_boxed(Band::Service, traits, Box::new(marked))?;
            }
        }
        assert!(
            until(|| handles
                .iter()
                .all(|handle| spawner.job_state(*handle) == SteppedJobState::Finished)),
            "a round of waited jobs did not end"
        );
        assert!(
            until(|| MARKED.load(Ordering::Acquire) >= marked_before + WAITED_JOBS * 2),
            "a round of waited tasks did not end"
        );
        Ok(())
    };
    // Warm until the waited worker played too: a loaded machine may keep it off the cores
    // through the first rounds, and it would be born inside the window.
    let mut warmed = 0;
    let warm = loop {
        round(&mut boxes_of(1))?;
        warmed += 1;
        // Read before the window: reading the status allocates.
        let warm = scheduler.status().jobs;
        if warmed >= WAITED_WARM_ROUNDS && warm.waited_tasks_run > 0 {
            break warm;
        }
        assert!(
            warmed < WAITED_WARM_ROUNDS_MOST,
            "the waited worker played nothing in {warmed} rounds of warm-up"
        );
    };
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for _ in 0..WAITED_COUNTED_ROUNDS {
        round(&mut boxes)?;
    }
    let allocated = window.allocated_bytes();
    // Under a load, a first step may go to a worker of service while the waited worker is not
    // free yet, and its job is then never sent back: the counted rounds, the window open, must
    // have played some on the waited worker and sent some back — never nothing, which would
    // prove nothing.
    let jobs = scheduler.status().jobs;
    assert!(
        jobs.waited_tasks_run > warm.waited_tasks_run,
        "no step played by the waited worker in the window"
    );
    assert!(
        jobs.waited_jobs_demoted > warm.waited_jobs_demoted,
        "no job sent back to the service in the window"
    );
    stopped(scheduler);
    Ok(allocated)
}

/// The periodic timer of 1 ms, tolerance 0, of both phases: its first due one period away.
fn ticking(scheduler: &Scheduler) -> TimerSpec {
    TimerSpec {
        name: "test.tick",
        module: t3dd_base::test_support::TEST_MODULE,
        kind: &TICK,
        payload: TaskPayload::default(),
        first_due: scheduler
            .clock()
            .now()
            .saturating_add(NanoDuration(TICK_PERIOD.0)),
        period: Some(TICK_PERIOD),
        tolerance_ns: Some(0),
    }
}

/// The first phase: a periodic timer of 1 ms, tolerance 0, and nothing else; the departures in
/// the window and the bytes allocated there.
fn timers_only() -> Result<(u64, usize), TaskError> {
    let mut config = SchedulerConfig::for_tests(1, 2);
    config.arena_initial_bytes = Some(SMALL_ARENA);
    let scheduler = started(&config)?;
    let timer = scheduler.arm_timer(ticking(&scheduler))?;
    std::thread::sleep(TICK_WARM);
    // The periods a late wake skipped count too: a coarse clock of the system (about 15 ms
    // under Windows) leaves fewer departures, never fewer periods.
    let periods = || TICKS.load(Ordering::Acquire) + scheduler.status().timers.skipped_periods;
    let before = periods();
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    std::thread::sleep(TICK_WINDOW);
    let allocated = window.allocated_bytes();
    let ticks = periods() - before;
    assert!(scheduler.disarm_timer(timer));
    stopped(scheduler);
    Ok((ticks, allocated))
}

/// The second phase: the bytes allocated by the process during the counted rounds.
fn steps_and_lanes() -> Result<usize, TaskError> {
    let scheduler = started(&SchedulerConfig::for_tests(2, 2))?;
    let spawner = scheduler.job_spawner();
    let lane = scheduler.open_lane(LaneSpec {
        name: "test.lane",
        max_concurrent: NonZeroU32::MIN,
        capacity: NonZeroU32::new(64).unwrap_or(NonZeroU32::MIN),
        band: Band::Deferred,
    })?;
    let (hot, cool) = (
        energy_state(false, ThermalLevel::Hot),
        energy_state(false, ThermalLevel::Cool),
    );
    let rounds = WARM_ROUNDS + COUNTED_ROUNDS;
    // The boxes, made before: their owners make them off the frame.
    let mut boxes: Vec<Box<dyn SteppedJob>> = (0..rounds * JOBS)
        .map(|_| Box::new(Steps(STEPS_EACH)) as Box<dyn SteppedJob>)
        .collect();
    let mut handles = Vec::with_capacity(usize::try_from(JOBS).unwrap_or(0));
    // A short periodic timer that leaves several times a round, through the whole window.
    let ticker = scheduler.arm_timer(ticking(&scheduler))?;
    // The stage moves once, before the window: the arenas never wait for a frame after.
    scheduler.advance_stage();
    let mut round = |done: u64, warm: bool| -> Result<(), TaskError> {
        handles.clear();
        // A job of the background band, paused by a heat and resumed by the cool.
        scheduler.set_energy_state(&hot);
        for at in 0..JOBS {
            let job = boxes.pop().ok_or(TaskError::Stopping)?;
            let priority = if at == 0 {
                JobPriority::Background
            } else {
                JobPriority::Normal
            };
            // The second job of each round is indivisible: its steps go to their own shelf
            // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), which allocates nothing more.
            handles.push(spawner.spawn_job(
                job,
                JobTraits {
                    priority,
                    blocking: false,
                    indivisible: at == 1,
                    preparation: false,
                },
            )?);
        }
        for _ in 0..ELEMENTS_EACH {
            lane.push(&ELEMENT, TaskPayload::default(), None)?;
        }
        let timer = scheduler.arm_timer(TimerSpec {
            name: "test.timer",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &FIRED_KIND,
            payload: TaskPayload::default(),
            first_due: Nanos(scheduler.clock().now().0),
            period: None,
            tolerance_ns: Some(0),
        })?;
        let far = scheduler.arm_timer(TimerSpec {
            name: "test.far",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &FIRED_KIND,
            payload: TaskPayload::default(),
            first_due: scheduler
                .clock()
                .now()
                .saturating_add(NanoDuration(60_000_000_000)),
            period: Some(NanoDuration(60_000_000_000)),
            tolerance_ns: None,
        })?;
        let steps = (done * JOBS + JOBS - 1) * u64::from(STEPS_EACH);
        let ran = until(|| STEPS.load(Ordering::Acquire) >= steps);
        // While warm only (it reads the status, which allocates): the job of the background
        // band was paused indeed.
        let paused = !warm || until(|| scheduler.status().jobs.paused == 1);
        scheduler.set_energy_state(&cool);
        let finished = until(|| {
            handles
                .iter()
                .all(|handle| spawner.job_state(*handle) == SteppedJobState::Finished)
        });
        let drained = until(|| {
            ELEMENTS.load(Ordering::Acquire) >= (done + 1) * ELEMENTS_EACH
                && FIRED.load(Ordering::Acquire) > done
        });
        scheduler.disarm_timer(timer);
        scheduler.disarm_timer(far);
        assert!(ran && paused && finished && drained, "a round did not end");
        Ok(())
    };
    for done in 0..WARM_ROUNDS {
        round(done, true)?;
    }
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for done in WARM_ROUNDS..rounds {
        round(done, false)?;
    }
    let allocated = window.allocated_bytes();
    assert!(scheduler.disarm_timer(ticker));
    drop(lane);
    stopped(scheduler);
    Ok(allocated)
}
