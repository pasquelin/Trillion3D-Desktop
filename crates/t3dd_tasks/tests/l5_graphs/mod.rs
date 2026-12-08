//! What the test programs of lot L5 that play graphs share: the calling thread attached as a
//! participant, a slot of graph, a graph installed in it, and one run of it to its end.

use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CoreOccupancy, GraphSlot, RunOutcome, RunWait, Scheduler,
    VersionBase,
};

/// The calling thread, attached to `scheduler` as a participant.
pub fn participant(scheduler: &Scheduler) -> AttachedThread {
    match scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
    {
        Ok(me) => me,
        Err(error) => panic!("the thread is attached: {error}"),
    }
}

/// A slot of graph of `scheduler`.
pub fn slot(scheduler: &Scheduler) -> GraphSlot {
    match scheduler.reserve_graph_slot() {
        Ok(slot) => slot,
        Err(error) => panic!("a slot is reserved: {error}"),
    }
}

/// Compiles, binds and installs `spec` in `slot`.
pub use t3dd_tasks::test_support::installed as install;

/// Runs the graph of `slot` once on `me`, to its end, whatever it is.
pub fn run_to_end(me: &mut AttachedThread, slot: GraphSlot) -> RunOutcome {
    let ticket = match me.run_graph(slot, Band::Frame, VersionBase(0)) {
        Ok(ticket) => ticket,
        Err(error) => panic!("the run starts: {error}"),
    };
    match me.wait(ticket) {
        Ok(RunWait::Finished(outcome)) => outcome,
        other => panic!("the run ends: {other:?}"),
    }
}

/// Runs the graph of `slot` once on `me`, to its end in `Done`.
pub fn run_once(me: &mut AttachedThread, slot: GraphSlot) {
    assert_eq!(run_to_end(me, slot), RunOutcome::Done);
}
