//! A worker of service born into a stop allocates nothing (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
//! amendment 52): the stop does not wait for the workers of service a loaded machine keeps off
//! the cores, and one born after it leaves before it makes its ring of the journal or its arena,
//! so that a process that runs on — another scheduler started after, a window open — sees no
//! allocation from it. One test in this program, so that no other test allocates while its
//! window is open.
//!
//! The window counts every thread of the process. The stop does not wait for the way out of
//! its frame worker either: what that thread does as it ends — the destructors of its
//! thread-locals, the end of its ring of the journal — is the stop's, not the workers' born
//! into it. Every other thread of the scheduler is joined before the window opens, and the
//! workers of service are joined before it is read, so that their whole end, destructors
//! included, is counted.
//!
//! The load is played in full: the other threads of the program keep what they hold on their
//! thread while the workers come back — every node `arc-swap` gives a thread for its reads is
//! held —, so that a worker that took one would make it by an allocation (issue #57).

#[path = "l2_common/machine.rs"]
mod machine;
mod poll;
mod wait;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use machine::{one_level, quiet_config};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_until};
use t3dd_tasks::test_support::{WorkerRole, worker_role_of};
use t3dd_tasks::{Count, NativeThreads, Scheduler, SchedulerConfig, TaskError, ThreadProvider};

/// The `main` of the programs whose windows count every allocation, shared by them, included by
/// path: the standard harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

t3dd_alloc::install_counting_allocator!();

/// Runs the test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[(
        "a_worker_born_into_a_stop_allocates_nothing",
        a_worker_born_into_a_stop_allocates_nothing,
    )])
}

/// The workers of service of the test.
const SERVICE_WORKERS: u32 = 2;

/// Fixed (test): the threads the test makes to hold every node of the reads of a command
/// (`t3dd_command::prime_this_thread`): far above the threads of the program ever alive at once,
/// the most nodes there may be free.
const HOLDERS: u32 = 64;

/// What the test and the provider share.
#[derive(Default)]
struct Held {
    /// The workers of service whose thread began, held before their body.
    arrived: AtomicU64,
    /// Whether their bodies may run.
    released: AtomicBool,
    /// The threads of the workers of service.
    service_threads: Mutex<Vec<JoinHandle<()>>>,
    /// Every other thread of the scheduler.
    other_threads: Mutex<Vec<JoinHandle<()>>>,
    /// Whether the holders of the nodes may end.
    holders_released: AtomicBool,
}

/// Whether every thread of `threads` ended within the bound of a wait and was joined without a
/// panic. Joined only once they ended, so that no join waits without a bound: the join then waits
/// for the destructors of their thread-locals, run after their body.
fn joined_within_bound(threads: Vec<JoinHandle<()>>) -> bool {
    let ended = wait::until(|| threads.iter().all(JoinHandle::is_finished));
    ended && threads.into_iter().all(|thread| thread.join().is_ok())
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
        let held = service.then(|| Arc::clone(&self.0));
        // The threads of the system, as `NativeThreads` makes them, their handles kept.
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .stack_size(stack_bytes)
            .spawn(move || {
                // Counted once the thread began: what the system gives a new thread is made
                // before the window opens.
                if let Some(held) = &held {
                    held.arrived.fetch_add(1, Ordering::AcqRel);
                    // Let go by the guard of the test, whatever way it ends; at most the bound of
                    // a whole test, as a last resort.
                    held_until(&held.released);
                }
                body();
            })
            .map_err(|_| TaskError::ThreadSpawnFailed {
                reason: "the system refused a new thread",
            })?;
        let threads = if service {
            &self.0.service_threads
        } else {
            &self.0.other_threads
        };
        threads.locked().push(thread);
        Ok(())
    }

    fn max_threads(&self) -> u32 {
        NativeThreads.max_threads()
    }

    fn caller_may_block(&self) -> bool {
        NativeThreads.caller_may_block()
    }
}

fn a_worker_born_into_a_stop_allocates_nothing() {
    let config = SchedulerConfig {
        frame_workers: Count::Set(1),
        service_workers: Count::Set(SERVICE_WORKERS),
        // No waited worker: the stop does not wait for one at rest either, so `workers_left`
        // would count it or not, by whether it got a core before the stop returned.
        waited_workers: 0,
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
        wait::until(|| held.arrived.load(Ordering::Acquire) == u64::from(SERVICE_WORKERS)),
        "a thread of a worker of service never began"
    );
    // Taken out of their locks before the window opens: a lock's first use may allocate.
    let service_threads = core::mem::take(&mut *held.service_threads.locked());
    let other_threads = core::mem::take(&mut *held.other_threads.locked());
    assert!(
        joined_within_bound(other_threads),
        "a thread of the scheduler never ended after the stop"
    );
    let holders_released = Lift::releasing(&held.holders_released);
    let holders = hold_every_node(&held);
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    drop(released);
    let left = joined_within_bound(service_threads);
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

/// Makes threads that each take a node of the reads of a command and hold it: more of them than
/// nodes may be free, so that no node is free once each took its own. Their handles.
fn hold_every_node(held: &Arc<Held>) -> Vec<JoinHandle<()>> {
    // Said by each holder once it took its node.
    let (says, took) = mpsc::channel();
    let holders = (0..HOLDERS)
        .map(|_| {
            let says = says.clone();
            let held_by_it = Arc::clone(held);
            std::thread::spawn(move || {
                t3dd_command::prime_this_thread();
                let _ = says.send(());
                held_until(&held_by_it.holders_released);
            })
        })
        .collect();
    for _ in 0..HOLDERS {
        assert!(
            took.recv_timeout(TEST_WAIT_LIMIT).is_ok(),
            "a holder of a node never took it"
        );
    }
    holders
}
