//! The start of a host (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md §3.7), in this order: the hold of the waker of the
//! journal, before anything of the process is touched (one host runs at a time in a process);
//! the profiler client of an instrumented build; the clocks before any thread of the engine, the seed of the tables, the facts of the machine read
//! once and replaced by the facts given; the registry of settings built with every set; the
//! files read through the storage, then the command line; the registry frozen; its catalogue
//! and its search; the values of layer 0 (memory, journal, names), so that the arenas of the
//! scheduler are made with their policy; the scheduler; the registry of commands built (the sets
//! of the foundation, of the program and of the modules, in this order; the handle of the
//! scheduler, the place of the file of the player and the state of the host published) and frozen;
//! the settings service; the values of the commands and the energy. A
//! start refused says its error, its code and its hint; nothing is served.

pub mod arguments;
pub mod error;
pub mod facts;
pub mod files;
pub(crate) mod limits;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::task::Waker;
use t3dd_settings::fact_names::{
    CPU_LEVELS, DEVICE_CLASS, MEMORY_ALLOWED_BYTES, MEMORY_COPY_SATURATION_THREADS,
    MEMORY_TOTAL_BYTES, USER_CONFIG_DIR,
};

use t3dd_alloc::rules::BUDGET_BYTES_LOWEST;
use t3dd_alloc::{MachineMemoryFacts, MemoryRuleFacts, PressureWatcher, read_machine_memory_facts};
use t3dd_base::{
    CodeList, HostKind, HostProfile, MonotonicClock, NanoDuration, SessionSeed, ThreadStopwatch,
    TrackId,
};
use t3dd_collections::{ContentHash, drawn_bits, install_hash_seed, unseeded_tables};
use t3dd_command::{
    BoundaryReads, CallSource, Capabilities, Effect, FilesGuard, Grants,
    HostFacts as CommandHostFacts, NoDocuments, PlayerTable, RegistryBuilder, ShippedOutput,
    StorageBackend, StoragePath, StorageRoot,
};
use t3dd_ecs::{FrozenTypes, TypeRegistry};
use t3dd_journal::{IdleWakerHold, hold_idle_waker};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{
    FileSettings, SETTING_COMMANDS, SettingsCatalog, SettingsSearch, SettingsService,
};
use t3dd_settings::file::{FileLimits, SettingsFileError, UserFilePlace};
use t3dd_settings::{
    DeclIndex, DefaultContext, FactSet, FactValue, FileLayer, ParsedSettingsFile, RegistrySettings,
    SettingSetDecl, SettingValue, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry,
    Source, VersionOut, value_before_freeze,
};
use t3dd_tasks::{Scheduler, SchedulerHandle, TASK_SET};
use t3dd_topology::{CpuQuota, CpuTopology, EnergyState, read_energy_state, read_topology};
use t3dd_user_folders::read_user_folders;

use self::arguments::{Launched, project_folder, read_arguments};
use self::error::EngineError;
use self::facts::{
    HostFacts, UNREAD_DEVICE_CLASS, clock_resolution, given_topology, machine_facts,
    quota_topology_facts, read_topology_facts,
};
use self::files::{
    FilesRead, Reader, host_storage, out_of_the_session, session_path, set_aside_player_file,
};
use self::limits::MemoryWatcher;
use crate::engine_commands::codes::{CodeTable, FOUNDATION_LISTS};
use crate::engine_commands::{FOUNDATION_SET, FoundationFacts, STOP_COMMAND, StopAsk};
use crate::events::HostSorter;
use crate::host::{FileRefused, HOST_SET, HostState, HostStateHandle, LaunchGrants, SetsOfProgram};
use crate::run::{self, DeclaredModules};
use crate::service_only::{
    FacadeTrack, JournalWaker, Lent, LoopWaker, PlayerWaker, RegistryWaker, ServiceOnlyLoop,
    ServiceOnlyWorld, forget_posted_drain, lot_rate,
};
use crate::settings::apply::{ChangedParts, FoundationInForce};
use crate::settings::boundary::BOUNDARY_READER;
use crate::settings::command::{CommandPlaySettings, CommandSettings};
use crate::settings::foundation::{EngineSettings, StopSettings};
use crate::settings::memory::PRESSURE_READING_OFF;
use crate::settings::{command_sets, foundation, inscribe_every_set, memory_sets, resolved};
use crate::signals::SignalWatch;
use crate::tasks::{
    EnergyFollower, FIRST_SAME_LEVEL_RATIO, scheduler_config, start_scheduler,
    topology_after_freeze,
};
use crate::working::working_folder;
use t3dd_base::KnownModule;
use t3dd_frame::commands::StatusBoard;
use t3dd_frame::service::ServiceNode;
use t3dd_module::{BuildMark, ModuleHost, PresentModule};

/// What the program of a host gives the facade at launch.
pub struct HostLaunch {
    /// The kind of the host.
    pub kind: HostKind,
    /// Its profile of launch.
    pub profile: HostProfile,
    /// Its arguments, the name of the program left out.
    pub arguments: Vec<String>,
    /// The sets of the crates the facade does not link (`mcp.*` for the settings host).
    pub sets: &'static [&'static SettingSetDecl],
    /// The commands, the codes and the main track of the program; `ProgramCommands::NONE` brings
    /// none (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    pub program: ProgramCommands,
}

/// What the program of a host brings to the one registry of commands of its process
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): its sets of commands, inscribed after those of the
/// foundation and before those of the modules; its lists of error codes, in the table of the codes
/// of the host under its kind; and who holds the main track. Data of the launch, the structure of
/// the program, not a behaviour: given as `sets` are.
#[derive(Clone, Copy)]
pub struct ProgramCommands {
    /// The sets of commands of the program.
    pub sets: &'static [&'static t3dd_command::CommandSet],
    /// The lists of error codes of the program.
    pub codes: &'static [&'static CodeList],
    /// Who opens and serves the main track.
    pub main_track: MainTrackHolder,
}

impl ProgramCommands {
    /// Neither a set nor a code, the main track left to the facade: a host as it was before.
    pub const NONE: Self = Self {
        sets: &[],
        codes: &[],
        main_track: MainTrackHolder::Facade,
    };
}

/// Fixed (structure): the number of the track a program holds beside the main one
/// (`MainTrackHolder::Beside`): the first after the main track, which a conductor sets aside at its
/// start, before any other track is born.
pub(crate) const PROGRAM_TRACK: TrackId = TrackId::from_raw(TrackId::MAIN.to_raw() + 1);

/// Who opens and serves the main track, and whether the program holds a track of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainTrackHolder {
    /// The facade opens and serves the main track: a world without entities, on the thread of the
    /// host.
    Facade,
    /// The program opens it before any server (`ServedBy::program_track_opener`), serves its
    /// boundary on its own thread, and closes it before `serve` returns. Refused with a conductor,
    /// which holds the main track (`engine.main_track_held`).
    Program,
    /// The host holds the main track — its conductor, or the facade without one —, and the program
    /// holds a track of its own beside it: the commands of its sets play there by default, on its
    /// thread, and no step nor image waits for them (`ServedBy::program_track_opener`, the
    /// `ServedBy` of a host with a conductor given by `Engine::served`).
    Beside,
}

/// What a host that runs a conductor adds to its launch, filled by
/// `EngineBuilder`: the modules present, in the order of the start, the directory of every
/// module of the engine, the build mark, the seed of the session when one is given, and the
/// values the program offers its modules.
pub(crate) struct ConductorLaunch {
    /// The modules present, in the order of the start.
    pub(crate) present: &'static [&'static PresentModule],
    /// Every module of the engine.
    pub(crate) directory: &'static [KnownModule],
    /// The build mark of the program, published with the registry of commands.
    pub(crate) mark: BuildMark,
    /// The seed of the session given by the program; none: `id.session_seed`, else the entropy.
    pub(crate) seed: Option<SessionSeed>,
    /// The values the program offers the modules that take them, each under its name
    /// (`EngineBuilder::host_offer`); none by default.
    pub(crate) host_offers: Vec<(&'static str, Box<dyn core::any::Any + Send>)>,
    /// The nodes the program lays in the graph of service of every track
    /// (`EngineBuilder::service_node`); none by default.
    pub(crate) service_nodes: Vec<Arc<dyn ServiceNode>>,
}

impl ConductorLaunch {
    /// The modules it runs, as the start declares them.
    fn modules(&self) -> ModuleList {
        ModuleList {
            present: self.present,
            directory: self.directory,
        }
    }
}

/// The modules a start declares (couture A): those present, in the order of the start, and the
/// directory of every module of the engine.
#[derive(Clone, Copy)]
pub(crate) struct ModuleList {
    /// The modules present, in the order of the start.
    pub(crate) present: &'static [&'static PresentModule],
    /// Every module of the engine.
    pub(crate) directory: &'static [KnownModule],
}

/// The modules of a start, when it has some: declared only, in a host without a track,
/// or run by the conductor of the host. One sequence of steps serves the three starts.
#[derive(Clone, Copy)]
enum StartModules<'a> {
    /// Declared, never prepared nor served: their host is let go just after their sets are
    /// inscribed, the setting each names as its `stop_wait` kept to be checked after the freeze.
    Declared(ModuleList),
    /// Run by the conductor of the host.
    Run(&'a ConductorLaunch),
}

impl<'a> StartModules<'a> {
    /// The modules the start declares.
    fn list(self) -> ModuleList {
        match self {
            StartModules::Declared(list) => list,
            StartModules::Run(conductor) => conductor.modules(),
        }
    }

    /// What the conductor adds, when one runs them.
    fn conductor(self) -> Option<&'a ConductorLaunch> {
        match self {
            StartModules::Declared(_) => None,
            StartModules::Run(conductor) => Some(conductor),
        }
    }
}

