//! What the tests of this crate and of the programs built on the facade share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates; docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md): the launch of a host of a test, its project and the
//! three folders of the user given as facts, so that nothing of the person running the tests is
//! read or written. The folder itself, removed at the end of the test, is the caller's
//! (`t3dd_base::test_support::TestFolder`). And what a test reads of a running engine through
//! its commands: its loop in one answer of `frame.status`, its workers awake, and the wait for
//! its rest, written once for the tests of the crate and its programs of tests.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use t3dd_base::{EngineError, ErrorCode, HostKind, HostSet, ModuleName};
use t3dd_command::{CallRequest, CallSource, Registry, Status};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
};
use t3dd_reflect::Reflect;
use t3dd_settings::fact_names::{USER_CACHE_DIR, USER_CONFIG_DIR, USER_DATA_DIR};

/// The three facts of the folders of the user, each with the name of its folder under the folder
/// of a test.
const USER_FOLDERS: [(&str, &str); 3] = [
    (USER_CONFIG_DIR, "config"),
    (USER_DATA_DIR, "data"),
    (USER_CACHE_DIR, "cache"),
];

/// The three folders of the user of a launch of a test under `folder`, by the name of their fact:
/// configuration, data, cache, in this order. Nothing is made.
pub fn user_folders(folder: &Path) -> [(&'static str, PathBuf); 3] {
    USER_FOLDERS.map(|(fact, name)| (fact, folder.join(name)))
}

/// The folder of configuration of the user of a launch of a test under `folder`.
pub fn user_config_folder(folder: &Path) -> PathBuf {
    let [(_, config), _, _] = USER_FOLDERS;
    folder.join(config)
}

/// The three folders of the user under `folder` given as facts (`--fact=name=path`), nothing made.
/// A path is written as a text, unquoted: an absolute path never reads as a value of JSON, so it
/// is read back as the text it is on every system, the separators of Windows included.
pub fn user_fact_arguments(folder: &Path) -> [String; 3] {
    user_folders(folder).map(|(fact, path)| format!("--fact={fact}={}", path.display()))
}

/// The threads past which the copies saturate, given to every host of a test: none runs the series
/// of copies that measures it, which would take 128 MiB and the workers of the frame beside each
/// test. A test of that measure takes it out of its arguments.
pub const COPY_SATURATION_GIVEN: &str = "--fact=memory.copy_saturation_threads=4";

/// The arguments of a launch of a test on the project `project`, then `more`: the folder of the
/// project and the three folders of the user under `folder` (absolute) made, those given as
/// facts, and `COPY_SATURATION_GIVEN`. A failure of the test, said, when a folder cannot be made.
pub fn launch_arguments(folder: &Path, project: &Path, more: &[&str]) -> Vec<String> {
    let made = user_folders(folder).map(|(_, path)| path);
    for path in made.iter().map(PathBuf::as_path).chain([project]) {
        if let Err(error) = std::fs::create_dir_all(path) {
            panic!("the folder of a test {} is made: {error}", path.display());
        }
    }
    let mut arguments = vec![String::from("--project"), project.display().to_string()];
    arguments.extend(user_fact_arguments(folder));
    arguments.push(COPY_SATURATION_GIVEN.to_owned());
    arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
    arguments
}

/// The answer of the preparation of a module of the tests that is only declared: a host without a
/// track never prepares it, and a test that would is told so.
pub fn never_prepared() -> Result<Box<dyn PreparedModule>, EngineError> {
    Err(EngineError::new(
        t3dd_module::codes::STEP_FAILED,
        t3dd_base::message!("a module only declared is never prepared"),
    ))
}

/// A tie of the module of the links of the tests: its target gone, its source goes too.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, t3dd_ecs::Component)]
#[reflect(name = "bonds.tie")]
#[component(relation(targets = "one", on_target_destroyed = "destroy_source"))]
struct Tie;

/// A thread of the module of the links of the tests, under a key of its own: kept dangling.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, t3dd_ecs::Component)]
#[reflect(name = "bonds.thread")]
#[component(relation(
    targets = "many",
    on_target_destroyed = "keep_dangling",
    setting_key = "threads"
))]
struct Thread;

