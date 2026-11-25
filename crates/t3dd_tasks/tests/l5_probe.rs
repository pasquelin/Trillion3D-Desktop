//! The probe of allocation per task (docs/design/ordonnanceur.md §3.17, amendment 25 point
//! 11), under the option `allocation-probe`: the graph is played on one participant, the
//! calling thread; the probe reads the count of the process before and after each task and
//! names the task whose count moved. A task that allocates on purpose is named; a task that
//! allocates nothing is not.

use core::ops::Range;

use t3dd_base::{HostKind, HostProfile, ModuleName, SessionSeed};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, Capabilities, CommandSettingsValues, Grants,
    HostFacts, RegistryBuilder, ShippedOutput, Status,
};
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Count, FrameTask, GraphSpec, NodeKind, NodeSpec,
    OrderConstraint, PlanInput, ProbeStatus, RunOutcome, RunWait, Scheduler, SchedulerConfig,
    SchedulerHandle, TASK_SET, TaskContext, TaskFault, VersionBase, WorkPlan,
    install_allocation_probe,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

t3dd_alloc::install_counting_allocator!();

/// The module of the systems of the test.
const MODULE: ModuleName = ModuleName("test");

/// The bytes the allocating system asks at each run.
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
            let kept = std::hint::black_box(vec![1_u8; ASKED]);
            drop(kept);
        }
        Ok(())
    }
}

#[test]
fn the_probe_names_the_task_that_allocates() {
    assert!(install_allocation_probe(&COUNTING_ALLOCATOR));
    // One participant: no worker, the calling thread runs the graph.
    let mut config = SchedulerConfig {
        frame_workers: Count::Set(0),
        service_workers: Count::Set(0),
        ..SchedulerConfig::default()
    };
    config.throttle.probe = false;
    let topology = match CpuTopology::from_description(&TopologyDescription::of_levels(
        vec![LevelDescription::cores("performance", 2)],
        128,
        16_384,
    )) {
        Ok(topology) => topology,
        Err(error) => panic!("{error}"),
    };
    let scheduler = match Scheduler::start(&config, &topology) {
        Ok(scheduler) => std::sync::Arc::new(scheduler),
        Err(error) => panic!("{error}"),
    };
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
    let mut allocating = NodeSpec::new(
        "test.allocates",
        MODULE,
        NodeKind::Parallel(Box::new(System { allocates: true })),
    );
    allocating.order = vec![OrderConstraint::After(1)];
    let compiled = match scheduler.compile_graph(GraphSpec {
        name: "test.probed",
        nodes: vec![
            allocating,
            NodeSpec::new(
                "test.quiet",
                MODULE,
                NodeKind::Parallel(Box::new(System { allocates: false })),
            ),
        ],
    }) {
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
    for _ in 0..3 {
        let ticket = match me.run_graph(slot, Band::Frame, VersionBase(0)) {
            Ok(ticket) => ticket,
            Err(error) => panic!("{error}"),
        };
        assert!(matches!(
            me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        ));
    }
    // Read by the command, as a person or an agent reads it.
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(
        &[],
        &settings,
        HostFacts {
            kind: HostKind::Game,
            profile: HostProfile::Development,
            output: ShippedOutput::Development,
            capabilities: Capabilities::NONE,
            caller_may_wait: true,
            session_seed: SessionSeed(0x53),
            steps_per_second: 120,
            project_fingerprint: 0x7a5e,
        },
    );
    if let Err(error) = builder.add_set(&TASK_SET) {
        panic!("{error}");
    }
    if let Err(error) = builder.publish(Box::new(SchedulerHandle::new(&scheduler))) {
        panic!("{error}");
    }
    let registry = match builder.freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("{error}"),
    };
    let mut source = CallSource::new(
        1,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Person, 0),
        true,
    );
    let Some(envelope) = registry
        .call(&mut source, CallRequest::json("task.probe.status", "{}"))
        .ready()
    else {
        panic!("answered at once");
    };
    assert_eq!(envelope.status, Status::Done);
    let Some(status) = envelope.result_as::<ProbeStatus>() else {
        panic!("its result");
    };
    assert!(status.compiled && status.counting);
    assert!(!status.limit.is_empty(), "the limit is said");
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
    drop(me);
}