/// A step of the start, marked when it is done, in the order it came: what `boot_order_holds`
/// reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootStep {
    /// The monotonic clock started, the journal given the clock.
    Clocks,
    /// The seed of the tables drawn.
    HashSeed,
    /// The facts of the machine read.
    FactsRead,
    /// The registry of settings built with every set.
    SetsInscribed,
    /// The sets and the keys of the modules inscribed, their host born before the sets of the
    /// engine: a host given modules, with a conductor or declaring them only.
    ModulesDeclared,
    /// The files read.
    FilesRead,
    /// The registry of settings frozen.
    SettingsFrozen,
    /// The host of the modules checked, and born again on the resolved values when they differ
    /// from those of its first birth: a host with a conductor only.
    ModuleHostBorn,
    /// The facts given by `setting.facts_override` applied.
    FactsGiven,
    /// The facts of the memory read again, the physical memory unread and its setting changed.
    MemoryReread,
    /// The topology read again, its setting changed.
    TopologyReread,
    /// The catalogue and the search of the settings frozen.
    CatalogFrozen,
    /// The values of layer 0 put in force: the memory, the journal, the names.
    LayerZeroApplied,
    /// The scheduler started.
    SchedulerStarted,
    /// The registry of commands frozen.
    CommandsFrozen,
    /// The settings service built.
    ServiceBuilt,
    /// The values of the commands and the energy put in force.
    CommandValuesApplied,
}

/// The readings of the machine the start made: each kind of fact is read once, and again
/// only when a setting asks it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MachineReads {
    /// The readings of the memory.
    pub memory: u32,
    /// The readings of the topology of the cores.
    pub topology: u32,
    /// The readings of the energy.
    pub energy: u32,
}

impl MachineReads {
    /// The facts of the memory, read and counted here.
    fn memory(&mut self, unread_total_bytes: u64) -> MachineMemoryFacts {
        self.memory += ONE_READING;
        read_machine_memory_facts(unread_total_bytes)
    }

    /// The topology of the cores, read and counted here.
    pub(crate) fn topology(
        &mut self,
        line_bytes: u32,
        page_bytes: u32,
        same_level_ratio: f64,
    ) -> Result<CpuTopology, t3dd_topology::TopologyError> {
        self.topology += ONE_READING;
        read_topology(line_bytes, page_bytes, same_level_ratio)
    }

    /// The energy, read and counted here.
    fn energy(&mut self) -> EnergyState {
        self.energy += ONE_READING;
        read_energy_state()
    }
}

/// A host started, before it serves.
pub struct RunningHost {
    pub(crate) service_loop: ServiceOnlyLoop,
    pub(crate) grants: LaunchGrants,
    /// The number of the source of calls of the agent of the server, taken from the registry.
    pub(crate) agent: u32,
    /// The sets the program passed, then those of the modules it declares.
    pub(crate) sets: Arc<[&'static SettingSetDecl]>,
    pub(crate) resolved: Vec<Box<dyn Reflect>>,
    /// The modules the program declares, each with whether it starts on.
    pub(crate) modules_on: Box<[(t3dd_base::ModuleName, bool)]>,
    pub(crate) steps: Vec<BootStep>,
    pub(crate) reads: MachineReads,
    pub(crate) threads: Arc<Mutex<Vec<t3dd_tasks::DedicatedThread>>>,
    /// The hold of the waker of the journal, taken at the first step of the start: one host
    /// runs at a time in the process. Never read, only let go; the last field, so that it is
    /// let go after the loop: with the host dropped unserved, or once the stop is done
    /// (`serve_and_report` leaves it to the end of its scope).
    pub(crate) _journal_wake: IdleWakerHold,
}

impl RunningHost {
    /// The steps of the start, in their order.
    pub fn boot_steps(&self) -> &[BootStep] {
        &self.steps
    }

    /// The readings of the machine the start made.
    pub fn machine_reads(&self) -> MachineReads {
        self.reads
    }

    /// The loop of the host, to run lots by hand (a test) or to read.
    pub fn service_loop(&mut self) -> &mut ServiceOnlyLoop {
        &mut self.service_loop
    }

    /// The registry of settings.
    pub fn settings(&self) -> &SettingsRegistry {
        self.service_loop.lent.service.registry()
    }

    /// The settings service, as the loop lends it.
    pub fn settings_service(&mut self) -> &mut SettingsService {
        &mut self.service_loop.lent.service
    }

    /// The registry of commands.
    pub fn commands(&self) -> &Arc<t3dd_command::Registry> {
        &self.service_loop.commands
    }

    /// The scheduler.
    pub fn scheduler(&self) -> &Arc<Scheduler> {
        &self.service_loop.scheduler
    }

    /// The state of the host.
    pub fn state(&self) -> &Arc<HostState> {
        &self.service_loop.state
    }
}

/// Fixed (structure): the first step of the main track.
const FIRST_STEP: u64 = 0;
/// Fixed (format): the invocation of an entry of the registry no call made.
const NO_INVOCATION: u64 = 0;
/// Fixed (structure): one reading of a kind of fact.
const ONE_READING: u32 = 1;

/// Puts the seed of the seeded tables, drawn once: the host whose call put it says, once per
/// process, how many seeded tables were made before it (`engine.hash_seed_late`); a host that
/// finds it put says nothing, the first said all. The start goes on: nothing is wrong, those
/// tables are less protected against keys chosen to collide.
fn install_the_hash_seed() {
    if !install_hash_seed(drawn_bits()) {
        return;
    }
    let late = unseeded_tables();
    if late > 0 {
        t3dd_journal::journal!(
            warn,
            "engine",
            "{}: {}: seeded tables made before the seed of the tables was put, each with a seed of its own, less protected against keys chosen to collide",
            error::HASH_SEED_LATE.as_str(),
            late
        );
    }
}

/// What is written before the freeze: the command line, and the files read so far.
struct Written<'a> {
    /// The arguments of the launch.
    launched: &'a Launched,
    /// The files of the project and of the session, parsed.
    files: &'a [ParsedSettingsFile],
    /// The names of the settings.
    index: &'a DeclIndex,
    /// The facts the rules of the defaults read.
    facts: &'a FactSet,
}

impl Written<'_> {
    /// The value the setting `name` takes from what is written so far, as the registry will
    /// resolve it.
    fn value(&self, name: &str) -> Option<SettingValue> {
        value_before_freeze(
            self.index,
            self.files,
            &self.launched.read.settings,
            self.facts,
            name,
        )
    }

    /// The text the setting `name` takes from what is written so far, taken as it is: no copy
    /// of its own; none when it is empty.
    fn text(&self, name: &str) -> Option<Box<str>> {
        match self.value(name) {
            Some(SettingValue::Text(text)) if !text.is_empty() => Some(text),
            _ => None,
        }
    }
}

/// The limits of a file of settings before the freeze, as the sources written so far set them
/// (`setting.file_max_depth`, `setting.file_max_bytes`).
fn limits_before_freeze(written: &Written<'_>) -> FileLimits {
    let whole = |name| {
        written
            .value(name)
            .and_then(|value| value.as_unsigned())
            .and_then(|value| u32::try_from(value).ok())
    };
    FileLimits::of(
        whole("setting.file_max_depth").unwrap_or(FileSettings::FILE_MAX_DEPTH_DEFAULT),
        whole("setting.file_max_bytes").unwrap_or(FileSettings::FILE_MAX_BYTES_DEFAULT),
    )
}

/// The place of the file of the player: the file `setting.user_file` names for a shipped game;
/// one file per project under `setting.dev_user_dir` for every other host, the project named
/// by its folder until the manifest of a project gives its identity. Computed once the files of
/// the project and of the session are read, so that both settings take effect as they are
/// declared.
fn player_place(
    project: &Path,
    written: &Written<'_>,
    context: DefaultContext,
) -> Option<UserFilePlace> {
    if context.profile == HostProfile::ShippedGame {
        let file = written.text("setting.user_file")?;
        return StoragePath::new(StorageRoot::User, &file).map(UserFilePlace::at);
    }
    // Empty where the system gives no folder of configuration, or where an author says none:
    // no place.
    let folder = written.text("setting.dev_user_dir")?;
    let identity = project.file_name()?.to_str()?;
    UserFilePlace::development(&folder, identity)
}

/// The place of the file for all the projects of the person: `setting.all_projects_file` under the
/// root `user`, on a host that has that source (`Source::read_by`); none on any other host, or
/// when the setting is empty (no such source: nothing read).
fn all_projects_place(written: &Written<'_>, context: DefaultContext) -> Option<StoragePath> {
    // A host that never reads the file says nothing of its setting.
    if !Source::AllProjects.read_by(context.profile) {
        return None;
    }
    // The text is the one the reader admitted: a place refused by the pattern of the setting
    // never comes here (`--set` refuses the start with its argument, a line of a file of the
    // session is refused at its place and the default holds, its file read).
    let text = written.text("setting.all_projects_file")?;
    t3dd_settings::commands::all_projects_file_of(context.profile, &text)
}

/// A refusal the start says of a file of settings.
pub(crate) struct Refused {
    /// The source its file feeds, when known: none for a folder that cannot be listed, a name that
    /// is no file of a source.
    layer: Option<FileLayer>,
    /// Whether the whole file is refused, not one line of it.
    whole: bool,
    /// Whether it is a folder of files of the project that cannot be listed.
    hides_files: bool,
    /// Whether a newer engine wrote it: a sound file, which this one does not read.
    pub(crate) newer: bool,
    /// The file.
    pub(crate) path: String,
    /// Where in the file; none when it could not be read at all.
    pub(crate) at: Option<t3dd_settings::FilePosition>,
    /// The fault alone, without its code nor its place.
    pub(crate) fault: String,
    /// Why, in one line: the code, the place and the fault.
    pub(crate) why: String,
}

impl Refused {
    /// The file or the folder at `path` refused whole, for `why`, no place in it to say.
    fn whole(layer: Option<FileLayer>, path: String, why: String) -> Self {
        Self {
            layer,
            whole: true,
            hides_files: false,
            newer: false,
            path,
            at: None,
            fault: why.clone(),
            why,
        }
    }

