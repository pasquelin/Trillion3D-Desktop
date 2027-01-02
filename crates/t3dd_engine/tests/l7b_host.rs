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
#[path = "common/service.rs"]
mod service;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::NO_MODULES;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, code_files, literal_at, without_items};
use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, ModuleName, TrackId};
use t3dd_command::test_support::{
    Heard, KeptAnswers, answer_json, envelope_json, interface_person, interface_person_numbered,
};
use t3dd_command::{CallRequest, CallTicket, Grants, Registry};
use t3dd_module::{
    BuildMark, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule, ServiceContext, StartOutput, StopContext,
};

use self::common::{Project, alone};
use self::service::service_classes_requested;
use t3dd_command::{COMMAND_LIST, EVENT_READ, SESSION_INFO};
use t3dd_engine::test_support::{
    COPY_SATURATION_GIVEN, LoopLook, RestCount, RestWait, loop_look, main_asleep, ran_loop_look,
    user_fact_arguments, workers_awake,
};
use t3dd_engine::{
    EngineInfoCommand, EngineLoadingOpenCommand, EngineLoadingStatusCommand, EngineStopCommand,
    ErrorListCommand, HostLaunch, JournalChannelListCommand, JournalClearCommand,
    JournalReadCommand, MemoryArenaListCommand, MemoryInfoCommand, MemoryPoolListCommand,
    MemoryPressureGetCommand, MemoryPressureSimulateCommand, MemoryStatusCommand,
    MemoryTagListCommand, MemoryTrimCommand, NameGetCommand, NameStatusCommand,
    ProfilingStatusCommand, RunningHost, start,
};
use t3dd_frame::commands::{FrameChannelListCommand, FrameConsumerListCommand, FrameStatusCommand};
use t3dd_module::commands::{
    ModuleDisableCommand, ModuleEnableCommand, ModuleListCommand, ModuleStatusCommand,
};
use t3dd_settings::commands::commands::{
    FactClearCommand, FactSimulateCommand, GetCommand, ProjectSetCommand, SetCommand,
};
use t3dd_tasks::{
    TaskStatusCommand, TaskThreadListCommand, TaskTimerListCommand, TaskTopologyRereadCommand,
};

/// The registry of a host started on a folder of the project named by the test says that name,
/// and `session.info`, called through it, says it too.
#[test]
fn the_registry_names_the_project_of_the_host() {
    let _alone = alone();
    let project = Project::named("the-named-game", None);
    let host = project.launch(&[], &[]);
    assert_eq!(host.commands().project(), "the-named-game");
    let folder = std::path::Path::new(host.commands().project_folder());
    assert!(folder.is_absolute() && folder.ends_with("the-named-game"));
    let value = answer(host.commands(), SESSION_INFO, "{}")
        .unwrap_or_else(|| panic!("session.info answers at once"));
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
        stop.registry_ended_here,
        "no handle held the registry: {stop:?}"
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
        stop.registry_ended_here,
        "no handle held the registry: {stop:?}"
    );
}

/// The module of the tests that watches a host with a conductor: how many times it declared
/// itself, and the registry of commands its preparation was lent.
struct Watcher;

/// The declarations of the module of the tests, counted.
static DECLARED: AtomicU32 = AtomicU32::new(0);

/// The installations of the module of the tests, counted.
static INSTALLED: AtomicU32 = AtomicU32::new(0);

/// The registry of commands lent to the last preparation of the module of the tests.
static LENT: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

/// The clock the last preparation of the module of the tests was given: the host's.
static PREPARED_ON: Mutex<Option<t3dd_base::MonotonicClock>> = Mutex::new(None);

impl ModuleDefinition for Watcher {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        DECLARED.fetch_add(1, Ordering::Relaxed);
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *LENT.locked() = Some(context.shared_commands());
        *PREPARED_ON.locked() = Some(context.clock());
        Ok(Box::new(Watcher))
    }
}

impl PreparedModule for Watcher {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        INSTALLED.fetch_add(1, Ordering::Relaxed);
        Ok(self)
    }
}

impl RunningModule for Watcher {
    t3dd_module::trims_nothing!();

    t3dd_module::stops_nothing!();
}

/// The module of the tests, written by hand (`PresentModule::new`).
static WATCHER: PresentModule = PresentModule::new(
    ModuleName("watcher"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &Watcher,
);

/// The modules of a program of the tests: the watcher alone.
static WATCHED: [&PresentModule; 1] = [&WATCHER];

/// The engine `builder` starts with the modules `present` of the tests, and the registry of
/// commands lent to the preparation of the last of them.
fn started_with(
    builder: t3dd_engine::EngineBuilder,
    present: &'static [&'static PresentModule],
) -> (t3dd_engine::Engine, Arc<Registry>) {
    let engine = started(builder.modules(present, NO_MODULES, BuildMark("")));
    let lent = LENT
        .locked()
        .take()
        .unwrap_or_else(|| panic!("the module was prepared"));
    (engine, lent)
}

/// An engine of `project`, its arguments then `more`, the watcher present: started, with the
/// registry of commands lent to its preparation and the count of its declarations.
fn watched(project: &Project, more: &[&str]) -> (t3dd_engine::Engine, Arc<Registry>, u32) {
    DECLARED.store(0, Ordering::Relaxed);
    let (engine, lent) = started_with(builder(project, more), &WATCHED);
    (engine, lent, DECLARED.load(Ordering::Relaxed))
}

/// The facts of the host the registry of commands of an engine of `project` holds, its
/// arguments then `more`, `seed` given to its builder.
fn host_facts(
    project: &Project,
    more: &[&str],
    seed: Option<t3dd_base::SessionSeed>,
) -> t3dd_command::HostFacts {
    let mut builder = builder(project, more);
    if let Some(seed) = seed {
        builder = builder.session_seed(seed);
    }
    let (engine, lent) = started_with(builder, &WATCHED);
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

/// The host reserves the board of the outputs as its settings say. Fault to see failing: values
/// written for `frame.output.*_requests_max`, and the declared ones in force.
#[test]
fn the_board_of_the_outputs_takes_the_resolved_bounds() {
    let _alone = alone();
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"frame.output.stage_requests_max\" = 5\n\
         \"frame.output.graph_requests_max\" = 6\n",
    ));
    let (engine, lent, _declared) = watched(&project, &[]);
    let bounds = driven(engine, lent, |lent| {
        let mut bounds = None;
        wait_until(lent, "frame.status answers", |lent| {
            bounds = answer(lent, FrameStatusCommand::NAME, "{}")
                .filter(|status| status["status"] == "done")
                .map(|status| {
                    let conductor = &status["result"]["conductor"];
                    ["stage_requests_max", "graph_requests_max"].map(|name| conductor[name].clone())
                });
            bounds.is_some()
        })?;
        Ok(bounds)
    });
    assert_eq!(bounds, Ok(Some([5, 6].map(serde_json::Value::from))));
}

/// The commands that read the board of the outputs find the one of the conductor. Fault to see
/// failing: a host that publishes no door to its board, or never opens it.
#[test]
fn the_commands_of_the_outputs_reach_the_board_of_the_host() {
    let _alone = alone();
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"frame.consumers.requests_max\" = 7\n",
    ));
    let (engine, lent, _declared) = watched(&project, &[]);
    let said = driven(engine, lent, |lent| {
        let consumers = answer(lent, FrameConsumerListCommand::NAME, "{}");
        let channels = answer(lent, FrameChannelListCommand::NAME, "{}");
        Ok((
            consumers.map(|list| list["result"]["requests_max"].clone()),
            channels.map(|list| list["status"].clone()),
        ))
    });
    assert_eq!(said, Ok((Some(7.into()), Some("done".into()))));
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

/// What `registry` answers to `name` with `args`, as JSON; `None` when the call waits for a
/// boundary.
fn answer(registry: &Registry, name: &str, args: &str) -> Option<serde_json::Value> {
    answer_json(
        registry,
        &mut interface_person(),
        CallRequest::json(name, args),
    )
}

/// The commands of the foundation that answer at once, with their arguments.
const AT_ONCE: [(&str, &str); 14] = [
    (JournalReadCommand::NAME, r#"{"limit": 4}"#),
    (JournalChannelListCommand::NAME, "{}"),
    (JournalClearCommand::NAME, "{}"),
    (MemoryStatusCommand::NAME, "{}"),
    (MemoryInfoCommand::NAME, "{}"),
    (MemoryTagListCommand::NAME, "{}"),
    (MemoryPressureGetCommand::NAME, "{}"),
    (MemoryArenaListCommand::NAME, "{}"),
    (MemoryPoolListCommand::NAME, "{}"),
    (ErrorListCommand::NAME, r#"{"domain": "engine"}"#),
    (NameStatusCommand::NAME, "{}"),
    (NameGetCommand::NAME, r#"{"texts": ["main"]}"#),
    (ProfilingStatusCommand::NAME, "{}"),
    (EngineInfoCommand::NAME, "{}"),
];

/// The commands of the memory a lot answers, with their arguments: the level simulated is given
/// back last.
const IN_A_LOT: [(&str, &str); 3] = [
    (MemoryTrimCommand::NAME, "{}"),
    (
        MemoryPressureSimulateCommand::NAME,
        r#"{"level": "warning"}"#,
    ),
    (MemoryPressureSimulateCommand::NAME, r#"{"level": "none"}"#),
];

/// The invocation of a call, answered at once or not.
fn invocation_of(ticket: CallTicket) -> t3dd_command::InvocationId {
    match ticket {
        CallTicket::Ready(envelope) => envelope.invocation,
        CallTicket::Queued(invocation) => invocation,
    }
}

/// The final envelope of `name` called with `args` on `registry`, or of its plan under `dry_run`,
/// as JSON; `lot` runs between two looks, for a host whose lots the test plays.
fn final_answer(
    registry: &Registry,
    name: &str,
    args: &str,
    dry_run: bool,
    lot: &mut dyn FnMut(),
) -> Result<serde_json::Value, String> {
    let request = CallRequest::json(name, args);
    let request = if dry_run { request.dry_run() } else { request };
    let invocation = match registry.call(&mut interface_person(), request) {
        CallTicket::Ready(envelope) if envelope.status != t3dd_command::Status::Pending => {
            return Ok(envelope_json(registry, &envelope));
        }
        ticket => invocation_of(ticket),
    };
    final_of(registry, name, invocation, &mut KeptAnswers::default(), lot)
}

/// The final envelope of the call `invocation` of `name`, as JSON; `answers` keeps those of other
/// calls met on the way; `lot` as in `final_answer`.
fn final_of(
    registry: &Registry,
    name: &str,
    invocation: t3dd_command::InvocationId,
    answers: &mut KeptAnswers,
    lot: &mut dyn FnMut(),
) -> Result<serde_json::Value, String> {
    let mut said = None;
    wait_until(registry, name, |registry| {
        said = answers.take_final(registry, invocation);
        if said.is_none() {
            lot();
        }
        said.is_some()
    })?;
    said.map(|envelope| envelope_json(registry, &envelope))
        .ok_or_else(|| format!("{name}: no answer"))
}

/// Each command of the foundation that answers at once answers in `registry`, without a
/// refusal.
fn foundation_answers(registry: &Registry, host: &str) {
    for (name, args) in AT_ONCE {
        let value = answer(registry, name, args)
            .unwrap_or_else(|| panic!("{name} answers at once in {host}"));
        assert!(
            value.get("error").is_none_or(serde_json::Value::is_null),
            "{name} answers without a refusal in {host}: {value}"
        );
    }
    // `memory.status` names each fact of the machine by the name the facts declare.
    let value = answer(registry, MemoryStatusCommand::NAME, "{}")
        .unwrap_or_else(|| panic!("memory.status answers at once in {host}"));
    let facts = value["result"]["facts"]
        .as_array()
        .unwrap_or_else(|| panic!("memory.status lists its facts: {value}"));
    assert!(!facts.is_empty(), "memory.status lists its facts: {value}");
    for fact in facts {
        let named = fact["name"].as_str().unwrap_or_default();
        assert!(
            t3dd_settings::known_fact(named).is_some(),
            "memory.status names the fact `{named}`, which the facts declare: {value}"
        );
    }
}

/// The commands of the foundation answer in a host without a track and in a host with a
/// conductor, and `engine.stop` stops both: the loop without a track returns after the lot that
/// served it, the conductor returns from its run.
#[test]
fn the_foundation_commands_answer_in_every_host() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&[], &[]);
    foundation_answers(host.commands(), "a host without a track");
    let commands = Arc::clone(host.commands());
    for (name, args) in IN_A_LOT {
        let said = final_answer(&commands, name, args, false, &mut || {
            let _report = host.service_loop().lot();
        })
        .unwrap_or_else(|said| panic!("{said}"));
        assert_eq!(said["status"], "done", "{name} without a track: {said}");
    }
    drop(commands);
    // No module runs there: no window of loading.
    let status = answer(host.commands(), EngineLoadingStatusCommand::NAME, "{}")
        .unwrap_or_else(|| panic!("engine.loading.status answers at once"));
    assert_eq!(
        status["error"]["code"], "command.unavailable",
        "a host without a conductor has no window of loading: {status}"
    );
    assert_eq!(
        status["error"]["hint"], "start the engine with its frame loop to have them",
        "the refusal says what to do: {status}"
    );
    assert!(
        answer(host.commands(), EngineStopCommand::NAME, "{}").is_none(),
        "engine.stop waits for the boundary"
    );
    // Returns by the stop asked, or once its patience is spent, which fails.
    let commands = Arc::clone(host.commands());
    let patience = std::cell::RefCell::new(Patience::new());
    let spent = std::cell::Cell::new(false);
    host.service_loop().run_until(&|_| {
        spent.set(patience.borrow_mut().spent(&commands));
        spent.get()
    });
    drop(commands);
    assert!(
        !spent.get(),
        "engine.stop ends the loop without a track: {}",
        patience.borrow().said()
    );
    drop(host);
    let (engine, lent, _declared) = watched(&project, &[]);
    foundation_answers(&lent, "a host with a conductor");
    let (said, run, engine) = run_driven(engine, lent, |lent| {
        for (name, args) in IN_A_LOT {
            let said = final_answer(lent, name, args, false, &mut || ())?;
            if said["status"] != "done" {
                return Err(format!("{name} with a conductor: {said}"));
            }
        }
        Ok(())
    });
    said.unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    assert!(engine.stop().stop.is_some());
}

/// `engine.info` says the role the program plays, what it is made as and the options of the
/// multiplayer it is built with, read of the constants of the crates that declare them; and the
/// threads past which a copy saturates once the start was given them, absent otherwise.
#[test]
fn engine_info_says_the_role_the_composition_and_the_options() {
    let _alone = alone();
    let project = Project::new(None);
    let info = |more: &[&str]| {
        // The fact of the other tests taken out: a host given none, which measures none without two
        // workers of the frame.
        let mut arguments = project.arguments(more);
        arguments.retain(|argument| argument != COPY_SATURATION_GIVEN);
        arguments.push("--set=task.frame_workers=1".to_owned());
        let builder = builder(&project, &[]).arguments(arguments);
        let (engine, lent) = started_with(builder, &WATCHED);
        let value = answer(&lent, EngineInfoCommand::NAME, "{}")
            .unwrap_or_else(|| panic!("engine.info answers at once"));
        drop(lent);
        drop(engine);
        value["result"].clone()
    };
    let solo = info(&[]);
    let built: Vec<&str> = [
        ("paired-tracks", t3dd_frame::PAIRED_TRACKS_BUILT),
        ("rollback", t3dd_ecs::ROLLBACK_BUILT),
        ("replication", t3dd_ecs::REPLICATION_BUILT),
    ]
    .into_iter()
    .filter_map(|(option, on)| on.then_some(option))
    .collect();
    assert_eq!(solo["role"], "solo", "{solo}");
    assert_eq!(
        solo["multiplayer_options"],
        serde_json::json!(built),
        "{solo}"
    );
    let made_as = if built.is_empty() { "solo" } else { "network" };
    assert_eq!(solo["composition"], made_as, "{solo}");
    assert!(solo["copy_saturation_threads"].is_null(), "{solo}");
    let measured = info(&["--fact=memory.copy_saturation_threads=5"]);
    assert_eq!(measured["copy_saturation_threads"], "5", "{measured}");
}

/// A program of the host `Game`, built without the options of the multiplayer and without the
/// module of the network, plays `solo`, and refuses at its start every other role, saying what
/// it needs: the option of the pair, the module of the network and the command that adds it, the
/// host of a server.
#[test]
fn engine_role_needs_what_it_needs() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent, _declared) = watched(&project, &["--set=engine.role=solo"]);
    let info = answer(&lent, EngineInfoCommand::NAME, "{}")
        .unwrap_or_else(|| panic!("engine.info answers at once"));
    assert_eq!(info["result"]["role"], "solo", "{info}");
    drop(lent);
    drop(engine);
    let refused = |role: &str| {
        builder(&project, &[&format!("--set=engine.role={role}")])
            .modules(&WATCHED, NO_MODULES, BuildMark(""))
            .start()
            .err()
            .unwrap_or_else(|| panic!("the role {role} is refused at the start"))
    };
    let pair = refused("local_pair");
    assert_eq!(pair.code.as_str(), "engine.role_needs_option");
    assert!(
        t3dd_engine::error_text(&pair).contains("paired-tracks"),
        "{}",
        t3dd_engine::error_text(&pair)
    );
    for role in ["host", "join", "scripted_player"] {
        let network = refused(role);
        assert_eq!(network.code.as_str(), "engine.role_needs_module", "{role}");
        assert_eq!(
            network.message.template().hint_command,
            Some("project.module.add"),
            "{role}"
        );
        assert!(
            t3dd_engine::error_text(&network).contains("net"),
            "{}",
            t3dd_engine::error_text(&network)
        );
    }
    let server = refused("server");
    assert_eq!(server.code.as_str(), "engine.role_needs_host");
    assert!(
        t3dd_engine::error_text(&server).contains("server"),
        "{}",
        t3dd_engine::error_text(&server)
    );
}

/// The codes of a module of the tests, each with its description.
mod coded_codes {
    t3dd_base::error_codes! {
        list OWN_CODES;
        /// A code of a module of the tests: in its own domain.
        pub OWN_CODE = "coded.own_code";
    }
    t3dd_base::error_codes! {
        list TAKEN_CODES;
        /// A code the foundation holds already.
        pub TAKEN_CODE = "base.text_invalid";
    }
}

/// The list of codes the module of the tests that declares codes declares, none by default.
static CODES: Mutex<Option<&'static t3dd_base::CodeList>> = Mutex::new(None);

/// A module of the tests that declares the codes of `CODES`, and is prepared as the watcher is.
struct Coded;

impl ModuleDefinition for Coded {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        if let Some(list) = *CODES.locked() {
            declared.error_codes(list);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Watcher.prepare(context)
    }
}

/// The module that declares codes, written by hand (`PresentModule::new`).
static CODED: PresentModule = PresentModule {
    name: ModuleName("coded"),
    module: &Coded,
    ..WATCHER
};

/// The modules of a program of the tests whose module declares codes.
static CODED_LIST: [&PresentModule; 1] = [&CODED];

/// The codes of the table `registry` serves, by `error.list`: each code, its description, its
/// owner; and the version of the list.
fn error_list(registry: &Registry) -> (Vec<(String, String, String)>, String) {
    let value = answer(registry, ErrorListCommand::NAME, "{}")
        .unwrap_or_else(|| panic!("error.list answers at once"));
    let result = &value["result"];
    let codes = result["codes"]
        .as_array()
        .unwrap_or_else(|| panic!("error.list gives its codes: {value}"))
        .iter()
        .map(|entry| {
            let text = |field: &str| entry[field].as_str().unwrap_or_default().to_owned();
            (text("code"), text("about"), text("owner"))
        })
        .collect();
    (
        codes,
        result["version"].as_str().unwrap_or_default().to_owned(),
    )
}

/// Every code of the table has a description and one owner; the version of the list changes
/// when a module adds a code, which `error.list` gives under its module, with its description:
/// the documentation of its declaration.
#[test]
fn error_list_describes_every_code_of_the_foundation() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    let (codes, version) = error_list(host.commands());
    drop(host);
    assert!(!codes.is_empty());
    for pair in codes.windows(2) {
        assert!(pair[0].0 < pair[1].0, "each code once, sorted: {pair:?}");
    }
    for (code, about, owner) in &codes {
        assert!(!about.is_empty(), "{code} has a description");
        assert!(!owner.is_empty(), "{code} has an owner");
    }
    *CODES.locked() = Some(&coded_codes::OWN_CODES);
    let (engine, lent) = started_with(builder(&project, &[]), &CODED_LIST);
    let (with_module, version_with_module) = error_list(&lent);
    drop(lent);
    drop(engine);
    *CODES.locked() = None;
    assert_ne!(
        version, version_with_module,
        "a code added changes the version"
    );
    let of_module: Vec<_> = with_module
        .iter()
        .filter(|(_, _, owner)| owner == "coded")
        .collect();
    assert_eq!(
        of_module,
        [&(
            "coded.own_code".to_owned(),
            "A code of a module of the tests: in its own domain.".to_owned(),
            "coded".to_owned()
        )],
        "the code of the module is given under it, with its description"
    );
}

/// A module that declares a code the foundation holds is refused at the start, the code, the
/// crate that holds it and the module named.
#[test]
fn a_module_code_taken_by_the_foundation_is_refused() {
    let _alone = alone();
    let project = Project::new(None);
    *CODES.locked() = Some(&coded_codes::TAKEN_CODES);
    let refused = builder(&project, &[])
        .modules(&CODED_LIST, NO_MODULES, BuildMark(""))
        .start()
        .err()
        .unwrap_or_else(|| panic!("a code of the foundation taken by a module is refused"));
    *CODES.locked() = None;
    assert_eq!(refused.code, t3dd_module::codes::DECLARED_TWICE);
    let said = t3dd_engine::error_text(&refused);
    for name in ["base.text_invalid", "t3dd_base", "coded"] {
        assert!(said.contains(name), "{said} names {name}");
    }
}

/// The texts of the codes the crates of the foundation the facade links declare, read in their
/// sources: each `"text"` given to `error_code!`, to `error_codes!` or to `ErrorCode::declare`,
/// out of the tests.
fn declared_codes() -> Vec<String> {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(crates.join("Cargo.toml"))
        .unwrap_or_else(|error| panic!("the manifest of the facade is read: {error}"));
    let dependencies = manifest
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .unwrap_or_default();
    let mut folders = vec![crates.join("src")];
    for line in dependencies.lines() {
        if let Some((_, path)) = line.split_once("path = \"") {
            let path = path.split('"').next().unwrap_or_default();
            folders.push(crates.join(path).join("src"));
        }
    }
    let mut codes = Vec::new();
    for folder in folders {
        let files = code_files(&folder)
            .unwrap_or_else(|error| panic!("the code of {} is read: {error}", folder.display()));
        for (path, code) in files {
            if !path.ends_with("tests.rs") {
                codes.extend(codes_in(&code));
            }
        }
    }
    codes.sort();
    codes.dedup();
    codes
}

/// The texts of the codes `code`, a source without its comments, declares out of the items kept
/// for its tests (`#[cfg(test)]`): each text given to `ErrorCode::declare`, and each a name takes
/// (`NAME = "text"`) in `error_code!` or `error_codes!`, on whatever line it lies.
fn codes_in(code: &str) -> Vec<String> {
    let code = without_items(code, &["#[cfg(test)]"]);
    let mut codes = Vec::new();
    let mut depth = 0_usize;
    // The depth of the call of the macro being read.
    let mut call = None;
    let mut at = 0;
    while let Some(sign) = code.as_bytes().get(at) {
        if let Some(literal) = literal_at(&code, at) {
            let before = code[..at].trim_end();
            let declared = before.ends_with("ErrorCode::declare(")
                || (call.is_some() && before.ends_with('='));
            let text = literal.text.and_then(|text| code.get(text));
            codes.extend(text.filter(|_| declared).map(str::to_owned));
            at = literal.end;
            continue;
        }
        match sign {
            b'(' | b'{' | b'[' => {
                let before = code[..at].trim_end();
                if before.ends_with("error_code!") || before.ends_with("error_codes!") {
                    call = Some(depth);
                }
                depth += 1;
            }
            b')' | b'}' | b']' => {
                depth = depth.saturating_sub(1);
                call = call.filter(|opened| *opened < depth);
            }
            _ => {}
        }
        at += 1;
    }
    codes
}

/// A code is read on whatever line it lies, after an item of tests whose text holds a brace too;
/// one of the tests, or a text that is no code, is not.
#[test]
fn a_code_is_read_wherever_it_is_declared() {
    let source = concat!(
        "#[cfg(test)]\nmod tests { const A: &str = \"{\"; error_code!(B = \"no.b\"); }\n",
        "t3dd_base::error_code!(\n    pub(crate) C\n        = \"yes.c\"\n);\n",
        "error_codes! { list MORE;\n    pub D = \"yes.d\";\n    pub E = \"yes.e\"; }\n",
        "static F: ErrorCode = ErrorCode::declare(\n    \"yes.f\");\n",
        "const G: &str = \"no.g\";\n",
    );
    assert_eq!(codes_in(source), ["yes.c", "yes.d", "yes.e", "yes.f"]);
}

