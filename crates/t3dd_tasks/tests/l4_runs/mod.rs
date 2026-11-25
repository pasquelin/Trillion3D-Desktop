//! For the tests of the lanes of lot L4: a run of a graph held open until it is let go.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::ModuleName;
use t3dd_tasks::{
    AttachedThread, Band, Choice, ExclusiveOutcome, ExclusiveTask, GraphSpec, NodeKind, NodeSpec,
    RunInput, RunTicket, Scheduler, SchedulerConfig, TaskContext, TaskFault, VersionBase,
};

use crate::l4_common::{LIMIT, workers};

/// The module of the graphs of the tests.
pub const MODULE: ModuleName = ModuleName("test");

/// An exclusive node that holds its run open until it is let go.
struct HeldOpen(Arc<AtomicBool>);

impl ExclusiveTask for HeldOpen {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let since = Instant::now();
        while !self.0.load(Ordering::Acquire) && since.elapsed() < LIMIT {
            std::thread::yield_now();
        }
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
    let spec = GraphSpec {
        name: "test",
        nodes: vec![NodeSpec::new(
            "test.held_open",
            MODULE,
            NodeKind::Exclusive(Box::new(HeldOpen(Arc::clone(release)))),
        )],
    };
    let compiled = match scheduler.compile_graph(spec) {
        Ok(compiled) => compiled,
        Err(error) => panic!("the graph compiles: {error}"),
    };
    let bound = match compiled.bind(&mut ()) {
        Ok(bound) => bound,
        Err(refused) => panic!("the graph binds: {}", refused.error.code),
    };
    let slot = match scheduler.reserve_graph_slot() {
        Ok(slot) => slot,
        Err(error) => panic!("a slot: {error}"),
    };
    if let Err(refused) = scheduler.install_graph(slot, bound) {
        panic!("the graph installs: {}", refused.error);
    }
    match me.run_graph(slot, Band::Frame, VersionBase(0)) {
        Ok(ticket) => ticket,
        Err(error) => panic!("the run starts: {error}"),
    }
}

/// The settings of a test that holds a run open: `frame` workers of frame and `service` of
/// service, the service never helping the frame — on one level it would, and a worker of
/// service that took the run held open would leave the background to nobody.
pub fn held_run_config(frame: u32, service: u32) -> SchedulerConfig {
    let mut config = workers(frame, service);
    config.service_helps_frame = Choice::Off;
    config
}

/// Lets the task held go when dropped — at the end of the test, or as it unwinds after a
/// failure, so that the failure is read, not a wait to the bound of time.
pub struct Released(pub Arc<AtomicBool>);

impl Drop for Released {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
