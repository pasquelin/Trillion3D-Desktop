//! A worker of service born into a stop allocates nothing (`docs/design/ordonnanceur.md`
//! amendment 52): the stop does not wait for the workers of service a loaded machine keeps off
//! the cores, and one born after it leaves before it makes its ring of the journal or its arena,
//! so that a process that runs on — another scheduler started after, a window open — sees no
//! allocation from it. One test in this program, so that no other test allocates while its
//! window is open.
//!
//! The load is played in full: the other threads of the program keep what they hold on their
//! thread while the workers come back — every node `arc-swap` gives a thread for its reads is
//! held —, so that a worker that took one would make it by an allocation (issue #57).

#[path = "l2_common/machine.rs"]
mod machine;
mod poll;

use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use machine::{one_level, quiet_config};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_until};
use t3dd_tasks::test_support::{WorkerRole, worker_role_of};
use t3dd_tasks::{Count, NativeThreads, Scheduler, SchedulerConfig, TaskError, ThreadProvider};

t3dd_alloc::install_counting_allocator!();

/// The workers of service of the test.
const SERVICE_WORKERS: u32 = 2;

/// Fixed (test): the most threads the test makes to hold every node of the reads of a command
/// (`t3dd_command::prime_this_thread`), far above the threads of a scheduler that ended.
const MOST_HOLDERS: u32 = 64;

/// What a holder of a node says once it took it: not yet, a node free taken back, or a node made.
const NOT_YET: u8 = 0;
const TAKEN_BACK: u8 = 1;
const MADE: u8 = 2;

/// What the test and the provider share.
#[derive(Default)]
struct Held {
    /// The workers of service whose thread began, held before their body.
    arrived: AtomicU64,
    /// Whether their bodies may run.
    released: AtomicBool,
    /// Those whose body ran and ended.
    left: AtomicU64,
    /// The other threads of the scheduler, made.
    others_made: AtomicU64,
    /// Those whose thread ended, what it kept on the thread given back.
    others_gone: AtomicU64,
    /// Whether the holders of the nodes may end.
    holders_released: AtomicBool,
}

/// Counts a thread of the scheduler gone as it falls, at the end of its thread. Made on the
/// thread before its body: where the locals of a thread fall in the reverse order of their first
/// use (macOS, Linux), it falls after the node the body took is given back. Elsewhere the test
/// may see a node free, and proves less; it never fails wrongly.
struct Gone(Arc<Held>);

impl Drop for Gone {
    fn drop(&mut self) {
        self.0.others_gone.fetch_add(1, Ordering::AcqRel);
    }
}

thread_local! {
    static GONE: RefCell<Option<Gone>> = const { RefCell::new(None) };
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
        let service = worker_role_of(name) == Some(WorkerRole::Service);
        let held = Arc::clone(&self.0);
        let spawned = NativeThreads.spawn(
            name,
            stack_bytes,
            Box::new(move || {
                if !service {
                    GONE.with(|gone| *gone.borrow_mut() = Some(Gone(held)));
                    body();
                    return;
                }
                // Counted once the thread began: what the system gives a new thread is made
                // before the window opens.
                held.arrived.fetch_add(1, Ordering::AcqRel);
                // Let go by the guard of the test, whatever way it ends; at most the bound of a
                // whole test, as a last resort.
                held_until(&held.released);
                body();
                held.left.fetch_add(1, Ordering::AcqRel);
            }),
        );
        if spawned.is_ok() && !service {
            self.0.others_made.fetch_add(1, Ordering::AcqRel);
        }
        spawned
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
    assert!(
        poll::until_within(TEST_WAIT_LIMIT, || held.others_gone.load(Ordering::Acquire)
            == held.others_made.load(Ordering::Acquire)),
        "another thread of the scheduler never ended"
    );
    let holders_released = Lift::releasing(&held.holders_released);
    let holders = hold_every_node(&held);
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
    drop(holders_released);
    for holder in holders {
        assert!(holder.join().is_ok(), "a holder of a node fell");
    }
}

/// Makes threads that each take a node of the reads of a command and hold it, one after the
/// other, until one had to make its node: no node is free then. Their handles.
fn hold_every_node(held: &Arc<Held>) -> Vec<JoinHandle<()>> {
    let mut holders = Vec::new();
    for _ in 0..MOST_HOLDERS {
        let said = Arc::new(AtomicU8::new(NOT_YET));
        let (said_by_it, held_by_it) = (Arc::clone(&said), Arc::clone(held));
        holders.push(std::thread::spawn(move || {
            let before = COUNTING_ALLOCATOR.total_allocated();
            t3dd_command::prime_this_thread();
            let made = COUNTING_ALLOCATOR.total_allocated() != before;
            said_by_it.store(if made { MADE } else { TAKEN_BACK }, Ordering::Release);
            held_until(&held_by_it.holders_released);
        }));
        assert!(
            poll::until_within(TEST_WAIT_LIMIT, || said.load(Ordering::Acquire) != NOT_YET),
            "a holder of a node never took it"
        );
        if said.load(Ordering::Acquire) == MADE {
            return holders;
        }
    }
    panic!("{MOST_HOLDERS} holders took a node back: one is never made")
}