/// Each code the foundation declares, read in its sources, is in the table of the host: no list
/// forgotten. `link.interrupted`, written by the commands with the envelope of a link broken, is
/// there too in a host without the module `link`, under that one owner.
#[test]
fn the_code_table_holds_every_code_of_the_foundation() {
    let _alone = alone();
    let declared = declared_codes();
    assert!(declared.iter().any(|code| code == "link.interrupted"));
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    let (table, _version) = error_list(host.commands());
    drop(host);
    for code in &declared {
        assert!(
            table.iter().any(|(held, _, _)| held == code),
            "{code} is declared and absent from the table"
        );
    }
    let owners: Vec<_> = table
        .iter()
        .filter(|(code, _, _)| code == "link.interrupted")
        .map(|(_, _, owner)| owner.as_str())
        .collect();
    assert_eq!(owners, ["link"], "one entry, under the owner link");
}

/// The answers of `registry` to `calls`, in their order: those that wait for a boundary
/// answered by a run of `engine`, which `engine.stop`, called last, ends; then the engine stopped.
fn answers_of_a_run(
    mut engine: t3dd_engine::Engine,
    registry: &Registry,
    calls: &[(&str, &str)],
) -> Vec<serde_json::Value> {
    let mut answers: Vec<Option<serde_json::Value>> = Vec::new();
    let mut waiting = Vec::new();
    // One source: each call of it has its own invocation.
    let mut source = interface_person();
    for (rank, (name, args)) in calls.iter().enumerate() {
        match registry.call(&mut source, CallRequest::json(name, args)) {
            CallTicket::Ready(envelope) => answers.push(Some(envelope_json(registry, &envelope))),
            CallTicket::Queued(invocation) => {
                answers.push(None);
                waiting.push((rank, invocation));
            }
        }
    }
    assert!(matches!(
        registry.call(
            &mut source,
            CallRequest::json(EngineStopCommand::NAME, "{}")
        ),
        CallTicket::Queued(_)
    ));
    let run = ran(&mut engine);
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    while let Some(envelope) = registry.take_outbound() {
        if let Some((rank, _)) = waiting
            .iter()
            .find(|(_, invocation)| *invocation == envelope.invocation)
        {
            answers[*rank] = Some(envelope_json(registry, &envelope));
        }
    }
    let _report = engine.stop();
    answers
        .into_iter()
        .zip(calls)
        .map(|(answer, (name, _))| answer.unwrap_or_else(|| panic!("{name} is answered")))
        .collect()
}

/// Setting default (frame.family.budgeted_family.budget_permille): the family of the tests.
pub const BUDGETED_FAMILY_BUDGET: u32 = 40;

/// A module of the tests that declares a family of systems with its budget.
struct Budgeted;

impl ModuleDefinition for Budgeted {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        let name = t3dd_base::NameKey::new("budgeted_family").map_err(|error| {
            EngineError::new(
                t3dd_base::HasErrorCode::code(&error),
                t3dd_base::message!("a key of the tests"),
            )
        })?;
        declared.family(t3dd_frame::family::SystemFamily {
            name,
            cadence: t3dd_frame::family::FamilyCadence::EveryStep,
            default_budget: t3dd_settings::key_default!(BUDGETED.name, BUDGETED_FAMILY_BUDGET),
            passes: None,
        });
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Watcher.prepare(context)
    }
}

/// The module that declares a family, written by hand (`PresentModule::new`).
static BUDGETED: PresentModule = PresentModule {
    name: ModuleName("budgeted"),
    module: &Budgeted,
    ..WATCHER
};

/// The modules of a program of the tests whose module declares a family.
static BUDGETED_LIST: [&PresentModule; 1] = [&BUDGETED];

/// The budget of a family a module declares is the default its module gives, as the registry
/// says it.
#[test]
fn family_budget_default_comes_from_its_module() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent) = started_with(builder(&project, &[]), &BUDGETED_LIST);
    let answers = answers_of_a_run(
        engine,
        &lent,
        &[(
            GetCommand::NAME,
            r#"{"names":["frame.family.budgeted_family.budget_permille"]}"#,
        )],
    );
    let state = &answers[0]["result"]["states"][0];
    assert_eq!(
        state["value"].as_str(),
        Some(BUDGETED_FAMILY_BUDGET.to_string().as_str()),
        "{}",
        answers[0]
    );
}

/// A setting of the foundation written in a host with a conductor takes effect by the one path of
/// the foundation, node S3 putting it in force: the length of a page of `command.list` follows
/// `command.list_limit`.
#[test]
fn core_settings_take_one_path() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent, _declared) = watched(&project, &[]);
    let answers = answers_of_a_run(
        engine,
        &lent,
        &[(
            SetCommand::NAME,
            r#"{"name":"command.list_limit","value":"2"}"#,
        )],
    );
    assert!(
        answers[0]
            .get("error")
            .is_none_or(serde_json::Value::is_null),
        "{}",
        answers[0]
    );
    let page =
        answer(&lent, COMMAND_LIST, "{}").unwrap_or_else(|| panic!("command.list answers at once"));
    assert_eq!(
        page["result"]["commands"].as_array().map(Vec::len),
        Some(2),
        "{page}"
    );
}

/// The generations of the modules, as `module.status` says them: wanted, and in force.
fn generations(registry: &Registry) -> (u64, u64) {
    let [wanted, in_force] = module_counts(registry, ["wanted_generation", "generation_in_force"]);
    (wanted, in_force)
}

/// The counts `fields` of `module.status`, read by one immediate command.
fn module_counts<const N: usize>(registry: &Registry, fields: [&str; N]) -> [u64; N] {
    let status = answer(registry, ModuleStatusCommand::NAME, "{}")
        .unwrap_or_else(|| panic!("module.status answers at once"));
    fields.map(|field| {
        count_of(&status["result"][field])
            .unwrap_or_else(|| panic!("module.status gives {field}: {status}"))
    })
}

/// The units of node S3 that lasted past the share of their lot, and the lots of service past their
/// end that left work of the modules to the next.
fn units_and_lots_late(registry: &Registry) -> [u64; 2] {
    module_counts(registry, ["service_overran", "service_lots_late"])
}

/// The launch installs a module once, the generation 1 in force: one run installs it, and the
/// generation stays the first.
#[test]
fn launch_installs_once_generation_one_is_in_force() {
    let _alone = alone();
    let project = Project::new(None);
    INSTALLED.store(0, Ordering::Relaxed);
    let (engine, lent, _declared) = watched(&project, &[]);
    let _answers = answers_of_a_run(engine, &lent, &[]);
    assert_eq!(INSTALLED.load(Ordering::Relaxed), 1, "installed once");
    assert_eq!(generations(&lent), (1, 1));
}

/// The settings of the module of the tests whose threads may take a time to end, given in
/// microseconds.
#[derive(Clone, Debug, PartialEq, t3dd_settings::Settings, t3dd_reflect::Reflect)]
#[reflect(name = "waiter.settings", version = 1, default)]
#[settings(domain = "waiter", group = none)]
pub struct WaiterSettings {
    /// How long the threads of the module may take to end after its stop, in the wrong unit.
    #[reflect(range(1..=600_000), unit = "us")]
    #[setting(default = 1_000, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, takes_effect = next_boundary)]
    pub wait_us: u32,
}

/// A module of the tests that names a time of the end of its threads not in milliseconds.
struct Waiter;

impl ModuleDefinition for Waiter {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(WaiterSettings::DECL);
        declared.stop_wait("waiter.wait_us");
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Watcher.prepare(context)
    }
}

/// The module that names a time of the end not in milliseconds.
static WAITER: PresentModule = PresentModule {
    name: ModuleName("waiter"),
    module: &Waiter,
    ..WATCHER
};

/// The modules of a program of the tests whose module names a time not in milliseconds.
static WAITER_LIST: [&PresentModule; 1] = [&WAITER];

/// The time of the end of the threads of a module is a setting in milliseconds: one in another
/// unit is refused at the freeze, the module and the setting named.
#[test]
fn a_stop_wait_not_in_milliseconds_is_refused() {
    let _alone = alone();
    let project = Project::new(None);
    let refused = builder(&project, &[])
        .modules(&WAITER_LIST, NO_MODULES, BuildMark(""))
        .start()
        .err()
        .unwrap_or_else(|| panic!("a time of the end not in milliseconds is refused"));
    assert_eq!(refused.code, t3dd_module::codes::STOP_WAIT_UNKNOWN);
    let said = t3dd_engine::error_text(&refused);
    for name in ["waiter", "waiter.wait_us"] {
        assert!(said.contains(name), "{said} names {name}");
    }
}

/// What the run of `engine` gave, once it ended without failing.
fn ran(engine: &mut t3dd_engine::Engine) -> t3dd_engine::ExitReport {
    engine
        .run()
        .unwrap_or_else(|error| panic!("the run ends: {}", t3dd_engine::error_text(&error)))
}

/// Fixed (test): the pause between two requests of the service of a module a test asks until it is
/// done (`run_until_asked`).
const ASK_EVERY: std::time::Duration = std::time::Duration::from_millis(1);

/// Stops the engine of its registry when dropped, unless the module `done` speaks for is done: the
/// thread that asks its service ends the run whatever ends it, a panic included.
struct StopOnDrop {
    commands: Arc<Registry>,
    done: &'static AtomicBool,
}

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        if !self.done.swap(true, Ordering::Relaxed) {
            let _stop = self.commands.call(
                &mut interface_person(),
                CallRequest::json(EngineStopCommand::NAME, "{}"),
            );
        }
    }
}

/// Runs `engine` while a thread asks the service of the module whose requester is kept in
/// `requester`, until the module says it is done in `done`, or the patience of the thread is spent:
/// then the thread stops the engine itself. The run ended as asked, the thread joined, `lent`
/// dropped, then the engine stopped. `done` is raised as this returns or falls, a test that fails
/// included, so that the thread ends.
fn run_until_asked(
    mut engine: t3dd_engine::Engine,
    lent: Arc<Registry>,
    requester: &Mutex<Option<t3dd_module::ServiceRequester>>,
    done: &'static AtomicBool,
) {
    let requester = requester
        .locked()
        .take()
        .unwrap_or_else(|| panic!("the module was prepared"));
    let _done = Lift::releasing(done);
    let commands = Arc::clone(&lent);
    let asker = std::thread::spawn(move || {
        let stopper = StopOnDrop { commands, done };
        let mut patience = Patience::new();
        while !done.load(Ordering::Relaxed) && !patience.spent(&stopper.commands) {
            requester.request();
            std::thread::sleep(ASK_EVERY);
        }
    });
    let run = ran(&mut engine);
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    if asker.join().is_err() {
        panic!("the thread that asks the service ends");
    }
    drop(lent);
    let _report = engine.stop();
}

/// Fixed (test): the share of a step a batch of a service may take, as the tests write it.
const RULED_FRACTION: f64 = 0.5;

/// The services of the module that reads the rules of its world.
static RULED_SERVES: AtomicU32 = AtomicU32::new(0);

/// Whether the module that reads the rules of its world saw the share written: set only then,
/// never when it gives up.
static RULED_SAW: AtomicBool = AtomicBool::new(false);

/// Whether the module that reads the rules of its world is done: it saw the share written, or
/// the thread that asks its service gave up; that thread stops then.
static RULED_DONE: AtomicBool = AtomicBool::new(false);

/// What asks the service of the module that reads the rules of its world.
static RULED_REQUESTER: Mutex<Option<t3dd_module::ServiceRequester>> = Mutex::new(None);

/// Keeps the requester of service of the module being prepared in `slot`, and the registry it
/// shares in `LENT`.
fn keep_requester(
    context: &mut PrepareContext<'_>,
    slot: &Mutex<Option<t3dd_module::ServiceRequester>>,
) {
    *slot.locked() = Some(context.opener().service_requester());
    *LENT.locked() = Some(context.shared_commands());
}

/// A module of the tests that reads, at each service, the share of a step a batch of a service
/// may take in the world of the main track; once it sees the one the test writes, it stops the
/// engine. Its services are not a bound: the share comes once the file of the project is written,
/// on a worker of service, which a machine under load may keep from a core while the main track
/// serves the module thousands of times.
struct Ruled;

/// The module that reads the rules of its world, running.
struct RuledRunning {
    commands: Arc<Registry>,
}

impl ModuleDefinition for Ruled {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        keep_requester(context, &RULED_REQUESTER);
        Ok(Box::new(RuledRunning {
            commands: context.shared_commands(),
        }))
    }
}

impl PreparedModule for RuledRunning {
    t3dd_module::installs_as_is!();
}

impl RunningModule for RuledRunning {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if RULED_DONE.load(Ordering::Relaxed) {
            return;
        }
        RULED_SERVES.fetch_add(1, Ordering::Relaxed);
        if ctx.world.rules().apply_batch_budget_fraction == RULED_FRACTION {
            RULED_SAW.store(true, Ordering::Relaxed);
            RULED_DONE.store(true, Ordering::Relaxed);
            let _stop = self.commands.call(
                &mut interface_person(),
                CallRequest::json(EngineStopCommand::NAME, "{}"),
            );
        }
    }

    t3dd_module::stops_nothing!();
}

/// The module that reads the rules of its world, written by hand (`PresentModule::new`).
static RULED: PresentModule = PresentModule {
    name: ModuleName("ruled"),
    module: &Ruled,
    ..WATCHER
};

/// The modules of a program of the tests whose module reads the rules of its world.
static RULED_LIST: [&PresentModule; 1] = [&RULED];

/// A set `ecs.*` changed at the registry while the engine runs reaches the world of the main
/// track by the dated path of the boundary (step 1c, `World::apply_settings_delta` then
/// `apply_rules`), the only path of the rules of the ECS: the share written in the file of the
/// project by `setting.project.set` is the one the world runs with when node S3 serves a module
/// afterwards. In this phase the main track is the only world of a host.
#[test]
fn ecs_rules_reach_every_world() {
    let _alone = alone();
    let project = Project::new(None);
    RULED_SERVES.store(0, Ordering::Relaxed);
    RULED_SAW.store(false, Ordering::Relaxed);
    RULED_DONE.store(false, Ordering::Relaxed);
    let (engine, lent) = started_with(builder(&project, &[]), &RULED_LIST);
    let _written = lent.call(
        &mut interface_person(),
        CallRequest::json(
            ProjectSetCommand::NAME,
            &format!(r#"{{"name":"ecs.apply.batch_budget_fraction","value":"{RULED_FRACTION}"}}"#),
        ),
    );
    // The service of the module asked until it is done, or the patience of the thread spent:
    // then the thread stops the engine itself, the share never seen.
    run_until_asked(engine, lent, &RULED_REQUESTER, &RULED_DONE);
    assert!(
        RULED_SAW.load(Ordering::Relaxed),
        "the share written reached the world in {} services",
        RULED_SERVES.load(Ordering::Relaxed)
    );
}

/// Fixed (test): how often the driver of a running engine reads its state.
const DRIVER_LOOK: std::time::Duration = std::time::Duration::from_millis(2);

/// Fixed (test): the longest a wait of the driver lasts whatever the engine does, past which it
/// fails: a worker of service that never sleeps again, which no rest of `TEST_WAIT_LIMIT` would
/// ever end. Far past what a machine under load holds the workers of service from their cores.
const DRIVER_HANG: std::time::Duration = std::time::Duration::from_secs(600);

/// How long a wait of the driver has lasted, counted in the time the engine rested: past the
/// bound of a wait of the tests (`TEST_WAIT_LIMIT`) of rest — every worker of service asleep —
/// the driver fails. A wake lost leaves the engine at rest for good: any bound finds it, and this
/// one only decides how long such a failure takes. Never what the test measures.
///
/// The work a call waits for — the writing of a file, a preparation, the pump of the scheduler
/// that tells its topics — runs on the workers of service, at the class `task.service_class`
/// (at least `economy` under the systems of Apple, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): on a
/// machine under load, the system may keep them from a core for tens of seconds, the engine
/// owing nothing meanwhile. The time a worker of service is awake — at work, or woken and waiting
/// for a core — is the machine's; only the time none of them is, the engine with nothing left to
/// do, counts against `TEST_WAIT_LIMIT`.
///
/// Only the workers of service are read: the conductor, the workers of the frame and the
/// timekeeper are not. A timekeeper woken by its due keeps its bit of a sleeper until it gets a
/// core: a dated work it holds back meanwhile counts as rest, and a wait that owes such a work
/// alone may fail after `TEST_WAIT_LIMIT` on a machine under load.
struct Patience {
    /// When the wait began.
    began: std::time::Instant,
    /// When the engine was last looked at.
    looked: std::time::Instant,
    /// Whether the engine rested at the last look.
    rested_at_last_look: bool,
    /// The time the engine rested since the wait began.
    rested: std::time::Duration,
}

impl Patience {
    /// A wait beginning now.
    fn new() -> Self {
        let now = std::time::Instant::now();
        Self {
            began: now,
            looked: now,
            rested_at_last_look: false,
            rested: std::time::Duration::ZERO,
        }
    }

    /// Whether the wait is spent: the engine of `registry` rested `TEST_WAIT_LIMIT` since it began,
    /// or it lasted `DRIVER_HANG`. The time since the last look counts as rest only when the
    /// engine rested at both ends of it.
    fn spent(&mut self, registry: &Registry) -> bool {
        let rests = engine_rests(registry);
        let now = std::time::Instant::now();
        if rests && self.rested_at_last_look {
            self.rested += now.duration_since(self.looked);
        }
        self.rested_at_last_look = rests;
        self.looked = now;
        self.rested > TEST_WAIT_LIMIT || now.duration_since(self.began) > DRIVER_HANG
    }

    /// What a spent wait says of itself.
    fn said(&self) -> String {
        format!(
            "{:?} of the engine at rest, {:?} in all",
            self.rested,
            self.looked.duration_since(self.began)
        )
    }
}

/// Whether the engine of `registry` rests: of the workers of service alive, as `task.worker.list`
/// lists them, none at work or searching beyond those the test holds (`HELD_BY_THE_TEST`); or its
/// scheduler stopping or gone, which the list refuses (`task.stopping`, or `command.unavailable`
/// for a host that published none). A worker gone or leaving is not counted. Any other answer
/// fails the test: a wait that could not read the rest would fall back on the clock unseen.
fn engine_rests(registry: &Registry) -> bool {
    let held = usize::try_from(HELD_BY_THE_TEST.load(Ordering::Acquire)).unwrap_or(usize::MAX);
    workers_awake(registry, &mut interface_person(), "service")
        .unwrap_or_else(|said| panic!("{said}"))
        <= held
}

/// Waits until `holds` says true of `registry`, its patience spent at most (`Patience`); `what`
/// names it.
fn wait_until(
    registry: &Registry,
    what: &str,
    holds: impl FnMut(&Registry) -> bool,
) -> Result<(), String> {
    wait_within(registry, what, &mut Patience::new(), holds)
}

/// `wait_until`, its patience `patience`, shared with the waits before and after it: a driver
/// that chains waits fails within one bound for them all.
fn wait_within(
    registry: &Registry,
    what: &str,
    patience: &mut Patience,
    mut holds: impl FnMut(&Registry) -> bool,
) -> Result<(), String> {
    while !holds(registry) {
        if patience.spent(registry) {
            return Err(format!("{what}: not within {}", patience.said()));
        }
        std::thread::sleep(DRIVER_LOOK);
    }
    Ok(())
}

/// Runs `engine` while `drive` works on `lent` from a thread of its own; `engine.stop` asked once
/// `drive` returned, a driver that panics included, so that the run ends whatever it found; the
/// registry a later preparation of a module of the tests was lent let go. What `drive` found,
/// the report of the run, and the engine, to be stopped.
fn run_driven<T: Send + 'static>(
    mut engine: t3dd_engine::Engine,
    lent: Arc<Registry>,
    drive: impl FnOnce(&Registry) -> Result<T, String> + Send + 'static,
) -> (
    Result<T, String>,
    t3dd_engine::ExitReport,
    t3dd_engine::Engine,
) {
    let driver = std::thread::spawn(move || {
        let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drive(&lent)))
            .unwrap_or_else(|_| Err(String::from("the driver failed")));
        let _stop = lent.call(
            &mut interface_person(),
            CallRequest::json(EngineStopCommand::NAME, "{}"),
        );
        found
    });
    let run = ran(&mut engine);
    let found = driver.join().unwrap_or_else(|_| panic!("the driver ends"));
    drop(LENT.locked().take());
    (found, run, engine)
}

/// `run_driven`, the run asked to end by `engine.stop`, then the engine stopped: what `drive`
/// found.
fn driven<T: Send + 'static>(
    engine: t3dd_engine::Engine,
    lent: Arc<Registry>,
    drive: impl FnOnce(&Registry) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (found, run, engine) = run_driven(engine, lent, drive);
    let _report = engine.stop();
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    found
}

/// Whether the main track of the engine of `registry` sleeps, as `frame.status` says it.
fn main_track_asleep(registry: &Registry) -> bool {
    main_asleep(registry, &mut interface_person())
}

/// Calls `name` with `args` on `registry`, its main track asleep first: the call is taken.
fn call_asleep(registry: &Registry, name: &str, args: &str) -> Result<(), String> {
    asked_asleep(registry, name, args).map(drop)
}

/// `call_asleep`, the invocation of the call taken given back.
fn asked_asleep(
    registry: &Registry,
    name: &str,
    args: &str,
) -> Result<t3dd_command::InvocationId, String> {
    wait_until(registry, "the main track falls asleep", main_track_asleep)?;
    asked(registry, name, args)
}

/// Calls `name` with `args` on `registry` as a person: the invocation of the call taken. A
/// command whose end is an event (`module.enable`, `module.disable`) answers `pending` at once,
/// nobody waiting: its end is read by the command that answer names (`ended_by_outcome`).
fn asked(
    registry: &Registry,
    name: &str,
    args: &str,
) -> Result<t3dd_command::InvocationId, String> {
    match registry.call(&mut interface_person(), CallRequest::json(name, args)) {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(envelope)
            if envelope.status == t3dd_command::Status::Pending
                && envelope.after_pending.is_some() =>
        {
            Ok(envelope.invocation)
        }
        CallTicket::Ready(envelope) => Err(format!(
            "{name} answered at once: {}",
            envelope_json(registry, &envelope)
        )),
    }
}