/// The components of the module of the links of the tests.
static BOND_TYPES: t3dd_ecs::ComponentSet = t3dd_ecs::component_set!(bonds: Tie, Thread);

/// A module of the tests that declares two types of link, and nothing else: `bonds.tie`, under its
/// own name as its key, and `bonds.thread`, under the key `threads`.
struct Bonds;

impl ModuleDefinition for Bonds {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.components(&BOND_TYPES);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        never_prepared()
    }
}

/// The module of the links of the tests, for a host of tools or of an editor.
static BONDS: PresentModule = PresentModule::new(
    ModuleName("bonds"),
    &[],
    HostSet::of(&[HostKind::Tool, HostKind::Editor]),
    &Bonds,
);

/// The modules of a host of the tests of the setting of the links (`ecs.relation.*`): the module
/// of the links of the tests alone, only declared.
pub static WITH_BONDS: [&PresentModule; 1] = [&BONDS];

/// The answer of `name` called with `args` by `source` on `registry`, read as `T`: `None` when
/// the command says `unavailable` (a loop before its first cycle) or, for `task.worker.list`, that
/// its scheduler stops; any other answer — a call that waits, a failure, a result of another
/// form — is an error that says it, so that a wait never falls back on the clock unseen.
fn read_now<T: Reflect, R>(
    registry: &Registry,
    source: &mut CallSource,
    (name, args): (&str, &str),
    absent: &[ErrorCode],
    read: impl FnOnce(&T) -> R,
) -> Result<Option<R>, String> {
    let Some(envelope) = registry.call(source, CallRequest::json(name, args)).ready() else {
        return Err(format!("{name} waits for a boundary: it answers at once"));
    };
    if envelope.status != Status::Done {
        return match &envelope.error {
            Some(error) if absent.contains(&error.0.code) => Ok(None),
            error => Err(format!("{name} fails: {error:?}")),
        };
    }
    envelope
        .result_as::<T>()
        .map(|result| Some(read(result)))
        .ok_or_else(|| format!("{name} answers a result of another form"))
}

/// What a test reads of the conductor of a running engine in one answer of `frame.status`.
#[derive(Clone, Debug)]
pub struct LoopLook {
    /// The conductor, as its last cycle left it.
    pub conductor: t3dd_frame::commands::ConductorEntry,
    /// Whether its main track sleeps.
    pub asleep: bool,
    /// The instant the next step of its main track is due, when it is due at one, in
    /// nanoseconds.
    pub step_due_ns: Option<u64>,
}

impl LoopLook {
    /// Its cycles.
    pub fn cycles(&self) -> u64 {
        self.conductor.cycle.tally.cycles
    }

    /// The waits it ended, at a deadline or woken.
    pub fn waits(&self) -> u64 {
        let tally = &self.conductor.cycle.tally;
        tally.wakes_at_deadline + tally.wakes_woken
    }

    /// Its lots in flight.
    pub fn in_flight(&self) -> u64 {
        self.conductor.cycle.in_flight
    }
}

/// What the conductor of the engine of `registry` says of itself in one answer of
/// `frame.status`, called by `source`; `None` before its first cycle. Any other failure is an
/// error that says it.
pub fn loop_look(registry: &Registry, source: &mut CallSource) -> Result<Option<LoopLook>, String> {
    read_now(
        registry,
        source,
        (t3dd_frame::commands::FrameStatusCommand::NAME, "{}"),
        &[t3dd_command::codes::UNAVAILABLE],
        |status: &t3dd_frame::commands::FrameStatus| {
            let main = status.tracks.iter().find(|track| track.main);
            LoopLook {
                conductor: status.conductor.clone(),
                asleep: main.is_some_and(|main| main.state == "asleep"),
                step_due_ns: main.and_then(|main| main.due_at_ns),
            }
        },
    )
}

