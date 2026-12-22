//! The probe of allocation per task (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/006-ordonnanceur-suivre-le-materiel-en-marche-de.md §3.17, amendment 25 point
//! 11), under the option `allocation-probe`: the graph is played on one participant, the
//! calling thread; the probe runs each task inside the measure by thread of
//! `allocation-counter`. A task that allocates on purpose is named; a task that allocates nothing
//! is not, nor a task inside which another ran on the spot and allocated, nor a task during which
//! another thread allocated.

mod l5_common;
mod l5_graphs;

use core::ops::Range;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use t3dd_tasks::{
    Band, Count, FrameTask, GraphSpec, NodeKind, NodeSpec, OrderConstraint, PlanInput, ProbeStatus,
    RunOutcome, Scheduler, SchedulerConfig, TaskContext, TaskFault, TaskKind, TaskPayload,
    TaskSettings, WorkPlan, install_allocation_probe,
};

use l5_common::bound::within;
use l5_common::{one_level, registry, start};
use l5_graphs::{install, participant, run_once, run_to_end, slot};
use t3dd_base::test_support::TEST_MODULE;
use t3dd_command::test_support::result_at_once;
use t3dd_tasks::TaskProbeStatusCommand;
use t3dd_tasks::test_support::test_config;

/// The bytes a task that allocates asks at each run.
const ASKED: usize = 4_096;

/// A system that allocates on purpose, or not at all.
struct System {
    allocates: bool,
}

impl FrameTask for System {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        if self.allocates {
            drop(std::hint::black_box(vec![1_u8; ASKED]));
        }
        Ok(())
    }
}

/// A task that allocates on purpose.
fn allocates(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    drop(std::hint::black_box(vec![1_u8; ASKED]));
}

static ALLOCATES: TaskKind = TaskKind {
    name: "test.child_allocates",
    run: allocates,
};

/// The tasks a parent posts: more than its queue and the global one hold, so that the last
/// ones run on the spot, inside the parent: the two queues at the fewest places their settings
/// admit, and as many again.
const POSTED: u32 = 2 * (LOCAL + GLOBAL);

/// The fewest places of the queue of a participant, and of a global queue, the settings admit.
const LOCAL: u32 = *TaskSettings::LOCAL_QUEUE_SLOTS_RANGE.start();
const GLOBAL: u32 = *TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start();

/// A system that allocates nothing itself, and posts tasks that do.
struct Parent;

impl FrameTask for Parent {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        for _ in 0..POSTED {
            // A full reserve refuses: the tasks posted before are enough.
            let _ = ctx.spawn_fixed(&ALLOCATES, TaskPayload::default(), Band::Frame);
        }
        Ok(())
    }
}

/// Whose turn it is between the task of `Overlapped` and the other thread: the task has not begun.
const BEFORE: u32 = 0;
/// The task runs, and waits for the other thread to allocate.
const RUNNING: u32 = 1;
/// The other thread allocated.
const ALLOCATED: u32 = 2;

/// The turn.
static TURN: AtomicU32 = AtomicU32::new(BEFORE);

/// Waits for `turn`, allocating nothing; the test is bounded as a whole (`within`).
fn wait_for(turn: u32) {
    while TURN.load(Ordering::Acquire) != turn {
        std::thread::yield_now();
    }
}

/// A system that allocates nothing, and during which another thread allocates.
struct Overlapped;

impl FrameTask for Overlapped {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        TURN.store(RUNNING, Ordering::Release);
        wait_for(ALLOCATED);
        Ok(())
    }
}

/// A system that allocates, then panics.
struct Panicking;

impl FrameTask for Panicking {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        drop(std::hint::black_box(vec![1_u8; ASKED]));
        panic!("the system of the test panics")
    }
}

/// A scheduler of `config` without any worker: the calling thread, attached, is the one
/// participant; the probe counts.
fn alone(config: SchedulerConfig) -> Arc<Scheduler> {
    start(
        &SchedulerConfig {
            frame_workers: Count::Set(0),
            service_workers: Count::Set(0),
            ..config
        },
        &one_level(2),
    )
}

/// Installs `spec` and plays it `runs` times on the calling thread.
fn play(scheduler: &Scheduler, spec: GraphSpec, runs: usize) {
    let mut me = participant(scheduler);
    let slot = slot(scheduler);
    install(scheduler, slot, spec);
    for _ in 0..runs {
        run_once(&mut me, slot);
    }
    drop(me);
}

/// What `task.probe.status` says, read as a person or an agent reads it.
fn probe_status(scheduler: &Arc<Scheduler>) -> ProbeStatus {
    let status: ProbeStatus = result_at_once(
        &registry(Some(scheduler)),
        TaskProbeStatusCommand::NAME,
        "{}",
    );
    assert!(status.compiled && status.counting);
    assert!(!status.limit.is_empty(), "the limit is said");
    status
}