/// For a command `name` whose end is an event, whether the call `invocation` has its end, read
/// by the command its `pending` names: `Some(Ok(true))` once done or `unchanged`, an error for
/// any other end; `None` for a command without such an end, answered by the outbound queue.
fn ended_by_outcome(
    registry: &Registry,
    name: &str,
    invocation: t3dd_command::InvocationId,
) -> Option<Result<bool, String>> {
    let reader = registry
        .decls()
        .find(|decl| decl.name == name)
        .and_then(|decl| decl.ending)?
        .after_pending;
    let args = format!(r#"{{"invocation":"{}"}}"#, invocation.number());
    let outcome = answer(registry, reader, &args).unwrap_or_default();
    Some(match outcome["result"]["status"].as_str() {
        Some("done" | "unchanged") => Ok(true),
        Some("not_applied" | "waiting") => Ok(false),
        _ => Err(format!("{name}: {outcome}")),
    })
}

/// `call_asleep`, then its final answer taken from the outbound queue, done, its patience spent
/// at most (`Patience`): what a driver that writes in a loop calls. The answers it would leave
/// there fill the queue, then the table of node S2 behind it, which then begins nothing more —
/// `engine.stop` included — until one is taken. This program has no endpoint to take them: the
/// envelopes of the calls of other drivers met meanwhile are dropped.
fn written_asleep(registry: &Registry, name: &str, args: &str) -> Result<(), String> {
    let invocation = asked_asleep(registry, name, args)?;
    answered(registry, name, invocation)
}

/// The final answer of the call `invocation` of `name` taken from the outbound queue, done, its
/// patience spent at most (`Patience`); the envelopes of other calls met meanwhile dropped.
fn answered(
    registry: &Registry,
    name: &str,
    invocation: t3dd_command::InvocationId,
) -> Result<(), String> {
    answered_at(registry, name, invocation).map(drop)
}

/// `answered`, and the step of the main track the call was applied in: a lot, in a host
/// without a track.
fn answered_at(
    registry: &Registry,
    name: &str,
    invocation: t3dd_command::InvocationId,
) -> Result<Option<t3dd_base::TickIndex>, String> {
    answered_within(registry, name, invocation, &mut Patience::new())
}

/// `answered_at`, its patience `patience`, shared with the waits before and after it.
fn answered_within(
    registry: &Registry,
    name: &str,
    invocation: t3dd_command::InvocationId,
    patience: &mut Patience,
) -> Result<Option<t3dd_base::TickIndex>, String> {
    let mut answers = KeptAnswers::default();
    loop {
        if let Some(envelope) = answers.take_final(registry, invocation) {
            if envelope.status != t3dd_command::Status::Done {
                return Err(format!("{name}: {}", envelope_json(registry, &envelope)));
            }
            return Ok(envelope.applied_at_tick);
        }
        if ended_by_outcome(registry, name, invocation).transpose()? == Some(true) {
            return Ok(None);
        }
        if patience.spent(registry) {
            return Err(format!("{name}: not answered within {}", patience.said()));
        }
        std::thread::sleep(DRIVER_LOOK);
    }
}

/// Switches the module `module` of the tests off then on again, its main track asleep before
/// each switch: it is installed again, each switch woken by what the test names;
/// `while_preparing` runs once the switch on is decided, the preparation posted.
fn switched_off_then_on(
    registry: &Registry,
    module: &str,
    while_preparing: impl FnOnce(&Registry) -> Result<(), String>,
) -> Result<(), String> {
    let (_, first) = generations(registry);
    call_asleep(
        registry,
        ModuleDisableCommand::NAME,
        &format!(r#"{{"name":"{module}","cascade":false}}"#),
    )?;
    wait_until(registry, "the module is switched off", |registry| {
        generations(registry).1 > first
    })?;
    let installed = INSTALLED.load(Ordering::Relaxed);
    let (_, off) = generations(registry);
    call_asleep(
        registry,
        ModuleEnableCommand::NAME,
        &format!(r#"{{"name":"{module}"}}"#),
    )?;
    wait_until(registry, "the switch on is decided", |registry| {
        generations(registry).0 > off
    })?;
    while_preparing(registry)?;
    wait_until(registry, "the module is installed again", |_| {
        INSTALLED.load(Ordering::Relaxed) > installed
    })
    .map_err(|said| {
        format!(
            "{said}: the last slow preparation began at {} ns and ended at {} ns; {} {}",
            SLOW_BEGAN.load(Ordering::Relaxed),
            SLOW_ENDED.load(Ordering::Relaxed),
            answer(registry, ModuleStatusCommand::NAME, "{}").unwrap_or_default(),
            answer(registry, FrameStatusCommand::NAME, "{}").unwrap_or_default()["result"]
        )
    })
}

/// A module switched on while the main track sleeps wakes it: the request deposited by
/// `module.enable` raises the word of work of the host and wakes the conductor, so that node S3
/// decides the switch and installs the module without any other wake
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A13.92 (f),
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
/// The other wakes are put out (`QUIET`): a deposit that wakes nobody
/// leaves the switch undecided.
#[test]
fn a_module_switched_on_wakes_a_sleeping_track() {
    let _alone = alone();
    let project = Project::new(Some(QUIET_PROJECT));
    let (engine, lent, _) = watched(&project, &QUIET);
    driven(engine, lent, |lent| {
        switched_off_then_on(lent, "watcher", |_| Ok(()))
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// Whether the preparation of the slow module waits for the test before it ends: armed by the
/// test once the engine started, lowered once the main track sleeps during the preparation.
static SLOW_HELD: AtomicBool = AtomicBool::new(false);

/// Whether the preparation of the slow module began since the test armed it.
static SLOW_PREPARING: AtomicBool = AtomicBool::new(false);

/// The workers of service the test itself holds at work: a preparation of the slow module held.
/// The engine owes nothing while the test holds them: they count as asleep (`engine_rests`).
static HELD_BY_THE_TEST: AtomicU32 = AtomicU32::new(0);

/// A module of the tests whose preparation, once the test holds it, ends only when the test
/// lets it go, or past `DRIVER_HANG`.
struct Slow;

impl ModuleDefinition for Slow {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        // The instants of the start and of the end of the preparation, on its clock: what a
        // failure says (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
        let clock = context.clock();
        SLOW_BEGAN.store(clock.now().0, Ordering::Relaxed);
        SLOW_PREPARING.store(true, Ordering::Release);
        HELD_BY_THE_TEST.fetch_add(1, Ordering::AcqRel);
        let _let_go = t3dd_base::test_support::until_within(DRIVER_HANG, DRIVER_LOOK, &mut || {
            !SLOW_HELD.load(Ordering::Acquire)
        });
        HELD_BY_THE_TEST.fetch_sub(1, Ordering::AcqRel);
        let prepared = Watcher.prepare(context);
        SLOW_ENDED.store(clock.now().0, Ordering::Relaxed);
        prepared
    }
}

/// The instant the last preparation of the slow module began, on its clock.
static SLOW_BEGAN: AtomicU64 = AtomicU64::new(0);

/// The instant it ended.
static SLOW_ENDED: AtomicU64 = AtomicU64::new(0);

/// The module whose preparation is slow, written by hand (`PresentModule::new`).
static SLOW: PresentModule = PresentModule {
    name: ModuleName("slow"),
    module: &Slow,
    ..WATCHER
};

/// The modules of a program of the tests whose module prepares slowly.
static SLOW_LIST: [&PresentModule; 1] = [&SLOW];

/// The end of a preparation wakes a sleeping track: the outcome of the preparation of a module
/// switched on, which ends while the conductor sleeps, wakes it through the board of the host, so
/// that the module is installed without any other wake (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). The
/// other wakes are put out (`QUIET`), and the preparation ends only once the main track sleeps:
/// an outcome that wakes nobody leaves the module uninstalled.
#[test]
fn a_preparation_ending_wakes_a_sleeping_track() {
    let _alone = alone();
    let project = Project::new(Some(QUIET_PROJECT));
    let (engine, lent) = started_with(builder(&project, &QUIET), &SLOW_LIST);
    SLOW_PREPARING.store(false, Ordering::Release);
    // Lowered as the guard falls, a driver that fails included: no preparation of the slow
    // module outlives the driver that holds it.
    let slow_held = Lift::holding(&SLOW_HELD);
    let found = driven(engine, lent, move |lent| {
        switched_off_then_on(lent, "slow", move |lent| {
            wait_until(lent, "the preparation begins", |_| {
                SLOW_PREPARING.load(Ordering::Acquire)
            })?;
            wait_until(
                lent,
                "the main track falls asleep during the preparation",
                main_track_asleep,
            )?;
            drop(slow_held);
            Ok(())
        })
    });
    found.unwrap_or_else(|said| panic!("{said}"));
}

/// Fixed (test): the rest after each call, whose waits are counted apart (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
const IDLE_REST: std::time::Duration = std::time::Duration::from_millis(300);

/// Fixed (test): how long the waits of the conductor stay the same for it to be at rest
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
const IDLE_QUIET: std::time::Duration = std::time::Duration::from_millis(60);

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the waits of a `setting.project.set` of a key that
/// takes effect at the next launch only, no version sent.
const SET_WITHOUT_VERSION_WAITS_MOST: u64 = 5;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the same for a key changed in play, a version sent.
const SET_WITH_VERSION_WAITS_MOST: u64 = 6;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
/// A31.1): the waits up to the hour of a step, on top of the bound, of a call that sends a
/// version. The version wakes the main track for the last step due; when it played that step
/// already, as when the call is applied within one step, it waits for the hour of the next.
const NEXT_STEP_WAITS_MOST: u64 = 1;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): `module.disable` of a module that forms no
/// graph: W1 the sleep at rest ended by the call, W2 the sleep during the lot of steps that takes
/// it, W3 the sleep during the lot of service that stops the module.
const DISABLE_WITHOUT_GRAPHS_WAITS_MOST: u64 = 3;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): `module.enable` of a module that forms no
/// graph: W1 to W3, W4 the sleep to the end of the preparation, W5 the sleep during the lot that
/// installs.
const ENABLE_WITHOUT_GRAPHS_WAITS_MOST: u64 = 5;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): `module.disable` of a module that forms the
/// graphs: W1 to W3, W4 the sleep to the compilation ended, W5 the lot that carries the graphs.
const DISABLE_WITH_GRAPHS_WAITS_MOST: u64 = 5;

/// Fixed (test): the lots of `module.disable` of a module that forms the graphs that a lot past its
/// end may split: the one that stops the module, whose recipe then waits for the next lot. The
/// other lots of a switch hold one unit.
const DISABLE_SPLITS_MOST: u64 = 1;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): `module.enable` of a module that forms the
/// graphs: W1 to W3, the end of the preparation, the lot that takes its outcome, the
/// compilation ended, the lot that carries the graphs, the lot that installs.
const ENABLE_WITH_GRAPHS_WAITS_MOST: u64 = 8;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the waits of a rest of `IDLE_REST` after a
/// call: the sleep taken again after the drain of the journal, and after the reading of the
/// pressure when its timer falls in the rest.
const REST_WAITS_MOST: u64 = 2;

/// The speed probe off, with it the measure of the ratio of the levels: their facts come back
/// by the pump of the scheduler whenever the probe or the measure ends, and wake the conductor
/// for a lot of facts no test asked (`QUIET`, and the rests that keep their own sources on).
const PROBE_OFF: &str = "--set=task.throttle.probe=off";

/// The project of the tests that count waits, beside `QUIET`: the share of node S3 the whole
/// nominal step, so that a suspended thread rarely splits a lot. The file holds it, for no
/// argument may give the share of the lot of service.
const QUIET_PROJECT: &str = "format = \"t3dd.settings.v1\"\n[values]\n\"frame.service.budget_fraction\" = 1\n\"module.install_budget_fraction\" = 1.0\n";

/// The settings of the tests that count waits, which put out the wakes that do not come from a call
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// the reading of the pressure not armed; each channel the host, the
/// conductor, the scheduler, the host of the modules and the settings write, named, at the level
/// `warning`, so that no record written at rest wakes the loop; the host of the modules at the
/// level `error`, since it warns of a unit past its share (`module.service_overran`), which the
/// system makes long when it suspends the thread: these tests then see no other warning of that
/// channel either; and the speed probe off, with it the measure of the ratio of the levels: their
/// facts (`cpu.throttled`, `cpu.level_ratio`) come back by the pump of the scheduler whenever the
/// probe or the measure ends — on a loaded machine, seconds after the start, inside the window of a
/// call —, and wake the conductor for a lot of facts the call never asked.
const QUIET: [&str; 9] = [
    "--set=memory.pressure.poll_interval_ms=0",
    PROBE_OFF,
    "--set=journal.level.engine=warning",
    "--set=journal.level.frame=warning",
    "--set=journal.level.module=error",
    "--set=journal.level.task=warning",
    "--set=journal.level.setting=warning",
    "--set=journal.level.command=warning",
    "--set=journal.level.ecs=warning",
];

/// Where the journal stands at the opening of a window or a rest: its newest number and the
/// instant, on its clock.
fn journal_mark() -> (u64, t3dd_base::Nanos) {
    (
        t3dd_journal::newest_sequence(),
        t3dd_journal::shared_clock().now(),
    )
}

/// Fails when the journal holds a record written since `mark`, naming each: `what` names the
/// window or the rest. The records not drained yet are drained first.
fn nothing_written((after, since): (u64, t3dd_base::Nanos), what: &str) -> Result<(), String> {
    t3dd_journal::test_support::drain_until_idle();
    let written = t3dd_journal::test_support::lines_since(after, since);
    if written.is_empty() {
        return Ok(());
    }
    Err(format!("{what} wrote to the journal: {written:?}"))
}

/// What the conductor of `registry` says of itself (`loop_look`); `None` before its first cycle.
fn look(registry: &Registry) -> Result<Option<LoopLook>, String> {
    loop_look(registry, &mut interface_person())
}

/// The waits the conductor of `registry` ended, and its lots of service that did nothing, as
/// `frame.status` says them. An error before its first cycle.
fn ran_counts(registry: &Registry) -> Result<(u64, u64), String> {
    let look = ran_look(registry)?;
    Ok((
        look.waits(),
        look.conductor.tallies.events.service_lots_idle,
    ))
}

/// The waits of the conductor that ended at the hour of a step of its main track, counted from
/// one look at the loop to the next.
struct StepHours {
    seen: LoopLook,
    reached: u64,
}

impl StepHours {
    /// None reached yet, the loop of `registry` looked at a first time.
    fn new(registry: &Registry) -> Result<Self, String> {
        Ok(Self {
            seen: ran_look(registry)?,
            reached: 0,
        })
    }

    /// Looks at the loop of `registry` again. A wait that ended at its deadline since the look
    /// before counts when the step due at that look has come, and when the deadline that look
    /// showed, if it has come too, was the hour of that step. When that look showed none, the
    /// wait it saw was not up to a step: another must have ended since. Only another deadline
    /// whose wait began and ended between two looks may count as an hour.
    fn follow(&mut self, registry: &Registry) -> Result<(), String> {
        let look = ran_look(registry)?;
        let (before, now) = (&self.seen.conductor.cycle, &look.conductor.cycle);
        if now.tally.wakes_at_deadline > before.tally.wakes_at_deadline {
            let come = |at: &u64| *at <= now.now_ns;
            let hour = self.seen.step_due_ns.filter(come);
            let of_a_step = match before.deadline_ns.filter(come) {
                None => hour.is_some() && look.waits() - self.seen.waits() > 1,
                shown => shown == hour,
            };
            if of_a_step {
                self.reached += 1;
            }
        }
        self.seen = look;
        Ok(())
    }
}

/// What `look` says once the loop ran a cycle (`ran_loop_look`).
fn ran_look(registry: &Registry) -> Result<LoopLook, String> {
    ran_loop_look(registry, &mut interface_person())
}

/// The waits of the conductor of `registry` once it rests: its main track asleep, the count of
/// its waits ended the same for `IDLE_QUIET`.
fn at_rest(registry: &Registry) -> Result<u64, String> {
    rest_of(registry, false, || Ok(()))
}

/// `at_rest`, with nothing left in flight for the same `IDLE_QUIET` (`RestWait::full`): a window
/// opened at this rest owes the engine no lot but the ones it causes.
fn at_full_rest(registry: &Registry) -> Result<u64, String> {
    rest_of(registry, true, || Ok(()))
}

/// The waits of the conductor of `registry` once it rests, fully when `full`
/// (`t3dd_engine::test_support::at_rest`), its patience spent at most (`Patience`); `each` runs
/// after each look but the last, and its error ends the wait.
fn rest_of(
    registry: &Registry,
    full: bool,
    mut each: impl FnMut() -> Result<(), String>,
) -> Result<u64, String> {
    let mut patience = Patience::new();
    t3dd_engine::test_support::at_rest(
        registry,
        &mut interface_person(),
        RestWait {
            count: RestCount::Waits,
            full,
            quiet: IDLE_QUIET,
            look: DRIVER_LOOK,
            spent: &mut || {
                each()
                    .err()
                    .or_else(|| patience.spent(registry).then(|| patience.said()))
            },
        },
    )
}

/// The state of the module `module` as `module.list` says it.
fn module_state(registry: &Registry, module: &str) -> String {
    answer(registry, ModuleListCommand::NAME, "{}")
        .and_then(|list| {
            list["result"]["modules"].as_array().and_then(|modules| {
                modules
                    .iter()
                    .find(|entry| entry["name"] == module)
                    .and_then(|entry| entry["state"].as_str().map(str::to_owned))
            })
        })
        .unwrap_or_default()
}

/// What a call of the tests waits for besides its final answer: nothing, the module on at the
/// generation wanted, or the module off at the generation wanted (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`),
/// read by immediate commands, which cost the conductor no wait.
#[derive(Clone, Copy)]
enum Effect {
    Answer,
    On(&'static str),
    Off(&'static str),
}

impl Effect {
    fn seen(self, registry: &Registry) -> bool {
        let (wanted, in_force) = generations(registry);
        match self {
            Self::Answer => true,
            Self::On(module) => wanted == in_force && module_state(registry, module) == "on",
            Self::Off(module) => wanted == in_force && module_state(registry, module) == "off",
        }
    }
}

/// What a counted call cost the conductor.
#[derive(Debug)]
struct CallCost {
    /// The command called.
    name: &'static str,
    /// The waits from the rest before the call to the first rest after its answer and its effect.
    waits: u64,
    /// Those of `waits` that ended at the hour of a step (`StepHours`).
    at_hour: u64,
    /// The units of node S3 past the share of their lot meanwhile, and the lots that left work past
    /// their end (`units_and_lots_late`).
    overran: u64,
    late: u64,
    /// The waits of the rest of `IDLE_REST` that follows.
    rest: u64,
}

/// Calls `name` with `args` and waits for its final answer, done, and its effect, then for a rest
/// of `IDLE_REST`: what it cost; when `quiet`, nothing written to the journal during either.
fn waits_of_a_call(
    registry: &Registry,
    (name, args, effect): (&'static str, &str, Effect),
    quiet: bool,
) -> Result<CallCost, String> {
    let before = at_rest(registry)?;
    let [overran_before, late_before] = units_and_lots_late(registry);
    let mut hours = StepHours::new(registry)?;
    let opened = journal_mark();
    let invocation = asked(registry, name, args)?;
    let mut patience = Patience::new();
    let mut answered = false;
    let mut answers = KeptAnswers::default();
    while !(answered && effect.seen(registry)) {
        // Once answered, its answer is not looked for again; its end read by its outcome is,
        // at each round, as an end other than done fails the call.
        if !answered && let Some(envelope) = answers.take_final(registry, invocation) {
            if envelope.status != t3dd_command::Status::Done {
                return Err(format!("{name}: {}", envelope_json(registry, &envelope)));
            }
            answered = true;
        }
        answered |= ended_by_outcome(registry, name, invocation).transpose()? == Some(true);
        if patience.spent(registry) {
            return Err(format!(
                "{name}: no answer or no effect within {}",
                patience.said()
            ));
        }
        hours.follow(registry)?;
        std::thread::sleep(DRIVER_LOOK);
    }
    let after = rest_of(registry, false, || hours.follow(registry))?;
    if quiet {
        nothing_written(opened, name)?;
    }
    let rest_opened = journal_mark();
    std::thread::sleep(IDLE_REST);
    let (rested, _) = ran_counts(registry)?;
    if quiet {
        nothing_written(rest_opened, "the rest")?;
    }
    let [overran, late] = units_and_lots_late(registry);
    Ok(CallCost {
        name,
        waits: after - before,
        at_hour: hours.reached,
        overran: overran - overran_before,
        late: late - late_before,
        rest: rested - after,
    })
}

/// What a run of counted calls measured: the cost of each call, and the lots of service that did
/// nothing.
type CallCosts = (Vec<CallCost>, u64);

/// Plays `calls` on the engine `engine`, whose commands are `lent`, each waited for to its final
/// answer and its effect and followed by a rest: what they cost; the engine stopped once played.
fn run_counted(
    engine: t3dd_engine::Engine,
    lent: Arc<Registry>,
    calls: Vec<(&'static str, &'static str, Effect)>,
    quiet: bool,
) -> Result<CallCosts, String> {
    driven(engine, lent, move |lent| {
        // What the start leaves to the workers of service, the calibration of the stopwatch
        // first, holds a worker longer than `IDLE_QUIET` without a wake: a call made meanwhile
        // waits for that worker, which splits its path in more waits than its own.
        at_full_rest(lent)?;
        let mut counted = Vec::new();
        for call in calls {
            counted.push(waits_of_a_call(lent, call, quiet)?);
        }
        let (_, idle) = ran_counts(lent)?;
        Ok((counted, idle))
    })
}

/// Asserts each call within its bound: its waits at most; how many waits ended at the hour of a
/// step it may have on top; and how many lots it may have split on top, whose rest waits for the
/// next lot — never more than the engine counted past their end, so that a call without one has no
/// wait on top, a lot cut before its end by mistake included. A lot is past its end by a unit too
/// long, or by a thread suspended between its start and node S3, which no unit shows (request 215).
/// Each rest within `REST_WAITS_MOST`; and no lot of service for nothing.
fn within_bounds(costs: &CallCosts, bounds: &[(u64, u64, u64)]) {
    for (cost, &(most, hours_most, splits_most)) in costs.0.iter().zip(bounds) {
        let &CallCost {
            name,
            waits,
            at_hour,
            overran,
            late,
            rest,
        } = cost;
        let on_top = at_hour.min(hours_most) + late.min(splits_most);
        assert!(
            waits <= most + on_top,
            "{name}: {waits} waits, {at_hour} of them to the hour of a step, {late} lots split past \
             their end, {overran} units past their share, at most {most}, {hours_most} to the hour \
             of a step and {splits_most} for a lot split: {costs:?}"
        );
        assert!(
            rest <= REST_WAITS_MOST,
            "the rest after {name}: {rest} waits, at most {REST_WAITS_MOST}: {costs:?}"
        );
    }
    assert_eq!(costs.1, 0, "lots of service for nothing: {costs:?}");
}

/// The calls of the test (e), on the module `module`.
fn calls_of(
    module: &'static str,
    on: &'static str,
    off: &'static str,
) -> Vec<(&'static str, &'static str, Effect)> {
    vec![
        (
            ProjectSetCommand::NAME,
            r#"{"name":"journal.history_records","value":"2048"}"#,
            Effect::Answer,
        ),
        (
            ProjectSetCommand::NAME,
            r#"{"name":"ecs.apply.batch_budget_fraction","value":"0.25"}"#,
            Effect::Answer,
        ),
        (ModuleDisableCommand::NAME, off, Effect::Off(module)),
        (ModuleEnableCommand::NAME, on, Effect::On(module)),
    ]
}

/// A call that waits for a background work, a module or a version costs the conductor the waits
/// of its path, each named, and no lot of service for nothing: a host with a conductor, its main
/// track asleep, the wakes that do not come from a call put out, plays a `setting.project.set`
/// of a key that takes effect at the next launch, one of a key changed in play, a
/// `module.disable` and a `module.enable` of the module of the tests, which forms no graph, each
/// waited for to its final answer and its effect, with a rest of `IDLE_REST` after each
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` to (c)).
#[test]
fn a_waiting_call_costs_no_idle_lot() {
    let _alone = alone();
    let project = Project::new(Some(QUIET_PROJECT));
    let (engine, lent, _) = watched(&project, &QUIET);
    let calls = calls_of(
        "watcher",
        r#"{"name":"watcher"}"#,
        r#"{"name":"watcher","cascade":false}"#,
    );
    let costs = run_counted(engine, lent, calls, true).unwrap_or_else(|said| panic!("{said}"));
    within_bounds(
        &costs,
        &[
            (SET_WITHOUT_VERSION_WAITS_MOST, 0, 0),
            (SET_WITH_VERSION_WAITS_MOST, NEXT_STEP_WAITS_MOST, 0),
            (DISABLE_WITHOUT_GRAPHS_WAITS_MOST, 0, 0),
            (ENABLE_WITHOUT_GRAPHS_WAITS_MOST, 0, 0),
        ],
    );
}

/// A count of `answer`'s JSON: a count of 64 bits is written as a text, a smaller one as a
/// number.
fn count_of(value: &serde_json::Value) -> Option<u64> {
    value
        .as_str()
        .and_then(|text| text.parse().ok())
        .or_else(|| value.as_u64())
}

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the gap the module of the tests asks between
/// the end of a service and the next.
const TICK_EVERY: std::time::Duration = std::time::Duration::from_millis(20);

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the services of the module that
/// ticks the test counts in one rest.
const TICK_SERVICES: u32 = 20;

/// What the module that ticks noted: its services, from the moment the test asks.
static TICKS: AtomicU32 = AtomicU32::new(0);

/// The instant the last service of the module that ticks ended, in nanoseconds on its clock:
/// written before `TICKS` counts the service.
static TICK_SERVED_AT: AtomicU64 = AtomicU64::new(0);

/// The requester of the service of the module that ticks.
static TICK_REQUESTER: Mutex<Option<t3dd_module::ServiceRequester>> = Mutex::new(None);

/// A module of the tests without a system that gives, at the end of each service, a due
/// `TICK_EVERY` later.
struct Ticking;

/// The module that ticks, running: its clock, and the due it gave last.
struct TickingRunning {
    clock: t3dd_base::MonotonicClock,
    due: Option<t3dd_base::Nanos>,
}

impl ModuleDefinition for Ticking {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        keep_requester(context, &TICK_REQUESTER);
        Ok(Box::new(TickingRunning {
            clock: context.clock(),
            due: None,
        }))
    }
}

impl PreparedModule for TickingRunning {
    t3dd_module::installs_as_is!();
}

impl RunningModule for TickingRunning {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        let every = t3dd_base::NanoDuration::from_duration(TICK_EVERY);
        let served = self.clock.now();
        self.due = Some(served.saturating_add(every));
        TICK_SERVED_AT.store(served.0, Ordering::Relaxed);
        TICKS.fetch_add(1, Ordering::Release);
    }

    fn service_due(&self) -> Option<t3dd_base::Nanos> {
        self.due
    }

    t3dd_module::stops_nothing!();
}

/// The module that ticks, written by hand (`PresentModule::new`).
static TICKING: PresentModule = PresentModule {
    name: ModuleName("ticking"),
    module: &Ticking,
    ..WATCHER
};

/// The modules of a program of the tests whose module ticks.
static TICKING_LIST: [&PresentModule; 1] = [&TICKING];

/// Every due at rest is served, and costs what it must (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the
/// main track asleep, the module that ticks asks a service `TICK_EVERY` after the end of each. Its
/// next `TICK_SERVICES` services come, none before its due, each costing the conductor at most two
/// waits, and no lot of service for nothing; the rest opens and closes on a service wholly
/// counted (`counts_after_a_service`). The other wakes are put out (`QUIET`): a due the wait
/// misses is served by nothing else, and the services stop. A clock of the wait ahead of the
/// host's makes the loop spin (the waits); a clock of the host ahead, the services too many.
///
/// No bound is on how late a service comes: that is the time the system takes to wake a thread,
/// never a rule of the engine. That the loop sleeps to the due exactly and serves it at the first
/// cycle there is proven in simulated time (`a_due_at_rest_is_served_at_its_instant`), and the
/// clocks of a host by `every_clock_of_the_host_reads_one_origin`; the lateness of the wakes is measured
/// (`bench/prep-frame-attente`).
#[test]
fn every_due_at_rest_is_served() {
    let _alone = alone();
    let project = Project::new(Some(QUIET_PROJECT));
    let (engine, lent) = started_with(builder(&project, &QUIET), &TICKING_LIST);
    driven(engine, lent, |lent| {
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        // Taken, so that no static keeps the board of the engine once it stopped.
        if let Some(requester) = TICK_REQUESTER.locked().take() {
            requester.request();
        }
        wait_until(lent, "the module is served", |_| {
            TICKS.load(Ordering::Relaxed) > 1
        })?;
        // Read before the rest opens and after it closes: never less than the rest lasted.
        let began = std::time::Instant::now();
        let ((opened, idle_before, _), first) = counts_after_a_service(lent)?;
        wait_until(lent, "every due is served", |_| {
            TICKS.load(Ordering::Relaxed) - first >= TICK_SERVICES
        })
        .map_err(|said| {
            let came = TICKS.load(Ordering::Relaxed) - first;
            format!("{said}: {came} of the {TICK_SERVICES} services came")
        })?;
        let ((closed, idle_after, asleep), last) = counts_after_a_service(lent)?;
        let lasted = began.elapsed();
        let services = u64::from(last - first);
        let waits = closed - opened;
        let idle = idle_after - idle_before;
        let broken = if !asleep {
            "the main track is awake"
        } else if u128::from(services) > lasted.as_nanos() / TICK_EVERY.as_nanos() + 1 {
            "too many services"
        } else if waits > 2 * services + 2 {
            "too many waits"
        } else if idle != 0 {
            "lots of service for nothing"
        } else {
            return Ok(());
        };
        Err(format!(
            "{broken}: {services} services in {lasted:?}, {waits} waits, {idle} idle lots"
        ))
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// The counts of the loop of `registry` (as `ran_counts` reads them), whether its main track
/// sleeps, and the services of the module that ticks, read together at a moment when the last
/// of these services is wholly in the counts: no service between the two reads of `TICKS`, and
/// the state of the loop published by a cycle that began after that service ended, with no lot
/// out — the cycle at the return of its lot, or a later one. So each service the counts hold is
/// counted with its waits, the sleep until its due and the sleep of its lot, both ended before
/// that cycle; and the sleep in
/// progress, toward the next due, is in neither. The conductor publishes its state at the end of
/// its cycle, after it launched its lots: a service read before that publication would leave the
/// sleep until its due in the window, and the service out of it — on a loaded machine, a wait
/// too many for the bound (seen once in 792 runs of the test under load).
fn counts_after_a_service(registry: &Registry) -> Result<((u64, u64, bool), u32), String> {
    let mut patience = Patience::new();
    loop {
        let ticks = TICKS.load(Ordering::Acquire);
        let served_at = TICK_SERVED_AT.load(Ordering::Relaxed);
        let look = look(registry)?;
        if let Some(look) = &look
            && look.conductor.cycle.now_ns > served_at
            && look.in_flight() == 0
            && TICKS.load(Ordering::Acquire) == ticks
        {
            let idle = look.conductor.tallies.events.service_lots_idle;
            return Ok(((look.waits(), idle, look.asleep), ticks));
        }
        if patience.spent(registry) {
            return Err(format!(
                "the loop never shows a service wholly: {look:?}, {}",
                patience.said()
            ));
        }
        std::thread::sleep(DRIVER_LOOK);
    }
}

/// Reads `first`, then `second`, then `first` again: whether `second` falls between the two
/// reads of `first`, the clocks of one origin.
fn one_origin(first: t3dd_base::MonotonicClock, second: t3dd_base::MonotonicClock) -> bool {
    let before = first.now();
    let read = second.now();
    let after = first.now();
    before <= read && read <= after
}

/// Every clock of a host reads one origin (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// two engines started one after the other in the process of the tests; for each,
/// the clock the journal keeps, the registry's, the host of the modules', and the scheduler's,
/// which the conductor and its wait read (the instant of its last cycle, `frame.status`), read
/// one origin.
#[test]
fn every_clock_of_the_host_reads_one_origin() {
    let _alone = alone();
    for _ in 0..2 {
        let project = Project::new(Some(QUIET_PROJECT));
        let (engine, lent, _) = watched(&project, &QUIET);
        let host = PREPARED_ON
            .locked()
            .take()
            .unwrap_or_else(|| panic!("the module was prepared"));
        let journal = t3dd_journal::shared_clock();
        assert!(one_origin(journal, lent.clock()), "the registry's");
        assert!(one_origin(journal, host), "the host of the modules'");
        let (before, cycle, after) = driven(engine, lent, move |lent| {
            wait_until(lent, "the main track falls asleep", main_track_asleep)?;
            // A call that the conductor plays: its cycle falls between the two reads.
            let before = journal.now();
            let _counted = waits_of_a_call(
                lent,
                (
                    ProjectSetCommand::NAME,
                    r#"{"name":"journal.history_records","value":"2048"}"#,
                    Effect::Answer,
                ),
                false,
            )?;
            let cycle = ran_look(lent)?.conductor.cycle.now_ns;
            let after = journal.now();
            Ok((before.0, cycle, after.0))
        })
        .unwrap_or_else(|said| panic!("{said}"));
        assert!(
            before <= cycle && cycle <= after,
            "the conductor's: its cycle at {cycle}, between {before} and {after} on the journal's"
        );
    }
}

/// A host without a track stopped by `engine.stop` ends in success, whatever its server gives
/// back as it is stopped (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
#[test]
fn engine_stop_ends_a_host_without_a_track_in_success() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    let (code, _report) = host.serve_and_report(Box::new(|served| {
        let commands = served.commands();
        let asked = commands.call(
            &mut interface_person(),
            CallRequest::json(EngineStopCommand::NAME, "{}"),
        );
        // The stop asked, once its lot answered it: the loop takes it at the end of that lot.
        if let CallTicket::Queued(invocation) = asked {
            let mut answers = KeptAnswers::default();
            let _answered = wait_until(&commands, "engine.stop is answered", |commands| {
                answers.take(commands, invocation).is_some()
            });
        }
        // What a server stopped from outside gives back: nothing finished, an error.
        Err(std::io::Error::other("stopped from outside"))
    }));
    assert_eq!(code, std::process::ExitCode::SUCCESS);
}

/// The switches of a module that forms the graphs cost the conductor the waits of their path,
/// the compilation and the lot that carries the graphs included (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
#[test]
fn a_switch_with_graphs_costs_its_named_waits() {
    let _alone = alone();
    let costs = switches_with_graphs(&BUDGETED_LIST);
    within_bounds(&costs, &SWITCHES_WITH_GRAPHS_BOUNDS);
}

/// The bounds of `switches_with_graphs`.
const SWITCHES_WITH_GRAPHS_BOUNDS: [(u64, u64, u64); 2] = [
    (DISABLE_WITH_GRAPHS_WAITS_MOST, 0, DISABLE_SPLITS_MOST),
    (ENABLE_WITH_GRAPHS_WAITS_MOST, 0, 0),
];

/// What the module `budgeted` of `present`, which forms the graphs, costs switched off then on.
fn switches_with_graphs(present: &'static [&'static PresentModule]) -> CallCosts {
    let project = Project::new(Some(QUIET_PROJECT));
    let (engine, lent) = started_with(builder(&project, &QUIET), present);
    let calls = vec![
        (
            ModuleDisableCommand::NAME,
            r#"{"name":"budgeted","cascade":false}"#,
            Effect::Off("budgeted"),
        ),
        (
            ModuleEnableCommand::NAME,
            r#"{"name":"budgeted"}"#,
            Effect::On("budgeted"),
        ),
    ];
    run_counted(engine, lent, calls, true).unwrap_or_else(|said| panic!("{said}"))
}

/// Fixed (test): how long the thread of node S3 is suspended in the stop of a module: past the
/// whole nominal step, the largest share the settings admit.
const SUSPENDED_FOR: std::time::Duration = std::time::Duration::from_millis(50);

/// The module `budgeted`, whose stop lasts `SUSPENDED_FOR`, as when a loaded machine suspends its
/// thread there. A real wait: the engine measures its units on the clock of the machine.
struct Suspended;

impl ModuleDefinition for Suspended {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Budgeted.declare()
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let _watcher = Watcher.prepare(context)?;
        Ok(Box::new(Suspended))
    }
}

impl PreparedModule for Suspended {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Suspended {
    t3dd_module::trims_nothing!();

    fn stop(self: Box<Self>, _context: &mut t3dd_module::StopContext<'_>) {
        std::thread::sleep(SUSPENDED_FOR);
    }
}

/// The modules of a program of the tests whose module is suspended in its stop.
static SUSPENDED_LIST: [&PresentModule; 1] = [&PresentModule {
    module: &Suspended,
    ..BUDGETED
}];

/// A unit made long by a loaded machine does not fail the counts of the waits (request 185): the
/// thread suspended in the stop of a module past its share, nothing is written to the journal, whose
/// record would wake the loop, and the call costs one more wait at most, that of the lot split.
/// Faults posed: the overrun written to the journal; the split not counted.
#[test]
fn a_suspended_thread_costs_a_call_its_split_lot_alone() {
    let _alone = alone();
    let costs = switches_with_graphs(&SUSPENDED_LIST);
    let off = &costs.0[0];
    assert!(off.overran > 0, "the stop past its share: {costs:?}");
    assert!(off.late > 0, "the lot of the stop split: {costs:?}");
    within_bounds(&costs, &SWITCHES_WITH_GRAPHS_BOUNDS);
}

/// Runs the engine of the module that forms the graphs, switched off then on — two recipes
/// compiled, each replacing the graphs in force — on a project whose file of settings holds
/// `project_toml`, and stops it: what the stop said.
fn stopped_after_two_recipes(project_toml: Option<&str>) -> t3dd_engine::ExitReport {
    let project = Project::new(project_toml);
    let (engine, lent) = started_with(builder(&project, &[]), &BUDGETED_LIST);
    let (found, run, engine) = run_driven(engine, lent, |lent| {
        switched_off_then_on(lent, "budgeted", |_| Ok(()))
    });
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    found.unwrap_or_else(|said| panic!("{said}"));
    engine.stop()
}

/// A host with a conductor ends its registry of commands on the thread of the facade, after
/// recipes compiled and replaced (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the stop frees the bodies
/// retired on its thread before it lets the registry go.
#[test]
fn a_host_with_a_conductor_ends_its_registry_here() {
    let _alone = alone();
    let report = stopped_after_two_recipes(None);
    let stop = report
        .stop
        .unwrap_or_else(|| panic!("the stop said what it did"));
    assert!(stop.registry_ended_here, "{stop:?}");
}

/// The same, the workers of service helping the frame (`task.service_helps_frame = steal`):
/// a worker of service that ran a node of the graphs replaced and sleeps is waited for until it
/// empties its cache.
#[test]
fn a_host_with_a_conductor_ends_its_registry_here_when_service_helps_frame() {
    let _alone = alone();
    let report = stopped_after_two_recipes(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_helps_frame\" = \"steal\"\n",
    ));
    let stop = report
        .stop
        .unwrap_or_else(|| panic!("the stop said what it did"));
    assert!(stop.registry_ended_here, "{stop:?}");
}

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the interval of the reading of the pressure
/// in the test of the rest: the lowest the setting admits.
const REST_POLL_MS: u64 = 50;

/// Fixed (test): the records the test writes at the opening of each rest, at `warning`.
const REST_RECORDS: u32 = 3;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the rest of the test with both sources of
/// its wakes on, in sleeps of `REST_POLL_MS` its driver takes one after the other: enough for the
/// readings of the pressure to be counted by the dozen. A machine that wakes its threads late makes
/// the rest longer by as much, so that the readings are held to the pace the machine keeps, never to
/// the clock.
const REST_POLLS: u64 = 12;

/// Fixed (test, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): one reading of the pressure out of this many
/// due in a rest at least falls in it. A reading that never falls at rest, or that waits for a
/// core of the class of the workers of service, falls far fewer times; a timekeeper late by a
/// pause of a loaded machine loses one or two.
const READINGS_DUE_PER_ONE_FALLEN: u64 = 2;

/// Fixed (test): the rests tried after each call of the test (g) before it fails, when a drain
/// of the journal took the records of each one by one.
const REST_ATTEMPTS: u32 = 5;

/// The rest of `REST_POLLS` sleeps after each call of the test (g), both sources of its wakes on:
/// three records written at its opening, the reading of the pressure falling during it. Its
/// waits, and the readings that fell. The three records are one source only while no drain
/// takes the first before the others are written: the engine wakes its loop once per rest
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.5), and a writer kept off its core between two records — on a loaded machine,
/// often by the loop it just woke — meets a loop that drained and rests again, which the next
/// record wakes once more. Such a rest proves nothing of the bound: it is seen by the history,
/// whose newest number, read again just after the last record, moved since the opening of the
/// rest, and tried again once at rest, at most `REST_ATTEMPTS` times. Every drain that stored a
/// record between the first record and that read is seen; one that came at once after the last
/// record moves it too, and its rest is tried again as well, for the cost of a rest. Only a
/// drain begun between two records that stores nothing before the read escapes it: the few
/// instructions of the start of a drain.
fn a_rest_with_its_sources(registry: &Registry) -> Result<(u64, u64), String> {
    for _ in 0..REST_ATTEMPTS {
        let (armed, fired) = timers(registry)?;
        if armed != 1 {
            return Err(format!(
                "{armed} timers armed at the opening of the rest: only the reading of the pressure is waited: {}",
                answer(registry, TaskTimerListCommand::NAME, "{}").unwrap_or_default()
            ));
        }
        let (opened, _) = ran_counts(registry)?;
        let before = t3dd_journal::newest_sequence();
        for _ in 0..REST_RECORDS {
            t3dd_journal::journal!(warn, "test.rest", "a record written at rest");
        }
        // Read after the last record: a drain that stored between the first and the last moved it.
        if t3dd_journal::newest_sequence() != before {
            at_rest(registry)?;
            continue;
        }
        for _ in 0..REST_POLLS {
            std::thread::sleep(std::time::Duration::from_millis(REST_POLL_MS));
        }
        let (closed, _) = ran_counts(registry)?;
        let (_, fired_after) = timers(registry)?;
        return Ok((closed - opened, fired_after - fired));
    }
    Err(format!(
        "the records of the rest were drained one by one in {REST_ATTEMPTS} rests"
    ))
}

/// The bound of the rests holds with both its sources on (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// after each call of the test (e), a rest of `REST_POLLS` sleeps where three records are written to
/// the journal at its opening and the reading of the pressure falls every `REST_POLL_MS` (at
/// least one reading out of `READINGS_DUE_PER_ONE_FALLEN` due), costs at most `REST_WAITS_MOST`
/// waits, and no lot of service for nothing. The speed probe is off (`PROBE_OFF`): a fact it
/// gives during a rest would count a wake no source of the rest asked. The floor of the class is
/// lowered to `idle`, so that the class asked is the class posed (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
fn a_rest_with_its_sources_costs_at_most_two_waits_at(class: &str) {
    let _alone = alone();
    let project = Project::new(Some(&format!(
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_class\" = \"{class}\"\n\"task.service_class_floor\" = \"idle\"\n"
    )));
    let poll = format!("--set=memory.pressure.poll_interval_ms={REST_POLL_MS}");
    let (engine, lent, _) = watched(
        &project,
        &[
            poll.as_str(),
            "--set=memory.pressure.idle_backoff_factor=1",
            PROBE_OFF,
        ],
    );
    let calls = calls_of(
        "watcher",
        r#"{"name":"watcher"}"#,
        r#"{"name":"watcher","cascade":false}"#,
    );
    let (rests, idle) = driven(engine, lent, move |lent| {
        at_rest(lent)?;
        let (_, idle_before) = ran_counts(lent)?;
        let mut rests = Vec::new();
        for call in calls {
            let _counted = waits_of_a_call(lent, call, false)?;
            at_rest(lent)?;
            rests.push((call.0, a_rest_with_its_sources(lent)?));
        }
        let (_, idle_after) = ran_counts(lent)?;
        Ok((rests, idle_after - idle_before))
    })
    .unwrap_or_else(|said| panic!("{said}"));
    let fewest = REST_POLLS / READINGS_DUE_PER_ONE_FALLEN;
    for (name, (waits, fired)) in &rests {
        assert!(
            *fired >= fewest,
            "the reading of the pressure fell {fired} times in the rest after {name}: {rests:?}"
        );
        assert!(
            *waits <= REST_WAITS_MOST,
            "the rest after {name}: {waits} waits, at most {REST_WAITS_MOST}: {rests:?}"
        );
    }
    assert_eq!(idle, 0, "lots of service for nothing");
}

/// The bound of the rests, the workers of service at the class `standard`.
#[test]
fn a_rest_with_its_sources_costs_at_most_two_waits() {
    a_rest_with_its_sources_costs_at_most_two_waits_at("standard");
}

/// The same at the class `idle`: the timekeeper, at its own class, fires the reading of the
/// pressure itself, which waits for no core of the class `idle` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
#[test]
fn a_rest_with_its_sources_costs_at_most_two_waits_at_idle() {
    a_rest_with_its_sources_costs_at_most_two_waits_at("idle");
}

/// The timers armed and those fired of the scheduler of `registry`, as `task.status` says them.
fn timers(registry: &Registry) -> Result<(u64, u64), String> {
    let status = answer(registry, TaskStatusCommand::NAME, "{}")
        .ok_or_else(|| String::from("task.status waits"))?;
    let read = |name: &str| {
        count_of(&status["result"][name])
            .ok_or_else(|| format!("task.status says {name}: {status}"))
    };
    Ok((read("timers_armed")?, read("timers_fired")?))
}

/// The work a person waits for that the waited workers of the scheduler of `registry` played,
/// as `task.status` says it.
fn waited_tasks_run(registry: &Registry) -> Result<u64, String> {
    let status = answer(registry, TaskStatusCommand::NAME, "{}")
        .ok_or_else(|| String::from("task.status waits"))?;
    count_of(&status["result"]["waited_tasks_run"])
        .ok_or_else(|| format!("task.status says waited_tasks_run: {status}"))
}

/// A `setting.project.set` played by a host whose project asks `idle` for its workers of service
/// — lifted to `economy` under the systems of Apple (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) —, with
/// `waited` waited workers (`task.waited_workers`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): it answers,
/// done; the steps the waited workers played meanwhile. The bounded load of computation of the
/// measure (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) is laid by the agent of measures around the
/// run, never by the test.
fn a_project_setting_saved_with(waited: u32) -> u64 {
    let _alone = alone();
    let project = Project::new(Some(&format!(
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_class\" = \"idle\"\n\"task.waited_workers\" = {waited}\n"
    )));
    let (engine, lent, _) = watched(&project, &[]);
    driven(engine, lent, move |lent| {
        at_rest(lent)?;
        let before = waited_tasks_run(lent)?;
        let _waits = waits_of_a_call(
            lent,
            (
                ProjectSetCommand::NAME,
                r#"{"name":"journal.history_records","value":"2048"}"#,
                Effect::Answer,
            ),
            false,
        )?;
        Ok(waited_tasks_run(lent)? - before)
    })
    .unwrap_or_else(|said| panic!("{said}"))
}

/// (l) A setting of the project saved with the workers of service asked at `idle` answers, its
/// writing played by the waited worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
#[test]
fn a_project_setting_saved_under_load_answers() {
    let run = a_project_setting_saved_with(1);
    assert!(
        run >= 1,
        "the waited worker played {run} steps of the writing"
    );
}

/// The same without a waited worker, the conduct before it: the writing runs on the
/// workers of service. Its writing waits for a worker of service asked at `idle`: under the
/// systems of Apple that class is lifted to `economy` by the floor of `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
/// so that a loaded machine no longer keeps it off the cores for minutes (at
/// least 600 s seen here before that amendment); elsewhere it stays `idle`, which a nice of 19
/// or the boost of a starved thread never leaves without a share.
#[test]
fn a_project_setting_saved_under_load_answers_without_waited_worker() {
    assert_eq!(a_project_setting_saved_with(0), 0);
}

/// The threads the preparations of the noting module ran on, in order.
static NOTED_ON: Mutex<Vec<std::thread::Thread>> = Mutex::new(Vec::new());

/// A module of the tests whose preparation notes its thread.
struct Noting;

impl ModuleDefinition for Noting {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        NOTED_ON.locked().push(std::thread::current());
        Watcher.prepare(context)
    }
}

/// The module whose preparation notes its thread, written by hand (`PresentModule::new`).
static NOTING: PresentModule = PresentModule {
    name: ModuleName("noting"),
    module: &Noting,
    ..WATCHER
};

/// The modules of a program of the tests whose module notes the thread of its preparation.
static NOTING_LIST: [&PresentModule; 1] = [&NOTING];

/// Whether the task that holds the worker of service runs.
static SERVICE_HELD: AtomicBool = AtomicBool::new(false);

/// Whether the test lets the worker of service go.
static SERVICE_FREED: AtomicBool = AtomicBool::new(false);

/// Holds the one worker of service of the engine of `registry` with a task of its band that
/// nobody waits for, until the guard given back drops — as the system holds a thread of the class
/// `idle` off the cores under a load of other programs; counted as held by the test
/// (`HELD_BY_THE_TEST`), so that the patience of a driver never counts it at work.
fn service_held(registry: &Registry) -> Result<Lift<'static>, String> {
    SERVICE_HELD.store(false, Ordering::Release);
    SERVICE_FREED.store(false, Ordering::Release);
    // Lets the worker of service go as it falls, a driver that fails included.
    let guard = Lift::releasing(&SERVICE_FREED);
    scheduler_of(registry)?
        .spawn_boxed(
            t3dd_tasks::Band::Service,
            t3dd_tasks::TaskTraits::default(),
            Box::new(|_ctx| {
                HELD_BY_THE_TEST.fetch_add(1, Ordering::AcqRel);
                SERVICE_HELD.store(true, Ordering::Release);
                let _freed =
                    t3dd_base::test_support::until_within(DRIVER_HANG, DRIVER_LOOK, &mut || {
                        SERVICE_FREED.load(Ordering::Acquire)
                    });
                HELD_BY_THE_TEST.fetch_sub(1, Ordering::AcqRel);
            }),
        )
        .map_err(|refused| format!("the task that holds the service is posted: {refused:?}"))?;
    wait_until(registry, "the worker of service is held", |_| {
        SERVICE_HELD.load(Ordering::Acquire)
    })?;
    Ok(guard)
}

/// The count `field` of the main track of the engine of `registry`, as `frame.status` says it;
/// `None` before the first cycle of the loop, when it answers `command.unavailable` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`),
/// any other failure an error.
fn main_track_count_yet(registry: &Registry, field: &str) -> Result<Option<u64>, String> {
    let status = answer(registry, FrameStatusCommand::NAME, "{}")
        .ok_or_else(|| String::from("frame.status waits"))?;
    if status["status"] != "done" {
        if status["error"]["code"] == "command.unavailable" {
            return Ok(None);
        }
        return Err(format!("frame.status fails: {status}"));
    }
    status["result"]["tracks"]
        .as_array()
        .and_then(|tracks| tracks.first())
        .and_then(|main| count_of(&main[field]))
        .map(Some)
        .ok_or_else(|| format!("frame.status says {field}: {status}"))
}

/// `main_track_count_yet`, the loop past its first cycle.
fn main_track_count(registry: &Registry, field: &str) -> Result<u64, String> {
    main_track_count_yet(registry, field)?
        .ok_or_else(|| String::from("frame.status: the loop has run no cycle yet"))
}

/// The steps the main track of the engine of `registry` played, as `frame.status` says them;
/// `None` before the first cycle of the loop.
fn steps_played_yet(registry: &Registry) -> Result<Option<u64>, String> {
    main_track_count_yet(registry, "steps_played")
}

/// The steps the main track of the engine of `registry` played, as `frame.status` says them.
fn steps_played(registry: &Registry) -> Result<u64, String> {
    main_track_count(registry, "steps_played")
}

/// Calls `name` with `args` on `registry` while its main track plays, and takes its final answer
/// (`answered`).
fn written_in_play(registry: &Registry, name: &str, args: &str) -> Result<(), String> {
    let invocation = asked(registry, name, args)?;
    answered(registry, name, invocation)
}

/// The text of `ONE_SERVICE_ONE_WAITED`, written once for it and `LAUNCH_ONE_SERVICE_ONE_WAITED`.
macro_rules! one_service_one_waited {
    () => {
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_workers\" = 1\n\"task.service_class\" = \"idle\"\n\"task.waited_workers\" = 1\n"
    };
}

/// Fixed (test condition): the settings of a project with one worker of service asked at `idle` —
/// the class a loaded system keeps off the cores, lifted to `economy` under the systems of Apple
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) — and one waited worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
const ONE_SERVICE_ONE_WAITED: &str = one_service_one_waited!();

/// Fixed (test condition): `ONE_SERVICE_ONE_WAITED` for the launch: the start waits for the
/// workers up to the top of `task.service.start_wait_ms`, so that on a loaded machine the waited
/// worker is in its turns before the launch; and the cap of the
/// blocking tasks has room past what the start posts, so that a blocking task of the start held by
/// the worker of service asked at `idle` (lifted to `economy` under Apple) never leaves the
/// preparation to the thread of the launch, which takes the waited shelf when the cap is full.
const LAUNCH_ONE_SERVICE_ONE_WAITED: &str = concat!(
    one_service_one_waited!(),
    "\"task.service.start_wait_ms\" = 10000\n\"task.service.max_blocking\" = 4\n"
);

/// Fixed (test condition): one worker of frame, and places of participants past the workers of the
/// start. The rule gives as many places as the machine has units, taken once at the start: on three
/// units, a second worker of service would find none, and its value would never be taken. The workers
/// of frame are written with them: those the rule gives on a machine of many units would not hold
/// within the places written.
const ROOM_FOR_A_SECOND_SERVICE: [&str; 2] = [
    "--set=task.frame_workers=1",
    "--set=task.max_participants=8",
];

/// An engine whose main track plays without rest (`frame.idle.sleep = false`), with one worker of
/// service asked at `idle` and one waited worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), its module the
/// noting one: `drive` runs once that one worker of service is held; the main track goes on
/// playing its steps. A switch of a module answers without a boundary of the track (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// the drive may end within one step, so the track is seen playing a step
/// past the count read before it, within the patience of the driver, never stuck. The driver
/// waits for the count first: `frame.status` answers `command.unavailable` before the first cycle
/// of the loop (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
fn held_service_in_play(drive: impl FnOnce(&Registry) -> Result<(), String> + Send + 'static) {
    let _alone = alone();
    let project = Project::new(Some(ONE_SERVICE_ONE_WAITED));
    let [one_frame_worker, places] = ROOM_FOR_A_SECOND_SERVICE;
    let (engine, lent) = started_with(
        builder(
            &project,
            &["--set=frame.idle.sleep=false", one_frame_worker, places],
        ),
        &NOTING_LIST,
    );
    driven(engine, lent, move |lent| {
        // A failure ends the wait too, then is given back by the read that follows.
        wait_until(lent, "the main track counts its steps", |lent| {
            !matches!(steps_played_yet(lent), Ok(None))
        })?;
        steps_played(lent)?;
        let _held = service_held(lent)?;
        let before = steps_played(lent)?;
        drive(lent)?;
        wait_until(lent, "the main track plays a step past the wait", |lent| {
            steps_played(lent).is_ok_and(|after| after > before)
        })
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// A module switched on in play while the one worker of service is held: its preparation, and
/// the compilation of the graphs that follows, are played by the waited worker, at its class, and
/// the module is installed while the main track goes on playing its steps; nothing is played by
/// the thread that plays the images (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Fault
/// posed: the preparation posted of priority `normal` — it waits for the worker of service held,
/// and the module never comes back on.
#[test]
fn a_module_switched_on_in_play_is_prepared_by_the_waited_worker() {
    held_service_in_play(|lent| {
        NOTED_ON.locked().clear();
        written_in_play(
            lent,
            ModuleDisableCommand::NAME,
            r#"{"name":"noting","cascade":false}"#,
        )?;
        wait_until(lent, "the module is off", |lent| {
            Effect::Off("noting").seen(lent)
        })?;
        written_in_play(lent, ModuleEnableCommand::NAME, r#"{"name":"noting"}"#)?;
        wait_until(lent, "the module is on again", |lent| {
            Effect::On("noting").seen(lent)
        })?;
        let noted = NOTED_ON.locked().clone();
        match noted.as_slice() {
            [thread]
                if t3dd_tasks::test_support::worker_role_of(thread.name().unwrap_or(""))
                    == Some(t3dd_tasks::test_support::WorkerRole::Waited) =>
            {
                Ok(())
            }
            _ => Err(format!("the preparation ran on {noted:?}")),
        }
    });
}

/// A person waits for the launch: its preparation is posted `interactive`, taken by the waited
/// worker, at its class, or by the thread of the launch that helps — never by the worker of
/// service at `idle`, which a loaded system keeps off the cores (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Which of the two takes it is not decided: the thread of the
/// launch takes the waited shelf when no waited worker is free — past
/// the bound of the start, or in the instant the waited worker, woken by the post, has its count
/// given back (T1) before its take (T3) —; seen once in a whole suite under load.
/// The waited worker alone is proved by `a_launch_is_prepared_by_the_waited_worker_at_its_class`
/// (`t3dd_module`), without the help. Fault seen failing: the help of the thread of the launch
/// taken off and the preparation posted `normal` — it ran on the worker of service.
#[test]
fn the_preparation_of_the_launch_never_runs_on_a_worker_of_service() {
    let _alone = alone();
    NOTED_ON.locked().clear();
    let launch = std::thread::current().id();
    let project = Project::new(Some(LAUNCH_ONE_SERVICE_ONE_WAITED));
    let (engine, lent) = started_with(builder(&project, &[]), &NOTING_LIST);
    driven(engine, lent, move |_| {
        let noted = NOTED_ON.locked().clone();
        match noted.as_slice() {
            [thread]
                if thread.id() == launch
                    || t3dd_tasks::test_support::worker_role_of(thread.name().unwrap_or(""))
                        == Some(t3dd_tasks::test_support::WorkerRole::Waited) =>
            {
                Ok(())
            }
            _ => Err(format!("the preparation of the launch ran on {noted:?}")),
        }
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// A value of `task.*` set in play while the one worker of service is held: the scheduler takes it
/// — a second worker of service — while the main track goes on playing its steps (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). The host gives no way to read the thread of the
/// application: what this test sees is the value taken past the worker of service held, which the
/// waited path alone allows here — the conductor never plays the service, and an attached thread
/// takes no waited work while the service family has a worker —; the facade's own test
/// (`the_application_of_task_values_runs_on_the_waited_worker`) reads the name of the thread. The
/// count of the waited work is not read: the steps of `setting.set`, itself `interactive`, are in
/// it. Fault posed: the application posted without the mark `waited` — it waits for the worker of
/// service held, and the scheduler never takes the value.
#[test]
fn a_value_of_the_scheduler_set_in_play_is_taken_past_the_worker_of_service_held() {
    held_service_in_play(|lent| {
        written_in_play(
            lent,
            SetCommand::NAME,
            r#"{"name":"task.service_workers","value":"2"}"#,
        )?;
        wait_until(lent, "the scheduler takes the value", |lent| {
            answer(lent, TaskStatusCommand::NAME, "{}")
                .and_then(|status| count_of(&status["result"]["service_workers"]))
                == Some(2)
        })
    });
}

/// Whether the scheduler of `registry` says its background paused for the low power mode.
fn paused_for_low_power(registry: &Registry) -> bool {
    answer(registry, TaskStatusCommand::NAME, "{}").is_some_and(|status| {
        status["result"]["background_paused_for"]
            .as_array()
            .is_some_and(|reasons| reasons.iter().any(|reason| reason == "low_power"))
    })
}

/// The energy follows the facts of the power in a host with a conductor (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// a simulated low power mode reaches the scheduler, by node S3 and the pump,
/// which pauses its background for it.
#[test]
fn energy_follows_simulated_power_facts_with_a_conductor() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent, _) = watched(&project, &[]);
    driven(engine, lent, |lent| {
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        if paused_for_low_power(lent) {
            return Err(String::from(
                "paused for the low power mode before it is simulated",
            ));
        }
        call_asleep(
            lent,
            FactSimulateCommand::NAME,
            &format!(
                r#"{{"facts":[{{"name":"{}","value":"true"}}]}}"#,
                t3dd_settings::fact_names::POWER_LOW_POWER_MODE
            ),
        )?;
        wait_until(
            lent,
            "the background pauses for the low power mode",
            paused_for_low_power,
        )
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// Whether the journal of `registry`, channel `engine`, holds a line numbered after `after`
/// that says `text`: the history is the process's, a line of an engine of an earlier test is
/// not this one's.
fn journal_says(registry: &Registry, text: &str, after: u64) -> bool {
    answer(
        registry,
        JournalReadCommand::NAME,
        &format!(
            r#"{{"channel": "{channel}", "after": "{after}"}}"#,
            channel = t3dd_engine::CHANNEL
        ),
    )
    .is_some_and(|said| {
        said["result"]["lines"].as_array().is_some_and(|lines| {
            lines.iter().any(|line| {
                line["text"]
                    .as_str()
                    .is_some_and(|line| line.contains(text))
            })
        })
    })
}

/// What the journal says when the scheduler takes a topology read again.
const TOPOLOGY_TAKEN: &str = "the scheduler runs on the topology read again";

/// A rereading asked at rest ends at rest in a host with a conductor (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// no other command after `task.topology.reread`, the topology read is taken —
/// the machine read twice, its facts move nothing, it goes with the configuration in force —
/// and the main track falls asleep again.
#[test]
fn a_topology_reread_ends_at_rest_with_a_conductor() {
    let _alone = alone();
    let project = Project::new(None);
    // The records of the tests before drained first: none of them is numbered past the mark.
    t3dd_journal::test_support::drain_until_idle();
    let mark = t3dd_journal::newest_sequence();
    let (engine, lent, _) = watched(&project, &[]);
    driven(engine, lent, move |lent| {
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        if journal_says(lent, TOPOLOGY_TAKEN, mark) {
            return Err(String::from(
                "a topology read again was taken before the rereading",
            ));
        }
        let reread = answer(lent, TaskTopologyRereadCommand::NAME, "{}");
        if reread.as_ref().is_none_or(|said| said["status"] != "done") {
            return Err(format!("the rereading is asked: {reread:?}"));
        }
        wait_until(lent, "the scheduler takes the topology read", |lent| {
            journal_says(lent, TOPOLOGY_TAKEN, mark)
        })?;
        wait_until(lent, "the main track falls asleep again", main_track_asleep)
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// Fixed (test): the most events a test of the topics reads at once.
const EVENTS_READ_AT_MOST: usize = 64;

/// The topics of the state of the scheduler are served in a host with a conductor (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// the numbers of the workers of service written, the scheduler
/// raises `task.workers.changed`, which the pump tells the registry at the return of a lot, from
/// a worker; the conductor, woken by that emitter, sorts it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
#[test]
fn the_scheduler_topics_are_served_with_a_conductor() {
    let _alone = alone();
    let project = Project::new(None);
    // The number of the start is written: on a machine of few cores, the rule gives one worker of
    // service, and the first write would change nothing.
    let (engine, lent, _) = watched(&project, &["--set=task.service_workers=2"]);
    driven(engine, lent, |lent| {
        let mut heard = Heard::sorted_by_the_host(lent, &["task.workers.changed"])?;
        let mut patience = Patience::new();
        // Two numbers, each of which differs from the one before; each write is a lot, whose
        // return posts the pump that tells what the one before changed. Its answer is taken:
        // while the workers of service wait for a core, the writes go on by thousands.
        for workers in ["1", "2"].into_iter().cycle() {
            written_asleep(
                lent,
                SetCommand::NAME,
                &format!(r#"{{"name":"task.service_workers","value":"{workers}"}}"#),
            )?;
            if !heard.all(lent, EVENTS_READ_AT_MOST).is_empty() {
                return Ok(());
            }
            if patience.spent(lent) {
                return Err(format!(
                    "task.workers.changed: not told within {}",
                    patience.said()
                ));
            }
        }
        Ok(())
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// Fixed (test): the writes of a driver in a loop, past twice what the queues of the commands of
/// `tight_queues` hold together: the outbound queue, and the table where node S2 keeps the answers
/// waiting for a place in it (as long as the global queue, the queue of a track).
const WRITES_PAST_THE_QUEUES: u32 = 2
    * (t3dd_command::settings::bounds::OUTBOUND_CAPACITY_LEAST
        + t3dd_command::settings::bounds::INBOUND_CAPACITY_LEAST);

/// A project whose queues of commands are the smallest their settings allow: a driver that would
/// leave its answers in the outbound queue fills it after a few writes.
fn tight_queues() -> Project {
    Project::new(Some(&format!(
        "format = \"t3dd.settings.v1\"\n[values]\n\"command.outbound_capacity\" = {}\n\"command.inbound_capacity\" = {}\n",
        t3dd_command::settings::bounds::OUTBOUND_CAPACITY_LEAST,
        t3dd_command::settings::bounds::INBOUND_CAPACITY_LEAST,
    )))
}

/// Once `driven` says the driver ended, waits for the end of the run (`ended`), its patience
/// spent at most (`Patience`); spent, the run is held: the outbound queue is emptied and
/// `engine.stop` asked again until the run ends, so that the test fails rather than hangs.
/// Whether the run was held.
fn run_held(registry: &Registry, driven: &AtomicBool, ended: &AtomicBool) -> bool {
    // Bounded: a driver that never ends leaves the run to the patience below, which holds it.
    let _driven = t3dd_base::test_support::until_within(DRIVER_HANG, DRIVER_LOOK, &mut || {
        driven.load(Ordering::Acquire) || ended.load(Ordering::Acquire)
    });
    let mut patience = Patience::new();
    while !ended.load(Ordering::Acquire) {
        if patience.spent(registry) {
            while !ended.load(Ordering::Acquire) {
                while registry.take_outbound().is_some() {}
                let _stop = registry.call(
                    &mut interface_person(),
                    CallRequest::json(EngineStopCommand::NAME, "{}"),
                );
                std::thread::sleep(DRIVER_LOOK);
            }
            return true;
        }
        std::thread::sleep(DRIVER_LOOK);
    }
    false
}

/// Runs an engine of `tight_queues` while `drive` works on it from a thread of its own, then asks
/// `engine.stop` (`run_driven`), its run watched (`run_held`); the engine stopped. What `drive`
/// found, whether the run was held, and why the run ended: the caller reads it after what
/// `drive` found, whose message says more of a failure.
fn driven_on_tight_queues(
    drive: impl FnOnce(&Registry) -> Result<(), String> + Send + 'static,
) -> (Result<(), String>, bool, t3dd_engine::ExitCause) {
    let _alone = alone();
    let project = tight_queues();
    let (engine, lent, _) = watched(&project, &[]);
    let registry = Arc::clone(&lent);
    let driven = Arc::new(AtomicBool::new(false));
    let ended = Arc::new(AtomicBool::new(false));
    let watch = {
        let (driven, ended) = (Arc::clone(&driven), Arc::clone(&ended));
        std::thread::spawn(move || run_held(&registry, &driven, &ended))
    };
    // Raised as it falls, a run that fails included: the watch of the run ends.
    let run_ended = Lift::releasing(&ended);
    let (found, run, engine) = run_driven(engine, lent, move |lent| {
        let found = drive(lent);
        driven.store(true, Ordering::Release);
        found
    });
    drop(run_ended);
    let held = watch
        .join()
        .unwrap_or_else(|_| panic!("the watch of the run ends"));
    let _report = engine.stop();
    (found, held, run.cause)
}

/// The arguments of the `write`-th `setting.set` of a driver: `command.list_limit` at 2 or 3 in
/// turn, so that each write changes the value.
fn list_limit_write(write: u32) -> String {
    format!(
        r#"{{"name":"command.list_limit","value":"{}"}}"#,
        2 + write % 2
    )
}

/// A driver that writes in a loop, past what the queues of the commands hold, still ends the run
/// by `engine.stop`: it takes the answer of each write (`written_asleep`). Left in the outbound
/// queue, the answers fill it, then the table of node S2 behind it; node S2 then begins nothing
/// more until a place is made (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, the room of the answers): what held
/// `the_scheduler_topics_are_served_with_a_conductor` for good, its writes looping while the
/// workers of service waited for a core.
#[test]
fn a_driver_writing_past_the_queues_still_stops_the_run() {
    let (found, held, cause) = driven_on_tight_queues(|lent| {
        (0..WRITES_PAST_THE_QUEUES)
            .try_for_each(|write| written_asleep(lent, SetCommand::NAME, &list_limit_write(write)))
    });
    found.unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(cause, t3dd_engine::ExitCause::Asked);
    assert!(
        !held,
        "the run ends on engine.stop, its answers taken by the driver"
    );
}

/// Calls `setting.set` once as a person, never taking its answer: whether the gate took it;
/// refused, it is refused `busy`, or the test fails.
fn write_taken(registry: &Registry, write: u32) -> Result<bool, String> {
    match registry.call(
        &mut interface_person(),
        CallRequest::json(SetCommand::NAME, &list_limit_write(write)),
    ) {
        CallTicket::Queued(_) => Ok(true),
        CallTicket::Ready(refused) if refused.error_code() == Some(t3dd_command::codes::BUSY) => {
            Ok(false)
        }
        CallTicket::Ready(refused) => Err(format!(
            "a write refused: {}",
            envelope_json(registry, &refused)
        )),
    }
}

/// After a write refused `busy`: writes again, its patience spent at most (`Patience`), until a
/// write is taken (the queue of the main track was full for an instant: `false`), or until a
/// write is refused once a lot of the main track launched past the refusal has returned, or once
/// the track sleeps behind its full table (`true`). A lot past the refusal: it opened its first
/// step with a boundary that took no call, so every queue behind the track is full. Steps are
/// counted when their lot returns, and the track has one lot in flight at most: the lot in flight
/// at the refusal may have read the queue before it; a lot that returns past the second count was
/// launched after one returned past the first, so after the refusal. The track asleep: the queue
/// of the main track refuses and its table is full of answers waiting for room in the outbound
/// queue (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
/// A43.6), so no lot comes until a take; the table of node S2 may still have places.
/// Either way, ordinary calls are refused, and the stop must pass by its reserved place. Asleep is
/// read before the write (`Registry::calls_waiting` false, a state the boundary publishes, never
/// judged after a duration): read after a refusal, a boundary in flight could have lowered its mark
/// and read the whole queue meanwhile. False before the write with a queue that refuses it means
/// its table was full, mark down: only a take wakes it, and the caller takes nothing; a queue
/// emptied meanwhile takes the next write (`false`).
fn refused_past_a_boundary(registry: &Registry, write: u32) -> Result<bool, String> {
    // Before the first cycle of the loop, `frame.status` has no count yet: no step played.
    let played = || steps_played_yet(registry).map(Option::unwrap_or_default);
    let seen = played()?;
    let mut first_return = None;
    let mut patience = Patience::new();
    loop {
        let played = played()?;
        let past = match first_return {
            None => {
                if played > seen {
                    first_return = Some(played);
                }
                false
            }
            Some(returned) => played > returned,
        };
        // Before the write: read after a refusal, a boundary in flight could have lowered its
        // mark and read the whole queue, and the track would look awake.
        let asleep = !registry.calls_waiting(TrackId::MAIN);
        if write_taken(registry, write)? {
            return Ok(false);
        }
        if past || asleep {
            return Ok(true);
        }
        if patience.spent(registry) {
            return Err(format!(
                "a write taken, a lot of the main track past a refusal, or the track asleep \
                 behind its full table: not within {}",
                patience.said()
            ));
        }
        std::thread::sleep(DRIVER_LOOK);
    }
}

/// Writes in a loop and never takes an answer, filling the queues on the way of a global call —
/// the outbound queue, the table of node S2, the global queue, then the main track — until the
/// gate still refuses a write `busy` past a boundary of the main track that began after a refusal
/// (every queue behind the track full), or with the main track asleep behind its full table
/// (`refused_past_a_boundary`): not the queue of the track full for an instant. Past `WRITES_PAST_THE_QUEUES` times four writes taken, it fails:
/// the queues never filled.
fn filled_without_reading(registry: &Registry) -> Result<(), String> {
    let mut taken = 0;
    while taken < 4 * WRITES_PAST_THE_QUEUES {
        if write_taken(registry, taken)? || !refused_past_a_boundary(registry, taken)? {
            taken += 1;
            continue;
        }
        return Ok(());
    }
    Err(format!("{taken} writes taken, and the queues never full"))
}

/// A caller of the process that never reads its answers fills every queue on the way of a global
/// call until the gate refuses it; `engine.stop` asked then still ends the run, in order: the
/// stop has a place of its own on its way to node S2, and one for its answer (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
/// §5). Without it, the stop was refused `busy`, or waited behind the writes for good.
#[test]
fn a_stop_passes_the_queues_of_a_caller_that_never_reads() {
    let (found, held, cause) = driven_on_tight_queues(filled_without_reading);
    found.unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(cause, t3dd_engine::ExitCause::Asked);
    assert!(!held, "the run ends on the first engine.stop");
}

/// Fixed (test): the arguments of an engine whose panics of systems stop it, with workers of
/// the frame that a task of the test panics on.
const PANICS_STOP: [&str; 2] = [
    "--set=task.panic.on_system=stop",
    "--set=task.frame_workers=2",
];

/// The scheduler of the host of `registry`, as its commands reach it.
fn scheduler_of(registry: &Registry) -> Result<Arc<t3dd_tasks::Scheduler>, String> {
    t3dd_command::published::<t3dd_tasks::SchedulerHandle>(registry)
        .ok_or_else(|| String::from("the scheduler is published"))?
        .scheduler()
        .map_err(|error| format!("the scheduler lives: {error:?}"))
}

/// The panics the frontiers of the workers of the scheduler of `registry` caught.
fn worker_panics(registry: &Registry) -> u64 {
    scheduler_of(registry).map_or(0, |scheduler| {
        let status = scheduler.status();
        status.worker_panics_application + status.worker_panics_engine
    })
}

/// A task of the reserve of the scheduler of `registry` panics on a worker of the frame: once
/// its panic is counted, its patience spent at most (`Patience`). The count is read from the
/// scheduler, and the patience by `task.worker.list`, answered at once (`immediate`), or refused
/// with `task.stopping`: the engine may be stopping, its conductor answering no command that
/// waits for it.
fn a_worker_panics(registry: &Registry) -> Result<(), String> {
    a_worker_panics_within(registry, &mut Patience::new())
}

/// `a_worker_panics`, its patience `patience`, shared with the waits before and after it.
fn a_worker_panics_within(registry: &Registry, patience: &mut Patience) -> Result<(), String> {
    let before = worker_panics(registry);
    scheduler_of(registry)?
        .spawn_boxed(
            t3dd_tasks::Band::Frame,
            t3dd_tasks::TaskTraits::default(),
            Box::new(|_| panic!("a task of the test panics")),
        )
        .map_err(|refused| format!("the task is posted: {refused}"))?;
    wait_within(registry, "the panic is counted", patience, |registry| {
        worker_panics(registry) > before
    })
}

/// Listens to `engine.stopped_on_panic` on `registry`, whose host sorts its events (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// a loss of its events fails the test that reads them (`Heard`), so that
/// no reading passes for one without a stop told.
fn listening(registry: &Registry) -> Result<Heard, String> {
    Heard::sorted_by_the_host(registry, &["engine.stopped_on_panic"])
}

/// Every event of `engine.stopped_on_panic` `ears` heard on `registry` so far; an event lost
/// fails the test.
fn stops_on_panic(registry: &Registry, ears: &mut Heard) -> Vec<t3dd_command::EventPayload> {
    ears.all(registry, EVENTS_READ_AT_MOST)
        .into_iter()
        .map(|(_, words)| words)
        .collect()
}

/// A worker of the engine of `registry` panics, then a lot is asked, whose return posts the pump
/// of the scheduler: once `ears` heard `engine.stopped_on_panic`, its patience spent at most
/// (`Patience`). The conductor reads the panic at its next cycle, woken for it, and the run may
/// end before the lot asked; `frame.status` then keeps the state the main track had at that
/// end, awake perhaps. The lot is therefore asked without waiting for the main track asleep
/// again; its answer is said only if the stop is never told. The pump it posts tells
/// `task.worker_panicked`, and never stops the engine a second time.
fn a_worker_panic_stops(registry: &Registry, ears: &mut Heard) -> Result<(), String> {
    wait_until(registry, "the main track falls asleep", main_track_asleep)?;
    a_worker_panics(registry)?;
    let lot = asked(
        registry,
        SetCommand::NAME,
        r#"{"name":"command.list_limit","value":"2"}"#,
    );
    wait_until(registry, "engine.stopped_on_panic is told", |registry| {
        !stops_on_panic(registry, ears).is_empty()
    })
    .map_err(|said| format!("{said}; the lot asked: {lot:?}"))
}

/// Fixed (format): the first word of `engine.stopped_on_panic` for a worker.
const FROM_A_WORKER: u64 = 2;

/// Fixed (format): the line the journal writes when a panic of a worker stops the engine.
const WORKER_PANIC_STOPS: &str = "a panic stops the engine in order, from the worker";

/// The lines the journal wrote since `opened` that say a panic of a worker stopped the engine.
fn worker_panic_stop_lines(opened: (u64, t3dd_base::Nanos)) -> usize {
    t3dd_journal::test_support::drain_until_idle();
    t3dd_journal::test_support::lines_since(opened.0, opened.1)
        .iter()
        .filter(|line| line.contains(WORKER_PANIC_STOPS))
        .count()
}

/// The engine stops in order on a panic of a worker under `task.panic.on_system = stop`
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the conductor
/// reads the panic at its next cycle, the run ends on `StoppedOnPanic`, and
/// `engine.stopped_on_panic`, read again once the run ended — every lot whose return could tell
/// it again returned —, was told once, with the source `worker`, and the journal said it once:
/// the pump of the scheduler, which a lot asked after the panic posts, does not stop the engine
/// a second time; the stop that follows ends the registry here.
#[test]
fn engine_stops_in_order_on_a_worker_panic_when_on_system_is_stop() {
    let _alone = alone();
    let project = Project::new(None);
    stops_once_on_a_worker_panic(&project, &PANICS_STOP, a_worker_panic_stops, |engine| {
        let stop = engine
            .stop()
            .stop
            .unwrap_or_else(|| panic!("the stop gives its report"));
        assert!(stop.registry_ended_here, "stopped in order: {stop:?}");
    });
}

/// A module of the tests whose preparation posts a task that panics, and waits until it was caught.
struct Panicking;

impl ModuleDefinition for Panicking {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let scheduler =
            scheduler_of(&context.shared_commands()).unwrap_or_else(|said| panic!("{said}"));
        let posted = scheduler.spawn_boxed(
            t3dd_tasks::Band::Frame,
            t3dd_tasks::TaskTraits::default(),
            Box::new(|_context| panic!("the trial panic of a task of a preparation")),
        );
        assert!(posted.is_ok(), "the task that panics is posted");
        assert!(
            t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, ASK_EVERY, &mut || {
                scheduler.stopping_worker_panic_count() == 1
            }),
            "the task panics during the start"
        );
        Watcher.prepare(context)
    }
}

/// The module whose preparation panics a task, written by hand (`PresentModule::new`).
static PANICKING: PresentModule = PresentModule {
    name: ModuleName("panicking"),
    module: &Panicking,
    ..WATCHER
};

/// The modules of a program of the tests whose preparation panics a task.
static PANICKING_LIST: [&PresentModule; 1] = [&PANICKING];

/// Under `task.panic.on_system = stop`, a task of a preparation that panics during the start stops
/// the engine at the first cycles of its run. Fault posed: the panics counted from the end of the
/// preparations → the engine runs on, until this test asks its stop.
#[test]
fn a_task_that_panics_during_the_start_stops_the_engine() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent) = started_with(builder(&project, &PANICS_STOP), &PANICKING_LIST);
    stopped_in_order_on_panic(
        run_to_a_stop_on_panic(engine, lent),
        "a task of a preparation",
    );
}

/// An engine of `project`, its arguments then `more`, driven by `drive` until a panic of a
/// worker stops it: the run ends on `StoppedOnPanic`, `engine.stopped_on_panic` told once, from
/// a worker; `stop` then stops the engine, and the journal said the stop on the panic once.
fn stops_once_on_a_worker_panic(
    project: &Project,
    more: &[&str],
    drive: impl FnOnce(&Registry, &mut Heard) -> Result<(), String> + Send + 'static,
    stop: impl FnOnce(t3dd_engine::Engine),
) {
    let opened = journal_mark();
    let (engine, lent, _) = watched(project, more);
    let registry = Arc::clone(&lent);
    let ears = listening(&registry).unwrap_or_else(|said| panic!("{said}"));
    let (found, run, engine) = run_driven(engine, lent, move |lent| {
        let mut ears = ears;
        drive(lent, &mut ears)?;
        Ok(ears)
    });
    let mut ears = found.unwrap_or_else(|said| panic!("{said}"));
    let heard = stops_on_panic(&registry, &mut ears);
    drop(ears);
    drop(registry);
    assert_eq!(run.cause, t3dd_engine::ExitCause::StoppedOnPanic);
    assert!(
        matches!(heard.as_slice(), [once] if once[0] == FROM_A_WORKER),
        "engine.stopped_on_panic told once, from a worker: {heard:?}"
    );
    stop(engine);
    assert_eq!(
        worker_panic_stop_lines(opened),
        1,
        "the journal says the stop on the panic once"
    );
}

/// A panic of a worker under `task.panic.on_system = stop` stops the engine while the one
/// worker of service is held — as a loaded system keeps a thread of the class `idle` off the
/// cores —, so that the pump of the scheduler never runs: the conductor reads the panic itself,
/// at its next cycle (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, decision of the maintainer of 2026-12-10).
/// `at_rest`: the main track asleep, no command asked after the panic, the conductor woken by
/// the panic; otherwise in play, the main track never resting. The run ends on
/// `StoppedOnPanic`, told once, from a worker, and said once by the journal. Fault posed: the
/// panic read by the pump only → the stop never comes, and the patience of the driver fails.
fn a_worker_panic_stops_without_the_pump(at_rest: bool) {
    let _alone = alone();
    let project = Project::new(None);
    let mut arguments = PANICS_STOP.to_vec();
    arguments.push("--set=task.service_workers=1");
    if !at_rest {
        arguments.push("--set=frame.idle.sleep=false");
    }
    let drive = move |lent: &Registry, ears: &mut Heard| {
        let _held = service_held(lent)?;
        if at_rest {
            wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        }
        a_worker_panics(lent)?;
        wait_until(lent, "engine.stopped_on_panic is told", |registry| {
            !stops_on_panic(registry, ears).is_empty()
        })
    };
    stops_once_on_a_worker_panic(&project, &arguments, drive, |engine| {
        assert_eq!(engine.stop().exit_code(), std::process::ExitCode::FAILURE);
    });
}

/// `a_worker_panic_stops_without_the_pump`, the conductor at rest, woken by the panic.
#[test]
fn a_worker_panic_at_rest_stops_the_engine_without_the_pump() {
    a_worker_panic_stops_without_the_pump(true);
}

/// `a_worker_panic_stops_without_the_pump`, the main track in play.
#[test]
fn a_worker_panic_in_play_stops_the_engine_without_the_pump() {
    a_worker_panic_stops_without_the_pump(false);
}

/// A run stopped on a panic ends in failure (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the cause
/// carried by the request of the stop, `ExitReport::exit_code` says `FAILURE`, for the run and
/// for the stop.
#[test]
fn a_panic_stop_ends_in_failure() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent, _) = watched(&project, &PANICS_STOP);
    let (found, run, engine) = run_driven(engine, lent, |lent| {
        let mut ears = listening(lent)?;
        a_worker_panic_stops(lent, &mut ears)
    });
    let stop = engine.stop();
    found.unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(run.exit_code(), std::process::ExitCode::FAILURE);
    assert_eq!(stop.exit_code(), std::process::ExitCode::FAILURE);
}

/// A host without a track stopped on a panic ends in failure (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// a worker panics under `task.panic.on_system = stop`, the next lot reads it and asks the stop
/// with its cause; the loop ends on it, whatever the server gives back.
#[test]
fn a_panic_stop_ends_a_host_without_a_track_in_failure() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&PANICS_STOP, &[]);
    let (code, _report) = host.serve_and_report(Box::new(|served| {
        let commands = served.commands();
        a_worker_panics(&commands).map_err(std::io::Error::other)?;
        // A lot, which reads the panic: the loop ends at its end.
        let _lot = commands.call(
            &mut interface_person(),
            CallRequest::json(
                SetCommand::NAME,
                r#"{"name":"command.list_limit","value":"2"}"#,
            ),
        );
        let _stopped = wait_until(&commands, "the scheduler stops", |commands| {
            scheduler_of(commands).is_err()
        });
        // What a server stopped from outside gives back: nothing finished, a success.
        Ok(())
    }));
    assert_eq!(code, std::process::ExitCode::FAILURE);
}

/// A panic of a worker caught under `task.panic.on_system = suspend` in a host without a track,
/// then the rule changed to `stop` by a lot, which puts it in force before it serves the
/// scheduler, stops nothing: whether a panic stops the engine is the rule in force when the
/// frontier of the worker caught it, never the one in force when the host reads it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
/// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). A lot after the change is served, and the host
/// ends in success. Fault posed: the rule read at the look → the panic under `suspend` stops the
/// host, which ends in failure.
///
/// The panic is first read by the lot that puts `stop` in force, or by a lot after it, never by
/// a lot before it: the host serves the scheduler — its topics, then the look at the panics —
/// once per lot, after the calls of the lot are applied. Each try changes a setting by a lot —
/// after a try that failed, `suspend` posed again before it —, waits for the loop at rest — that
/// lot served —, makes a worker panic, then poses `stop` by a lot, and waits for
/// `task.worker_panicked`, the panic read. The word of a panic is published after its count, which
/// the try waits for: a lot of `stop` that looked before it finds nothing, and the try then poses
/// neutral lots, `stop` in force all the same, until one reads it. The lot of `stop` that comes
/// right after the lot of the change (its step the next one) says no lot came between to read the
/// panic under the rule of the panic; another lot between, a wake of the loop by its due for one,
/// and the try starts again. One patience for the tries and every wait in them: the test fails
/// within its bound.
#[test]
fn a_panic_under_suspend_read_after_a_change_to_stop_stops_nothing() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(
        &[
            "--set=task.panic.on_system=suspend",
            "--set=task.frame_workers=2",
        ],
        &[],
    );
    let state = Arc::clone(host.state());
    let (code, _report) = host.serve_and_report(Box::new(move |served| {
        let commands = served.commands();
        // The loop of the host sorts the events; the test reads what it numbered.
        let mut told = Heard::sorted_by_the_host(&commands, &["task.worker_panicked"])
            .map_err(std::io::Error::other)?;
        let mut patience = Patience::new();
        let mut tries = 0_u32;
        while !a_panic_first_read_by_the_lot_of_stop(
            &commands,
            &state,
            &mut told,
            tries,
            &mut patience,
        )
        .map_err(std::io::Error::other)?
        {
            tries = tries.saturating_add(1);
            if patience.spent(&commands) {
                return Err(std::io::Error::other(format!(
                    "a panic first read by the lot of stop: not within {}",
                    patience.said()
                )));
            }
        }
        let invocation = asked(
            &commands,
            SetCommand::NAME,
            r#"{"name":"command.list_limit","value":"2"}"#,
        )
        .map_err(std::io::Error::other)?;
        answered(&commands, SetCommand::NAME, invocation).map_err(std::io::Error::other)?;
        scheduler_of(&commands)
            .map(drop)
            .map_err(std::io::Error::other)
    }));
    assert_eq!(code, std::process::ExitCode::SUCCESS);
}

/// A try of `a_panic_under_suspend_read_after_a_change_to_stop_stops_nothing`, the try
/// numbered `try_number`, `patience` shared by its waits: whether the panic was first read by
/// the lot of `stop` or a lot after it, the step of that lot the one right after the lot of the
/// change, which the loop at rest says served.
fn a_panic_first_read_by_the_lot_of_stop(
    registry: &Registry,
    state: &t3dd_engine::HostState,
    told: &mut Heard,
    try_number: u32,
    patience: &mut Patience,
) -> Result<bool, String> {
    let set = |name: &str,
               value: &str,
               patience: &mut Patience|
     -> Result<Option<t3dd_base::TickIndex>, String> {
        let args = format!(r#"{{"name":"{name}","value":"{value}"}}"#);
        let invocation = asked(registry, SetCommand::NAME, &args)?;
        answered_within(registry, SetCommand::NAME, invocation, patience)
    };
    if try_number > 0 {
        set(
            t3dd_tasks::TaskPanicSettings::ON_SYSTEM_NAME,
            "suspend",
            patience,
        )?;
    }
    // A change at each try: a value unchanged is not done.
    let limit = if try_number.is_multiple_of(2) {
        "3"
    } else {
        "4"
    };
    let changed = set(
        t3dd_engine::settings::command::CommandSettings::LIST_LIMIT_NAME,
        limit,
        patience,
    )?;
    wait_within(
        registry,
        "the loop at rest after the lot of the change",
        patience,
        |_| state.asleep(),
    )?;
    a_worker_panics_within(registry, patience)?;
    let stopped = set(
        t3dd_tasks::TaskPanicSettings::ON_SYSTEM_NAME,
        "stop",
        patience,
    )?;
    // The word of the panic may be published after the lot of `stop` looked: a neutral lot, the
    // loop and the engine at rest, reads it then, `stop` in force all the same. Its value
    // differs from the one before, and from those of the changes of the tries.
    let mut neutral_lots = 0_u32;
    while told.since(registry, EVENTS_READ_AT_MOST).is_empty() {
        if state.asleep() && engine_rests(registry) {
            let neutral = if neutral_lots.is_multiple_of(2) {
                "5"
            } else {
                "6"
            };
            set(
                t3dd_engine::settings::command::CommandSettings::LIST_LIMIT_NAME,
                neutral,
                patience,
            )?;
            neutral_lots = neutral_lots.saturating_add(1);
        }
        if patience.spent(registry) {
            return Err(format!("the panic told: not within {}", patience.said()));
        }
        std::thread::sleep(DRIVER_LOOK);
    }
    Ok(changed
        .zip(stopped)
        .is_some_and(|(changed, stopped)| stopped.0 == changed.0.saturating_add(1)))
}

/// A module of the tests whose stop makes a worker panic.
struct PanicsAtStop;

/// The running module of `PanicsAtStop`: the registry of commands its preparation was lent.
struct PanicsAtStopRunning(Arc<Registry>);

impl ModuleDefinition for PanicsAtStop {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let lent = context.shared_commands();
        *LENT.locked() = Some(Arc::clone(&lent));
        Ok(Box::new(PanicsAtStopRunning(lent)))
    }
}

impl PreparedModule for PanicsAtStopRunning {
    t3dd_module::installs_as_is!();
}

impl RunningModule for PanicsAtStopRunning {
    t3dd_module::trims_nothing!();

    /// A task of the frame panics, once counted; what came of it kept for the test.
    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        *PANICKED_AT_STOP.locked() = Some(a_worker_panics(&self.0));
    }
}

/// What came of the panic the stop of `PanicsAtStop` made, once it stopped.
static PANICKED_AT_STOP: Mutex<Option<Result<(), String>>> = Mutex::new(None);

/// The module whose stop makes a worker panic, written by hand (`PresentModule::new`).
static PANICS_AT_STOP: PresentModule = PresentModule {
    name: ModuleName("panics_at_stop"),
    module: &PanicsAtStop,
    ..WATCHER
};

/// The modules of a program of the tests whose module's stop makes a worker panic.
static PANICS_AT_STOP_LIST: [&PresentModule; 1] = [&PANICS_AT_STOP];

/// A panic of a worker under `task.panic.on_system = stop` that comes while the modules stop —
/// after the end of the run, which ended on `engine.stop` — is read by the stop, after the
/// modules stopped and the conductor closed, and fails the exit (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
/// Fault posed: the stop reads the panics only before the modules stop → the exit a
/// success.
#[test]
fn a_worker_panic_at_the_stop_of_a_module_fails_the_exit() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent) = started_with(builder(&project, &PANICS_STOP), &PANICS_AT_STOP_LIST);
    let (found, run, engine) = run_driven(engine, lent, |_| Ok(()));
    found.unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    let stop = engine.stop();
    let panicked = PANICKED_AT_STOP.locked().take();
    assert_eq!(
        panicked,
        Some(Ok(())),
        "a worker panicked at the stop of the module"
    );
    assert_eq!(
        stop.cause,
        t3dd_engine::ExitCause::StoppedOnPanic,
        "the panic at the stop of the module is read by the stop"
    );
    assert_eq!(stop.exit_code(), std::process::ExitCode::FAILURE);
}

/// Two panics of workers under `task.panic.on_system = stop`, the first read by a cycle of the
/// conductor, which ends the run on it, the second after the run, read by the stop: the engine
/// tells `engine.stopped_on_panic` once and the journal says it once (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
/// Faults posed: the line of the journal written before the guard of the first panic
/// → two lines; the stop telling the panic again after a run that told one → two events.
#[test]
fn a_second_worker_panic_read_by_the_stop_is_not_told_again() {
    let _alone = alone();
    let project = Project::new(None);
    let opened = journal_mark();
    let (engine, lent, _) = watched(&project, &PANICS_STOP);
    let registry = Arc::clone(&lent);
    let ears = listening(&registry).unwrap_or_else(|said| panic!("{said}"));
    let (found, run, engine) = run_driven(engine, lent, move |lent| {
        let mut ears = ears;
        a_worker_panic_stops(lent, &mut ears)?;
        Ok(ears)
    });
    let mut ears = found.unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(run.cause, t3dd_engine::ExitCause::StoppedOnPanic);
    a_worker_panics(&registry).unwrap_or_else(|said| panic!("{said}"));
    let stop = engine.stop();
    let heard = stops_on_panic(&registry, &mut ears);
    drop(ears);
    drop(registry);
    assert_eq!(stop.exit_code(), std::process::ExitCode::FAILURE);
    assert!(
        matches!(heard.as_slice(), [once] if once[0] == FROM_A_WORKER),
        "engine.stopped_on_panic told once, from a worker: {heard:?}"
    );
    assert_eq!(
        worker_panic_stop_lines(opened),
        1,
        "the journal says the stop on the panics once"
    );
}

/// A system of a module of the tests that panics at each step.
#[t3dd_ecs::system(module = "crashing", exclusive)]
fn boom(_world: &mut t3dd_ecs::World) -> Result<(), t3dd_ecs::EcsError> {
    panic!("the system of the test panics");
}

/// A module of the tests whose system panics at each step.
struct Crashing;

impl ModuleDefinition for Crashing {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.system(&BOOM);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Watcher.prepare(context)
    }
}

/// The module whose system panics, written by hand (`PresentModule::new`).
static CRASHING: PresentModule = PresentModule {
    name: ModuleName("crashing"),
    module: &Crashing,
    ..WATCHER
};

/// The modules of a program of the tests whose module's system panics.
static CRASHING_LIST: [&PresentModule; 1] = [&CRASHING];

/// Runs `engine` to its end on a panic, a watch stopping it from outside once its patience is
/// spent (`Patience`), the test failing then on its cause; then stops it: the report of the run
/// and of the stop.
fn run_to_a_stop_on_panic(
    mut engine: t3dd_engine::Engine,
    lent: Arc<Registry>,
) -> (t3dd_engine::ExitReport, t3dd_engine::ExitReport) {
    let (ended, watch_end) = std::sync::mpsc::channel::<()>();
    let watched = Arc::clone(&lent);
    let watch = std::thread::spawn(move || {
        let mut patience = Patience::new();
        while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            watch_end.recv_timeout(DRIVER_LOOK)
        {
            if patience.spent(&watched) {
                let _stop = watched.call(
                    &mut interface_person(),
                    CallRequest::json(EngineStopCommand::NAME, "{}"),
                );
                return;
            }
        }
    });
    let run = ran(&mut engine);
    let _ended = ended.send(());
    assert!(watch.join().is_ok());
    drop(lent);
    (run, engine.stop())
}

/// Asserts a run that ended on a panic `what`, and a stop in order that fails the exit.
fn stopped_in_order_on_panic(
    (run, stop): (t3dd_engine::ExitReport, t3dd_engine::ExitReport),
    what: &str,
) {
    assert_eq!(
        run.cause,
        t3dd_engine::ExitCause::StoppedOnPanic,
        "the run ended on the panic of {what}"
    );
    assert!(
        stop.stop.is_some_and(|stop| stop.registry_ended_here),
        "stopped in order: {stop:?}"
    );
    assert_eq!(stop.exit_code(), std::process::ExitCode::FAILURE);
}

/// A system of a module that panics, under `task.panic.on_system = stop`, stops a host that
/// runs a conductor in order, from end to end (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the run of
/// the main track fails on the node of the system, the conductor gives it back to the facade,
/// which asks the stop on the panic; the run ends on its own with the cause `StoppedOnPanic`,
/// and the stop, in order, fails the exit.
#[test]
fn engine_stops_in_order_on_a_system_panic_when_on_system_is_stop_in_a_host() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent) = started_with(builder(&project, &PANICS_STOP), &CRASHING_LIST);
    stopped_in_order_on_panic(run_to_a_stop_on_panic(engine, lent), "the system");
}

/// A node of the template of the steps of the main track that panics stops a host that runs a
/// conductor in order, from end to end, whatever `task.panic.on_system` says (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// the run of the step fails on the node, of the origin `template`,
/// the conductor gives it back to the facade, which asks the stop on the panic; the run ends on
/// its own with the cause `StoppedOnPanic`, and the stop, in order, fails the exit.
#[test]
fn engine_stops_in_order_on_a_template_node_panic_in_a_host() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent, _declared) = watched(&project, &["--set=frame.idle.sleep=false"]);
    let _asked = t3dd_frame::step::panic_a_template_node_once();
    stopped_in_order_on_panic(
        run_to_a_stop_on_panic(engine, lent),
        "a node of the template",
    );
}

