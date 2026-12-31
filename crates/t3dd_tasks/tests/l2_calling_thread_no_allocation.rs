//! Reading what the calling thread is allocates nothing (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/005-ordonnanceur-le-monde-pendant-une-etape-une-s.md §3.11,
//! §6): once a thread touched its marks, ten thousand readings in a task of a frame worker,
//! in a task of the frame bands on a worker of service that helps the frame and on an attached
//! participant, and on a thread attached as the conductor ask nothing of the heap. The counting
//! allocator of t3dd_alloc sees every allocation of the process; one test in this program, so
//! that no other test allocates while its window is open.

mod born;
#[path = "l2_common/frame_runners.rs"]
mod frame_runners;
#[path = "l2_common/machine.rs"]
mod machine;

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::process::ExitCode;
use std::time::Instant;
use t3dd_base::test_support::{TEST_RUN_LIMIT, until_within};

use frame_runners::{one_frame_worker_alone, service_runs_the_frame};
use machine::{one_level, quiet_config};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CallingThread, CoreOccupancy, Scheduler, TaskContext, TaskError, TaskKind,
    TaskPayload, calling_thread,
};

/// The `main` of the programs whose windows count every allocation, shared by them, included by
/// path: the standard harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

t3dd_alloc::install_counting_allocator!();

/// Runs the test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[(
        "calling_thread_allocates_nothing",
        calling_thread_allocates_nothing,
    )])
}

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
static DONE: [AtomicU64; EXPECTED.len()] = [const { AtomicU64::new(0) }; EXPECTED.len()];
static TOLD: [AtomicU64; EXPECTED.len()] = [const { AtomicU64::new(0) }; EXPECTED.len()];
static ALLOCATED: [AtomicUsize; EXPECTED.len()] = [const { AtomicUsize::new(0) }; EXPECTED.len()];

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

fn calling_thread_allocates_nothing() {
    match t3dd_base::test_support::within_limit(run) {
        Ok(readings) => {
            for (on, readings) in readings {
                assert_eq!(readings.told, READINGS, "readings {on}");
                assert_eq!(readings.allocated, 0, "bytes allocated reading {on}");
            }
        }
        Err(error) => panic!("{error}"),
    }
}

/// The readings on a frame worker, on a worker of service that helps the frame, on an attached
/// participant, then on the conductor.
fn run() -> Result<[(&'static str, Readings); 4], TaskError> {
    let started = Instant::now();
    // A frame worker; the service never helps it.
    let scheduler = Scheduler::start(&one_frame_worker_alone(), &one_level(4))?;
    born::wait_until_born(&scheduler);
    read_on_a_worker(&scheduler, ON_FRAME_WORKER, started)?;
    drop(scheduler);
    // No frame worker: the worker of service runs the frame bands.
    let scheduler = Scheduler::start(&service_runs_the_frame(), &one_level(4))?;
    born::wait_until_born(&scheduler);
    read_on_a_worker(&scheduler, ON_HELPING_SERVICE, started)?;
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
        // A refused pump ends the wait, and fails the run with its own error.
        let mut refused = None;
        wait_for(started, || match me.pump(PUMP_BUDGET) {
            Ok(_) => DONE[ON_ATTACHED_PARTICIPANT].load(Ordering::Acquire) >= run,
            Err(error) => {
                refused = Some(error);
                true
            }
        })?;
        if let Some(error) = refused {
            return Err(error);
        }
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

/// Runs the reading task of place `at` `RUNS` times on a worker of `scheduler`, one after the
/// other.
fn read_on_a_worker(scheduler: &Scheduler, at: usize, started: Instant) -> Result<(), TaskError> {
    for run in 1..=RUNS {
        scheduler.spawn_fixed(&READ_IN_TASK, payload_of(at), Band::Frame)?;
        // The thread of the test spins, allocating nothing, while the worker reads.
        wait_for(started, || DONE[at].load(Ordering::Acquire) >= run)?;
    }
    Ok(())
}

/// Spins until `done` — which may run a turn of work itself, as a pump — within the bound of
/// the test.
fn wait_for(started: Instant, mut done: impl FnMut() -> bool) -> Result<(), TaskError> {
    // A yield between two looks: the one wait for a fact, which asks nothing of the heap.
    let left = TEST_RUN_LIMIT.saturating_sub(started.elapsed());
    if until_within(left, core::time::Duration::ZERO, &mut done) {
        Ok(())
    } else {
        Err(TaskError::Stopping)
    }
}
