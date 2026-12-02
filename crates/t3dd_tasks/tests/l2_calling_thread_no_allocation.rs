//! Reading what the calling thread is allocates nothing (docs/design/ordonnanceur.md §3.11,
//! §6): once a thread touched its marks, ten thousand readings in a task of a frame worker
//! and ten thousand on a thread attached as the conductor ask nothing of the heap. The
//! counting allocator of t3dd_alloc sees every allocation of the process; one test in this
//! program, so that no other test allocates while its window is open.

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::mpsc;
use std::time::Instant;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_tasks::{
    AttachedRole, Band, CallingThread, Choice, CoreOccupancy, Count, Scheduler, SchedulerConfig,
    TaskContext, TaskError, TaskKind, TaskPayload, calling_thread,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

t3dd_alloc::install_counting_allocator!();

/// The bound of time of the test.
const LIMIT: Duration = Duration::from_secs(120);

/// The readings counted, per thread.
const READINGS: u64 = 10_000;

/// The runs of the task that reads on the frame worker: the last one is counted, those before
/// warm the scheduler.
const RUNS: u64 = 3;

/// The runs of the reading task done.
static DONE: AtomicU64 = AtomicU64::new(0);
/// The bytes the process allocated during the readings of the last run.
static ALLOCATED: AtomicUsize = AtomicUsize::new(0);
/// The readings of the last run that told a frame worker.
static FRAME_READINGS: AtomicU64 = AtomicU64::new(0);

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

fn read_on_worker(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let readings = read_many(CallingThread::FrameWorker);
    FRAME_READINGS.store(readings.told, Ordering::Release);
    ALLOCATED.store(readings.allocated, Ordering::Release);
    DONE.fetch_add(1, Ordering::AcqRel);
}

static READ_ON_WORKER: TaskKind = TaskKind {
    name: "test.read_on_worker",
    run: read_on_worker,
};

#[test]
fn calling_thread_allocates_nothing() {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(run());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(Ok([on_worker, on_conductor])) => {
            assert_eq!(on_worker.told, READINGS, "readings of a frame worker");
            assert_eq!(
                on_worker.allocated, 0,
                "bytes allocated reading on a frame worker"
            );
            assert_eq!(on_conductor.told, READINGS, "readings of the conductor");
            assert_eq!(
                on_conductor.allocated, 0,
                "bytes allocated reading on the conductor"
            );
        }
        Ok(Err(error)) => panic!("{error}"),
        Err(_) => panic!("the test did not end within {LIMIT:?}"),
    }
}

/// The readings on a frame worker, then on the conductor.
fn run() -> Result<[Readings; 2], TaskError> {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", 4)],
        128,
        16_384,
    );
    let topology = CpuTopology::from_description(&description)?;
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = Count::Set(1);
    config.service_helps_frame = Choice::Off;
    let scheduler = Scheduler::start(&config, &topology)?;
    let started = Instant::now();
    // The thread of the test spins, allocating nothing, while the worker reads.
    for run in 1..=RUNS {
        scheduler.spawn_fixed(&READ_ON_WORKER, TaskPayload::default(), Band::Frame)?;
        while DONE.load(Ordering::Acquire) < run {
            if started.elapsed() > LIMIT {
                return Err(TaskError::Stopping);
            }
            std::thread::yield_now();
        }
    }
    let on_worker = Readings {
        told: FRAME_READINGS.load(Ordering::Acquire),
        allocated: ALLOCATED.load(Ordering::Acquire),
    };
    let conductor =
        scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
    let on_conductor = read_many(CallingThread::Conductor);
    drop(conductor);
    drop(scheduler);
    Ok([on_worker, on_conductor])
}