/// The entity the module that places one made in the world of the main track, at its
/// installation, before the first step.
static PLACED: Mutex<Option<t3dd_ecs::EntityHandle>> = Mutex::new(None);

/// Whether the module that places one saw the global placement of its entity computed by a
/// step of the main track: set only then, never when the thread that asks its service gives up.
static PLACED_SEEN: AtomicBool = AtomicBool::new(false);

/// Whether the module that places one is done: it saw its entity placed, or the thread that
/// asks its service gave up; that thread stops then.
static PLACED_DONE: AtomicBool = AtomicBool::new(false);

/// The services of the module that places one.
static PLACED_SERVES: AtomicU32 = AtomicU32::new(0);

/// What asks the service of the module that places one.
static PLACED_REQUESTER: Mutex<Option<t3dd_module::ServiceRequester>> = Mutex::new(None);

/// The placement the entity of the module that places one is born with.
fn placed_at() -> t3dd_ecs::spatial::Placement {
    t3dd_ecs::spatial::Placement {
        position: t3dd_math::WorldPosition::from_array([3.0, -2.0, 5.0]),
        ..t3dd_ecs::spatial::Placement::default()
    }
}

/// The placement the module that places one gives its entity at its first service, after its
/// birth: only a step computes the global placement of it.
fn moved_to() -> t3dd_ecs::spatial::Placement {
    t3dd_ecs::spatial::Placement {
        position: t3dd_math::WorldPosition::from_array([-7.0, 11.0, 2.0]),
        ..t3dd_ecs::spatial::Placement::default()
    }
}