/// `loop_look`, the loop past its first cycle: a loop that never ran one is an error that says it.
pub fn ran_loop_look(registry: &Registry, source: &mut CallSource) -> Result<LoopLook, String> {
    loop_look(registry, source)?
        .ok_or_else(|| String::from("frame.status: the loop has run no cycle yet"))
}

/// Whether the main track of the engine of `registry` sleeps, as `frame.status` says it to
/// `source` (`loop_look`): not before the first cycle, nor when the status answers wrong.
pub fn main_asleep(registry: &Registry, source: &mut CallSource) -> bool {
    loop_look(registry, source).is_ok_and(|look| look.is_some_and(|look| look.asleep))
}

/// The workers of the family `family` (`frame` or `service`) of the engine of `registry` awake,
/// as `task.worker.list` lists them to `source`: at work, or searching — woken, a core given or
/// not yet —; none when its scheduler stops or is gone. A worker gone or leaving is not counted.
/// Any other answer is an error that says it: a wait that could not read the workers would fall
/// back on the clock unseen.
pub fn workers_awake(
    registry: &Registry,
    source: &mut CallSource,
    family: &str,
) -> Result<usize, String> {
    let awake = read_now(
        registry,
        source,
        (
            t3dd_tasks::TaskWorkerListCommand::NAME,
            &format!(r#"{{"family":"{family}"}}"#),
        ),
        &[
            t3dd_tasks::codes::STOPPING,
            t3dd_command::codes::UNAVAILABLE,
        ],
        |list: &t3dd_tasks::WorkerList| {
            list.workers
                .iter()
                .filter(|worker| worker.state == "running" || worker.state == "searching")
                .count()
        },
    )?;
    Ok(awake.unwrap_or(0))
}

/// What a rest of an engine counts: the waits its conductor ended, or its cycles.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RestCount {
    /// The waits ended, at a deadline or woken.
    Waits,
    /// The cycles.
    Cycles,
}

/// How a test waits for an engine at rest.
pub struct RestWait<'a> {
    /// What the rest counts, and gives back.
    pub count: RestCount,
    /// Whether nothing may be left in flight: no lot of the conductor out, no worker of the frame
    /// or of the service awake. Work the conductor does not wait for — a lot of service still
    /// out while its track sleeps, the measure of the costs of the propagation the start posted
    /// on the workers of the frame, the pump of the scheduler on those of the service — may end
    /// long after the conductor fell quiet on a machine under load, and wake it then.
    pub full: bool,
    /// How long the rest lasts, its count the same, before it is taken.
    pub quiet: Duration,
    /// The pause between two looks.
    pub look: Duration,
    /// Whether the wait is spent, and what it says of itself then: the bound of the caller.
    pub spent: &'a mut dyn FnMut() -> Option<String>,
}

/// Waits until the engine of `registry`, read by `source`, rests as `wait` asks: its main track
/// asleep, its count the same and, for a full rest, nothing left in flight, for `wait.quiet`.
/// The count, then; an error past the bound of `wait`, or when a list answers wrong.
pub fn at_rest(
    registry: &Registry,
    source: &mut CallSource,
    wait: RestWait<'_>,
) -> Result<u64, String> {
    let mut seen = None;
    let mut since = Instant::now();
    loop {
        std::thread::sleep(wait.look);
        let look = loop_look(registry, source)?;
        let count = look.as_ref().map(|look| match wait.count {
            RestCount::Waits => look.waits(),
            RestCount::Cycles => look.cycles(),
        });
        let rests = match look {
            Some(look) if look.asleep && count == seen => {
                !wait.full
                    || (look.in_flight() == 0
                        && workers_awake(registry, source, "frame")? == 0
                        && workers_awake(registry, source, "service")? == 0)
            }
            _ => false,
        };
        if !rests {
            seen = count;
            since = Instant::now();
        } else if let Some(count) = seen.filter(|_| since.elapsed() >= wait.quiet) {
            return Ok(count);
        }
        if let Some(said) = (wait.spent)() {
            return Err(format!("the loop never rests: {seen:?} counted, {said}"));
        }
    }
}
