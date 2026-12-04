//! The facade, what the rest of it gives every host: the name of its project said by the
//! registry of commands, and the numbers of its sources taken from the registry. Each test starts
//! a host on a project of its own (`common::Project`); the tests run one at a time.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program starts hosts on projects of its own"
)]
mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use t3dd_command::{CallRequest, CallSource, CallTicket, Grants};

use self::common::{Project, alone};

/// A source of calls of a person at the interface.
fn person() -> CallSource {
    let mut source = CallSource::interface(u32::MAX);
    source.set_grants(Grants::interface().grant_all());
    source
}

/// The registry of a host started on a folder of the project named by the test says that name,
/// and `session.info`, called through it, says it too.
#[test]
fn the_registry_names_the_project_of_the_host() {
    let _alone = alone();
    let project = Project::named("the-named-game", None);
    let host = project.launch(&[], &[]);
    assert_eq!(host.commands().project(), "the-named-game");
    let envelope = match host
        .commands()
        .call(&mut person(), CallRequest::json("session.info", "{}"))
    {
        CallTicket::Ready(envelope) => envelope,
        CallTicket::Queued(_) => panic!("session.info answers at once"),
    };
    let mut bytes = Vec::new();
    if let Err(error) = envelope.write_json(host.commands(), &mut bytes) {
        panic!("the envelope is written: {error}");
    }
    let value: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => panic!("the envelope is JSON: {error}"),
    };
    assert_eq!(value["result"]["project"], "the-named-game", "{value}");
}

/// The two sources of a host — the saves of the files of the player, then the agent of the
/// server — take their numbers from the registry, the first two it gives: the next number it
/// gives is the third, and neither is a number written in the facade.
#[test]
fn the_host_sources_come_from_the_registry() {
    let _alone = alone();
    let project = Project::named("sources", None);
    let mut host = project.launch(&[], &[]);
    let saves = host.settings_service().save_source();
    assert_eq!(saves.number, 1, "the saves take the first number");
    let agent = Arc::new(AtomicU32::new(0));
    let seen = Arc::clone(&agent);
    let commands = Arc::clone(host.commands());
    let (_code, _report) = host.serve_and_report(Box::new(move |served| {
        seen.store(
            served.agent_source(Grants::NONE).id().number,
            Ordering::Relaxed,
        );
        Ok(())
    }));
    assert_eq!(
        agent.load(Ordering::Relaxed),
        2,
        "the agent takes the second"
    );
    assert_eq!(
        commands.take_source_number(),
        Some(3),
        "the registry gave the two numbers of the host"
    );
}