/// Whether the module that places one moved its entity.
static PLACED_MOVED: AtomicBool = AtomicBool::new(false);

/// A module of the tests that places an entity in the world of the main track at its
/// installation, then, at each service, reads its global placement; once a step computed it, it
/// stops the engine.
struct Placer;

/// The module that places one, running.
struct PlacerRunning {
    commands: Arc<Registry>,
}

impl ModuleDefinition for Placer {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        keep_requester(context, &PLACED_REQUESTER);
        Ok(Box::new(PlacerRunning {
            commands: context.shared_commands(),
        }))
    }
}

impl PreparedModule for PlacerRunning {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        use t3dd_ecs::Component as _;
        let placed = ctx
            .world
            .create_now(&mut t3dd_ecs::ReflectedValues(&[(
                t3dd_ecs::spatial::Placement::DECL,
                &placed_at(),
            )]))
            .unwrap_or_else(|refused| panic!("the entity is placed: {refused}"));
        *PLACED.locked() = Some(placed);
        Ok(self)
    }
}

impl RunningModule for PlacerRunning {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if PLACED_DONE.load(Ordering::Relaxed) {
            return;
        }
        PLACED_SERVES.fetch_add(1, Ordering::Relaxed);
        let placed = *PLACED.locked();
        if let Some(placed) = placed
            && !PLACED_MOVED.load(Ordering::Relaxed)
        {
            ctx.world
                .insert_now(placed, moved_to())
                .unwrap_or_else(|refused| panic!("the entity is moved: {refused}"));
            PLACED_MOVED.store(true, Ordering::Relaxed);
            return;
        }
        let computed =
            placed.is_some_and(|placed| {
                let Ok(mut globals) = t3dd_ecs::query::QueryState::<
                    &t3dd_ecs::spatial::GlobalPlacement,
                >::new(ctx.world.types()) else {
                    return false;
                };
                let expected = t3dd_ecs::spatial::GlobalPlacement::of_root(&moved_to());
                ctx.world
                    .query(&mut globals, t3dd_ecs::change::WorldVersion(0))
                    .and_then(|run| run.get(placed).map(|held| *held))
                    .is_ok_and(|held| t3dd_ecs::SameBits::same_bits(&held, &expected))
            });
        if computed {
            PLACED_SEEN.store(true, Ordering::Relaxed);
            PLACED_DONE.store(true, Ordering::Relaxed);
            let _stop = self.commands.call(
                &mut interface_person(),
                CallRequest::json(EngineStopCommand::NAME, "{}"),
            );
        }
    }

    t3dd_module::stops_nothing!();
}

