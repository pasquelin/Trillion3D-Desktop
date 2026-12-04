//! The facade, what the rest of it gives every host: the name of its project said by the
//! registry of commands, and the numbers of its sources taken from the registry; and a host that
//! runs a conductor, which a module of the tests watches from its preparation, lent the registry
//! of commands as every module is. Each test starts a host on a project of its own
//! (`common::Project`); the tests run one at a time.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program starts hosts on projects of its own"
)]
mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostKind, HostSet, KnownModule, ModuleName};
use t3dd_command::{CallRequest, CallSource, CallTicket, Grants, Registry};
use t3dd_module::{
    BuildMark, InitialState, LoadFingerprint, ModuleDeclarations, ModuleDefinition, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};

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

/// The module of the tests that watches a host with a conductor: how many times it declared
/// itself, and the registry of commands its preparation was lent.
struct Watcher;

/// The declarations of the module of the tests, counted.
static DECLARED: AtomicU32 = AtomicU32::new(0);

/// The registry of commands lent to the last preparation of the module of the tests.
static LENT: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

impl ModuleDefinition for Watcher {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        DECLARED.fetch_add(1, Ordering::Relaxed);
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *LENT.lock().unwrap_or_else(PoisonError::into_inner) = Some(context.shared_commands());
        Ok(Box::new(Watcher))
    }
}

impl PreparedModule for Watcher {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Watcher {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// The module of the tests, as the generated list of a program names it.
static WATCHER: PresentModule = PresentModule {
    name: ModuleName("watcher"),
    extra_domains: &[],
    requires: &[],
    hosts: HostSet::of(&[HostKind::Game]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: InitialState {
        development: true,
        shipped: true,
    },
    module: &Watcher,
    reloadable: false,
    fingerprint: LoadFingerprint {
        toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
    },
};

/// The modules of a program of the tests: the watcher alone.
static WATCHED: [&PresentModule; 1] = [&WATCHER];

/// The directory of the engine of the tests: no module beyond those present.
static DIRECTORY: [KnownModule; 0] = [];

/// An engine of `project`, its arguments then `more`, the watcher present: started, with the
/// registry of commands lent to its preparation and the count of its declarations.
fn watched(project: &Project, more: &[&str]) -> (t3dd_engine::Engine, Arc<Registry>, u32) {
    DECLARED.store(0, Ordering::Relaxed);
    let engine = started(builder(project, more).modules(&WATCHED, &DIRECTORY, BuildMark("")));
    let lent = LENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_else(|| panic!("the watcher was prepared"));
    (engine, lent, DECLARED.load(Ordering::Relaxed))
}

/// The facts of the host the registry of commands of an engine of `project` holds, its
/// arguments then `more`, `seed` given to its builder.
fn host_facts(
    project: &Project,
    more: &[&str],
    seed: Option<t3dd_base::SessionSeed>,
) -> t3dd_command::HostFacts {
    DECLARED.store(0, Ordering::Relaxed);
    let mut builder = builder(project, more).modules(&WATCHED, &DIRECTORY, BuildMark(""));
    if let Some(seed) = seed {
        builder = builder.session_seed(seed);
    }
    let engine = started(builder);
    let lent = LENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_else(|| panic!("the watcher was prepared"));
    let facts = *lent.host();
    drop(lent);
    drop(engine);
    facts
}

/// The module host is born on the values the registry resolved: a value it reads at its birth
/// resolved otherwise than the one of its first birth, before the freeze, makes it born a second
/// time — its declarations made twice —; the same value keeps the first host.
#[test]
fn a_module_host_is_born_on_the_resolved_values() {
    let _alone = alone();
    let reserve = |requests: u32| {
        let project = Project::new(Some(&format!(
            "format = \"t3dd.settings.v1\"\n[values]\n\"module.switch_requests_per_module\" = {requests}\n"
        )));
        let (engine, lent, declared) = watched(&project, &[]);
        drop(lent);
        drop(engine);
        declared
    };
    assert_eq!(reserve(8), 2, "a reserve resolved larger: born again");
    assert_eq!(
        reserve(2),
        1,
        "the reserve of the first birth, the least of its range: kept"
    );
}

/// The main track takes `frame.sim.rate_hz` as the registry resolved it, a value of the command
/// line included: the steps per second the registry of commands counts its bounds on follow it.
#[test]
fn the_main_track_takes_the_resolved_rate() {
    let _alone = alone();
    let project = Project::new(None);
    assert_eq!(
        host_facts(&project, &["--set=frame.sim.rate_hz=60/1"], None).steps_per_second,
        60
    );
    assert_eq!(
        host_facts(&project, &[], None).steps_per_second,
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
    let seven = ["--set=id.session_seed=7"];
    assert_eq!(
        host_facts(&project, &seven, Some(given)).session_seed,
        given
    );
    assert_eq!(
        host_facts(&project, &seven, None).session_seed,
        t3dd_base::SessionSeed::from_drawn_bits(7),
        "id.session_seed without a seed given"
    );
}