    /// The file of `layer` at `path` its reading refused: with its place, when its bytes hold the
    /// fault (no text, a file too big).
    fn unread(layer: FileLayer, path: String, refused: &SettingsFileError) -> Self {
        let whole = Self::whole(Some(layer), path, refused.to_string());
        match refused {
            SettingsFileError::Invalid(error) => Self {
                at: Some(error.at),
                fault: error.message.to_string(),
                ..whole
            },
            SettingsFileError::VersionTooNew => Self {
                newer: true,
                ..whole
            },
            _ => whole,
        }
    }

    /// Whether it leaves the project without one of its files of settings: the file of the project,
    /// of a platform or of a profile, refused whole, or the folder of some that cannot be listed.
    fn loses_a_file_of_the_project(&self) -> bool {
        self.hides_files
            || self.whole
                && matches!(
                    self.layer,
                    Some(FileLayer::Project | FileLayer::Platform(_) | FileLayer::ProjectProfiles)
                )
    }
}

/// Applies `facts` to the registry, after its freeze: the derived defaults that read them
/// follow.
pub(crate) fn apply_facts(registry: &mut SettingsRegistry, facts: FactSet) {
    let mut batch = SettingsBatch::new();
    batch.push(NO_INVOCATION, SettingsEntry::Facts(facts));
    let mut out = VersionOut::new();
    let _version = registry.apply_batch(&mut batch, &mut out);
    out.free_released();
}