/// The module that places one, written by hand (`PresentModule::new`).
static PLACER: PresentModule = PresentModule {
    name: ModuleName("placer"),
    module: &Placer,
    ..WATCHER
};

/// The modules of a program of the tests whose module places an entity.
static PLACER_LIST: [&PresentModule; 1] = [&PLACER];

/// A world of a host holds the placement, as every world (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 6) and
/// the sets of the display: it publishes from its first step, its copy of `frame.publish`
/// installed, never refused for a missing one
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A21.16;
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
/// An entity placed before the first step, then moved, has its global
/// placement computed by a step of the main track, the propagation in its graph; the journal says
/// neither that the world publishes nothing nor that its copy is missing.
#[test]
fn a_host_world_publishes_its_first_step() {
    let _alone = alone();
    let project = Project::new(None);
    PLACED_SEEN.store(false, Ordering::Relaxed);
    PLACED_DONE.store(false, Ordering::Relaxed);
    PLACED_MOVED.store(false, Ordering::Relaxed);
    PLACED_SERVES.store(0, Ordering::Relaxed);
    let opened = journal_mark();
    // The main track never sleeps: it steps at its rate whatever its world holds.
    let (engine, lent) = started_with(
        builder(&project, &["--set=frame.idle.sleep=false"]),
        &PLACER_LIST,
    );
    // The service of the module asked until it is done, or the patience of the thread spent:
    // then the thread stops the engine itself, the entity never seen placed.
    run_until_asked(engine, lent, &PLACED_REQUESTER, &PLACED_DONE);
    assert!(
        PLACED_SEEN.load(Ordering::Relaxed),
        "the global placement computed by a step, in {} services",
        PLACED_SERVES.load(Ordering::Relaxed)
    );
    t3dd_journal::test_support::drain_until_idle();
    let written = t3dd_journal::test_support::lines_since(opened.0, opened.1);
    for code in [
        t3dd_frame::publish::codes::PUBLISH_ABSENT.as_str(),
        t3dd_frame::publish::codes::PUBLISH_SETTINGS_MISSING.as_str(),
    ] {
        assert!(
            written.iter().all(|line| !line.contains(code)),
            "{code}: {written:?}"
        );
    }
    *PLACED.locked() = None;
}

