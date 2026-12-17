//! What the facade owes the commands of the world (docs/design/core.md amendment 49): their set
//! inscribed in a host with a conductor only; the declarations of the types of the world
//! published with the registry of the commands, with their freeze, which the main world takes and
//! which `world.types.reload` reads; the frame workers of each level said in `cpu.levels`. Each
//! test starts a host on a project of its own (`common::Project`); the tests run one at a time.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program starts hosts on projects of its own"
)]
mod common;

use std::sync::{Arc, Mutex};

use t3dd_base::NO_MODULES;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName};
use t3dd_command::test_support::{KeptAnswers, envelope_json, interface_person};
use t3dd_command::{CallRequest, CallTicket, Registry};
use t3dd_ecs::{Component, ComponentDecl, ComponentSet, FrozenTypes, TypeRegistry};
use t3dd_engine::EngineStopCommand;
use t3dd_module::{
    BuildMark, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule, ServiceContext, StartOutput,
};

use self::common::{Project, alone, wait_for_value};

/// A component the module of the tests declares: a type of the world that is not of the socle.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "lender.mark")]
struct Mark {
    count: u32,
}

impl Component for Mark {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Mark>();
}

/// The components of the module of the tests.
static MARKS: ComponentSet = ComponentSet {
    module: "lender",
    components: &[Mark::DECL],
};

/// The registry of commands lent to the last preparation of the module of the tests.
static LENT: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

/// The module of the tests: it declares a component, and keeps the registry of commands its
/// preparation is lent.
struct Lender;

impl ModuleDefinition for Lender {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.components(&MARKS);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *LENT.locked() = Some(context.shared_commands());
        Ok(Box::new(Lender))
    }
}

impl PreparedModule for Lender {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Lender {
    t3dd_module::trims_nothing!();

    t3dd_module::stops_nothing!();
}

/// The module of the tests, written by hand (`PresentModule::new`).
static LENDER: PresentModule = PresentModule::new(
    ModuleName("lender"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &Lender,
);

/// The modules of a program of the tests: the lender alone.
static PRESENT: [&PresentModule; 1] = [&LENDER];

/// An engine with a conductor on `project`, the lender present, its arguments then `more`:
/// started, with the registry of commands lent to the preparation of the lender.
fn engine(project: &Project, more: &[&str]) -> (t3dd_engine::Engine, Arc<Registry>) {
    let started = t3dd_engine::EngineBuilder::new(HostKind::Game, t3dd_base::HostProfile::Headless)
        .arguments(project.arguments(more))
        .modules(&PRESENT, NO_MODULES, BuildMark(""))
        .start()
        .unwrap_or_else(|error| panic!("the engine starts: {}", t3dd_engine::error_text(&error)));
    let lent = LENT
        .locked()
        .take()
        .unwrap_or_else(|| panic!("the lender was prepared"));
    (started, lent)
}

/// Asks the stop of the engine of its registry when dropped: the thread that calls during a run
/// ends the run whatever ends it, a panic included.
struct StopOnDrop(Arc<Registry>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let _stop = self.0.call(
            &mut interface_person(),
            CallRequest::json(EngineStopCommand::NAME, "{}"),
        );
    }
}

/// Runs `engine` while a thread calls `calls` on `lent`, then stops it; what `calls` gave, once
/// the run ended as asked and the engine stopped.
fn during_run<T: Send + 'static>(
    mut engine: t3dd_engine::Engine,
    lent: Arc<Registry>,
    calls: impl FnOnce(&Registry) -> T + Send + 'static,
) -> T {
    let caller = std::thread::spawn(move || {
        let stopper = StopOnDrop(lent);
        calls(&stopper.0)
    });
    let run = engine
        .run()
        .unwrap_or_else(|error| panic!("the run ends: {}", t3dd_engine::error_text(&error)));
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    let called = caller
        .join()
        .unwrap_or_else(|_| panic!("the thread that calls ends"));
    let _report = engine.stop();
    called
}

