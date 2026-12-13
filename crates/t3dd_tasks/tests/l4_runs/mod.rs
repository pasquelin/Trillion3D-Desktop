//! For the tests of the lanes of lot L4: a run of a graph held open until it is let go.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use t3dd_base::test_support::TEST_INNER_WAIT_LIMIT;

use t3dd_base::ModuleName;
use t3dd_tasks::{
    AttachedThread, Band, Choice, ExclusiveOutcome, ExclusiveTask, GraphSpec, NodeKind, NodeSpec,
    RunInput, RunTicket, Scheduler, SchedulerConfig, TaskContext, TaskFault, VersionBase,
};

/// The module of the graphs of the tests.
pub const MODULE: ModuleName = ModuleName("test");

/// An exclusive node that holds its run open until it is let go, at most the bound of an inner
/// wait: a run never let go ends before the wait of the test around it.
struct HeldOpen(Arc<AtomicBool>);

impl ExclusiveTask for HeldOpen {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let _ = crate::poll::until_within(TEST_INNER_WAIT_LIMIT, || self.0.load(Ordering::Acquire));
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Starts, from `me`, a run of a graph of one exclusive node held open until `release`: its
/// ticket.
pub fn held_run(
    scheduler: &Scheduler,
    me: &mut AttachedThread,
    release: &Arc<AtomicBool>,
) -> RunTicket {
    let spec = GraphSpec::new(
        "test",
        vec![NodeSpec::new(
            "test.held_open",
            MODULE,
            NodeKind::Exclusive(Box::new(HeldOpen(Arc::clone(release)))),
        )],
    );
    let slot = match scheduler.reserve_graph_slot() {
        Ok(slot) => slot,
        Err(error) => panic!("a slot: {error}"),
    };
    t3dd_tasks::test_support::installed(scheduler, slot, spec);
    match me.run_graph(slot, Band::Frame, VersionBase(0)) {
        Ok(ticket) => ticket,
        Err(error) => panic!("the run starts: {error}"),
    }
}

/// The settings of a test that holds a run open: `frame` workers of frame and `service` of
/// service, the service never helping the frame — on one level it would, and a worker of
/// service that took the run held open would leave the background to nobody.
pub fn held_run_config(frame: u32, service: u32) -> SchedulerConfig {
    let mut config = SchedulerConfig::for_tests(frame, service);
    config.service_helps_frame = Choice::Off;
    config
}
