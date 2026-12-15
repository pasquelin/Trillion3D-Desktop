//! Switching systems, and the counts of each node, allocate nothing in steady state
//! (docs/design/ordonnanceur.md amendment 50). The counting allocator of t3dd_alloc sees every
//! allocation of the process; one test in this program, so that no other test allocates while its
//! window is open: a test that ends allocates after it let go of any turn — its end sent to the
//! harness, its line written, its thread gone —, which a loaded machine may delay into the window
//! of the next one.

mod l5_graphs;
mod switch_common;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::test_support::within_limit;
use t3dd_tasks::AttachedThread;

use switch_common::{System, always, install, play, rank, start, system_node};

t3dd_alloc::install_counting_allocator!();

/// Switching systems, and runs in which a system plans, skips and is counted, allocate
/// nothing in steady state.
#[test]
fn node_counters_allocate_nothing() {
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
}
