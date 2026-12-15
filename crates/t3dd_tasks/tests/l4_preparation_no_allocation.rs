//! No allocation per step of preparation (docs/design/ordonnanceur.md amendment 72, the test
//! `preparation_window_allocates_nothing_per_step`): a window open and its helpers born, the post of
//! a step of preparation, its admission under the bound of memory, its take by a helper or a worker
//! of service, its run, the end of the creation and the wake of the next taker allocate nothing on
//! any thread of the process once warm. The boxes of the jobs are made before the window, as their
//! owners make them off the frame. One test in this program, so that no other test allocates while
//! its window is open.

mod bound;
mod l4_common;
mod poll;

use core::sync::atomic::{AtomicU64, Ordering};

use l4_common::{one_level, until, within};
use t3dd_alloc::MemoryPressure;
use t3dd_alloc::counting::AllocationWindow;
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::{
    JobTraits, Scheduler, SchedulerConfig, SteppedJob, TaskContext, TaskError, WindowKind,
};

t3dd_alloc::install_counting_allocator!();

/// The steps run.
static STEPS: AtomicU64 = AtomicU64::new(0);

/// A step of preparation that writes in the arena it is lent.
struct Creation;

impl SteppedJob for Creation {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        let _written = ctx.scratch().alloc_slice_fill_copy(8, 1_u32);
        STEPS.fetch_add(1, Ordering::AcqRel);
        JobStep::Done
    }
}

/// The traits of a step of preparation.
const PREPARATION: JobTraits = JobTraits {
    priority: JobPriority::Normal,
    blocking: false,
    indivisible: true,
    preparation: true,
};

/// Rounds of warm-up, then counted; jobs per round.
const WARM_ROUNDS: u64 = 20;
const COUNTED_ROUNDS: u64 = 100;
const JOBS: u64 = 16;

#[test]
fn preparation_window_allocates_nothing_per_step() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        // A bound of memory that admits a few creations at once: its admissions counted too.
        window.set_memory(MemoryPressure::Normal, 16 << 30, 0);
        let rounds = WARM_ROUNDS + COUNTED_ROUNDS;
        let mut boxes: Vec<Box<dyn SteppedJob>> = (0..rounds * JOBS)
            .map(|_| Box::new(Creation) as Box<dyn SteppedJob>)
            .collect();
        let mut round = |done: u64| -> Result<(), TaskError> {
            for _ in 0..JOBS {
                if let Some(job) = boxes.pop() {
                    spawner.spawn_job(job, PREPARATION)?;
                }
            }
            assert!(until(|| STEPS.load(Ordering::Acquire) == (done + 1) * JOBS));
            Ok(())
        };
        for done in 0..WARM_ROUNDS {
            round(done)?;
        }
        let counting = AllocationWindow::open(&COUNTING_ALLOCATOR);
        for done in WARM_ROUNDS..rounds {
            round(done)?;
        }
        let allocated = counting.allocated_bytes();
        drop(window);
        assert_eq!(allocated, 0, "the steps of preparation allocated");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