/// The final answer of `registry` to `name` with `args`, as JSON, within the bound of a wait of
/// the tests (`common::wait_for_value`).
fn answered(registry: &Registry, name: &str, args: &str) -> serde_json::Value {
    let invocation = match registry.call(&mut interface_person(), CallRequest::json(name, args)) {
        CallTicket::Ready(envelope) => return envelope_json(registry, &envelope),
        CallTicket::Queued(invocation) => invocation,
    };
    let mut answers = KeptAnswers::default();
    let envelope = wait_for_value(name, || answers.take_final(registry, invocation));
    envelope_json(registry, &envelope)
}

/// The names of the commands of the world (`t3dd_ecs::commands::SET`).
fn world_commands() -> impl Iterator<Item = &'static str> {
    t3dd_ecs::commands::SET
        .commands
        .iter()
        .map(|command| command.name)
}

/// The commands of the world are in the catalogue of a host with a conductor, which lends worlds
/// by its tracks, and in none of a host without a track, where each would only answer
/// `command.unavailable`.
#[test]
fn world_commands_are_listed_with_a_conductor_only() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    for name in world_commands() {
        assert!(
            host.commands().find(name).is_none(),
            "{name} is not offered without a conductor"
        );
    }
    drop(host);
    let (engine, lent) = engine(&project, &[]);
    for name in world_commands() {
        assert!(
            lent.find(name).is_some(),
            "{name} is offered with a conductor"
        );
    }
    drop(lent);
    let _report = engine.stop();
}

/// A host with a conductor publishes the declarations of the types of the world — those of the
/// socle, of the step and of each module present — and their freeze: the freeze holds the same
/// types at the same keys as the declarations frozen again, the main world holds those very
/// types, and `world.types.reload` finds nothing to renumber.
#[test]
fn the_published_declarations_freeze_into_the_types_of_the_main_world() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent) = engine(&project, &[]);
    let declarations = t3dd_command::published::<TypeRegistry>(&lent)
        .unwrap_or_else(|| panic!("the declarations are published"));
    let frozen = t3dd_command::published::<FrozenTypes>(&lent)
        .unwrap_or_else(|| panic!("their freeze is published"));
    let again = declarations
        .freeze()
        .unwrap_or_else(|refused| panic!("the declarations freeze: {refused}"));
    let names = |types: &FrozenTypes| -> Vec<&'static str> {
        types.keys().map(|key| types.name_of(key)).collect()
    };
    assert_eq!(
        names(frozen),
        names(&again),
        "the same types at the same keys"
    );
    assert!(
        frozen.key_of::<Mark>().is_some(),
        "the component of the module is declared"
    );
    let mut published = names(frozen);
    published.sort_unstable();
    let listed = during_run(engine, lent, |registry| {
        answered(registry, "component.list", "{}")
    });
    let mut in_world: Vec<&str> = listed["result"]["types"]
        .as_array()
        .unwrap_or_else(|| panic!("component.list gives its types: {listed}"))
        .iter()
        .filter_map(|row| row["name"].as_str())
        .collect();
    in_world.sort_unstable();
    assert_eq!(
        in_world, published,
        "the main world holds the types published"
    );
}

/// `world.types.reload`, in a running host, finds the declarations the facade published: the
/// same as those of the main world, nothing to renumber, every type kept.
#[test]
fn types_reload_finds_the_published_declarations() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent) = engine(&project, &[]);
    let types = t3dd_command::published::<FrozenTypes>(&lent)
        .unwrap_or_else(|| panic!("the freeze of the types is published"))
        .len();
    let reloaded = during_run(engine, lent, |registry| {
        answered(registry, "world.types.reload", "{}")
    });
    assert_eq!(reloaded["status"], "done", "{reloaded}");
    assert_eq!(reloaded["result"]["rekeyed"], false, "{reloaded}");
    assert_eq!(
        reloaded["result"]["types"].as_u64(),
        u64::try_from(types).ok(),
        "{reloaded}"
    );
}

