//! A boundary with nothing to do does nothing for it: no pop of an empty queue, no read of the
//! clock, no walk of a table; and what comes is still taken at its step.

use super::*;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::probe::{Probe, counted};

/// The steps a test runs with nothing to do.
const IDLE_STEPS: u64 = 16;

/// What `probe` counted on this thread while `run` ran.
fn counted_during(probe: Probe, run: impl FnOnce()) -> u64 {
    let before = counted(probe);
    run();
    counted(probe) - before
}

/// Queues `demo.set` to `value`; its invocation.
fn queue_set(
    registry: &Registry,
    source: &mut CallSource,
    value: i64,
) -> Result<crate::ids::InvocationId, Box<dyn std::error::Error>> {
    match registry.call(
        source,
        CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
    ) {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(envelope) => Err(format!("{envelope:?}").into()),
    }
}

#[test]
fn an_idle_boundary_pops_no_queue() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let popped = counted_during(Probe::InboundPop, || {
        for _ in 0..IDLE_STEPS {
            track.step(&registry);
        }
    });
    assert_eq!(popped, 0, "pops of the inbound queue with nothing in it");
    let finished = counted_during(Probe::FinishedPop, || {
        track.step(&registry);
    });
    assert_eq!(finished, 0, "pops of the reads finished with none");
    // A call that comes is popped once, and applied at its step.
    let mut source = interface();
    let invocation = queue_set(&registry, &mut source, 7)?;
    let popped = counted_during(Probe::InboundPop, || {
        track.step(&registry);
    });
    assert_eq!(popped, 1);
    assert_eq!(track.world.value, 7);
    assert!(
        drain(&registry)
            .iter()
            .any(|envelope| envelope.invocation == invocation && envelope.status == Status::Done)
    );
    Ok(())
}

#[test]
fn a_read_finished_for_want_of_room_goes_out_at_the_next_boundary() -> Outcome {
    let mut values = settings();
    least_queues(&mut values);
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    let invocation = match registry.call(&mut source, CallRequest::json("demo.get", "{}")) {
        CallTicket::Queued(invocation) => invocation,
        CallTicket::Ready(envelope) => return Err(format!("{envelope:?}").into()),
    };
    // The outbound queue full: node 2 keeps the answer of the read with it.
    while registry.outbound.push(filler()).is_ok() {}
    track.step(&registry);
    let fillers = drain(&registry);
    assert!(
        fillers
            .iter()
            .all(|envelope| envelope.invocation != invocation),
        "the read found room"
    );
    // The next boundary puts it out, popped once.
    let finished = counted_during(Probe::FinishedPop, || {
        track.step(&registry);
    });
    assert_eq!(finished, 1);
    assert!(
        drain(&registry)
            .iter()
            .any(|envelope| envelope.invocation == invocation && envelope.status == Status::Done)
    );
    Ok(())
}
