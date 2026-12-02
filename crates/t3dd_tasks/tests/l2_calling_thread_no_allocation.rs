//! Reading what the calling thread is allocates nothing (docs/design/ordonnanceur.md §3.11,
//! §6): once a thread touched its marks, ten thousand readings in a task of a frame worker,
//! in a task of the frame bands on a worker of service that helps the frame and on an attached
//! participant, and on a thread attached as the conductor ask nothing of the heap. The counting
//! allocator of t3dd_alloc sees every allocation of the process; one test in this program, so
//! that no other test allocates while its window is open.

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::mpsc;
use std::time::Instant;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CallingThread, Choice, CoreOccupancy, Count, Scheduler,
    SchedulerConfig, TaskContext, TaskError, TaskKind, TaskPayload, calling_thread,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

t3dd_alloc::install_counting_allocator!();

/// The bound of time of the test.
const LIMIT: Duration = Duration::from_secs(120);

/// The readings counted, per thread.
const READINGS: u64 = 10_000;

/// The runs of each reading task: the last one is counted, those before warm the scheduler.
const RUNS: u64 = 3;

/// The time a turn of `pump` may take.
const PUMP_BUDGET: NanoDuration = NanoDuration(1_000_000);

/// The places of the reading tasks, named by the first word of their payload, and what each
/// should tell.
const ON_FRAME_WORKER: usize = 0;
const ON_HELPING_SERVICE: usize = 1;
const ON_ATTACHED_PARTICIPANT: usize = 2;
const EXPECTED: [CallingThread; 3] = [
    CallingThread::FrameWorker,
    CallingThread::FrameTask,
    CallingThread::FrameTask,
];

/// Per place: the runs of its reading task done, the readings of its last run that told what
/// was expected, and the bytes the process allocated during them.
static DONE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static TOLD: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static ALLOCATED: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];

/// What the readings of one thread gave.
#[derive(Clone, Copy, Debug)]
struct Readings {
    /// Those that told what the thread is.
    told: u64,
    /// The bytes the process allocated meanwhile.
    allocated: usize,
}

/// `READINGS` readings, after a first one, under a window of the allocations of the process,
/// each expected to tell `expected`.
fn read_many(expected: CallingThread) -> Readings {
    let _ = calling_thread();
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    let mut told = 0_u64;
    for _ in 0..READINGS {
        let reading = calling_thread();
        if reading == expected && !std::hint::black_box(reading.name()).is_empty() {
            told += 1;
        }
    }
    Readings {
        told,
        allocated: window.allocated_bytes(),
    }
}

fn read_in_task(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    let Some(at) = usize::try_from(payload.0[0])
        .ok()
        .filter(|at| *at < EXPECTED.len())
    else {
        return;
    };
    let readings = read_many(EXPECTED[at]);
    TOLD[at].store(readings.told, Ordering::Release);
    ALLOCATED[at].store(readings.allocated, Ordering::Release);
    DONE[at].fetch_add(1, Ordering::AcqRel);
}

static READ_IN_TASK: TaskKind = TaskKind {
    name: "test.read_in_task",
    run: read_in_task,
};

/// The payload of the reading task of place `at`.
fn payload_of(at: usize) -> TaskPayload {
    TaskPayload([u64::try_from(at).unwrap_or(u64::MAX), 0, 0, 0])
}

/// What the last run of the reading task of place `at` gave.
fn last_run(at: usize) -> Readings {
    Readings {
        told: TOLD[at].load(Ordering::Acquire),
        allocated: ALLOCATED[at].load(Ordering::Acquire),
    }
}

#[test]
fn calling_thread_allocates_nothing() {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(run());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(Ok(readings)) => {
            for (on, readings) in readings {
                assert_eq!(readings.told, READINGS, "readings {on}");
                assert_eq!(readings.allocated, 0, "bytes allocated reading {on}");
            }
        }
        Ok(Err(error)) => panic!("{error}"),
        Err(_) => panic!("the test did not end within {LIMIT:?}"),
    }
}

/// The readings on a frame worker, on a worker of service that helps the frame, on an attached
/// participant, then on the conductor.
fn run() -> Result<[(&'static str, Readings); 4], TaskError> {
    let started = Instant::now();
    // A frame worker; the service never helps it.
    let mut config = quiet_config();
    config.frame_workers = Count::Set(1);
    config.service_helps_frame = Choice::Off;
    let scheduler = Scheduler::start(&config, &machine()?)?;
    for run in 1..=RUNS {
        scheduler.spawn_fixed(&READ_IN_TASK, payload_of(ON_FRAME_WORKER), Band::Frame)?;
        // The thread of the test spins, allocating nothing, while the worker reads.
        wait_for(started, || {
            DONE[ON_FRAME_WORKER].load(Ordering::Acquire) >= run
        })?;
    }
    drop(scheduler);
    // No frame worker: the worker of service runs the frame bands.
    let mut config = quiet_config();
    config.frame_workers = Count::Set(0);
    config.service_workers = Count::Set(1);
    config.service_helps_frame = Choice::On;
    let scheduler = Scheduler::start(&config, &machine()?)?;
    for run in 1..=RUNS {
        scheduler.spawn_fixed(&READ_IN_TASK, payload_of(ON_HELPING_SERVICE), Band::Frame)?;
        wait_for(started, || {
            DONE[ON_HELPING_SERVICE].load(Ordering::Acquire) >= run
        })?;
    }
    // A task of the frame bound to this thread, attached as a participant, run at its pump.
    let mut me = scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
    let to = me.id().ok_or(TaskError::Stopping)?;
    for run in 1..=RUNS {
        scheduler.spawn_fixed_to(
            to,
            &READ_IN_TASK,
            payload_of(ON_ATTACHED_PARTICIPANT),
            Band::Frame,
        )?;
        pump_until(&mut me, started, run)?;
    }
    drop(me);
    let conductor =
        scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
    let on_conductor = read_many(CallingThread::Conductor);
    drop(conductor);
    drop(scheduler);
    Ok([
        ("on a frame worker", last_run(ON_FRAME_WORKER)),
        (
            "on a worker of service that helps the frame",
            last_run(ON_HELPING_SERVICE),
        ),
        (
            "on an attached participant",
            last_run(ON_ATTACHED_PARTICIPANT),
        ),
        ("on the conductor", on_conductor),
    ])
}

/// Pumps `me` until the reading task bound to it ran `run` times.
fn pump_until(me: &mut AttachedThread, started: Instant, run: u64) -> Result<(), TaskError> {
    while DONE[ON_ATTACHED_PARTICIPANT].load(Ordering::Acquire) < run {
        if started.elapsed() > LIMIT {
            return Err(TaskError::Stopping);
        }
        me.pump(PUMP_BUDGET);
    }
    Ok(())
}

/// Spins until `done`, within the bound of the test.
fn wait_for(started: Instant, mut done: impl FnMut() -> bool) -> Result<(), TaskError> {
    while !done() {
        if started.elapsed() > LIMIT {
            return Err(TaskError::Stopping);
        }
        std::thread::yield_now();
    }
    Ok(())
}

/// A machine of four cores of one level, given rather than read.
fn machine() -> Result<CpuTopology, TaskError> {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", 4)],
        128,
        16_384,
    );
    Ok(CpuTopology::from_description(&description)?)
}

/// The settings of the test: the probe off.
fn quiet_config() -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config
}