/// The classes the workers of service of the engine of `registry` asked, as `task.thread.list`
/// says them.
fn service_classes_of(registry: &Registry) -> Result<Vec<String>, String> {
    let listed = answer(registry, TaskThreadListCommand::NAME, "{}")
        .ok_or_else(|| String::from("task.thread.list waits"))?;
    let service = service_classes_requested(&listed)?;
    if service.is_empty() {
        return Err(format!("the host has no worker of service: {listed}"));
    }
    Ok(service)
}

/// A host that plays images never puts a worker of service at the class `idle` where the system
/// keeps such a thread off the cores for minutes under load (at least 600 s seen here) — macOS and the mobile systems of
/// Apple, whose quality of service `background` it is —, even when the project writes `idle`: the
/// floor of the class (`task.service_class_floor`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), which holds
/// for every host there, lifts it to `economy`. Elsewhere the class written is the class asked:
/// nothing changes under Linux and Windows. Fault seen failing: the floor not applied — the
/// workers of service asked `idle`.
#[test]
fn a_host_that_plays_images_puts_no_worker_of_service_at_the_held_class() {
    let _alone = alone();
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_class\" = \"idle\"\n",
    ));
    let (engine, lent, _) = watched(&project, &[]);
    let requested =
        driven(engine, lent, service_classes_of).unwrap_or_else(|said| panic!("{said}"));
    let lifted = if cfg!(target_vendor = "apple") {
        "economy"
    } else {
        "idle"
    };
    assert!(
        requested.iter().all(|class| class == lifted),
        "{requested:?}"
    );
}

