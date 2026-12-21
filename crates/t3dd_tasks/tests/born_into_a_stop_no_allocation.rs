//! A worker of service born into a stop allocates nothing (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
//! amendment 52): the stop does not wait for the workers of service a loaded machine keeps off
//! the cores, and one born after it leaves before it makes its ring of the journal or its arena,
//! so that a process that runs on — another scheduler started after, a window open — sees no
//! allocation from it. One test in this program, so that no other test allocates while its
//! window is open.

#[path = "l2_common/machine.rs"]
mod machine;
mod poll;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use machine::{one_level, quiet_config};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_until};
use t3dd_tasks::test_support::{WorkerRole, worker_role_of};
use t3dd_tasks::{Count, NativeThreads, Scheduler, SchedulerConfig, TaskError, ThreadProvider};

t3dd_alloc::install_counting_allocator!();

/// The workers of service of the test.
const SERVICE_WORKERS: u32 = 2;

/// What the test and the provider share.
#[derive(Default)]
struct Held {
    /// The workers of service whose thread began, held before their body.
    arrived: AtomicU64,
    /// Whether their bodies may run.
    released: AtomicBool,
    /// Those whose body ran and ended.
    left: AtomicU64,
}

/// The threads of the system, those of the workers of service held at their beginning until
/// the test lets them go: a loaded machine that keeps them off the cores until after the stop.
#[derive(Clone, Default)]
struct KeptOff(Arc<Held>);

impl ThreadProvider for KeptOff {
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        let held = (worker_role_of(name) == Some(WorkerRole::Service)).then(|| Arc::clone(&self.0));
        NativeThreads.spawn(
            name,
            stack_bytes,
            Box::new(move || {
                // Counted once the thread began: what the system gives a new thread is made
                // before the window opens.
                if let Some(held) = &held {
                    held.arrived.fetch_add(1, Ordering::AcqRel);
                    // Let go by the guard of the test, whatever way it ends; at most the bound of
                    // a whole test, as a last resort.
                    held_until(&held.released);
                }
                body();
                if let Some(held) = held {
                    held.left.fetch_add(1, Ordering::AcqRel);
                }
            }),
        )
    }

    fn max_threads(&self) -> u32 {
        NativeThreads.max_threads()
    }

    fn caller_may_block(&self) -> bool {
        NativeThreads.caller_may_block()
    }
}

#[test]
fn a_worker_born_into_a_stop_allocates_nothing() {
    let config = SchedulerConfig {
        frame_workers: Count::Set(1),
        service_workers: Count::Set(SERVICE_WORKERS),
        ..quiet_config()
    };
    let kept_off = KeptOff::default();
    let held = Arc::clone(&kept_off.0);
    let released = Lift::releasing(&held.released);
    let scheduler = Scheduler::start_with(&config, &one_level(4), Box::new(kept_off))
        .unwrap_or_else(|error| panic!("{error}"));
    let report = scheduler.stop();
    assert_eq!(report.workers_left, SERVICE_WORKERS);
    assert!(
        poll::until_within(TEST_WAIT_LIMIT, || held.arrived.load(Ordering::Acquire)
            == u64::from(SERVICE_WORKERS)),
        "a thread of a worker of service never began"
    );
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    drop(released);
    let left = poll::until_within(TEST_WAIT_LIMIT, || {
        held.left.load(Ordering::Acquire) == u64::from(SERVICE_WORKERS)
    });
    let allocated = window.allocated_bytes();
    assert!(left, "a worker of service born into the stop never left");
    assert_eq!(
        allocated, 0,
        "bytes allocated by the workers of service born into the stop"
    );
}
