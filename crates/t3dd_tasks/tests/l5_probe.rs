//! The probe of allocation per task (docs/design/ordonnanceur.md §3.17, amendment 25 point
//! 11), under the option `allocation-probe`: the graph is played on one participant, the
//! calling thread; the probe reads the count of the process before and after each task and
//! names the task whose count moved. A task that allocates on purpose is named; a task that
//! allocates nothing is not, nor a task inside which another ran on the spot and allocated.

mod l5_calls;
mod l5_common;

use core::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::ModuleName;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Count, FrameTask, GraphSpec, NodeKind, NodeSpec,
    OrderConstraint, PlanInput, ProbeStatus, RunOutcome, RunWait, Scheduler, SchedulerConfig,
    TaskContext, TaskFault, TaskKind, TaskPayload, VersionBase, WorkPlan, install_allocation_probe,
};

use l5_calls::result;
use l5_common::{one_level, quiet, registry, start, within};

t3dd_alloc::install_counting_allocator!();

/// The module of the systems of the test.
const MODULE: ModuleName = ModuleName("test");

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
/// ones run on the spot, inside the parent.
const POSTED: usize = 64;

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

/// The probe counts the whole process: the tests of this program run one at a time, or the
/// allocations of one would be counted for the tasks of the other.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Runs `body` alone among the tests of this program, within the bound of time.
fn alone_within(body: impl FnOnce() + Send + 'static) {
    within(|| {
        let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        body();
    });
}

/// A scheduler of `config` without any worker: the calling thread, attached, is the one
/// participant; the probe counts.
fn alone(config: SchedulerConfig) -> Arc<Scheduler> {
    // The first test given the allocator to the probe; the others find it taken, and
    // `task.probe.status` says it counts.
    let _first = install_allocation_probe(&COUNTING_ALLOCATOR);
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
    let mut me = match scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
    {
        Ok(me) => me,
        Err(error) => panic!("{error}"),
    };
    let slot = match scheduler.reserve_graph_slot() {
        Ok(slot) => slot,
        Err(error) => panic!("{error}"),
    };
    let compiled = match scheduler.compile_graph(spec) {
        Ok(compiled) => compiled,
        Err(error) => panic!("{error}"),
    };
    let bound = match compiled.bind(&mut ()) {
        Ok(bound) => bound,
        Err(refused) => panic!("{}", refused.node),
    };
    if let Err(refused) = scheduler.install_graph(slot, bound) {
        panic!("{}", refused.error);
    }
    for _ in 0..runs {
        let ticket = match me.run_graph(slot, Band::Frame, VersionBase(0)) {
            Ok(ticket) => ticket,
            Err(error) => panic!("{error}"),
        };
        assert!(matches!(
            me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        ));
    }
    drop(me);
}

/// What `task.probe.status` says, read as a person or an agent reads it.
fn probe_status(scheduler: &Arc<Scheduler>) -> ProbeStatus {
    let status: ProbeStatus = result(&registry(Some(scheduler)), "task.probe.status", "{}");
    assert!(status.compiled && status.counting);
    assert!(!status.limit.is_empty(), "the limit is said");
    status
}

#[test]
fn the_probe_names_the_task_that_allocates() {
    alone_within(|| {
        let scheduler = alone(quiet());
        let mut allocating = NodeSpec::new(
            "test.allocates",
            MODULE,
            NodeKind::Parallel(Box::new(System { allocates: true })),
        );
        allocating.order = vec![OrderConstraint::After(1)];
        let quiet_node = NodeSpec::new(
            "test.quiet",
            MODULE,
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
    });
}

#[test]
fn a_task_run_inside_another_is_counted_for_itself() {
    alone_within(|| {
        // The smallest queues: the tasks the parent posts past them run inside it.
        let mut config = quiet();
        config.local_queue_slots = 1;
        config.global_queue_slots = Count::Set(1);
        let scheduler = alone(config);
        play(
            &scheduler,
            GraphSpec::new(
                "test.nested",
                vec![NodeSpec::new(
                    "test.parent",
                    MODULE,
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
    });
}
