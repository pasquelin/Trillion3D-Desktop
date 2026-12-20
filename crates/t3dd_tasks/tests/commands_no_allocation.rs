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
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, DedicatedSpec, JobTraits, Scheduler, SchedulerConfig,
    SteppedJob, TaskContext, TaskError, TaskKind, TaskPayload, WindowKind,
};

/// The workers of each family.
const FRAME: u32 = 2;
const SERVICE: u32 = 2;
/// The cores of the machine, and the helpers of a window of loading there: one per core no worker
/// of service holds.
const CORES: u16 = 8;
const HELPERS: u32 = CORES as u32 - SERVICE;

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

/// A step of preparation held, as a task is, until every thread that takes one has one.
struct ReadOnEachHelper;

/// The steps of preparation begun, those that counted, and what their reads allocated.
static PREPARING: AtomicU32 = AtomicU32::new(0);
static PREPARED: AtomicU32 = AtomicU32::new(0);
static ALLOCATED_PREPARING: AtomicU64 = AtomicU64::new(0);

impl SteppedJob for ReadOnEachHelper {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        PREPARING.fetch_add(1, Ordering::AcqRel);
        assert!(until(
            || PREPARING.load(Ordering::Acquire) == HELPERS + SERVICE
        ));
        ALLOCATED_PREPARING.fetch_add(read(), Ordering::AcqRel);
        PREPARED.fetch_add(1, Ordering::AcqRel);
        JobStep::Done
    }
}

#[test]
fn every_thread_of_the_scheduler_is_ready_for_the_commands() {
    let (attached, dedicated) = within(|| {
        let scheduler = Scheduler::start(
            &SchedulerConfig::for_tests(FRAME, SERVICE),
            &one_level(CORES),
        )?;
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
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        for _ in 0..HELPERS + SERVICE {
            scheduler.job_spawner().spawn_job(
                Box::new(ReadOnEachHelper),
                JobTraits {
                    priority: JobPriority::Normal,
                    blocking: false,
                    indivisible: true,
                    preparation: true,
                },
            )?;
        }
        assert!(until(|| {
            PREPARED.load(Ordering::Acquire) == HELPERS + SERVICE
        }));
        window.close();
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
    assert_eq!(
        ALLOCATED_PREPARING.load(Ordering::Acquire),
        0,
        "the helpers of preparation"
    );
    assert_eq!(attached, 0, "an attached thread");
    assert_eq!(dedicated, Ok(0), "a dedicated thread");
}
