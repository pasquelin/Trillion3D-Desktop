//! No allocation in steady state for what lot L4 adds (docs/design/ordonnanceur.md §6;
//! amendment 21 points 3, 4, 10, 12): a job in steps started, stepped, paused for energy and
//! resumed, a lane fed and drained, timers armed, fired and disarmed allocate nothing on any
//! thread of the process once warm. The boxes of the jobs are made before the window, as their
//! owners make them off the frame. One test in this program, so that no other test allocates
//! while its window is open.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::mpsc;
use std::time::Instant;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::{ModuleName, NanoDuration, Nanos};
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::{
    Band, Count, JobTraits, LaneSpec, Scheduler, SchedulerConfig, SteppedJob, SteppedJobState,
    TaskContext, TaskError, TaskKind, TaskPayload, TimerSpec,
};
use t3dd_topology::{
    CpuTopology, EnergyState, LevelDescription, ThermalLevel, TopologyDescription,
};

t3dd_alloc::install_counting_allocator!();

/// The bound of time of the test.
const LIMIT: Duration = Duration::from_secs(120);

/// The steps run, the elements of the lane run, the timers fired.
static STEPS: AtomicU64 = AtomicU64::new(0);
static ELEMENTS: AtomicU64 = AtomicU64::new(0);
static FIRED: AtomicU64 = AtomicU64::new(0);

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

fn element(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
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

/// Rounds of warm-up, then counted; jobs and elements per round.
const WARM_ROUNDS: u64 = 50;
const COUNTED_ROUNDS: u64 = 200;
const JOBS: u64 = 8;
const ELEMENTS_EACH: u64 = 16;

#[test]
fn job_steps_allocate_nothing() {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(run());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(Ok(allocated)) => assert_eq!(allocated, 0, "bytes allocated in steady state"),
        Ok(Err(error)) => panic!("{error}"),
        Err(_) => panic!("the test did not end within {LIMIT:?}"),
    }
}

/// Waits until `done`, at most `LIMIT`.
fn wait(started: Instant, done: impl Fn() -> bool) -> Result<(), TaskError> {
    while !done() {
        if started.elapsed() > LIMIT {
            return Err(TaskError::Stopping);
        }
        std::thread::yield_now();
    }
    Ok(())
}

/// Runs the rounds; the bytes allocated by the process during the counted ones.
fn run() -> Result<usize, TaskError> {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", 4)],
        128,
        16_384,
    );
    let topology = CpuTopology::from_description(&description)?;
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.arena_initial_bytes = Some(64 << 10);
    config.frame_workers = Count::Set(2);
    config.service_workers = Count::Set(2);
    let scheduler = Scheduler::start(&config, &topology)?;
    let spawner = scheduler.job_spawner();
    let lane = scheduler.open_lane(LaneSpec {
        name: "test.lane",
        max_concurrent: NonZeroU32::MIN,
        capacity: NonZeroU32::new(64).unwrap_or(NonZeroU32::MIN),
        band: Band::Deferred,
    })?;
    let hot = EnergyState {
        low_power: Some(false),
        thermal: Some(ThermalLevel::Hot),
        absent: Vec::new(),
    };
    let cool = EnergyState {
        low_power: Some(false),
        thermal: Some(ThermalLevel::Cool),
        absent: Vec::new(),
    };
    let rounds = WARM_ROUNDS + COUNTED_ROUNDS;
    // The boxes, made before: their owners make them off the frame.
    let mut boxes: Vec<Box<dyn SteppedJob>> = (0..rounds * JOBS)
        .map(|_| Box::new(Steps(STEPS_EACH)) as Box<dyn SteppedJob>)
        .collect();
    let mut handles = Vec::with_capacity(usize::try_from(JOBS).unwrap_or(0));
    let started = Instant::now();
    let mut round = |done: u64| -> Result<(), TaskError> {
        scheduler.advance_stage();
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
            handles.push(spawner.spawn_job(
                job,
                JobTraits {
                    priority,
                    blocking: false,
                },
            )?);
        }
        for _ in 0..ELEMENTS_EACH {
            lane.push(&ELEMENT, TaskPayload::default(), None)?;
        }
        let timer = scheduler.arm_timer(TimerSpec {
            name: "test.timer",
            module: ModuleName("test"),
            kind: &FIRED_KIND,
            payload: TaskPayload::default(),
            first_due: Nanos(scheduler.clock().now().0),
            period: None,
            tolerance_ns: Some(0),
        })?;
        let far = scheduler.arm_timer(TimerSpec {
            name: "test.far",
            module: ModuleName("test"),
            kind: &FIRED_KIND,
            payload: TaskPayload::default(),
            first_due: Nanos(scheduler.clock().now().0 + 60_000_000_000),
            period: Some(NanoDuration(60_000_000_000)),
            tolerance_ns: None,
        })?;
        let steps = (done * JOBS + JOBS - 1) * u64::from(STEPS_EACH);
        wait(started, || STEPS.load(Ordering::Acquire) >= steps)?;
        scheduler.set_energy_state(&cool);
        wait(started, || {
            handles
                .iter()
                .all(|handle| spawner.job_state(*handle) == SteppedJobState::Finished)
        })?;
        wait(started, || {
            ELEMENTS.load(Ordering::Acquire) >= (done + 1) * ELEMENTS_EACH
                && FIRED.load(Ordering::Acquire) > done
        })?;
        scheduler.disarm_timer(timer);
        scheduler.disarm_timer(far);
        Ok(())
    };
    for done in 0..WARM_ROUNDS {
        round(done)?;
    }
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for done in WARM_ROUNDS..rounds {
        round(done)?;
    }
    let allocated = window.allocated_bytes();
    drop(lane);
    drop(scheduler);
    Ok(allocated)
}
