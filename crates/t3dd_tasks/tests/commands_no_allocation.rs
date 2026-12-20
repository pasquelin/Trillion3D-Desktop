//! Every thread of the scheduler reads the registry of commands without allocating: what the
//! first read of a thread makes (`t3dd_command::prime_this_thread`) is made as the thread is
//! born or attached, never in the image where it first answers a call. One test in this program:
//! a thread that ended would leave what it made to the next one, and hide a thread not ready.

mod bound;
mod l4_common;
mod poll;

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::channel;

use l4_common::{one_level, until, within};
use t3dd_base::test_support::allocations_of;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, DedicatedSpec, Scheduler, SchedulerConfig, TaskContext,
    TaskError, TaskKind, TaskPayload,
};

/// The workers of each family.
const FRAME: u32 = 2;
const SERVICE: u32 = 2;

/// The tasks begun, each held until every worker has one, and those that counted.
static BEGUN: AtomicU32 = AtomicU32::new(0);
static COUNTED: AtomicU32 = AtomicU32::new(0);
/// What the reads of the workers allocated.
static ALLOCATED: AtomicU64 = AtomicU64::new(0);

/// What a read of this thread allocates.
fn read() -> u64 {
    allocations_of!(t3dd_command::prime_this_thread)
}

fn read_on_each_worker(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    BEGUN.fetch_add(1, Ordering::AcqRel);
    assert!(until(|| BEGUN.load(Ordering::Acquire) == FRAME + SERVICE));
    ALLOCATED.fetch_add(read(), Ordering::AcqRel);
    COUNTED.fetch_add(1, Ordering::AcqRel);
}

static READ: TaskKind = TaskKind {
    name: "test.read_on_each_worker",
    run: read_on_each_worker,
};

#[test]
fn every_thread_of_the_scheduler_is_ready_for_the_commands() {
    let (attached, dedicated) = within(|| {
        let scheduler =
            Scheduler::start(&SchedulerConfig::for_tests(FRAME, SERVICE), &one_level(8))?;
        // The service first, and held: free, it would help with the tasks of the frame, and the
        // workers of frame take none of its own.
        for (band, workers, begun) in [
            (Band::Service, SERVICE, SERVICE),
            (Band::Frame, FRAME, SERVICE + FRAME),
        ] {
            for _ in 0..workers {
                scheduler.spawn_fixed(&READ, TaskPayload::default(), band)?;
            }
            assert!(until(|| BEGUN.load(Ordering::Acquire) == begun));
        }
        assert!(until(|| {
            COUNTED.load(Ordering::Acquire) == FRAME + SERVICE
        }));
        let conductor =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        let attached = read();
        let (said, heard) = channel();
        let _thread = scheduler.spawn_dedicated(
            DedicatedSpec::sleeping_service("t3dd-test-reader"),
            Box::new(move |_thread| {
                let _ = said.send(read());
            }),
        )?;
        let dedicated = heard.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
        drop(conductor);
        scheduler.stop();
        Ok::<_, TaskError>((attached, dedicated))
    })
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(ALLOCATED.load(Ordering::Acquire), 0, "the workers");
    assert_eq!(attached, 0, "an attached thread");
    assert_eq!(dedicated, Ok(0), "a dedicated thread");
}
