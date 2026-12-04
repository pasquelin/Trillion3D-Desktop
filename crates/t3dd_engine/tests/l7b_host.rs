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

/// The builder of an engine of `project`, its arguments then `more`.
fn builder(project: &Project, more: &[&str]) -> t3dd_engine::EngineBuilder {
    t3dd_engine::EngineBuilder::new(t3dd_base::HostKind::Game, t3dd_base::HostProfile::Headless)
        .arguments(project.arguments(more))
}

/// An engine of `project`, its arguments then `more`, started.
fn engine(project: &Project, more: &[&str]) -> t3dd_engine::Engine {
    started(builder(project, more))
}

/// The engine `builder` starts.
fn started(builder: t3dd_engine::EngineBuilder) -> t3dd_engine::Engine {
    match builder.start() {
        Ok(engine) => engine,
        Err(error) => panic!("the engine starts: {}", t3dd_engine::error_text(&error)),
    }
}

/// A host with a conductor stops in order: its conductor closed and its last counts given, its
/// scheduler stopped by the facade, no handle left holding it; without a run, the cause is
/// `Asked`.
#[test]
fn a_host_with_a_conductor_stops_in_order() {
    let _alone = alone();
    let project = Project::new(None);
    let report = engine(&project, &[]).stop();
    assert_eq!(report.cause, t3dd_engine::ExitCause::Asked);
    let stop = report
        .stop
        .unwrap_or_else(|| panic!("the stop gives its report"));
    assert!(
        stop.workers_left.is_some(),
        "no handle held the scheduler: {stop:?}"
    );
    assert!(
        report.conductor.is_some(),
        "the conductor gave its last counts"
    );
    assert_eq!(report.exit_code(), std::process::ExitCode::SUCCESS);
}

/// An engine dropped without its stop stops in order all the same: the hold of the process is let
/// go, and a second engine starts.
#[test]
fn an_engine_dropped_without_stop_stops_in_order() {
    let _alone = alone();
    let project = Project::new(None);
    drop(engine(&project, &[]));
    let report = engine(&project, &[]).stop();
    let stop = report
        .stop
        .unwrap_or_else(|| panic!("the stop gives its report"));
    assert!(
        stop.workers_left.is_some(),
        "no handle held the scheduler: {stop:?}"
    );
}

/// The facts of the host the registry of commands of `engine` holds.
fn host_facts(engine: &t3dd_engine::Engine) -> t3dd_command::HostFacts {
    *engine
        .commands()
        .unwrap_or_else(|| panic!("the engine runs"))
        .host()
}

/// The main track takes `frame.sim.rate_hz` as the registry resolved it, a value of the command
/// line included: the steps per second the registry of commands counts its bounds on follow it.
#[test]
fn the_main_track_takes_the_resolved_rate() {
    let _alone = alone();
    let project = Project::new(None);
    let at_sixty = engine(&project, &["--set=frame.sim.rate_hz=60/1"]);
    assert_eq!(host_facts(&at_sixty).steps_per_second, 60);
    drop(at_sixty);
    let by_default = engine(&project, &[]);
    assert_eq!(
        host_facts(&by_default).steps_per_second,
        t3dd_frame::settings::FrameSimSettings::default()
            .rate_hz
            .num(),
        "the rate of the declaration, without a value written"
    );
}

/// The seed of the session the program gives wins over `id.session_seed`.
#[test]
fn the_session_seed_of_the_builder_wins() {
    let _alone = alone();
    let project = Project::new(None);
    let given = t3dd_base::SessionSeed::from_drawn_bits(0x5eed);
    let engine = started(builder(&project, &["--set=id.session_seed=7"]).session_seed(given));
    assert_eq!(host_facts(&engine).session_seed, given);
    drop(engine);
    let written = engine_seed(&project);
    assert_eq!(
        written,
        t3dd_base::SessionSeed::from_drawn_bits(7),
        "id.session_seed without a seed given"
    );
}

/// The seed of an engine of `project` launched with `id.session_seed = 7`.
fn engine_seed(project: &Project) -> t3dd_base::SessionSeed {
    host_facts(&engine(project, &["--set=id.session_seed=7"])).session_seed
}
