//! A call made to a host without a track, as a person, in the tests that call commands: included
//! only by them, next to `common`.

use std::sync::Arc;

use t3dd_command::test_support::{KeptAnswers, envelope_json, interface_person};
use t3dd_command::{CallRequest, CallTicket, Envelope};
use t3dd_engine::RunningHost;

use crate::common::wait_for_value;

/// Calls `name` with `args` on `host` as a person, running lots until it is answered.
pub fn call(host: &mut RunningHost, name: &str, args: &str) -> Envelope {
    call_request(host, CallRequest::json(name, args))
}

/// Makes `request` on `host` as a person, running lots until it is answered: a dry run too.
pub fn call_request(host: &mut RunningHost, request: CallRequest<'_>) -> Envelope {
    let name = request.name;
    let commands = Arc::clone(host.commands());
    match commands.call(&mut interface_person(), request) {
        CallTicket::Ready(envelope) => *envelope,
        CallTicket::Queued(invocation) => {
            // A job runs on a worker meanwhile: the lots go on until its answer comes.
            let mut answers = KeptAnswers::default();
            wait_for_value(name, || {
                host.service_loop().lot();
                answers
                    .take_final(&commands, invocation)
                    .map(|envelope| *envelope)
            })
        }
    }
}

/// The envelope `envelope` of `host`, as JSON.
pub fn json(host: &RunningHost, envelope: &Envelope) -> serde_json::Value {
    envelope_json(host.commands(), envelope)
}