/// The events a read of `event.read` gives of `topic` on `registry`, at once: `None` while it
/// answers no list.
fn events_read(registry: &Registry, topic: &str) -> Option<usize> {
    let read = answer(
        registry,
        EVENT_READ,
        &format!(r#"{{"topics":["{topic}"],"after":0}}"#),
    )?;
    read["result"]["events"].as_array().map(Vec::len)
}

/// A host with a conductor sorts its events (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): a `setting.set`
/// emits `setting.changed` in its lot of service, which sorts it at its return, and `event.read`
/// gives it. Fault posed: no sorter in the facade → the read gives nothing, and the driver's
/// patience fails.
#[test]
fn a_host_with_a_conductor_sees_setting_changed_through_event_read() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent, _) = watched(&project, &[]);
    driven(engine, lent, |lent| {
        // Read, so that its events are kept.
        let _kept = Heard::sorted_by_the_host(lent, &["setting.changed"])?;
        written_asleep(
            lent,
            SetCommand::NAME,
            r#"{"name":"command.list_limit","value":"2"}"#,
        )?;
        wait_until(lent, "event.read gives setting.changed", |lent| {
            events_read(lent, "setting.changed").is_some_and(|events| events > 0)
        })
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// How long the read of events of a test waits: far past the lot that numbers its event, so that
/// only a read never served waits it whole.
const EVENT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// A read of `topic` that waits on `registry`, for the events numbered after the newest of the
/// topic now: its source, and when it was asked.
fn a_read_waits(
    registry: &Registry,
    topic: &str,
) -> Result<(t3dd_command::CallSource, std::time::Instant), String> {
    let id = registry
        .topic(topic)
        .ok_or_else(|| format!("{topic} is declared"))?;
    let after = registry.read_newest(&[id], 1).last;
    let mut reader = interface_person();
    let read = format!(
        r#"{{"topics":["{topic}"],"after":{after},"wait_ms":{}}}"#,
        EVENT_WAIT.as_millis()
    );
    let waiting = registry
        .call(&mut reader, CallRequest::json(EVENT_READ, &read))
        .ready();
    if !waiting.is_some_and(|envelope| envelope.status == t3dd_command::Status::Pending) {
        return Err(String::from("the read does not wait"));
    }
    Ok((reader, std::time::Instant::now()))
}

/// The answer of the read of `setting.changed` `reader` waits for, taken as soon as it comes,
/// its patience spent at most (`Patience`): how long after `asked` the event of the write of
/// `command.list_limit` at 2 came, done, before the deadline. Other writers emit on the topic
/// at any time — the facts of the machine the pump of the scheduler or the reader of the memory
/// pressure gives, taken by the lot of the main track, maybe the lot of the write —: an answer
/// without the write is read past, by a read that waits again after its last event, within the
/// same deadline.
fn served_with_the_write(
    registry: &Registry,
    (reader, asked): (&mut t3dd_command::CallSource, std::time::Instant),
) -> Result<std::time::Duration, String> {
    let the_write = |words: &serde_json::Value| {
        let words: Option<Vec<u64>> = words
            .as_array()
            .map(|words| words.iter().filter_map(count_of).collect());
        words
            .as_deref()
            .and_then(t3dd_settings::commands::SettingChangedEvent::from_words)
            .is_some_and(|event| {
                event.cause == t3dd_settings::Cause::Write
                    && event.new == Some(t3dd_settings::SettingValue::Unsigned(2))
            })
    };
    let mut patience = Patience::new();
    let mut answered = None;
    loop {
        if let Some(answer) = answered.take().or_else(|| {
            registry
                .service_waits(reader)
                .first()
                .map(|envelope| envelope_json(registry, envelope))
        }) {
            let waited = asked.elapsed();
            let events = answer["result"]["events"].as_array();
            if answer["status"] != "done" || waited >= EVENT_WAIT || events.is_none() {
                return Err(format!("the read answered after {waited:?}: {answer}"));
            }
            if events.is_some_and(|events| events.iter().any(|event| the_write(&event["payload"])))
            {
                return Ok(waited);
            }
            let last = count_of(&answer["result"]["last"])
                .ok_or_else(|| format!("the read says its last event: {answer}"))?;
            // Read again after the last event: answered at once when the write is already
            // numbered, else waiting for it.
            let read = format!(
                r#"{{"topics":["setting.changed"],"after":{last},"wait_ms":{}}}"#,
                EVENT_WAIT.as_millis()
            );
            answered = registry
                .call(reader, CallRequest::json(EVENT_READ, &read))
                .ready()
                .filter(|envelope| envelope.status != t3dd_command::Status::Pending)
                .map(|envelope| envelope_json(registry, &envelope));
            continue;
        }
        if patience.spent(registry) {
            return Err(format!("the read: not answered within {}", patience.said()));
        }
        std::thread::sleep(DRIVER_LOOK);
    }
}

/// The answer of the read `reader` waits for, taken as soon as it comes, its patience spent at
/// most (`Patience`): how long after `asked` it came, done with one event, before its deadline.
fn served_with_one_event(
    registry: &Registry,
    (reader, asked): (&mut t3dd_command::CallSource, std::time::Instant),
) -> Result<std::time::Duration, String> {
    let mut patience = Patience::new();
    loop {
        if let Some(envelope) = registry.service_waits(reader).first() {
            let answer = envelope_json(registry, envelope);
            let events = answer["result"]["events"].as_array().map(Vec::len);
            let waited = asked.elapsed();
            return if answer["status"] == "done" && events == Some(1) && waited < EVENT_WAIT {
                Ok(waited)
            } else {
                Err(format!("the read answered after {waited:?}: {answer}"))
            };
        }
        if patience.spent(registry) {
            return Err(format!("the read: not answered within {}", patience.said()));
        }
        std::thread::sleep(DRIVER_LOOK);
    }
}

/// A read of `setting.changed` that waits, then a `setting.set` made after it, in a host with a
/// conductor: the lot of the write sorts its event at its return, which serves the read with
/// that event, well before its deadline (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Two events of
/// the topic emitted out of a lot first, as the facts of the machine may bring at any time, do
/// not hide it. Fault posed: no sorter in the facade → the read is answered at its deadline,
/// without an event.
#[test]
fn a_waiting_event_read_is_served_before_its_deadline_with_a_conductor() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent, _) = watched(&project, &[]);
    driven(engine, lent, |lent| {
        let _kept = Heard::sorted_by_the_host(lent, &["setting.changed"])?;
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        let (mut reader, asked) = a_read_waits(lent, "setting.changed")?;
        emitted_out_of_a_lot(lent, "setting.changed")?;
        emitted_out_of_a_lot(lent, "setting.changed")?;
        written_asleep(
            lent,
            SetCommand::NAME,
            r#"{"name":"command.list_limit","value":"2"}"#,
        )?;
        served_with_the_write(lent, (&mut reader, asked)).map(drop)
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// The waits of the conductor of `registry` that a wake ended, as `frame.status` says them.
fn wakes_woken(registry: &Registry) -> Result<u64, String> {
    Ok(ran_look(registry)?.conductor.cycle.tally.wakes_woken)
}

/// Emits one event of `topic` on `registry`, from the calling thread, out of any lot.
fn emitted_out_of_a_lot(registry: &Registry, topic: &str) -> Result<(), String> {
    let id = registry
        .topic(topic)
        .ok_or_else(|| format!("{topic} is declared"))?;
    let _emitted = registry.emit(
        id,
        TrackId::MAIN,
        t3dd_base::TickIndex(0),
        t3dd_command::InvocationId::NONE,
        [1; t3dd_command::EVENT_PAYLOAD_WORDS],
    );
    Ok(())
}

/// An event emitted on another thread than the conductor's, out of any lot, while the conductor
/// rests, wakes it — a wake ends its wait —, whose cycle sorts it at its end and launches no lot
/// for it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Fault posed: the wake of an emitter of
/// events that wakes nothing → the conductor asleep never sorts the event, and the driver's
/// patience fails.
///
/// The window counts only the lots the event causes. The start leaves work the conductor does not
/// wait for — the measure of the costs of the propagation on the workers of the frame, and the
/// lots that hand its costs to the world —, which a machine under load may keep from a core,
/// the conductor's own thread included, longer than any quiet a driver can wait for: a lot it
/// owes may then leave in the window. So the engine is settled first (`settled`): an event
/// emitted at a full rest brings the conductor to a cycle, after which nothing it owes is left —
/// a lot such a cycle launches is owed by the start, and the rest is waited for again. The event
/// under test is emitted only then, and its window admits no lot. The reading of the pressure of
/// memory is off, so that a change of the machine's pressure never gives the conductor a fact to
/// take in the window.
#[test]
fn an_event_emitted_out_of_a_lot_wakes_the_conductor_without_a_lot() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent, _) = watched(&project, &[PRESSURE_READING_OFF]);
    driven(engine, lent, |lent| {
        let mut heard = Heard::sorted_by_the_host(lent, &["job.progress"])?;
        settled(lent, &mut heard)?;
        let lots = event_window(lent, &mut heard)?;
        if lots != 0 {
            return Err(format!("the event ran {lots} lots of service"));
        }
        Ok(())
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// Fixed (test): the argument that turns the reading of the pressure of memory off
/// (`memory.pressure.poll_interval_ms` at 0).
const PRESSURE_READING_OFF: &str = "--set=memory.pressure.poll_interval_ms=0";

/// Emits one event of `job.progress` on `registry` once its engine is fully at rest
/// (`at_full_rest`), and waits until `heard` hears it sorted and the conductor wrote, at the end
/// of a cycle after the emission, a wait a wake ended since: the lots of service of the main track
/// launched in that window. The counts are read from a cycle the conductor ended after the wake,
/// never from one it has not written yet: a lot launched by the cycle the wake began is never
/// missed, and a conductor that a machine under load keeps from a core at the emission is waited
/// for: its wake is counted by the wait it ends.
fn event_window(registry: &Registry, heard: &mut Heard) -> Result<u64, String> {
    let _waits = at_full_rest(registry)?;
    let cycles = ran_look(registry)?.cycles();
    let lots = main_track_count(registry, "service_lots")?;
    let woken = wakes_woken(registry)?;
    emitted_out_of_a_lot(registry, "job.progress")?;
    let mut told = 0;
    wait_until(
        registry,
        "the event emitted out of a lot is sorted, and a wake ended a wait of the conductor",
        |registry| {
            told += heard.since(registry, 1).len();
            told > 0
                && ran_look(registry).is_ok_and(|now| now.cycles() > cycles)
                && wakes_woken(registry).is_ok_and(|now| now > woken)
        },
    )?;
    Ok(main_track_count(registry, "service_lots")?.saturating_sub(lots))
}

/// Fixed (test): the events `settled` emits at most. The start owes the conductor a short chain of
/// lots of service (the measure of the costs of the propagation handed, then its costs given to
/// the world, and what their returns bring); each event that meets one of them lets the chain go
/// on, however late the machine runs it, and the chain ends. Past this count, the events
/// themselves run lots.
const SETTLING_EVENTS_MOST: u32 = 16;

/// Settles the engine of `registry`: an event emitted at a full rest (`event_window`), until the
/// cycle it brings launches no lot — the conductor then owes nothing, every lot of the start
/// served —, `SETTLING_EVENTS_MOST` events at most.
fn settled(registry: &Registry, heard: &mut Heard) -> Result<(), String> {
    for _ in 0..SETTLING_EVENTS_MOST {
        if event_window(registry, heard)? == 0 {
            return Ok(());
        }
    }
    Err(format!(
        "the events ran lots of service: each of {SETTLING_EVENTS_MOST} events emitted at a full \
         rest met one"
    ))
}

/// Fixed (test): the longest interval between two passes at rest (`event.sort_interval_us`, its
/// highest bound), so that a read served past it is seen.
const LONGEST_SORT_INTERVAL_US: u64 =
    t3dd_command::settings::bounds::EVENT_SORT_INTERVAL_US_MOST as u64;

/// At rest, an event emitted on another thread serves a read of its topic that waits within the
/// interval between two passes at rest (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the conductor,
/// which waits for a wake alone, is woken by the emitter. Fault posed: an emitter that never
/// wakes a conductor waiting for a wake alone → the read answered at its deadline.
#[test]
fn a_waiting_event_read_at_rest_is_served_within_the_interval() {
    let _alone = alone();
    let project = Project::new(None);
    let interval = format!("--set=event.sort_interval_us={LONGEST_SORT_INTERVAL_US}");
    let (engine, lent, _) = watched(&project, &[&interval]);
    driven(engine, lent, |lent| {
        let _kept = Heard::sorted_by_the_host(lent, &["job.progress"])?;
        let _waits = at_rest(lent)?;
        let (mut reader, asked) = a_read_waits(lent, "job.progress")?;
        let woken = wakes_woken(lent)?;
        emitted_out_of_a_lot(lent, "job.progress")?;
        let waited = served_with_one_event(lent, (&mut reader, asked))?;
        // Woken by the emitter: a wake ended the wait, never its deadline nor a look.
        if wakes_woken(lent)? <= woken {
            return Err(String::from("no wake ended the wait of the conductor"));
        }
        if waited.as_micros() >= u128::from(LONGEST_SORT_INTERVAL_US) {
            return Err(format!(
                "the read served after {waited:?}, past the interval"
            ));
        }
        Ok(())
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// The module of the tests that holds the window of loading: it says each window done at its
/// service while `HOLDER_RELEASES` says so, and keeps its opener for the test.
struct Holder;

/// Whether the holder says the window done at its service.
static HOLDER_RELEASES: AtomicBool = AtomicBool::new(true);

/// The opener of the last preparation of the holder: what the test asks its service through.
static HOLDER_OPENER: Mutex<Option<t3dd_module::ModuleOpener>> = Mutex::new(None);

impl ModuleDefinition for Holder {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *LENT.locked() = Some(context.shared_commands());
        let opener = context.opener();
        *HOLDER_OPENER.locked() = Some(opener.clone());
        Ok(Box::new(Holding {
            hold: opener.loading_hold()?,
            watch: opener.loading_watch(),
        }))
    }
}

/// The holder running: its hold and its watch of the window.
struct Holding {
    hold: t3dd_module::LoadingHold,
    watch: t3dd_module::LoadingWatch,
}

impl PreparedModule for Holding {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Holding {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        if let t3dd_module::LoadingPhase::Open { epoch } = self.watch.phase()
            && HOLDER_RELEASES.load(Ordering::Acquire)
        {
            self.hold.done(epoch);
        }
    }
}

/// The holder, written by hand.
static HOLDER: PresentModule = PresentModule::new(
    ModuleName("holder"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &Holder,
);

/// The modules of a program of the tests that holds the window: the holder alone.
static HOLDING: [&PresentModule; 1] = [&HOLDER];

/// The final envelope of `engine.loading.open` called with `args` on `registry` — its plan alone
/// under `dry_run` —, as JSON: at once, or once its boundary answered it.
fn loading_opened(
    registry: &Registry,
    args: &str,
    dry_run: bool,
) -> Result<serde_json::Value, String> {
    final_answer(
        registry,
        EngineLoadingOpenCommand::NAME,
        args,
        dry_run,
        &mut || (),
    )
}

/// The window of loading as `engine.loading.status` says it: its number, and whether it is open.
fn loading_window(registry: &Registry) -> Option<(u64, bool)> {
    let status = answer(registry, EngineLoadingStatusCommand::NAME, "{}")?;
    Some((
        // A number of 64 bits is written as text in an answer.
        status["result"]["epoch"].as_str()?.parse().ok()?,
        status["result"]["open"].as_bool()?,
    ))
}

/// Fixed (test): the topics two windows tell, each opened and closed.
const TOPICS_OF_TWO_WINDOWS: usize = 4;

/// In a running engine, the window of loading goes by its commands and its topics: the first
/// window, held by a module, closes once it says it done; `engine.loading.open` opens the second,
/// of the kind asked; a second opening while it is held is refused with
/// `engine.loading_already_open`, its plan too; it closes once its module says it done; and
/// `engine.loading_opened` then `engine.loading_done` say each window, in order.
#[test]
fn the_window_of_loading_goes_by_its_commands_and_topics() {
    let _alone = alone();
    let project = Project::new(None);
    HOLDER_RELEASES.store(true, Ordering::Release);
    let (engine, lent) = started_with(builder(&project, &[]), &HOLDING);
    let mut heard =
        Heard::sorted_by_the_host(&lent, &["engine.loading_opened", "engine.loading_done"])
            .unwrap_or_else(|said| panic!("{said}"));
    driven(engine, lent, move |lent| {
        wait_until(lent, "the first window closes", |registry| {
            loading_window(registry) == Some((1, false))
        })?;
        HOLDER_RELEASES.store(false, Ordering::Release);
        let opened = loading_opened(lent, r#"{"reason":"t","kind":"in_play"}"#, false)?;
        if opened["result"]["epoch"] != "2" {
            return Err(format!("the second window opens: {opened}"));
        }
        wait_until(lent, "the second window is open", |registry| {
            loading_window(registry) == Some((2, true))
        })?;
        let again = loading_opened(lent, r#"{"reason":"again"}"#, false)?;
        if again["error"]["code"] != "engine.loading_already_open" {
            return Err(format!("a second opening is refused: {again}"));
        }
        let plan = loading_opened(lent, r#"{"reason":"again"}"#, true)?;
        if plan["error"]["code"] != "engine.loading_already_open" {
            return Err(format!("the plan of a second opening is refused: {plan}"));
        }
        HOLDER_RELEASES.store(true, Ordering::Release);
        HOLDER_OPENER
            .locked()
            .as_ref()
            .ok_or("the holder kept its opener")?
            .request_service();
        wait_until(lent, "the second window closes", |registry| {
            loading_window(registry) == Some((2, false))
        })?;
        // The window is closed as soon as the host decides it, at its service point; its topic is
        // told just after, and heard once the host sorted it: the four topics are awaited, never
        // read at the closing.
        let mut told: Vec<(usize, u64, u64)> = Vec::new();
        wait_until(
            lent,
            "the topics of the two windows are heard",
            |registry| {
                told.extend(heard.since(registry, EVENTS_READ_AT_MOST).into_iter().map(
                    |(topic, words)| (topic, words[0], if topic == 0 { words[2] } else { 0 }),
                ));
                told.len() >= TOPICS_OF_TWO_WINDOWS
            },
        )?;
        let kind_in_play = t3dd_tasks::WindowKind::InPlay.word();
        if told != [(0, 1, 0), (1, 1, 0), (0, 2, kind_in_play), (1, 2, 0)] {
            return Err(format!("the topics of the two windows, in order: {told:?}"));
        }
        Ok(())
    })
    .unwrap_or_else(|said| panic!("{said}"));
    drop(HOLDER_OPENER.locked().take());
}

/// Fixed (test): the values a hoarder keeps between two trims.
const HOARD: usize = 4_096;

/// Fixed (test): longer than the budget of a lot of service, so that a trim stops between the two
/// hoarders.
const SLOW_TRIM: std::time::Duration = std::time::Duration::from_millis(60);

/// What a hoarder saw at each of its trims: the scope, and the owners the lot had already
/// recorded.
static TRIMS_SEEN: [Mutex<Vec<(t3dd_alloc::TrimScope, usize)>>; 2] =
    [Mutex::new(Vec::new()), Mutex::new(Vec::new())];

/// Whether the trim of a hoarder lasts `SLOW_TRIM`.
static TRIM_SLOWLY: AtomicBool = AtomicBool::new(false);

/// The tags of the hoarders, the owners they record.
const HOARDS: [&str; 2] = ["hoarder_a.kept", "hoarder_b.kept"];

/// A module of the tests that keeps a buffer until a trim, by its place.
struct Hoarder(usize);

/// The hoarder on: its buffer, counted under its tag.
struct Hoarding {
    place: usize,
    kept: t3dd_alloc::FrameBuffer<u64>,
    account: t3dd_alloc::MemoryAccount,
}

impl ModuleDefinition for Hoarder {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *LENT.locked() = Some(context.shared_commands());
        TRIMS_SEEN[self.0].locked().clear();
        let account = t3dd_alloc::declare_account(HOARDS[self.0])
            .unwrap_or_else(|_| panic!("the tag of the hoarder is declared"));
        Ok(Box::new(Hoarding {
            place: self.0,
            kept: t3dd_alloc::FrameBuffer::new(account, HOARD),
            account,
        }))
    }
}

impl PreparedModule for Hoarding {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Hoarding {
    fn trim(
        &mut self,
        scope: t3dd_alloc::TrimScope,
        report: &mut t3dd_alloc::TrimReport,
        _gone: &mut t3dd_ecs::RoomToFree,
    ) {
        TRIMS_SEEN[self.place]
            .locked()
            .push((scope, report.given_back().len()));
        if TRIM_SLOWLY.load(Ordering::Relaxed) {
            std::thread::sleep(SLOW_TRIM);
        }
        if scope.covers_buffers() {
            let held = self.account.stats().reserved_bytes;
            self.kept = t3dd_alloc::FrameBuffer::new(self.account, 0);
            let left = self.account.stats().reserved_bytes;
            report.record(HOARDS[self.place], held - left);
        }
    }

    t3dd_module::stops_nothing!();
}

static HOARDER_A: PresentModule = PresentModule::new(
    ModuleName("hoarder_a"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &Hoarder(0),
);
static HOARDER_B: PresentModule = PresentModule::new(
    ModuleName("hoarder_b"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &Hoarder(1),
);

/// The modules of a program of the tests of the trims.
static HOARDERS: [&PresentModule; 2] = [&HOARDER_A, &HOARDER_B];

/// Fixed (test): the bytes a hoarder keeps.
fn hoard_bytes() -> u64 {
    u64::try_from(HOARD * size_of::<u64>()).unwrap_or(u64::MAX)
}

/// Runs an engine of the two hoarders, `more` in its arguments, while `drive` works on it; the
/// reading of the pressure off, so that no trim comes from the machine.
fn with_hoarders(
    more: &[&str],
    drive: impl FnOnce(&Registry) -> Result<(), String> + Send + 'static,
) {
    let _alone = alone();
    TRIM_SLOWLY.store(false, Ordering::Relaxed);
    let project = Project::new(None);
    let mut arguments = vec![PRESSURE_READING_OFF];
    arguments.extend_from_slice(more);
    let (engine, lent) = started_with(builder(&project, &arguments), &HOARDERS);
    driven(engine, lent, |lent| {
        wait_until(lent, "the hoarders are on", |lent| {
            HOARDS
                .iter()
                .all(|tag| tag_bytes(lent, tag) == hoard_bytes())
        })?;
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        drive(lent)
    })
    .unwrap_or_else(|said| panic!("{said}"));
}

/// The bytes the tag `name` holds, as `memory.tag.list` shows them.
fn tag_bytes(registry: &Registry, name: &str) -> u64 {
    let said = answer(registry, MemoryTagListCommand::NAME, "{}").unwrap_or_default();
    said["result"]["tags"]
        .as_array()
        .and_then(|tags| tags.iter().find(|tag| tag["name"] == name))
        .and_then(|tag| count_of(&tag["reserved_bytes"]))
        .unwrap_or(0)
}

/// The final answer of `memory.trim` with `args`, played by the run of the engine.
fn trimmed(registry: &Registry, args: &str) -> Result<serde_json::Value, String> {
    final_answer(registry, MemoryTrimCommand::NAME, args, false, &mut || ())
}

/// Fixed (test): the number of the person at the interface who asks the trims a test does not wait
/// for: beside `interface_person`, whose calls — `engine.stop` too — would bear the same numbers.
const TRIM_ASKER: u32 = 2;

/// Asks `memory.trim` with `args` as `asker` and does not wait: the invocation of the call. One
/// `asker` for the calls of a test, so that each bears its own number.
fn trim_not_awaited(
    registry: &Registry,
    asker: &mut t3dd_command::CallSource,
    args: &str,
) -> t3dd_command::InvocationId {
    invocation_of(registry.call(asker, CallRequest::json(MemoryTrimCommand::NAME, args)))
}

/// Simulates the pressure `level`, the main track asleep first, and waits for the answer.
fn simulate_level(registry: &Registry, level: &str) -> Result<(), String> {
    written_asleep(
        registry,
        MemoryPressureSimulateCommand::NAME,
        &format!(r#"{{"level": "{level}"}}"#),
    )
}

/// The bytes the owner `name` gave back in the answer `said` of `memory.trim`; none when it is
/// not named.
fn given_by(said: &serde_json::Value, name: &str) -> Option<u64> {
    said["result"]["owners"]
        .as_array()?
        .iter()
        .find(|owner| owner["owner"] == name)
        .and_then(|owner| count_of(&owner["bytes"]))
}

/// The state of the part `name` in the answer `said` of `memory.trim`.
fn part_of(said: &serde_json::Value, name: &str) -> Option<String> {
    said["result"]["parts"]
        .as_array()?
        .iter()
        .find(|part| part["part"] == name)
        .and_then(|part| part["state"].as_str())
        .map(str::to_owned)
}

/// The scopes the hoarder `place` was trimmed with.
fn scopes_seen(place: usize) -> Vec<t3dd_alloc::TrimScope> {
    TRIMS_SEEN[place]
        .locked()
        .iter()
        .map(|(scope, _)| *scope)
        .collect()
}

/// `memory.trim` answers once the trim is done, with what each owner gave back, and the memory
/// read after shows it gone.
#[test]
fn memory_trim_then_status_shows_what_each_owner_gave_back() {
    with_hoarders(&[], |lent| {
        let said = trimmed(lent, "{}")?;
        assert_eq!(said["status"], "done", "{said}");
        assert_eq!(said["result"]["scope"], "all", "{said}");
        for tag in HOARDS {
            assert_eq!(given_by(&said, tag), Some(hoard_bytes()), "{said}");
            assert_eq!(tag_bytes(lent, tag), 0, "{tag} after the answer");
        }
        let owners = said["result"]["owners"].as_array().cloned();
        let sum: u64 = owners
            .unwrap_or_default()
            .iter()
            .filter_map(|owner| count_of(&owner["bytes"]))
            .sum();
        assert_eq!(
            count_of(&said["result"]["total_bytes"]),
            Some(sum),
            "{said}"
        );
        for (part, state) in [("arenas", "asked"), ("pools", "done"), ("buffers", "done")] {
            assert_eq!(part_of(&said, part).as_deref(), Some(state), "{said}");
        }
        let status = answer(lent, MemoryStatusCommand::NAME, "{}").unwrap_or_default();
        assert!(status["result"]["tagged_bytes"].is_string(), "{status}");
        Ok(())
    });
}

/// A trim the budget of the lot cuts between two modules goes on at the next lot: the answer
/// waits for its end, and counts each module once.
#[test]
fn memory_trim_over_several_lots_counts_each_owner_once() {
    with_hoarders(&[], |lent| {
        TRIM_SLOWLY.store(true, Ordering::Relaxed);
        let said = trimmed(lent, "{}")?;
        for (place, tag) in HOARDS.iter().enumerate() {
            assert_eq!(given_by(&said, tag), Some(hoard_bytes()), "{said}");
            assert_eq!(
                *TRIMS_SEEN[place].locked(),
                [(t3dd_alloc::TrimScope::All, 0)],
                "{tag}: once, in a lot where no other module had recorded"
            );
        }
        Ok(())
    });
}

/// Two trims of different scopes asked one after the other, neither awaited, each get the answer
/// of their own scope.
#[test]
fn two_trims_asked_together_each_get_their_own_answer() {
    with_hoarders(&[], |lent| {
        let mut asker = interface_person_numbered(TRIM_ASKER);
        let mut ask = |args: &str| trim_not_awaited(lent, &mut asker, args);
        let asked = [
            ("pools", ask(r#"{"scope": "pools"}"#)),
            ("buffers", ask(r#"{"scope": "buffers"}"#)),
        ];
        // One reader for both: an answer met while looking for the other is kept.
        let mut answers = KeptAnswers::default();
        for (scope, invocation) in asked {
            let said = final_of(
                lent,
                MemoryTrimCommand::NAME,
                invocation,
                &mut answers,
                &mut || (),
            )?;
            assert_eq!(said["status"], "done", "{said}");
            assert_eq!(said["result"]["scope"], scope, "{said}");
            let buffers = (scope == "buffers").then(hoard_bytes);
            assert_eq!(given_by(&said, HOARDS[0]), buffers, "{said}");
        }
        let mut seen = scopes_seen(0);
        seen.sort_by_key(|scope| scope.as_str());
        assert_eq!(
            seen,
            [t3dd_alloc::TrimScope::Buffers, t3dd_alloc::TrimScope::Pools]
        );
        Ok(())
    });
}

/// Fixed (test): the longest delay of the nudge of the allocator
/// (`memory.release.nudge_delay_ms`, its highest bound).
const LONGEST_NUDGE: std::time::Duration = std::time::Duration::from_secs(60);

/// A trim whose nudge waits when the engine stops is answered — done, or cancelled by the stop —,
/// and the stop does not wait for the nudge. Fault posed: `TrimAsks::close` that does nothing →
/// the stop lasts the delay of the nudge.
#[test]
fn a_trim_asked_before_the_stop_is_answered() {
    let _alone = alone();
    TRIM_SLOWLY.store(false, Ordering::Relaxed);
    let project = Project::new(None);
    let delay = format!(
        "--set=memory.release.nudge_delay_ms={}",
        LONGEST_NUDGE.as_millis()
    );
    let arguments: [&str; 3] = [PRESSURE_READING_OFF, "--set=memory.release.on=trim", &delay];
    let (engine, lent) = started_with(builder(&project, &arguments), &HOARDERS);
    let kept = Arc::clone(&lent);
    let (asked, _run, engine) = run_driven(engine, lent, |lent| {
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        let mut heard = Heard::sorted_by_the_host(lent, &["memory.trimmed"])?;
        let invocation = trim_not_awaited(lent, &mut interface_person_numbered(TRIM_ASKER), "{}");
        wait_until(lent, "the trim is served", |lent| {
            !heard.since(lent, 1).is_empty()
        })?;
        // Only the nudge is left, which waits its delay.
        Ok((invocation, std::time::Instant::now()))
    });
    let _report = engine.stop();
    let (invocation, stopped_at) = asked.unwrap_or_else(|said| panic!("{said}"));
    let lasted = stopped_at.elapsed();
    assert!(
        lasted < LONGEST_NUDGE / 2,
        "the stop waited for the nudge: {lasted:?}"
    );
    let said = KeptAnswers::default()
        .take_final(&kept, invocation)
        .unwrap_or_else(|| panic!("the trim is left without an answer"));
    assert_ne!(said.status, t3dd_command::Status::Pending);
}

/// `memory.trimmed` tells each trim, asked or set off by the pressure, and
/// `memory.pressure.changed` each change of the level in force, with the words their
/// declarations say.
#[test]
fn the_trims_and_the_levels_are_told_by_their_topics() {
    with_hoarders(&[], |lent| {
        let topics = ["memory.trimmed", "memory.pressure.changed"];
        let mut heard = Heard::sorted_by_the_host(lent, &topics)?;
        let said = trimmed(lent, r#"{"scope": "buffers"}"#)?;
        for level in ["critical", "none"] {
            simulate_level(lent, level)?;
        }
        let mut told: [Vec<[u64; 3]>; 2] = [Vec::new(), Vec::new()];
        wait_until(lent, "the two trims and the two levels are told", |lent| {
            for (topic, words) in heard.since(lent, EVENTS_READ_AT_MOST) {
                told[topic].push([words[0], words[1], words[2]]);
            }
            told.iter().all(|events| events.len() >= 2)
        })?;
        let [trims, levels] = told;
        let owners = said["result"]["owners"].as_array().map_or(0, Vec::len);
        let scope = |scope: t3dd_alloc::TrimScope| u64::from(scope.byte());
        let asked = [
            scope(t3dd_alloc::TrimScope::Buffers),
            count_of(&said["result"]["total_bytes"]).unwrap_or(0),
            u64::try_from(owners).unwrap_or(u64::MAX),
        ];
        assert!(asked[1] >= 2 * hoard_bytes(), "{said}");
        assert_eq!(trims[0], asked, "the trim asked, as its answer says it");
        assert_eq!(trims[1][0], scope(t3dd_alloc::TrimScope::All));
        assert_eq!(trims.len(), 2, "{trims:?}");
        let level = |level: t3dd_alloc::MemoryPressure| u64::from(level.code());
        let normal = level(t3dd_alloc::MemoryPressure::Normal);
        let critical = level(t3dd_alloc::MemoryPressure::Critical);
        assert_eq!(levels, [[critical, normal, 1], [normal, critical, 0]]);
        Ok(())
    });
}

/// A pressure that comes and goes trims once per `memory.arena.high_water_window_s`, so that the
/// images do not make again what each trim gave back; a higher level trims at once; the window
/// over, the pressure trims again.
#[test]
fn a_pressure_that_comes_and_goes_trims_once_a_window() {
    with_hoarders(&["--set=memory.arena.high_water_window_s=3600"], |lent| {
        let trims = || scopes_seen(0).len();
        for _ in 0..3 {
            simulate_level(lent, "warning")?;
            wait_until(lent, "the first rise trims", |_| trims() >= 1)?;
            simulate_level(lent, "none")?;
        }
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        assert_eq!(trims(), 1, "each return of the pressure trimmed");
        simulate_level(lent, "critical")?;
        wait_until(lent, "a higher level trims", |_| trims() == 2)?;
        written_asleep(
            lent,
            SetCommand::NAME,
            r#"{"name":"memory.arena.high_water_window_s","value":"0.1"}"#,
        )?;
        let mut simulated = Ok(());
        wait_until(lent, "the window over, a return trims", |lent| {
            simulated = simulate_level(lent, "none").and_then(|()| simulate_level(lent, "warning"));
            simulated.is_err() || trims() >= 3
        })?;
        simulated?;
        // A pressure that never leaves the levels that trim: it rises again all the same.
        let trimmed_so_far = trims();
        let mut simulated = Ok(());
        wait_until(lent, "a rise from warning to critical trims", |lent| {
            simulated =
                simulate_level(lent, "critical").and_then(|()| simulate_level(lent, "warning"));
            simulated.is_err() || trims() >= trimmed_so_far + 2
        })?;
        simulated
    });
}

/// A simulated pressure trims every running module, once for a pressure that lasts, again when it
/// rises.
#[test]
fn a_simulated_pressure_trims_every_running_module() {
    with_hoarders(&[], |lent| {
        let simulate = |level: &str| simulate_level(lent, level);
        let trimmed = |times: usize| {
            wait_until(lent, "every module is trimmed", |_| {
                (0..HOARDS.len()).all(|place| scopes_seen(place).len() == times)
            })
        };
        simulate("warning")?;
        trimmed(1)?;
        // Lots go on under the same pressure: it trims no more.
        for workers in ["2", "1"] {
            written_asleep(
                lent,
                SetCommand::NAME,
                &format!(r#"{{"name":"task.service_workers","value":"{workers}"}}"#),
            )?;
        }
        trimmed(1)?;
        simulate("critical")?;
        trimmed(2)?;
        simulate("none")
    });
}

/// `memory.trim.on_pressure` at `never`: no pressure trims.
#[test]
fn a_pressure_trims_nothing_when_the_setting_is_off() {
    with_hoarders(&["--set=memory.trim.on_pressure=never"], |lent| {
        for level in ["warning", "critical", "none"] {
            simulate_level(lent, level)?;
        }
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        assert_eq!(scopes_seen(0), []);
        assert_eq!(tag_bytes(lent, HOARDS[0]), hoard_bytes());
        Ok(())
    });
}

/// The level `memory.pressure.get` says: in force, then simulated.
fn pressure_said(registry: &Registry) -> (String, String) {
    let said = answer(registry, MemoryPressureGetCommand::NAME, "{}").unwrap_or_default();
    let text = |field: &str| {
        said["result"][field]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    (text("level"), text("simulated"))
}

/// `memory.pressure.simulate` and `setting.fact.simulate` write one value, which either gives
/// back.
#[test]
fn pressure_simulate_is_fact_simulate() {
    with_hoarders(&["--set=memory.trim.on_pressure=never"], |lent| {
        let read = pressure_said(lent).0;
        let simulate = |args: &str| {
            final_answer(
                lent,
                MemoryPressureSimulateCommand::NAME,
                args,
                false,
                &mut || (),
            )
        };
        // Simulating the level read changes no fact, yet holds the pressure: said done.
        let facts = format!(r#"{{"facts":[{{"name":"memory.pressure","value":"{read}"}}]}}"#);
        for status in ["done", "unchanged"] {
            let said = final_answer(lent, FactSimulateCommand::NAME, &facts, false, &mut || ())?;
            assert_eq!(said["status"], status, "{said}");
        }
        assert_eq!(pressure_said(lent), (read.clone(), read.clone()));
        let _back = simulate(r#"{"level": "none"}"#)?;
        let critical = (String::from("critical"), String::from("critical"));
        let said = simulate(r#"{"level": "critical"}"#)?;
        assert_eq!(said["result"]["previous"], "none", "{said}");
        assert_eq!(pressure_said(lent), critical);
        // Given back by the other command: the fact was the settings' own.
        written_asleep(
            lent,
            FactClearCommand::NAME,
            r#"{"names":["memory.pressure"]}"#,
        )?;
        assert_eq!(pressure_said(lent), (read.clone(), String::new()));
        written_asleep(
            lent,
            FactSimulateCommand::NAME,
            r#"{"facts":[{"name":"memory.pressure","value":"warning"}]}"#,
        )?;
        let said = simulate(r#"{"level": "critical"}"#)?;
        assert_eq!(said["result"]["previous"], "warning", "{said}");
        let _back = simulate(r#"{"level": "none"}"#)?;
        assert_eq!(pressure_said(lent), (read, String::new()));
        let refused = simulate("{}")?;
        assert_eq!(
            refused["error"]["code"], "command.invalid_arguments",
            "{refused}"
        );
        Ok(())
    });
}

/// `none` gives the reading of the machine back, to the memory and to the settings.
#[test]
fn pressure_simulate_none_gives_the_reading_back() {
    with_hoarders(&["--set=memory.trim.on_pressure=never"], |lent| {
        let read = pressure_said(lent);
        for level in ["critical", "none"] {
            simulate_level(lent, level)?;
        }
        assert_eq!(pressure_said(lent), read);
        Ok(())
    });
}

/// The scope `allocator` is refused while `memory.release.on` is `never`, its default, with the
/// reason; nothing is trimmed.
#[test]
fn memory_trim_allocator_is_refused_while_release_is_never() {
    with_hoarders(&["--set=memory.release.on=never"], |lent| {
        let said = trimmed(lent, r#"{"scope": "allocator"}"#)?;
        assert_eq!(
            said["error"]["code"], "memory.release_unavailable",
            "{said}"
        );
        assert!(
            said["error"].to_string().contains("memory.release.on"),
            "the refusal names the setting: {said}"
        );
        assert_eq!(scopes_seen(0), []);
        Ok(())
    });
}

/// With `memory.release.on` at `trim`, the scope `allocator` answers after the nudge of the
/// global allocator, the other scopes first.
#[test]
fn memory_trim_allocator_answers_after_the_nudge() {
    with_hoarders(&["--set=memory.release.on=trim"], |lent| {
        let said = trimmed(lent, r#"{"scope": "allocator"}"#)?;
        assert_eq!(said["status"], "done", "{said}");
        assert_eq!(given_by(&said, HOARDS[0]), Some(hoard_bytes()), "{said}");
        assert_eq!(
            part_of(&said, "allocator").as_deref(),
            Some("done"),
            "{said}"
        );
        Ok(())
    });
}

/// A dry run of `memory.trim` frees nothing and says so: the bytes its plan expects back are those of
/// its arenas, which a worker at rest barely uses, and none is counted as removed. Faults this test is
/// made to see: a plan that frees, the bytes given back counted as removed, and those bytes left out.
#[test]
fn memory_trim_dry_run_frees_nothing() {
    /// Fixed (test): the first chunk of each arena, far above what a stage of this host uses.
    const ARENA_BYTES: u64 = 1 << 20;
    let arenas = format!("--set=memory.arena.initial_bytes={ARENA_BYTES}");
    with_hoarders(&[&arenas], |lent| {
        let said = final_answer(lent, MemoryTrimCommand::NAME, "{}", true, &mut || ())?;
        assert!(
            said.get("error").is_none_or(serde_json::Value::is_null),
            "{said}"
        );
        wait_until(lent, "the main track falls asleep", main_track_asleep)?;
        for (place, tag) in HOARDS.iter().enumerate() {
            assert_eq!(scopes_seen(place), [], "{said}");
            assert_eq!(tag_bytes(lent, tag), hoard_bytes(), "{said}");
        }
        let plan = |field: &str| said["result"][field].as_str().unwrap_or_default();
        assert_eq!(plan("bytes_removed"), "0", "{said}");
        let given_back: u64 = plan("bytes_given_back").parse().unwrap_or(0);
        assert!(given_back > ARENA_BYTES / 2, "{said}");
        let expected = format!("arenas: about {} bytes", plan("bytes_given_back"));
        let arenas = said["result"]["changes"][0].as_str().unwrap_or_default();
        assert!(arenas.starts_with(&expected), "{said}");
        Ok(())
    });
}

/// The final envelope of `name` called with `args` on `host`, a host without a track whose lots the
/// test plays.
fn answered_by_lots(host: &mut RunningHost, name: &str, args: &str) -> serde_json::Value {
    let commands = Arc::clone(host.commands());
    final_answer(&commands, name, args, false, &mut || {
        let _report = host.service_loop().lot();
    })
    .unwrap_or_else(|said| panic!("{said}"))
}

/// In a host without a track, `memory.trim` answers and says each part: the arenas are asked of
/// their workers, the pools and the buffers have no world.
#[test]
fn memory_trim_in_a_host_without_a_track_says_each_scope() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&[], &[]);
    let mut trim = |args: &str| answered_by_lots(&mut host, MemoryTrimCommand::NAME, args);
    let all = trim("{}");
    for (part, state) in [
        ("arenas", "asked"),
        ("pools", "without_object"),
        ("buffers", "without_object"),
    ] {
        assert_eq!(part_of(&all, part).as_deref(), Some(state), "{all}");
    }
    let arenas = trim(r#"{"scope": "arenas"}"#);
    assert_eq!(part_of(&arenas, "arenas").as_deref(), Some("asked"));
    assert_eq!(part_of(&arenas, "pools"), None, "{arenas}");
}

/// In a host without a track, `memory.release.on` at `trim`, the scope `allocator` answers after
/// the nudge of the global allocator, the parts without a world said so (request 318).
#[test]
fn memory_trim_allocator_answers_in_a_host_without_a_track() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&["--set=memory.release.on=trim"], &[]);
    let said = answered_by_lots(
        &mut host,
        MemoryTrimCommand::NAME,
        r#"{"scope": "allocator"}"#,
    );
    assert_eq!(said["status"], "done", "{said}");
    for (part, state) in [("allocator", "done"), ("pools", "without_object")] {
        assert_eq!(part_of(&said, part).as_deref(), Some(state), "{said}");
    }
}

/// A shipped game refuses to simulate a level of pressure: it reads the pressure of its machine,
/// which stays as it was (request 318).
#[test]
fn pressure_simulate_is_refused_in_a_shipped_game() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = common::started(start(HostLaunch {
        kind: HostKind::Game,
        profile: HostProfile::ShippedGame,
        // No folder of project: it is the author's.
        arguments: user_fact_arguments(project.root()).into(),
        ..project.launching(&[], &[])
    }));
    let before = pressure_said(host.commands());
    let said = answered_by_lots(
        &mut host,
        MemoryPressureSimulateCommand::NAME,
        r#"{"level": "critical"}"#,
    );
    assert_eq!(
        said["error"]["code"], "command.unsupported_in_mode",
        "{said}"
    );
    assert_eq!(pressure_said(host.commands()), before);
}

/// `memory.pool.list` names each pool alive by its tag, keeps one tag when asked, and forgets a
/// pool gone.
#[test]
fn pool_list_names_every_pool_by_tag() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    let pool = |tag: &'static str| {
        let account = t3dd_alloc::declare_account(tag)
            .unwrap_or_else(|_| panic!("the tag {tag} is declared"));
        t3dd_alloc::Pool::<u64>::new(
            account,
            t3dd_alloc::PoolLimits {
                layout: t3dd_alloc::PoolLayout::Blocks,
                slots_per_block: 16,
                initial_blocks: 1,
                max_blocks: 4,
                overflow: t3dd_alloc::PoolOverflow::Refuse,
            },
        )
        .unwrap_or_else(|_| panic!("the pool of {tag} is made"))
    };
    let tags = |args: &str| {
        let said = answer(host.commands(), MemoryPoolListCommand::NAME, args).unwrap_or_default();
        said["result"]["pools"]
            .as_array()
            .map(|pools| {
                pools
                    .iter()
                    .filter_map(|pool| pool["tag"].as_str().map(str::to_owned))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(|| panic!("the pools are listed: {said}"))
    };
    let (first, second) = (pool("test.pool_list.first"), pool("test.pool_list.second"));
    let every = tags("{}");
    for tag in ["test.pool_list.first", "test.pool_list.second"] {
        assert!(every.iter().any(|listed| listed == tag), "{every:?}");
    }
    let one = r#"{"tag": "test.pool_list.first"}"#;
    assert_eq!(tags(one), ["test.pool_list.first"]);
    drop(first);
    assert_eq!(tags(one), Vec::<String>::new());
    drop(second);
}