/// The measure is given once to the program and the tasks seen are its own: the cases are played
/// in one test, one after the other.
#[test]
fn the_probe_names_the_tasks_that_allocate() {
    within(|| {
        assert!(install_allocation_probe(|work| {
            allocation_counter::measure(work).bytes_total
        }));
        a_task_that_allocates_is_named();
        a_task_run_inside_another_is_counted_for_itself();
        an_allocation_of_another_thread_is_not_the_task_s();
        a_task_that_panics_is_counted_and_ends_its_measure();
    });
}

fn a_task_that_allocates_is_named() {
    let scheduler = alone(test_config());
    let mut allocating = NodeSpec::new(
        "test.allocates",
        TEST_MODULE,
        NodeKind::Parallel(Box::new(System { allocates: true })),
    );
    allocating.order = vec![OrderConstraint::After(1)];
    let quiet_node = NodeSpec::new(
        "test.quiet",
        TEST_MODULE,
        NodeKind::Parallel(Box::new(System { allocates: false })),
    );
    play(
        &scheduler,
        GraphSpec::new("test.probed", vec![allocating, quiet_node]),
        3,
    );
    let status = probe_status(&scheduler);
    let Some(named) = status
        .tasks
        .iter()
        .find(|task| task.task == "test.allocates")
    else {
        panic!("the task that allocates is named: {:?}", status.tasks);
    };
    assert_eq!(named.runs, 3);
    assert!(named.bytes >= 3 * u64::try_from(ASKED).unwrap_or(u64::MAX));
    assert!(
        status.tasks.iter().all(|task| task.task != "test.quiet"),
        "a task that allocates nothing is not named: {:?}",
        status.tasks
    );
}

fn a_task_run_inside_another_is_counted_for_itself() {
    // The smallest queues the settings admit: the tasks the parent posts past them run
    // inside it.
    let mut config = test_config();
    config.local_queue_slots = LOCAL;
    config.global_queue_slots = Count::Set(GLOBAL);
    let scheduler = alone(config);
    play(
        &scheduler,
        GraphSpec::new(
            "test.nested",
            vec![NodeSpec::new(
                "test.parent",
                TEST_MODULE,
                NodeKind::Parallel(Box::new(Parent)),
            )],
        ),
        1,
    );
    assert!(
        scheduler
            .status()
            .counter(t3dd_tasks::Counter::OverflowInline)
            > 0,
        "tasks ran inside the parent"
    );
    let status = probe_status(&scheduler);
    assert!(
        status
            .tasks
            .iter()
            .any(|task| task.task == "test.child_allocates"),
        "the tasks inside are named: {:?}",
        status.tasks
    );
    assert!(
        status.tasks.iter().all(|task| task.task != "test.parent"),
        "the task around them allocated nothing of its own: {:?}",
        status.tasks
    );
}

/// The order is forced: the other thread allocates once the task runs, and the task ends after.
fn an_allocation_of_another_thread_is_not_the_task_s() {
    let scheduler = alone(test_config());
    std::thread::scope(|scope| {
        scope.spawn(|| {
            wait_for(RUNNING);
            drop(std::hint::black_box(vec![1_u8; ASKED]));
            TURN.store(ALLOCATED, Ordering::Release);
        });
        let node = NodeSpec::new(
            "test.overlapped",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(Overlapped)),
        );
        play(&scheduler, GraphSpec::new("test.overlap", vec![node]), 1);
    });
    let status = probe_status(&scheduler);
    assert!(
        status
            .tasks
            .iter()
            .all(|task| task.task != "test.overlapped"),
        "the allocation of another thread is counted for the task: {:?}",
        status.tasks
    );
}

/// A system that panics, its panic caught by the run of its graph: the task is named, and the one
/// run after it on the same thread is not.
fn a_task_that_panics_is_counted_and_ends_its_measure() {
    let scheduler = alone(test_config());
    let system =
        |name, task: Box<dyn FrameTask>| NodeSpec::new(name, TEST_MODULE, NodeKind::Parallel(task));
    let mut me = participant(&scheduler);
    let slot = slot(&scheduler);
    let panicking = system("test.panics", Box::new(Panicking));
    install(
        &scheduler,
        slot,
        GraphSpec::new("test.panic", vec![panicking]),
    );
    assert_ne!(run_to_end(&mut me, slot), RunOutcome::Done);
    let quiet = system("test.after_panic", Box::new(System { allocates: false }));
    install(&scheduler, slot, GraphSpec::new("test.after", vec![quiet]));
    run_once(&mut me, slot);
    drop(me);
    let status = probe_status(&scheduler);
    let bytes_of = |name: &str| {
        let mut tasks = status.tasks.iter();
        tasks.find(|task| task.task == name).map(|task| task.bytes)
    };
    let asked = u64::try_from(ASKED).unwrap_or(u64::MAX);
    assert!(bytes_of("test.panics").is_some_and(|bytes| bytes >= asked));
    assert_eq!(bytes_of("test.after_panic"), None);
}
