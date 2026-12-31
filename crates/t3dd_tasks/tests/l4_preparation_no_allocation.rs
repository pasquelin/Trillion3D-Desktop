//! No allocation per step of preparation (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, the test
//! `preparation_window_allocates_nothing_per_step`): a window open and its helpers born, the post of
//! a step of preparation, its admission under the bound of memory, its take by a helper or a worker
//! of service, its run, the end of the creation and the wake of the next taker allocate nothing on
//! any thread of the process once warm. The boxes of the jobs are made before the window, as their
//! owners make them off the frame. A helper asks nothing of the heap either from its class on
//! (`a_helper_makes_all_it_keeps_before_its_class`), the priming tasks it runs after it aside. The tests of this program run one after the
//! other, so that no other test allocates while a window is open.

mod born;
mod bound;
mod l4_common;
mod poll;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::process::ExitCode;
use std::sync::Arc;

use l4_common::{one_level, until, within};
use t3dd_alloc::MemoryPressure;
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::NanoDuration;
use t3dd_base::test_support::Lift;
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::test_support::{every_helper_asleep, start_with_service_held_before_its_class};
use t3dd_tasks::{
    GuardStage, InPlayMode, JobTraits, NativeThreads, Scheduler, SchedulerConfig, SteppedJob,
    TaskContext, TaskError, WindowKind,
};

/// The `main` of the programs whose windows count every allocation, shared by them, included by
/// path: the standard harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

t3dd_alloc::install_counting_allocator!();

/// Runs the tests of the program on the main thread, as the arguments choose them.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[
        (
            "preparation_window_allocates_nothing_per_step",
            preparation_window_allocates_nothing_per_step,
        ),
        (
            "a_helper_makes_all_it_keeps_before_its_class",
            a_helper_makes_all_it_keeps_before_its_class,
        ),
    ])
}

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
/// The tracks the counted rounds report, each first in its round: within the trends kept.
const TRACKS_REPORTED: u32 = 24;
/// A report of the conductor: a stage that works 4 ms of an image of 16 ms.
const IMAGE_WORK: NanoDuration = NanoDuration(4_000_000);
const IMAGE_PERIOD: NanoDuration = NanoDuration(16_000_000);
/// The stage of output late each round, past its period and the slack: the guard never climbs,
/// `H` stays at 0, and every report — the first of each track included — reaches its trend
/// « helpers off » (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 13).
const LATE_WORK: NanoDuration = NanoDuration(40_000_000);

fn preparation_window_allocates_nothing_per_step() {
    within(|| {
        // In play, the guard of the image judging: the reports of the conductor are counted too,
        // and the first report of a track, which takes its place of trend, allocates nothing
        // (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 4 G3); `H` held at 0, the steps go to the worker of service.
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.preparation.in_play_mode = InPlayMode::GuardedAll;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let window = scheduler.open_preparation_window(WindowKind::InPlay);
        // A bound of memory that admits a few creations at once: its admissions counted too.
        window.set_memory(MemoryPressure::Normal, 16 << 30, 0);
        // The opening made the threads of the helpers, which it does not wait for.
        born::wait_until_born(&scheduler);
        let rounds = WARM_ROUNDS + COUNTED_ROUNDS;
        let mut boxes: Vec<Box<dyn SteppedJob>> = (0..rounds * JOBS)
            .map(|_| Box::new(Creation) as Box<dyn SteppedJob>)
            .collect();
        let mut round = |done: u64| -> Result<(), TaskError> {
            // The output each round; a track of its own, first reported here, past the warm-up.
            window.report_stage(GuardStage::Output, LATE_WORK, IMAGE_PERIOD);
            if done >= WARM_ROUNDS {
                let track = u8::try_from(done % u64::from(TRACKS_REPORTED)).unwrap_or(0);
                window.report_stage(GuardStage::Track(track), IMAGE_WORK, IMAGE_PERIOD);
            }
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
        assert_eq!(scheduler.preparation_width(), 1, "`H` left 0");
        drop(window);
        assert_eq!(allocated, 0, "the steps of preparation allocated");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A helper of preparation makes all it keeps before it poses its class, the entry in the group of
/// the idle included: held there, as a loaded machine may keep it off the cores from its class on,
/// then let go under a window, it asks nothing of the heap until it sleeps (request 383). The set of
/// play where its group exists; elsewhere that of the screen of loading, which goes by the same
/// way: the lowest class there may stay off the cores longer than a test waits.
/// Fault planted: its arena, the first read of its class or the entry in its group made after its
/// class.
fn a_helper_makes_all_it_keeps_before_its_class() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.preparation.in_play_mode = InPlayMode::GuardedAll;
        config.preparation.linux_cgroup_idle = true;
        let hold = Arc::new(AtomicBool::new(false));
        let held = Lift::holding(&hold);
        let scheduler = start_with_service_held_before_its_class(
            &config,
            &one_level(4),
            Box::new(NativeThreads),
            &hold,
        )?;
        let kind = if cfg!(any(target_os = "linux", target_os = "android")) {
            WindowKind::InPlay
        } else {
            WindowKind::LoadingScreen
        };
        let window = scheduler.open_preparation_window(kind);
        born::wait_until_born(&scheduler);
        assert!(!every_helper_asleep(&scheduler), "no helper was held");
        let counting = AllocationWindow::open(&COUNTING_ALLOCATOR);
        drop(held);
        let asleep = until(|| every_helper_asleep(&scheduler));
        let allocated = counting.allocated_bytes();
        drop(window);
        assert!(asleep, "a helper never came to its sleep");
        assert_eq!(allocated, 0, "a helper allocated after its class");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