/// The frame workers `cpu.levels` says, all levels together, in the answer of
/// `setting.fact.list` `facts`.
fn frame_workers_said(facts: &serde_json::Value) -> u64 {
    let levels = facts["result"]["facts"]
        .as_array()
        .and_then(|facts| facts.iter().find(|fact| fact["name"] == "cpu.levels"))
        .unwrap_or_else(|| panic!("cpu.levels is listed: {facts}"));
    serde_json::from_str::<serde_json::Value>(
        levels["value"]
            .as_str()
            .unwrap_or_else(|| panic!("cpu.levels has a value: {levels}")),
    )
    .ok()
    .and_then(|value| value.as_array().cloned())
    .unwrap_or_else(|| panic!("cpu.levels is a list: {levels}"))
    .iter()
    .filter_map(|level| level["frame_workers"].as_u64())
    .sum()
}

/// The frame workers that run and do not leave, in the answer of `task.worker.list` `workers`.
fn frame_workers_running(workers: &serde_json::Value) -> u64 {
    let running = workers["result"]["workers"]
        .as_array()
        .unwrap_or_else(|| panic!("task.worker.list gives its workers: {workers}"))
        .iter()
        .filter(|worker| worker["role"] == "frame" && worker["state"] != "leaving")
        .count();
    u64::try_from(running).unwrap_or(u64::MAX)
}

/// A running host says in `cpu.levels` the frame workers its scheduler placed: as many as it
/// runs, whatever their levels.
#[test]
fn a_running_host_says_its_frame_workers_in_its_levels() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent) = engine(&project, &[]);
    let (facts, workers) = during_run(engine, lent, |registry| {
        (
            answered(registry, "setting.fact.list", "{}"),
            answered(registry, "task.worker.list", "{}"),
        )
    });
    let running = frame_workers_running(&workers);
    assert!(running > 0, "the host runs frame workers: {workers}");
    assert_eq!(
        frame_workers_said(&facts),
        running,
        "cpu.levels says each frame worker on its level: {facts}"
    );
}

/// Fixed (test): the frame workers the person gives in `cpu.levels`, more than the host runs.
const GIVEN_FRAME_WORKERS: u64 = 13;

/// Fixed (test): one level of sixteen cores given by the person, with `GIVEN_FRAME_WORKERS` frame
/// workers on it.
const GIVEN_LEVELS: &str = r#"--fact=cpu.levels=[{"name":"p","available":16,"max":16,"l1d_bytes":65536,"l2_bytes":4194304,"cores_per_l2":4,"frame_workers":13}]"#;

/// The frame workers the person gives in `cpu.levels` win over those the scheduler placed: at
/// the start, and after `task.frame_workers` written in a running host.
#[test]
fn frame_workers_given_by_the_person_are_kept() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, lent) = engine(&project, &[GIVEN_LEVELS]);
    let (at_start, after_write) = during_run(engine, lent, |registry| {
        let at_start = answered(registry, "setting.fact.list", "{}");
        let written = answered(
            registry,
            "setting.set",
            r#"{"name":"task.frame_workers","value":"1"}"#,
        );
        assert_eq!(written["status"], "done", "{written}");
        wait_for_value("one frame worker", || {
            (frame_workers_running(&answered(registry, "task.worker.list", "{}")) == 1)
                .then_some(())
        });
        // Two passes of service after the workers changed: any fact the pump would push is
        // taken by then.
        let _first = answered(registry, "setting.fact.list", "{}");
        (at_start, answered(registry, "setting.fact.list", "{}"))
    });
    assert_eq!(
        frame_workers_said(&at_start),
        GIVEN_FRAME_WORKERS,
        "{at_start}"
    );
    assert_eq!(
        frame_workers_said(&after_write),
        GIVEN_FRAME_WORKERS,
        "{after_write}"
    );
}
