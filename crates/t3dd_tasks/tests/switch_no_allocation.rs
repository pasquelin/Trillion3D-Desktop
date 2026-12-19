//! Switching systems, and the counts of each node, allocate nothing in steady state
//! (`005-ordonnanceur-de-taches/amendements/050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts.md`). The counting allocator of t3dd_alloc sees every
//! allocation of the process; one test in this program, run without the standard harness on the
//! main thread (`005-ordonnanceur-de-taches/amendements/077-les-fenetres-sans-allocation-seules-dans-leur-programme.md`), so that nothing else allocates while its window is open: no other
//! test, whose end allocates after it let go of any turn — its end sent to the harness, its line
//! written, its thread gone —, which a loaded machine may delay into the window; and no warning of
//! the standard harness, which writes one for a test still running after 60 s.

mod l5_graphs;
mod switch_common;

use std::process::ExitCode;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::test_support::within_limit;
use t3dd_tasks::AttachedThread;

use switch_common::{System, always, install, play, rank, start, system_node};

/// The runner of the test programs without the harness, shared by them, included by path.
#[path = "../../t3dd_base/tests/common/main_thread_runner.rs"]
mod main_thread_runner;

use main_thread_runner::Test;
use main_thread_runner::outcome::Ran;

t3dd_alloc::install_counting_allocator!();

/// Runs the one test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    let (arguments, []) = main_thread_runner::arguments(std::env::args(), []);
    let test: Test<fn() -> Ran> = Test {
        name: "node_counters_allocate_nothing",
        allocation: false,
        body: node_counters_allocate_nothing,
    };
    main_thread_runner::run(&arguments, &[test], |body: fn() -> Ran| body())
}

/// Switching systems, and runs in which a system plans, skips and is counted, allocate
/// nothing in steady state.
fn node_counters_allocate_nothing() -> Ran {
    let allocated = within_limit(|| {
        let (scheduler, mut me) = start(true);
        let system = System::new();
        let slot = install(
            &scheduler,
            vec![always("first"), system_node("system", &system)],
        );
        let node = rank(&scheduler, slot, "system");
        let runs = |count: u32, me: &mut AttachedThread| {
            for run in 0..count {
                assert!(scheduler.switch_system(slot, node, run % 2 == 0).is_ok());
                play(me, slot, 1);
            }
        };
        runs(200, &mut me);
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        runs(1_000, &mut me);
        window.allocated_bytes()
    });
    assert_eq!(allocated, 0, "bytes allocated by the counts of the nodes");
    Ok(None)
}