/// The facts of the text of a file of given facts: one fact per line, `name=value`, as
/// `--fact` takes it; a line that starts with `#` is a comment, and so is an empty line. A
/// refusal names the file and its line.
fn facts_of_text(
    text: &str,
    path: &StoragePath,
    index: &t3dd_settings::DeclIndex,
) -> Result<FactSet, EngineError> {
    let (numbers, lines): (Vec<usize>, Vec<String>) = text
        .lines()
        .enumerate()
        .map(|(rank, line)| (rank + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
        .map(|(number, line)| (number, format!("--fact={line}")))
        .unzip();
    let arguments: Vec<&str> = lines.iter().map(String::as_str).collect();
    let read =
        t3dd_settings::file::read_command_line(&arguments, index, &RegistrySettings::default());
    if let Some(refused) = read.errors.first() {
        let line = usize::try_from(refused.argument)
            .ok()
            .and_then(|rank| numbers.get(rank))
            .copied()
            .unwrap_or_default();
        return Err(error::fact(format!(
            "{path}: line {line}: {}: {}",
            refused.code, refused.message
        )));
    }
    let given = fact_set(&read.facts);
    // The root `user` of the storage is made before this file is read: its folder is given on
    // the command line alone.
    if !matches!(given.get(USER_CONFIG_DIR), FactValue::Absent) {
        return Err(error::fact(format!(
            "{path}: the fact {USER_CONFIG_DIR} is given with --fact, never in a file of facts: the folder of the player is placed before the file is read"
        )));
    }
    Ok(given)
}

/// `read` with the facts `given` written over it: a fact given wins over every reading made
/// after it, one that no longer knows the fact included; one rule for every reading of the start.
pub(crate) fn over_given(mut read: FactSet, given: &FactSet) -> FactSet {
    for (name, value) in given.iter() {
        if read.iter().any(|(told, _)| told == name) {
            read.set(name, value.clone());
        }
    }
    read
}

/// The facts a reading of a command line gives, as a set: a fact given twice keeps its last
/// value.
fn fact_set(given: &[(Box<str>, FactValue)]) -> FactSet {
    let mut facts = FactSet::new();
    for (name, value) in given {
        facts.set(name, value.clone());
    }
    facts
}

/// The machine as the start reads it: once, and its readings counted.
struct Machine {
    memory: MachineMemoryFacts,
    topology: CpuTopology,
    given_topology: bool,
    /// The quota of the process as the machine was read: levels given replace `topology` and say
    /// nothing of it.
    quota: Option<CpuQuota>,
    energy: EnergyState,
    facts: FactSet,
    /// Every fact the launch gave, by `--fact` and `setting.facts_override`.
    given: FactSet,
    resolution_ns: u64,
    reads: MachineReads,
}

/// Reads the machine: the memory, the topology, the energy, the folders, the clock.
fn read_machine(clock: &MonotonicClock, host: &HostFacts) -> Result<Machine, EngineError> {
    let mut reads = MachineReads::default();
    let memory = reads.memory(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    // The line read, else the alignment the engine is compiled with: the most cautious.
    let line = memory
        .cache_line_bytes
        .unwrap_or(t3dd_alloc::CACHE_ALIGNMENT_BYTES);
    let topology = reads
        .topology(line, memory.page_bytes, FIRST_SAME_LEVEL_RATIO)
        .map_err(|refused| error::scheduler(&refused))?;
    limits::say_at_start(&memory, &topology);
    let energy = reads.energy();
    let folders = read_user_folders();
    let resolution_ns = clock_resolution(clock);
    let facts = machine_facts(&memory, &topology, &energy, &folders, resolution_ns, host);
    Ok(Machine {
        memory,
        quota: topology.quota(),
        topology,
        given_topology: false,
        energy,
        facts,
        given: FactSet::new(),
        resolution_ns,
        reads,
    })
}

impl Machine {
    /// Takes `given`, facts given by the launch: when they give the levels of the cores, the
    /// scheduler starts on them; every fact given is kept, to win over the readings after it.
    /// The facts of the machine are not written: only the start before the freeze reads them
    /// (`write_given`).
    ///
    /// # Errors
    ///
    /// `engine.fact_invalid`: levels given that the topology refuses, a class of device the
    /// engine does not know.
    fn take_given(&mut self, given: &FactSet) -> Result<(), EngineError> {
        if let FactValue::Text(class) = given.get(DEVICE_CLASS)
            && t3dd_alloc::DeviceClass::parse(class).is_err()
        {
            return Err(error::fact(format!(
                "the fact {DEVICE_CLASS} given, `{class}`, is no class of device: {}",
                t3dd_settings::DEVICE_CLASSES.join(", ")
            )));
        }
        if let Some(topology) =
            given_topology(given.get(CPU_LEVELS), &self.topology).map_err(error::fact)?
        {
            self.topology = topology;
            self.given_topology = true;
        }
        for (name, value) in given.iter() {
            self.given.set(name, value.clone());
        }
        Ok(())
    }

    /// Writes into the facts of the machine what `given`, taken, changes: the units the process
    /// may use and the share of them the quota gives follow the levels given, and every fact given
    /// wins over what the levels give.
    fn write_given(&mut self, given: &FactSet) {
        if self.given_topology {
            quota_topology_facts(&mut self.facts, &self.topology, self.quota);
        }
        for (name, value) in given.iter() {
            self.facts.set(name, value.clone());
        }
    }

    /// What a registry already made takes of `given`, facts taken after it: them, and what the
    /// levels given change, every fact the launch gave winning over it.
    fn facts_after(&self, mut given: FactSet) -> FactSet {
        if self.given_topology {
            quota_topology_facts(&mut given, &self.topology, self.quota);
        }
        over_given(given, &self.given)
    }
}

/// The memory a rule of the memory reads, from the facts.
fn rule_facts(facts: &FactSet, memory: &MachineMemoryFacts) -> MemoryRuleFacts {
    let allowed = match facts.get(MEMORY_ALLOWED_BYTES) {
        FactValue::Unsigned(bytes) => *bytes,
        _ => memory.allowed_bytes,
    };
    let device_class = match facts.get(DEVICE_CLASS) {
        FactValue::Text(text) => t3dd_alloc::DeviceClass::parse(text).ok(),
        _ => None,
    }
    .unwrap_or(UNREAD_DEVICE_CLASS);
    MemoryRuleFacts {
        page_bytes: memory.page_bytes,
        allowed_bytes: allowed,
        device_class,
        os: std::env::consts::OS,
    }
}

/// The roots of the storage known before the freeze: the project, the user, the working
/// folder; a root whose folder the system does not give refuses its paths.
fn early_roots(project: &Path, user: Option<&Path>, working: &Path) -> Vec<(StorageRoot, PathBuf)> {
    let mut roots = vec![
        (StorageRoot::Project, project.to_path_buf()),
        (StorageRoot::Local, working.to_path_buf()),
    ];
    if let Some(user) = user {
        roots.push((StorageRoot::User, user.to_path_buf()));
    }
    roots
}

/// Every root of the storage of the registry of commands: those known before the freeze, the
/// kept copies and the checkpoints its settings give.
fn storage_roots(
    early: Vec<(StorageRoot, PathBuf)>,
    commands: &t3dd_command::CommandSettingsValues,
) -> Vec<(StorageRoot, PathBuf)> {
    let mut roots = early;
    if let Some(backup) = &commands.persist_backup_dir {
        roots.push((StorageRoot::Backup, backup.clone()));
    }
    if let Some(checkpoints) = &commands.job_checkpoint_dir {
        roots.push((StorageRoot::Checkpoint, checkpoints.clone()));
    }
    roots
}

/// The clocks, the seed, the facts, the registry of settings with its files and the command
/// line, frozen: what the start does before any thread of the engine.
struct Frozen {
    clock: MonotonicClock,
    host: HostFacts,
    machine: Machine,
    launched: Launched,
    project: PathBuf,
    early: Vec<(StorageRoot, PathBuf)>,
    place: Option<UserFilePlace>,
    registry: SettingsRegistry,
    given_device_class: bool,
    /// The host of the modules of a host with a conductor, born on the resolved values.
    modules: Option<ModuleHost>,
    /// The declarations of the types of the world of a host with a conductor, and their freeze.
    world_types: Option<DeclaredTypes>,
    /// What a host that only declares its modules keeps of them for its program.
    declared: crate::host::DeclaredSettings,
    /// What the files of settings hold that is refused, each with its file.
    files_refused: Box<[FileRefused]>,
    /// The files the launch names, which give settings or facts: kept as those of the settings
    /// are (`FilesGuard`).
    launch_files: Vec<StoragePath>,
}

/// The declarations of the types of the world a host with a conductor publishes with the
/// registry of the commands, and their freeze, made once at the start: what `world.types.reload`
/// reads (`published::<TypeRegistry>`, `published::<FrozenTypes>`), and what the main world is
/// made with (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
struct DeclaredTypes {
    /// The declarations, not frozen.
    declarations: TypeRegistry,
    /// Their freeze.
    frozen: FrozenTypes,
}

/// The start up to the freeze of the registry of settings, and the facts given or read again
/// after it.
fn freeze(
    launch: &HostLaunch,
    with_modules: Option<StartModules<'_>>,
    storage_of: StorageOf,
    steps: &mut Vec<BootStep>,
) -> Result<Frozen, EngineError> {
    // The journal keeps the first clock given, or the one its first record started: the first
    // host of a process without a record gives the origin, and every host takes the clock the
    // journal keeps, for its scheduler, its registry, its host of the modules and its wait.
    let _first = t3dd_journal::set_clock(MonotonicClock::start());
    let clock = t3dd_journal::shared_clock();
    steps.push(BootStep::Clocks);
    install_the_hash_seed();
    steps.push(BootStep::HashSeed);
    // Asked once of the provider of threads the scheduler is made with.
    let host = HostFacts {
        kind: launch.kind,
        profile: launch.profile,
        caller_may_wait: t3dd_tasks::ThreadProvider::caller_may_block(&t3dd_tasks::NativeThreads),
    };
    let mut machine = read_machine(&clock, &host)?;
    steps.push(BootStep::FactsRead);
    // Couture A, its first half: the host of the modules born before the sets of the engine, so
    // that the keys of the families of its modules are declared once, with them.
    let list = with_modules.map(StartModules::list);
    let declared = list
        .map(|list| run::born_before_freeze(list, clock))
        .transpose()?;
    let families = declared
        .as_ref()
        .map(DeclaredModules::family_budget_keys)
        .unwrap_or_default();
    // The channels of the journal frozen once per process, those of the foundation and of the
    // modules present, before the sets: each is a key of `journal.level.*`. A second host of the
    // process keeps the channels of the first.
    let module_channels = declared
        .as_ref()
        .map(DeclaredModules::journal_channels)
        .unwrap_or_default();
    let channels = crate::settings::foundation::journal_channels(launch.profile, &module_channels);
    match t3dd_journal::freeze_channels(&channels) {
        Ok(()) | Err(t3dd_journal::JournalError::ChannelsAlreadyFrozen) => {}
        Err(refused) => return Err(error::part("the channels of the journal", &refused)),
    }
    let directory = list.map_or(&[][..], |list| list.directory);
    let mut builder = SettingsBuilder::new(directory, launch.kind, launch.profile);
    // The declarations of the types of the world, made once, not frozen yet: the keys of the
    // setting of the links are its types of link; a host with a conductor publishes them, and
    // freezes them for its main world, once its host of the modules is born.
    let world_types = run::world_declarations(declared.as_ref().map(DeclaredModules::host));
    inscribe_every_set(
        &mut builder,
        launch.sets,
        launch.profile,
        &families,
        world_types.component_sets(),
    )?;
    steps.push(BootStep::SetsInscribed);
    // Its second half, before the command line is read, so that a `--set` of a key of a module
    // is known.
    if let Some(declared) = &declared {
        run::inscribe_modules(&mut builder, declared, launch.profile)?;
        steps.push(BootStep::ModulesDeclared);
    }
    // Modules declared only serve the declarations: their host is let go here, nothing of them
    // prepared nor served, only the setting each names as its `stop_wait` kept, checked after the
    // freeze so that a fault of a manifest is said by a host that only declares it too.
    // Those a conductor runs are born again after the freeze.
    // Their modules and their sets kept for the program, which reads and follows those values.
    let (to_run, declared_waits, held) = match (declared, with_modules) {
        (Some(declared), Some(StartModules::Run(conductor))) => {
            // A program beside the conductor reads and follows the values of the modules it runs;
            // their codes are in the table of the host by the modules themselves.
            let held = if launch.program.main_track == MainTrackHolder::Beside {
                crate::host::DeclaredSettings {
                    codes: Vec::new(),
                    ..declared.settings_held()
                }
            } else {
                crate::host::DeclaredSettings::default()
            };
            (Some((declared, conductor)), Vec::new(), held)
        }
        (Some(declared), Some(StartModules::Declared(_))) => (
            None,
            declared.stop_waits().collect(),
            declared.settings_held(),
        ),
        _ => (None, Vec::new(), crate::host::DeclaredSettings::default()),
    };
    let own = RegistrySettings::reading_at_launch();
    let mut launched = read_arguments(&launch.arguments, builder.decl_index(), &own)?;
    let given = fact_set(&launched.read.facts);
    machine.take_given(&given)?;
    machine.write_given(&given);
    builder.add_facts(machine.facts.clone());
    // The files: of the project, of the player, of the session, through the storage.
    let working = working_folder();
    let project = project_folder(&mut launched.read, working);
    let user = match machine.facts.get(USER_CONFIG_DIR) {
        FactValue::Text(folder) => Some(PathBuf::from(&**folder)),
        _ => None,
    };
    let early = early_roots(&project, user.as_deref(), working);
    let storage = storage_of(early.clone());
    let context = DefaultContext {
        host: launch.kind,
        profile: launch.profile,
    };
    let mut files = FilesRead::default();
    let all_projects;
    let place = {
        let reader = Reader {
            storage: &*storage,
            working,
            index: builder.decl_index(),
            own: &own,
            limits: FileLimits::default(),
        };
        reader.check_project(&project)?;
        reader.project_files(&mut files);
        reader.session_files(&launched.read.files, &mut files);
        // The file for all the projects, on a host that has that source: its place comes from
        // the session, so it is known once the files of the session are read; it is read under
        // the same limits, and the freeze ranks it under the project (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md,
        // point 5).
        all_projects = all_projects_place(
            &Written {
                launched: &launched,
                files: &files.parsed,
                index: builder.decl_index(),
                facts: &machine.facts,
            },
            context,
        );
        if let Some(path) = &all_projects {
            reader.all_projects_file(path, &mut files);
        }
        let written = Written {
            launched: &launched,
            files: &files.parsed,
            index: builder.decl_index(),
            facts: &machine.facts,
        };
        let place = player_place(&project, &written, context);
        match &place {
            Some(place) => {
                // With the limits the sources written so far set: a file the project allows is
                // never set aside for the limit of the engine.
                let reader = Reader {
                    limits: limits_before_freeze(&written),
                    ..reader
                };
                reader.player_file(place, &mut files);
            }
            None => t3dd_journal::journal!(
                warn,
                "engine",
                "this host has no place for the file of the player ({}): its values are neither read nor written",
                if context.profile == HostProfile::ShippedGame {
                    "setting.user_file empty, or not a path of the folder of the user"
                } else {
                    "setting.dev_user_dir empty, or a folder of the project without a name, or whose name is no text"
                }
            ),
        }
        place
    };
    // The files refused whole, by their layer and their path as read: what the journal says of
    // their faults (a file refused, not a line).
    let whole_refused: Vec<(FileLayer, Box<str>)> = files
        .parsed
        .iter()
        .filter(|parsed| parsed.whole_refused)
        .map(|parsed| (parsed.origin.layer, parsed.origin.path.clone()))
        .collect();
    for parsed in files.parsed {
        builder.add_source_file(parsed);
    }
    steps.push(BootStep::FilesRead);
    builder.add_command_line(&launched.read.settings);
    let (mut registry, report) = builder
        .freeze()
        .map_err(|refused| error::freeze("settings", &refused))?;
    steps.push(BootStep::SettingsFrozen);
    let file_settings = resolved::<FileSettings>(&registry, FileSettings::DECL);
    // Each refusal with the source of its file, when known, and whether the whole file is
    // refused or one line of it.
    let mut refused_files = files.unreadable;
    for (path, layer, refused) in &report.file_errors {
        let whole = whole_refused
            .iter()
            .any(|(held, file)| held == layer && file == path);
        let layer = Some(*layer);
        // Each fault on its own line: the error, then each further fault of its sort.
        let mut said = |at: t3dd_settings::FilePosition, message: &str| {
            refused_files.push(Refused {
                layer,
                whole,
                hides_files: false,
                newer: refused.code == t3dd_settings::codes::FILE_VERSION_TOO_NEW,
                path: path.to_string(),
                at: Some(at),
                fault: message.to_owned(),
                why: format!(
                    "{}: line {}, column {}: {message}",
                    refused.code, at.line, at.column
                ),
            });
        };
        said(refused.at, &refused.message);
        refused.write_further(&mut said);
    }
    // The editor writes the project: on the defaults in place of a file it could not read, the person
    // would work on another project than theirs, without a word. A game, a tool and a server start
    // on the other sources, and one line refused stops none of them
    // (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md).
    if launch.kind == HostKind::Editor
        && let Some(refused) = refused_files
            .iter()
            .find(|refused| refused.loses_a_file_of_the_project())
    {
        return Err(error::project_file(refused));
    }
    // A fault of the file for all the projects never stops a start, strict or not: the CI never
    // reads it, and a file of the person must not keep any of its projects from opening
    // (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md, point 4). Known by its layer, never by its text.
    if file_settings.strict_files
        && let Some(refused) = refused_files
            .iter()
            .find(|refused| refused.layer != Some(FileLayer::AllProjects))
    {
        return Err(error::file(refused));
    }
    for refused in &refused_files {
        // The standard output belongs to the server: what the start says goes to the standard
        // error, and to the journal, which an agent reads.
        t3dd_base::say_error!("warning: {}: {}", refused.path, refused.why);
        if refused.whole {
            t3dd_journal::journal!(
                warn,
                "engine",
                "a file of settings is refused, the host starts without it: {}: {}",
                refused.path.clone(),
                refused.why.clone()
            );
        } else {
            t3dd_journal::journal!(
                warn,
                "engine",
                "a line of a file of settings is refused, the host starts without it: {}: {}",
                refused.path.clone(),
                refused.why.clone()
            );
        }
    }
    // Past the refusals of a strict start, which stops before: a file of the player that is no
    // file of settings is set aside, and the host starts on the other sources.
    if files.player_unreadable
        && let Some(place) = &place
    {
        set_aside_player_file(&*storage, place, &file_settings.unreadable_user_file_suffix);
    }
    // Facts given by a file, the memory read again, the topology read again: once each, at
    // most, after the freeze.
    if !file_settings.facts_override.is_empty() {
        let path = session_path(&file_settings.facts_override, working).ok_or_else(|| {
            error::fact(format!(
                "{}: {}",
                file_settings.facts_override,
                out_of_the_session(working)
            ))
        })?;
        let reader = Reader {
            storage: &*storage,
            working,
            index: registry.decl_index(),
            own: &own,
            limits: file_settings.file_limits(),
        };
        let text = reader
            .text(&path)?
            .ok_or_else(|| error::fact(SettingsFileError::not_found(&path).to_string()))?;
        let given = facts_of_text(&text, &path, registry.decl_index())?;
        machine.take_given(&given)?;
        apply_facts(&mut registry, machine.facts_after(given));
        steps.push(BootStep::FactsGiven);
    }
    let memory = memory_sets(&registry);
    if machine.memory.total_bytes.is_none()
        && memory.memory.unread_total_bytes != t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES
    {
        machine.memory = machine.reads.memory(memory.memory.unread_total_bytes);
        let read = FactSet::new().with(
            MEMORY_ALLOWED_BYTES,
            FactValue::Unsigned(machine.memory.allowed_bytes),
        );
        apply_facts(&mut registry, over_given(read, &machine.given));
        steps.push(BootStep::MemoryReread);
    }
    if let Some(topology) = topology_after_freeze(
        &registry,
        machine.given_topology,
        machine.topology.line_bytes(),
        machine.topology.page_bytes(),
        &mut machine.reads,
    ) {
        let mut read = FactSet::new();
        read_topology_facts(&mut read, &topology);
        apply_facts(&mut registry, over_given(read, &machine.given));
        machine.topology = topology;
        steps.push(BootStep::TopologyReread);
    }
    let given_device_class = !matches!(machine.given.get(DEVICE_CLASS), FactValue::Absent);
    // After the freeze: the unit of each `stop_wait` of the modules only declared checked; those a
    // conductor runs check theirs, then are born again on the resolved values.
    run::check_stop_waits(declared_waits, &registry)?;
    let (modules, world_types) = match to_run {
        Some((declared, conductor)) => {
            let host = run::born_on_resolved(declared, conductor.modules(), &registry, clock)?;
            steps.push(BootStep::ModuleHostBorn);
            // Frozen once, off every frame, before any thread of the engine: the main world takes
            // this freeze, and the dry run of `world.types.reload` compares to it
            // (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
            let frozen = run::main_types(&world_types, &host)?;
            (
                Some(host),
                Some(DeclaredTypes {
                    declarations: world_types,
                    frozen,
                }),
            )
        }
        None => (None, None),
    };
    let launch_files = launched
        .read
        .files
        .iter()
        .map(|file| &*file.path)
        .chain(Some(file_settings.facts_override.as_str()).filter(|path| !path.is_empty()))
        .filter_map(|given| session_path(given, working))
        .collect();
    Ok(Frozen {
        clock,
        host,
        machine,
        launched,
        project,
        early,
        place,
        registry,
        given_device_class,
        modules,
        world_types,
        declared: held,
        files_refused: refused_files
            .into_iter()
            .map(|refused| FileRefused {
                path: refused.path,
                why: refused.why,
            })
            .collect(),
        launch_files,
    })
}

/// The start of a host: the steps of §3.7, in the order said at the head of this module.
///
/// # Errors
///
/// A refusal of the start: another host that runs in the process (`engine.host_already_running`,
/// nothing of the process touched), an argument, a key declared twice, a file under
/// `setting.strict_files`, a fact given wrong, the folder of the project, the memory under the
/// lowest budget, the scheduler; its code, its message and its hint.
pub fn start(launch: HostLaunch) -> Result<RunningHost, EngineError> {
    start_on(launch, None, host_storage)
}

/// The start of a host without a track given the declarations of the modules its program links
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the steps of [`start`], the modules `present` declared
/// before the freeze with the directory `directory` of every module of the engine — their sets,
/// their sets of keys, `module.*.initial_state` with the default of each manifest, the channels of
/// their journal —, never run. No module is prepared nor served, no thread is asked for them, and
/// their commands are not inscribed: a value of their settings waits for the host that runs them.
/// No build mark: nothing of a module that does not run is published.
///
/// # Errors
///
/// Those of [`start`], and the birth of the host of the modules refused: a requirement unknown or
/// in a loop, a `declare` that failed, a name declared twice, the reserve too large;
/// `module.stop_wait_unknown`, a module whose `stop_wait` names a setting not in milliseconds.
pub fn start_declaring(
    launch: HostLaunch,
    present: &'static [&'static PresentModule],
    directory: &'static [KnownModule],
) -> Result<RunningHost, EngineError> {
    start_on(
        launch,
        Some(ModuleList { present, directory }),
        host_storage,
    )
}

/// What makes the storage of a host on its roots: the one choice of its backend, made once and
/// given to the reader of the files and to the registry of commands.
pub(crate) type StorageOf = fn(Vec<(StorageRoot, PathBuf)>) -> Box<dyn StorageBackend>;

/// The start of a host without a track on the storage `storage_of` makes — the native files for
/// every host, another backend for a test of the crate —, the modules `declared` given when it has
/// some: declared only, never run.
pub(crate) fn start_on(
    launch: HostLaunch,
    declared: Option<ModuleList>,
    storage_of: StorageOf,
) -> Result<RunningHost, EngineError> {
    let parts = common_start(&launch, declared.map(StartModules::Declared), storage_of)?;
    without_track(launch, parts)
}

/// What the start common to every host gives once the values of the commands are in force
/// (`BootStep::CommandValuesApplied`): the parts a host without a track builds its loop on, and
/// a host with a conductor its conductor.
pub(crate) struct StartParts {
    pub(crate) clock: MonotonicClock,
    pub(crate) commands: Arc<t3dd_command::Registry>,
    pub(crate) service: SettingsService,
    pub(crate) saves: CallSource,
    /// The number of the source of calls of the agent of the server, taken from the registry.
    pub(crate) agent: u32,
    pub(crate) scheduler: Arc<Scheduler>,
    pub(crate) socle: FoundationInForce,
    pub(crate) energy: EnergyFollower,
    pub(crate) pressure: MemoryWatcher,
    /// The values of the memory put in force at the start.
    pub(crate) memory_values: t3dd_alloc::MemorySettingsValues,
    pub(crate) next_pressure: Option<t3dd_base::Nanos>,
    pub(crate) record: Option<t3dd_collections::SequencedRing<t3dd_command::CallRecordEntry>>,
    pub(crate) global: t3dd_command::GlobalCommands,
    pub(crate) budget: t3dd_command::BoundaryBudget,
    pub(crate) play: t3dd_command::PlayLimits,
    pub(crate) base: crate::settings::Foundation,
    pub(crate) topology: CpuTopology,
    /// The facts the person gives (`--fact`, a file of facts): they win over every reading,
    /// those of a rereading and the frame workers the facade counts included.
    pub(crate) given: FactSet,
    pub(crate) resolution_ns: u64,
    pub(crate) reads: MachineReads,
    pub(crate) state: Arc<HostState>,
    pub(crate) grants: LaunchGrants,
    pub(crate) steps: Vec<BootStep>,
    /// The hold of the waker of the journal, taken at the first step of the start.
    pub(crate) journal_wake: IdleWakerHold,
    /// The host of the modules of a host with a conductor, its board published.
    pub(crate) modules: Option<ModuleHost>,
    /// What a host that only declares its modules keeps of them for its program.
    pub(crate) declared: crate::host::DeclaredSettings,
    /// The writing end of the board of the conductor, whose reading end is published: a host
    /// with a conductor only.
    pub(crate) status_board: Option<Box<StatusBoard>>,
    /// The queue of the main thread, when a loop of the system takes it and the conductor runs on
    /// a thread of its own: its door is published.
    pub(crate) main_thread: Option<crate::run::MainThreadWait>,
    /// The watch of the stop signals of the system, from now to the end of the stop.
    pub(crate) signals: Option<SignalWatch>,
    /// The dedicated threads a program beside a conductor starts, which the stop asks to end.
    pub(crate) threads: Arc<Mutex<Vec<t3dd_tasks::DedicatedThread>>>,
    /// The sets that program follows, told by the pass of the settings of the conductor; none in
    /// a host whose program holds no track.
    pub(crate) followed: Option<Arc<[&'static SettingSetDecl]>>,
    /// Whether the main track starts paused (`EngineBuilder::paused`).
    pub(crate) paused: bool,
    /// The nodes the program lays in the graph of service of every track.
    pub(crate) service_nodes: Vec<Arc<dyn ServiceNode>>,
}

/// The start common to every host up to the values of the commands in force, for a host with the
/// conductor `conductor`.
pub(crate) fn start_parts(
    launch: &HostLaunch,
    conductor: &ConductorLaunch,
    storage_of: StorageOf,
) -> Result<StartParts, EngineError> {
    // A conductor holds the main track: refused before anything of the process is touched, before
    // any thread. A track of the program beside it is not.
    if launch.program.main_track == MainTrackHolder::Program {
        return Err(error::main_track_held());
    }
    common_start(launch, Some(StartModules::Run(conductor)), storage_of)
}

/// The start common to every host, in the order said at the head of this module, up to the
/// values of the commands in force: the modules `with_modules` declared before the freeze, and
/// run when a conductor runs them.
fn common_start(
    launch: &HostLaunch,
    with_modules: Option<StartModules<'_>>,
    storage_of: StorageOf,
) -> Result<StartParts, EngineError> {
    let conductor = with_modules.and_then(StartModules::conductor);
    // Before anything of the process is touched: a second host while one runs is refused here.
    let journal_wake = hold_idle_waker(holder_name(launch.kind, launch.profile))
        .map_err(|refused| error::host_already_running(&refused))?;
    // Before the first thread and the first event of the host: none pays for the start.
    t3dd_profiling::start_client();
    let mut steps = Vec::new();
    let Frozen {
        clock,
        host,
        machine,
        launched,
        project,
        early,
        place,
        registry,
        given_device_class,
        modules,
        world_types,
        declared,
        files_refused,
        launch_files,
    } = freeze(launch, with_modules, storage_of, &mut steps)?;
    let memory_facts = rule_facts(registry.facts(), &machine.memory);
    if memory_facts.allowed_bytes < BUDGET_BYTES_LOWEST {
        return Err(error::memory_too_small(
            memory_facts.allowed_bytes,
            BUDGET_BYTES_LOWEST,
        ));
    }
    if !given_device_class {
        t3dd_journal::journal!(
            info,
            "engine",
            "device.class is not read on this system: the host takes {}",
            UNREAD_DEVICE_CLASS.as_str()
        );
    }
    let catalog = SettingsCatalog::freeze(&registry);
    let commands_sets = command_sets(&registry);
    let commands_values = commands_sets.values();
    let search = SettingsSearch::freeze(&registry, &catalog, &commands_values.search);
    steps.push(BootStep::CatalogFrozen);
    // The crates of layer 0 take their values before any thread of the scheduler.
    let memory = memory_sets(&registry);
    let mut socle = FoundationInForce::resolved(memory_facts, commands_values.clone());
    let memory_values = socle.apply_memory(&memory);
    socle.apply_journal_and_names(&registry, ChangedParts::ALL);
    steps.push(BootStep::LayerZeroApplied);
    let mut config = scheduler_config(&registry, &memory, machine.resolution_ns);
    // A host with a conductor paces its frame workers on the step of its main track from the
    // start: `frame.sim.rate_hz` resolved, read once; the lots of a host
    // without a track keep their own rate.
    let main_rate = conductor.map(|_| run::main_rate(&registry));
    if let Some(rate) = main_rate {
        config.initial_frame_period = Some(run::step_period(rate));
    }
    let scheduler = start_scheduler(&config, &machine.topology, clock)?;
    // A topology given rather than read is never read again, as after the freeze
    // (`topology_after_freeze`): `task.topology.reread` asks nothing and says so, so that the
    // scheduler and the facts stay on the levels the person gives.
    if machine.given_topology {
        scheduler.close_rereads();
    }
    steps.push(BootStep::SchedulerStarted);
    let base = foundation(&registry);
    // The seed the program gives, else `id.session_seed`, else the entropy.
    let seed = conductor
        .and_then(|conductor| conductor.seed)
        .unwrap_or_else(|| {
            SessionSeed::from_drawn_bits(base.id.session_seed.unwrap_or_else(drawn_bits))
        });
    let rate = main_rate.unwrap_or_else(|| lot_rate(base.service_only.lot_budget_us));
    let state = Arc::new(HostState::new(
        launch.sets.len() + declared.sets.len(),
        files_refused,
    ));
    let mut builder = RegistryBuilder::new(
        &[],
        &commands_values,
        CommandHostFacts {
            kind: launch.kind,
            profile: launch.profile,
            output: ShippedOutput::Development,
            capabilities: Capabilities::NONE,
            caller_may_wait: host.caller_may_wait,
            session_seed: seed,
            // The whole steps of a second of the main track, or of lots without a track: what
            // the registry counts its bounds on.
            steps_per_second: rate.num().checked_div(rate.den()).unwrap_or(u32::MAX),
            project_fingerprint: fingerprint(&project),
        },
    );
    let base_sets: &[&'static t3dd_command::CommandSet] = &[
        &t3dd_command::CORE_SET,
        #[cfg(feature = "federation")]
        &t3dd_command::FEDERATION_SET,
        &SETTING_COMMANDS,
        &TASK_SET,
        &HOST_SET,
        &FOUNDATION_SET,
    ];
    // Couture B: a host with a conductor adds the commands of the loop, those of the host of the
    // modules and the sets of each module present, in the order of the start.
    let module_sets = || {
        modules.iter().flat_map(|host| {
            [
                &t3dd_frame::commands::FRAME_SET,
                // The commands of the world: only a host with a conductor lends worlds, by its
                // tracks (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
                &t3dd_ecs::commands::SET,
                &t3dd_module::commands::SET,
                &crate::engine_commands::tracks::TRACK_SET,
            ]
            .into_iter()
            .map(|set| (set, NamedSet::Conductor))
            .chain(
                host.declarations()
                    .flat_map(|(_, declared)| declared.command_sets().iter().copied())
                    .map(|set| (set, NamedSet::of(set))),
            )
        })
    };
    // The sets of the program after those of the foundation and before those of the modules:
    // one catalogue. A name declared twice, the program being one of the
    // two, refuses the start with both sets named; any other, as the registry says it.
    // Built again only by a refusal, which reads the sets before it: nothing kept when every set
    // is inscribed.
    let kind = launch.kind.as_str();
    let named_sets = || {
        base_sets
            .iter()
            .map(|set| (*set, NamedSet::of(set)))
            .chain(
                launch
                    .program
                    .sets
                    .iter()
                    .map(|set| (*set, NamedSet::Program(kind))),
            )
            .chain(module_sets())
    };
    for (rank, (set, named)) in named_sets().enumerate() {
        builder.add_set(set).map_err(|refused| {
            let inscribed: Vec<_> = named_sets().take(rank).collect();
            set_refused(&refused, set, named, &inscribed)
        })?;
    }
    // `engine.stop` has a place of its own on its way to node S2: a caller that never reads its
    // answers cannot hold the stop back (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §5, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    builder.stop_command(STOP_COMMAND);
    if launch.program.main_track == MainTrackHolder::Beside {
        builder.program_track(PROGRAM_TRACK, launch.program.sets);
    }
    // The table of the codes of the host, and the refusal of a code of a module the foundation
    // holds, before the registry freezes.
    let code_table = CodeTable::build(
        FOUNDATION_LISTS,
        (launch.kind, launch.program.codes),
        modules
            .iter()
            .flat_map(ModuleHost::declarations)
            .map(|(module, declared)| (module, declared.code_lists()))
            // Those of the modules only declared too: a program that runs their work itself
            // answers with their codes.
            .chain(
                declared
                    .codes
                    .iter()
                    .map(|(module, lists)| (*module, lists.as_slice())),
            ),
    )?;
    let roots = storage_roots(early, &commands_values);
    let guard = FilesGuard::of(&roots, &launch_files);
    builder.with_storage(storage_of(roots));
    // One origin per host: the registry reads its deadlines on the clock of the freeze.
    builder.with_clock(clock);
    builder.project(&project_name(&project));
    // A path that is no text names nothing a person could type: the name alone is said.
    builder.project_folder(project.to_str().unwrap_or_default());
    let mut published: Vec<Box<dyn core::any::Any + Send + Sync>> = vec![
        Box::new(catalog),
        Box::new(search),
        Box::new(guard),
        Box::new(SchedulerHandle::new(&scheduler)),
        Box::new(HostStateHandle(Arc::clone(&state))),
        Box::new(code_table),
        Box::new(FoundationFacts {
            machine: machine.memory,
            allocator: memory_values.allocator.resolve_for_this_target(),
            device_class: memory_facts.device_class.as_str().to_owned(),
            clock_resolution_ns: machine.resolution_ns,
            role: resolved::<EngineSettings>(&registry, EngineSettings::DECL).role,
            copy_saturation_threads: Arc::new(AtomicU64::new(
                match registry.facts().get(MEMORY_COPY_SATURATION_THREADS) {
                    FactValue::Unsigned(threads) => *threads,
                    _ => 0,
                },
            )),
        }),
        Box::new(StopAsk::default()),
        Box::new(Arc::new(
            crate::engine_commands::memory::TrimAsks::of_a_new_host(memory_values),
        )),
    ];
    if let Some(place) = place {
        published.push(Box::new(place));
    }
    // The reading ends a host with a conductor publishes: the board of its loop, the board of
    // its modules, its build mark; and the door of the main thread, when a loop of the system
    // takes it.
    let mut main_thread = None;
    let status_board = match (&modules, conductor) {
        (Some(host), Some(conductor)) => {
            let (board, reader) = StatusBoard::new();
            published.push(Box::new(reader));
            published.push(Box::new(host.board()));
            // Opened once the board of the outputs is made, on the thread of the conductor.
            published.push(Box::new(t3dd_frame::conductor::OutputBoardDoor::default()));
            // The births `world.track.open` asks: as many waiting as the table holds tracks,
            // `frame.tracks.limit` as the conductor reads it when it is made.
            let limit = resolved::<t3dd_frame::settings::FrameTracksSettings>(
                &registry,
                t3dd_frame::settings::FrameTracksSettings::DECL,
            )
            .limit;
            published.push(Box::new(Arc::new(
                crate::engine_commands::tracks::TrackAsks::new(
                    host.board(),
                    core::num::NonZeroUsize::new(usize::from(limit))
                        .unwrap_or(core::num::NonZeroUsize::MIN),
                ),
            )));
            published.push(Box::new(conductor.mark));
            // The declarations of the types of the world and their freeze, for
            // `world.types.reload` (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
            if let Some(DeclaredTypes {
                declarations,
                frozen,
            }) = world_types
            {
                published.push(Box::new(declarations));
                published.push(Box::new(frozen));
            }
            if let Some((door, wait)) =
                crate::run::takes_the_main_thread(launch.profile, host, &registry)
            {
                published.push(Box::new(door));
                main_thread = Some(wait);
            }
            Some(Box::new(board))
        }
        _ => None,
    };
    for state in published {
        builder
            .publish(state)
            .map_err(|refused| error::freeze("commands", &refused))?;
    }
    let commands = Arc::new(
        builder
            .freeze()
            .map_err(|refused| error::freeze("commands", &refused))?,
    );
    steps.push(BootStep::CommandsFrozen);
    // The stop signals of the system ask the stop through the request just published.
    let signals = SignalWatch::start(
        &commands,
        &resolved::<StopSettings>(&registry, StopSettings::DECL),
    );
    // The numbers of the two sources of the host, from the registry, just after its freeze: the
    // saves of the files of the player first, then the agent of the server.
    let (saves_number, agent) = commands
        .take_source_number()
        .zip(commands.take_source_number())
        .ok_or_else(|| {
            error::part(
                "the sources of the host",
                &"the registry has no number of a source left",
            )
        })?;
    commands.set_runner(Box::new(scheduler.job_runner(Arc::downgrade(&commands))));
    // What the reader of the boundary gives both kinds of host.
    let (budget, play) = (BOUNDARY_READER.read)(
        registry
            .current(CommandSettings::DECL, None)
            .ok_or_else(|| error::part("the main track", &"command.* is not inscribed"))?,
        registry
            .current(CommandPlaySettings::DECL, None)
            .ok_or_else(|| error::part("the main track", &"command.play.* is not inscribed"))?,
        rate,
    );
    let compiler = registry.profile_compiler();
    let mut saves = CallSource::interface(saves_number);
    saves.set_grants(Grants::NONE.grant(Effect::Persist));
    let service = SettingsService::new(registry, compiler, saves.id());
    steps.push(BootStep::ServiceBuilt);
    socle.apply_commands(service.registry(), &commands);
    let energy = EnergyFollower::started(&scheduler, service.registry(), machine.energy);
    steps.push(BootStep::CommandValuesApplied);
    let total = match service.registry().facts().get(MEMORY_TOTAL_BYTES) {
        FactValue::Unsigned(bytes) => Some(*bytes),
        _ => machine.memory.total_bytes,
    };
    // Against the memory read, never the one given: a change is one of the readings.
    let watcher = PressureWatcher::new(&memory_values, total, machine.memory.allowed_bytes)
        .map_err(|refused| error::part("the watcher of the pressure", &refused))?;
    let pressure = MemoryWatcher::new(watcher, &machine.memory).keeping_given(&machine.given);
    let next_pressure =
        (memory_values.pressure_poll_interval_ms != PRESSURE_READING_OFF).then(|| clock.now());
    let record = commands.open_global_record();
    let global = commands.open_global().ok_or_else(|| {
        error::part(
            "the global commands",
            &"the session has no range of identities left for them",
        )
    })?;
    // A first drain of the journal here, on the thread of the start, off every image: it makes
    // the history and enters the rings, the sites and the channels met so far. Left to the first
    // drain of a worker of service, they would be made at its turn, which on a machine whose low
    // classes wait for a core comes after the warm-up, inside the steady state (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    // Busy, another drain makes them at the same moment.
    let _first_drain = t3dd_journal::drain();
    calibrate_in_the_background(&scheduler);
    Ok(StartParts {
        clock,
        commands,
        service,
        saves,
        agent,
        scheduler,
        socle,
        energy,
        pressure,
        memory_values,
        next_pressure,
        record,
        global,
        budget,
        play,
        base,
        given: machine.given,
        topology: machine.topology,
        resolution_ns: machine.resolution_ns,
        reads: machine.reads,
        state,
        grants: launched.grants,
        steps,
        journal_wake,
        modules,
        declared,
        status_board,
        main_thread,
        signals,
        threads: Arc::new(Mutex::new(Vec::new())),
        followed: None,
        paused: false,
        service_nodes: Vec::new(),
    })
}

/// Posts the calibration of the stopwatch (`ThreadStopwatch::calibrate`) as a task of service: its
/// two hundred milliseconds at most are never on the path of the start nor in an image, and the
/// stopwatches read the clock of the system until its end. Posted as a task that blocks: only a
/// worker of service takes it. Without one, no thread is free to calibrate off the image, and the
/// stopwatches keep the clock of the system.
fn calibrate_in_the_background(scheduler: &Scheduler) {
    if ThreadStopwatch::calibrated() {
        return;
    }
    let posted = scheduler.spawn_boxed(
        t3dd_tasks::Band::Service,
        t3dd_tasks::TaskTraits {
            blocking: true,
            ..t3dd_tasks::TaskTraits::default()
        },
        Box::new(|_context| {
            let _zone = t3dd_profiling::cpu_zone!("engine calibration of the stopwatch");
            ThreadStopwatch::calibrate();
        }),
    );
    if let Err(refused) = posted {
        t3dd_journal::journal!(
            info,
            "engine",
            "the stopwatches keep the clock of the system, their counter is not calibrated: {}",
            refused.to_string()
        );
    }
}

/// The branch of a host without a track: its main track without a world, its table of
/// players, the copies of the sets of the host, and the loop that serves them, built on the
/// parts of the common start.
fn without_track(launch: HostLaunch, parts: StartParts) -> Result<RunningHost, EngineError> {
    let StartParts {
        clock,
        commands,
        service,
        saves,
        agent,
        scheduler,
        socle,
        energy,
        pressure,
        memory_values: _,
        given: _,
        next_pressure,
        record,
        global,
        budget,
        play,
        base,
        topology,
        resolution_ns,
        reads,
        state,
        grants,
        steps,
        journal_wake,
        modules: _,
        declared,
        status_board: _,
        main_thread: _,
        signals,
        threads,
        followed: _,
        paused: _,
        service_nodes: _,
    } = parts;
    // The main track, without a world, when the facade holds it; the program opens its own
    // otherwise, before any server.
    let facade_track = match launch.program.main_track {
        MainTrackHolder::Facade | MainTrackHolder::Beside => {
            Some(facade_main_track(&commands, &play)?)
        }
        MainTrackHolder::Program => None,
    };
    // The sets the program passed, then those of the modules it declares, with their copies and
    // whether each module starts on: what its server reads and follows.
    let SetsOfProgram {
        sets: host_sets,
        resolved: resolved_sets,
        modules_on,
    } = SetsOfProgram::read(launch.sets, &declared, service.registry());
    // The one sorter of the events of the host, taken by its loop at its birth.
    let sorter = HostSorter::taken(&commands)?;
    forget_posted_drain();
    let post_retry_us =
        resolved::<EngineSettings>(service.registry(), EngineSettings::DECL).post_retry_us;
    let waker = Arc::new(LoopWaker::new(&state));
    commands.set_service_waker(Box::new(RegistryWaker(Arc::clone(&waker))));
    // A stop asked from another thread than the loop's — a stop signal of the system — wakes it.
    if let Some(ask) = t3dd_command::published::<StopAsk>(&commands) {
        ask.follow_service_loop(Arc::clone(&waker));
    }
    // The trims asked wake the jobs of this registry.
    if let Some(trims) =
        t3dd_command::published::<Arc<crate::engine_commands::memory::TrimAsks>>(&commands)
    {
        trims.follow_registry(&commands);
    }
    // The panics of the workers this loop reads, counted before the waker is given: none
    // between the two is lost.
    let panics = crate::tasks::upkeep::WorkerPanicWatch::new(&scheduler);
    // `task.topology.reread` wakes the loop, at rest too: its next lot posts the rereading; a
    // panic of a worker that stops the engine wakes it too, its next lot reads it.
    let asked = Arc::clone(&waker);
    let _taken = scheduler.set_host_waker(Box::new(move |_why| asked.wake()));
    // The journal wakes the loop of this host asleep, until its hold is let go.
    journal_wake.set_waker(Waker::from(Arc::new(JournalWaker(Arc::clone(&waker)))));
    let service_loop = ServiceOnlyLoop {
        upkeep: crate::tasks::upkeep::SchedulerUpkeep::new(&commands, &scheduler, topology),
        panics,
        commands,
        lent: Lent {
            service,
            scheduler: SchedulerHandle::new(&scheduler),
        },
        facade_track,
        history: NoDocuments,
        tick: FIRST_STEP,
        next_step: None,
        global,
        record,
        saves,
        budget,
        play,
        lot_budget: NanoDuration::from_micros(base.service_only.lot_budget_us),
        drain_retry: NanoDuration::from_micros(post_retry_us),
        drain_retry_due: None,
        reads_left: false,
        stopped_by: None,
        clock,
        player_waker: Waker::from(Arc::new(PlayerWaker(Arc::clone(&waker)))),
        waker,
        energy,
        pressure,
        next_pressure,
        socle,
        scheduler,
        resolution_ns,
        state,
        host_sets: Arc::clone(&host_sets),
        pending_facts: None,
        writes_saves: false,
        stop_due: None,
        active_since_poll: false,
        signals,
        sorter,
    };
    Ok(RunningHost {
        service_loop,
        grants,
        agent,
        sets: host_sets,
        resolved: resolved_sets,
        modules_on,
        steps,
        reads,
        threads,
        _journal_wake: journal_wake,
    })
}

/// The main track a facade holds: opened with the bounds `play`, its world without entities, its
/// table of players with the local player.
fn facade_main_track(
    commands: &t3dd_command::Registry,
    play: &t3dd_command::PlayLimits,
) -> Result<FacadeTrack, EngineError> {
    let main = commands
        .open_track(TrackId::MAIN, play)
        .map_err(|refused| error::part("the main track", &refused))?;
    let mut players = PlayerTable::new(play)
        .map_err(|refused| error::part("the table of the players", &refused))?;
    let _local = players.add(true);
    Ok(FacadeTrack {
        world: ServiceOnlyWorld {
            reads: BoundaryReads::new(&main),
            players,
        },
        commands: main,
    })
}

/// The name of the project a host runs, as the registry of commands says it (`session.info`, the
/// announcement of the link): the last part of the path of its folder, what is no text in it
/// replaced by the character of replacement, as the fingerprint reads the path; empty for a
/// folder without a name, the root of a file system.
fn project_name(project: &Path) -> String {
    project
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A set of commands as a refusal of a name declared twice names it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NamedSet {
    /// A set of the foundation.
    Foundation,
    /// A set a conductor brings: its loop, the host of the modules, the tracks.
    Conductor,
    /// The set of a module, by its module.
    Module(&'static str),
    /// A set of the program, by the kind of its host.
    Program(&'static str),
}

impl NamedSet {
    /// A set of the foundation or of a module, by its module.
    fn of(set: &t3dd_command::CommandSet) -> Self {
        set.module
            .map_or(Self::Foundation, |module| Self::Module(module.0))
    }
}

impl core::fmt::Display for NamedSet {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Foundation => f.write_str("the set of the foundation"),
            Self::Conductor => f.write_str("the set of the conductor"),
            Self::Module(module) => write!(f, "the set of the module {module}"),
            Self::Program(kind) => write!(f, "the set of the program ({kind})"),
        }
    }
}

/// The refusal of `set` (`named`) by the registry, `inscribed` the sets before it: for a name
/// declared twice (`command.name_duplicate`) where the program is one of the two, both sets named
/// — the first command of `set`, in its order, that a set before it or
/// `set` itself declares already, as the registry reads them; « twice by » the one set when `set`
/// declares it twice, or is passed twice —; a set of the program refused for another cause says
/// it is the program's; any other refusal as the registry says it. The owner of a name is not
/// kept in the registry: `t3dd_command` does not change, and the start, refused, reads the sets
/// again here.
fn set_refused(
    refused: &t3dd_command::RegistrationError,
    set: &t3dd_command::CommandSet,
    named: NamedSet,
    inscribed: &[(&t3dd_command::CommandSet, NamedSet)],
) -> EngineError {
    let held = (refused.code() == t3dd_command::codes::NAME_DUPLICATE)
        .then(|| {
            set.commands.iter().enumerate().find_map(|(rank, decl)| {
                if set.commands[..rank]
                    .iter()
                    .any(|other| other.name == decl.name)
                {
                    // Twice in `set` itself.
                    return Some((decl.name, None));
                }
                inscribed
                    .iter()
                    .find(|(before, _)| before.commands.iter().any(|other| other.name == decl.name))
                    // The same set passed twice is the one set.
                    .map(|&(before, named_before)| {
                        (
                            decl.name,
                            (!(core::ptr::eq(before, set) && named_before == named))
                                .then_some(named_before),
                        )
                    })
            })
        })
        .flatten();
    let program = matches!(named, NamedSet::Program(_));
    match held {
        Some((name, None)) if program => error::freeze(
            "commands",
            &format!("{refused}: the command {name} is declared twice by {named}"),
        ),
        Some((name, Some(before))) if program || matches!(before, NamedSet::Program(_)) => {
            error::freeze(
                "commands",
                &format!("{refused}: the command {name} is declared by {before} and by {named}"),
            )
        }
        _ if program => error::freeze("commands", &format!("{refused}: {named}")),
        _ => error::freeze("commands", refused),
    }
}

/// The fingerprint of the project: the head of the hash of its folder.
fn fingerprint(project: &Path) -> u64 {
    ContentHash::of(project.to_string_lossy().as_bytes())
        .0
        .first_chunk()
        .copied()
        .map(u64::from_le_bytes)
        .unwrap_or_default()
}

/// The name of a host by its kind and its profile, as the hold of the waker of the journal
/// keeps it: what a second host refused while this one runs is told.
fn holder_name(kind: HostKind, profile: HostProfile) -> &'static str {
    match (kind, profile) {
        (HostKind::Game, HostProfile::Development) => "game, development",
        (HostKind::Game, HostProfile::ShippedGame) => "game, shipped_game",
        (HostKind::Game, HostProfile::Headless) => "game, headless",
        (HostKind::Editor, HostProfile::Development) => "editor, development",
        (HostKind::Editor, HostProfile::ShippedGame) => "editor, shipped_game",
        (HostKind::Editor, HostProfile::Headless) => "editor, headless",
        (HostKind::Tool, HostProfile::Development) => "tool, development",
        (HostKind::Tool, HostProfile::ShippedGame) => "tool, shipped_game",
        (HostKind::Tool, HostProfile::Headless) => "tool, headless",
        (HostKind::Server, HostProfile::Development) => "server, development",
        (HostKind::Server, HostProfile::ShippedGame) => "server, shipped_game",
        (HostKind::Server, HostProfile::Headless) => "server, headless",
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile, MonotonicClock, NameKey};
    use t3dd_settings::fact_names::{CPU_AVAILABLE_TOTAL, CPU_LEVELS, CPU_QUOTA};
    use t3dd_settings::{CpuLevel, FactSet, FactValue};
    use t3dd_topology::{CpuQuota, CpuTopology, LevelDescription, TopologyDescription};

    use super::{
        HostFacts, Machine, facts::read_topology_facts, holder_name, project_name, read_machine,
    };

    /// Fixed (test): the quota of the machine of the test, 4 processors.
    const FOUR_PROCESSORS: CpuQuota = CpuQuota {
        runtime_us: 400_000,
        period_us: 100_000,
    };

    /// The machine as the start reads it, with 16 units and a quota of 4 processors.
    fn sixteen_units_and_a_quota() -> Machine {
        let host = HostFacts {
            kind: HostKind::Tool,
            profile: HostProfile::Headless,
            caller_may_wait: true,
        };
        let mut machine = read_machine(&MonotonicClock::start(), &host)
            .unwrap_or_else(|refused| panic!("the machine is read: {refused}"));
        let mut described =
            TopologyDescription::of_levels(vec![LevelDescription::cores("all", 16)], 64, 4_096);
        described.quota = Some(FOUR_PROCESSORS);
        machine.topology = CpuTopology::from_description(&described)
            .unwrap_or_else(|refused| panic!("the machine of the test: {refused}"));
        machine.quota = machine.topology.quota();
        read_topology_facts(&mut machine.facts, &machine.topology);
        machine
    }

    /// Eight units given as one level.
    fn eight_units() -> FactSet {
        let level = CpuLevel {
            name: NameKey::new("all").unwrap_or_else(|refused| panic!("a name: {refused:?}")),
            available: 8,
            max: 8,
            l1d_bytes: 0,
            l2_bytes: 0,
            cores_per_l2: 0,
            threads_per_core: 0,
            available_cores: 0,
            frame_workers: 0,
        };
        FactSet::new().with(CPU_LEVELS, FactValue::Levels(Box::new([level])))
    }

    /// The quota read stays the same processors on the levels given, by the command line as by a
    /// file of facts: its share is of the units given; a share given by hand stays as given.
    /// Fault seen failing: the share of the units read, half the processors of the quota.
    #[test]
    fn the_quota_is_a_share_of_the_units_given() {
        let mut machine = sixteen_units_and_a_quota();
        assert_eq!(machine.facts.get(CPU_QUOTA), &FactValue::Float(0.25));
        let by_hand = eight_units().with(CPU_QUOTA, FactValue::Float(0.75));
        for (given, share) in [(eight_units(), 0.5), (by_hand, 0.75)] {
            machine
                .take_given(&given)
                .unwrap_or_else(|refused| panic!("the levels given: {refused}"));
            machine.write_given(&given);
            let after = machine.facts_after(given);
            for facts in [&machine.facts, &after] {
                assert_eq!(facts.get(CPU_AVAILABLE_TOTAL), &FactValue::Unsigned(8));
                assert_eq!(facts.get(CPU_QUOTA), &FactValue::Float(share));
            }
        }
    }

    /// The name of a folder that is no text is still a name: what is no text in it is replaced
    /// by the character of replacement, never an empty name.
    #[test]
    fn a_project_name_that_is_no_text_is_replaced() {
        let folder = no_text_folder();
        let name = project_name(&folder);
        assert!(!name.is_empty(), "a name that is no text gave no name");
        assert!(
            name.contains(char::REPLACEMENT_CHARACTER),
            "the name {name} does not carry the character of replacement"
        );
        assert!(name.starts_with("game"), "the name {name} lost its text");
        // A folder with a name in text keeps it whole; the root has none.
        assert_eq!(project_name(&std::env::temp_dir().join("a-game")), "a-game");
        assert_eq!(project_name(std::path::Path::new("/")), "");
    }

    /// A path whose last part is no text: bytes out of UTF-8 on a system of the Unix family.
    #[cfg(unix)]
    fn no_text_folder() -> std::path::PathBuf {
        use std::os::unix::ffi::OsStrExt as _;
        let name = std::ffi::OsStr::from_bytes(b"game\xff");
        std::env::temp_dir().join(name)
    }

    /// A path whose last part is no text: half of a pair of UTF-16 under Windows.
    #[cfg(windows)]
    fn no_text_folder() -> std::path::PathBuf {
        use std::os::windows::ffi::OsStringExt as _;
        let name = std::ffi::OsString::from_wide(&[0x67, 0x61, 0x6d, 0x65, 0xd800]);
        std::env::temp_dir().join(name)
    }

    /// The name of each host is its kind and its profile, in their text forms.
    #[test]
    fn a_holder_is_named_by_its_kind_and_profile() {
        for kind in HostKind::ALL {
            for profile in HostProfile::ALL {
                assert_eq!(
                    holder_name(kind, profile),
                    format!("{}, {}", kind.as_str(), profile.as_str())
                );
            }
        }
    }
}
