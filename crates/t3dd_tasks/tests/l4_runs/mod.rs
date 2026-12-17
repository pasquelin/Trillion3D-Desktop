//! For the tests of the lanes of lot L4: a run of a graph held open until it is let go, and
//! the wait for a lane it stopped.

use core::sync::atomic::AtomicBool;
use std::sync::Arc;

use t3dd_base::test_support::{Lift, TEST_MODULE};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, ExclusiveOutcome, ExclusiveTask,
    GraphSpec, NodeKind, NodeSpec, RunInput, RunTicket, Scheduler, SchedulerConfig, TaskContext,
    TaskError, TaskFault, VersionBase,
};

/// An exclusive node that holds its run open until it is let go, at most the bound of a whole
/// test: a run is held open across several waits of the test in a row, longer than the bound of
/// one.
struct HeldOpen(Arc<AtomicBool>);

impl ExclusiveTask for HeldOpen {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        t3dd_base::test_support::held_until(&self.0);
        Ok(ExclusiveOutcome::Continue)
    }
}

/// What `held_run` gives: the participant, the guard that lets its run go as it falls, and the
/// ticket of the run. Bound in that order, the guard falls before the participant.
pub type HeldRun<'a> = (AttachedThread, Lift<'a>, RunTicket);

/// Attaches the calling thread to `scheduler` as a participant and starts from it a run of a
/// graph of one exclusive node held open until `release` rises, raised by the guard given back
/// (`Lift::releasing`), taken before the run starts.
///
/// # Errors
///
/// What the attach refused.
pub fn held_run<'a>(
    scheduler: &Scheduler,
    release: &'a Arc<AtomicBool>,
) -> Result<HeldRun<'a>, TaskError> {
    let mut me = scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
    let released = Lift::releasing(release);
    let spec = GraphSpec::new(
        "test",
        vec![NodeSpec::new(
            "test.held_open",
            TEST_MODULE,
            NodeKind::Exclusive(Box::new(HeldOpen(Arc::clone(release)))),
        )],
    );
    let slot = crate::graph_slot::reserved_slot(scheduler);
    t3dd_tasks::test_support::installed(scheduler, slot, spec);
    match me.run_graph(slot, Band::Frame, VersionBase(0)) {
        Ok(ticket) => Ok((me, released, ticket)),
        Err(error) => panic!("the run starts: {error}"),
    }
}

/// Waits until a lane of `scheduler` is stopped, its head waiting for a run: whether one was.
pub fn a_lane_stopped(scheduler: &Scheduler, until: fn(&mut dyn FnMut() -> bool) -> bool) -> bool {
    until(&mut || {
        scheduler
            .lane_list()
            .iter()
            .any(|lane| lane.activity.stopped)
    })
}

/// The settings of a test that holds a run open: `frame` workers of frame and `service` of
/// service, the service never helping the frame — on one level it would, and a worker of
/// service that took the run held open would leave the background to nobody.
pub fn held_run_config(frame: u32, service: u32) -> SchedulerConfig {
    let mut config = SchedulerConfig::for_tests(frame, service);
    config.service_helps_frame = Choice::Off;
    config
}
