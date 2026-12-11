//! A call made to a host without a track, as a person, in the tests that call commands: included
//! only by them, next to `common`.

use std::sync::Arc;

use t3dd_command::test_support::{envelope_json, interface_person};
use t3dd_command::{CallRequest, CallTicket, Envelope, Status};
use t3dd_engine::RunningHost;

use crate::common::wait_for_value;

/// Calls `name` with `args` on `host` as a person, running lots until it is answered.
pub fn call(host: &mut RunningHost, name: &str, args: &str) -> Envelope {
    let commands = Arc::clone(host.commands());
    match commands.call(&mut interface_person(), CallRequest::json(name, args)) {
        CallTicket::Ready(envelope) => *envelope,
        CallTicket::Queued(invocation) => {
            // A job runs on a worker meanwhile: the lots go on until its answer comes.
            wait_for_value(name, || {
                host.service_loop().lot();
                let mut answer = None;
                while let Some(envelope) = commands.take_outbound() {
                    if envelope.invocation == invocation && envelope.status != Status::Pending {
                        answer = Some(*envelope);
                    }
                }
                answer
            })
        }
    }
}

/// The envelope `envelope` of `host`, as JSON.
pub fn json(host: &RunningHost, envelope: &Envelope) -> serde_json::Value {
    envelope_json(host.commands(), envelope)
}
