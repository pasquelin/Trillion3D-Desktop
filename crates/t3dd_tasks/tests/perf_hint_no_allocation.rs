//! No allocation when the attached participant keeps time (no worker of service) and opens a
//! new sink of the performance hint at its pump, during an image: the list of the threads the
//! session opens for was reserved at the start
//! (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md
//! §6, C-2). The counting allocator of t3dd_alloc sees every allocation of the process; one
//! test in this program, so that no other test allocates while its window is open.

#[path = "l2_common/machine.rs"]
mod machine;

use core::sync::atomic::{AtomicU64, Ordering};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use machine::{one_level, quiet_config};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::NanoDuration;
use t3dd_base::test_support::TEST_RUN_LIMIT;
use t3dd_tasks::{
    AttachedRole, CoreOccupancy, Count, OsThreadId, PerfHintSink, PerfHintState, Scheduler,
    TaskError,
};

/// The `main` of the programs whose windows count every allocation, shared by them, included by
/// path: the standard harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

t3dd_alloc::install_counting_allocator!();

/// Runs the test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[(
        "a_sink_opened_by_the_attached_participant_allocates_nothing",
        a_sink_opened_by_the_attached_participant_allocates_nothing,
    )])
}

/// A sink that counts its openings.
struct CountingOpens(Arc<AtomicU64>);

impl PerfHintSink for CountingOpens {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        self.0.fetch_add(1, Ordering::AcqRel);
        PerfHintState::Active
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {}

    fn close(&mut self) {}
}

/// Fixed (test): the period of the image of the test.
const IMAGE_PERIOD: NanoDuration = NanoDuration(16_666_667);
/// Fixed (test): how long one pump runs at most.
const PUMP_BUDGET: NanoDuration = NanoDuration(100_000);

fn a_sink_opened_by_the_attached_participant_allocates_nothing() {
    match t3dd_base::test_support::within_limit(run) {
        Ok(allocated) => assert_eq!(allocated, 0, "bytes allocated opening a new sink"),
        Err(error) => panic!("{error}"),
    }
}

/// Opens a first sink, then a second one inside a window: the bytes the window counted.
fn run() -> Result<usize, TaskError> {
    let mut config = quiet_config();
    config.frame_workers = Count::Set(1);
    config.service_workers = Count::Set(0);
    config.perf_hint = true;
    config.initial_frame_period = Some(IMAGE_PERIOD);
    let scheduler = Scheduler::start(&config, &one_level(4))?;
    let mut me = scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
    let started = Instant::now();
    let opened = Arc::new(AtomicU64::new(0));
    let mut open = |sink: Box<dyn PerfHintSink>, wanted: u64| -> Result<(), TaskError> {
        scheduler.set_perf_hint(sink);
        while opened.load(Ordering::Acquire) < wanted {
            assert!(me.pump(PUMP_BUDGET).is_ok());
            if started.elapsed() > TEST_RUN_LIMIT {
                return Err(TaskError::Stopping);
            }
        }
        Ok(())
    };
    open(Box::new(CountingOpens(Arc::clone(&opened))), 1)?;
    // The second sink made before the window: its poster allocates it, off the image.
    let second: Box<dyn PerfHintSink> = Box::new(CountingOpens(Arc::clone(&opened)));
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    open(second, 2)?;
    let allocated = window.allocated_bytes();
    drop(me);
    drop(scheduler);
    Ok(allocated)
}
