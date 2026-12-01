//! No allocation in steady state (docs/design/ordonnanceur.md §6, C-2): posting, stealing,
//! running, waking and sleeping allocate nothing on any thread of the process once warm.
//! The counting allocator of t3dd_alloc sees every allocation of the process; one test in
//! this program, so that no other test allocates while its window is open.

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::mpsc;
use std::time::Instant;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Scheduler, SchedulerConfig, TaskContext, TaskError,
    TaskKind, TaskPayload,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

t3dd_alloc::install_counting_allocator!();

/// The bound of time of the test.
const LIMIT: Duration = Duration::from_secs(120);

/// The tasks run.
static RAN: AtomicU64 = AtomicU64::new(0);

fn count(ctx: &TaskContext<'_>, payload: TaskPayload) {
    // Each task writes in the arena it is lent: the arena keeps its chunk, nothing more is
    // asked of the heap.
    let scratch = ctx.scratch().alloc_slice_fill_copy(16, payload.0[0]);
    if scratch.iter().all(|value| *value == payload.0[0]) {
        RAN.fetch_add(1, Ordering::AcqRel);
    }
}

static COUNT: TaskKind = TaskKind {
    name: "test.count",
    run: count,
};

/// Tasks of a frame and of service per round.
const FRAME_TASKS: u64 = 64;
const SERVICE_TASKS: u64 = 16;
/// Rounds of warm-up, then counted.
const WARM_ROUNDS: u64 = 200;
const COUNTED_ROUNDS: u64 = 1_000;

#[test]
fn a_warm_scheduler_allocates_nothing() {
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
    let scheduler = Scheduler::start(&config, &topology)?;
    let mut me = scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
    let started = Instant::now();
    let mut round = |rounds_done: u64| -> Result<(), TaskError> {
        // A round is a stage: each participant resets its arena before its next task.
        scheduler.advance_stage();
        for at in 0..FRAME_TASKS {
            me.spawn_fixed(&COUNT, TaskPayload([at, 0, 0, 0]), Band::Frame)?;
        }
        for at in 0..SERVICE_TASKS {
            scheduler.spawn_fixed(&COUNT, TaskPayload([at, 1, 0, 0]), Band::Service)?;
        }
        let wanted = (rounds_done + 1) * (FRAME_TASKS + SERVICE_TASKS);
        while RAN.load(Ordering::Acquire) < wanted {
            assert!(me.pump(NanoDuration(100_000)).is_ok());
            if started.elapsed() > LIMIT {
                return Err(TaskError::Stopping);
            }
        }
        Ok(())
    };
    for done in 0..WARM_ROUNDS {
        round(done)?;
    }
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for done in WARM_ROUNDS..WARM_ROUNDS + COUNTED_ROUNDS {
        round(done)?;
    }
    let allocated = window.allocated_bytes();
    drop(me);
    drop(scheduler);
    Ok(allocated)
}
