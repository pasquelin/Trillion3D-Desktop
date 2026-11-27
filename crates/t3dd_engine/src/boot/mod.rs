//! The start of a host (docs/design/core.md §3.7, amendment 25 points 2 and 16 (a)), in this
//! order: the clocks before any thread, the seed of the tables, the facts of the machine read
//! once and replaced by the facts given; the registry of settings built with every set; the
//! files read through the storage, then the command line; the registry frozen; its catalogue
//! and its search; the values of layer 0 (memory, journal, names), so that the arenas of the
//! scheduler are made with their policy; the scheduler; the registry of commands built (the
//! handle of the scheduler, the place of the file of the player and the state of the host
//! published) and frozen; the settings service; the values of the commands and the energy. A
//! start refused says its error, its code and its hint; nothing is served.

pub mod arguments;
pub mod error;
pub mod facts;
pub mod files;
pub mod folders;

use std::collections::VecDeque;
use std::hash::{BuildHasher, Hasher as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::task::Waker;

use t3dd_alloc::rules::BUDGET_BYTES_LOWEST;
use t3dd_alloc::{MachineMemoryFacts, MemoryRuleFacts, PressureWatcher, read_machine_memory_facts};
use t3dd_base::{HostKind, HostProfile, IdSource, MonotonicClock, SessionSeed, ThreadStopwatch};
use t3dd_collections::{ContentHash, install_hash_seed};
use t3dd_command::{
    BoundaryReads, CallSource, Capabilities, Effect, Grants, HostFacts as CommandHostFacts,
    MAIN_TRACK, NoDocuments, PlayerTable, RegistryBuilder, ShippedOutput, StoragePath, StorageRoot,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{
    DEV_USER_FOLDER, FileSettings, SETTING_COMMANDS, SettingsCatalog, SettingsSearch,
    SettingsService,
};
use t3dd_settings::file::{FileLimits, UserFilePlace};
use t3dd_settings::{
    DefaultContext, DefaultRule, FactSet, FactValue, FactView, RegistrySettings, SettingSetDecl,
    SettingValue, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry, VersionOut,
};
use t3dd_tasks::{Scheduler, SchedulerHandle, TASK_SET, TaskEvents, ThrottleEvents};
use t3dd_topology::{CpuTopology, EnergyState, read_energy_state, read_topology};

use self::arguments::{Launched, project_given, read_arguments};
use self::error::EngineError;
use self::facts::{
    HostFacts, LEVELS, UNREAD_DEVICE_CLASS, clock_resolution, given_topology, machine_facts,
    topology_facts,
};
use self::files::{FilesRead, Reader, host_storage, session_path};
use self::folders::read_user_folders;
use crate::host::{HOST_SET, HostState, HostStateHandle, LaunchGrants};
use crate::service_only::{
    JournalWaker, Lent, LoopWaker, RegistryWaker, SAVES_SOURCE, ServiceOnlyLoop, ServiceOnlyWorld,
    lot_rate,
};
use crate::settings::apply::{ChangedParts, SocleInForce};
use crate::settings::boundary::BOUNDARY_READER;
use crate::settings::command::{CommandPlaySettings, CommandSettings};
use crate::settings::memory::PRESSURE_READING_OFF;
use crate::settings::{
    command_sets, foundation, inscribe_every_set, memory_sets, resolved, task_sets,
};
use crate::tasks::{
    EnergyFollower, FIRST_SAME_LEVEL_RATIO, SchedulerFacts, scheduler_config, start_scheduler,
    topology_after_freeze,
};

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
}

/// A step of the start, marked when it is done, in the order it came: what `boot_order_holds`
/// reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootStep {
    /// The monotonic clock started, the stopwatch calibrated, the journal given the clock.
    Clocks,
    /// The seed of the tables drawn.
    HashSeed,
    /// The facts of the machine read.
    FactsRead,
    /// The registry of settings built with every set.
    SetsInscribed,
    /// The files read.
    FilesRead,
    /// The registry of settings frozen.
    SettingsFrozen,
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

/// A host started, before it serves.
pub struct RunningHost {
    pub(crate) service_loop: ServiceOnlyLoop,
    pub(crate) grants: LaunchGrants,
    pub(crate) sets: &'static [&'static SettingSetDecl],
    pub(crate) resolved: Vec<Box<dyn Reflect>>,
    pub(crate) steps: Vec<BootStep>,
    pub(crate) reads: MachineReads,
    pub(crate) threads: Arc<Mutex<Vec<t3dd_tasks::DedicatedThread>>>,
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

    /// What wakes the loop of the host.
    pub fn service_loop_waker(&self) -> &Arc<LoopWaker> {
        self.service_loop.waker()
    }
}

/// Fixed (structure): the first step of the main track, and the first identity of its
/// global commands.
const FIRST_STEP: u64 = 0;
/// Fixed (format): the invocation of an entry of the registry no call made.
const NO_INVOCATION: u64 = 0;
/// Fixed (structure): one reading of a kind of fact.
const ONE_READING: u32 = 1;

/// Bits drawn from the entropy of the system, by the keys the standard library draws for its
/// tables: no `unsafe`, no dependency.
fn drawn_bits() -> u64 {
    std::hash::RandomState::new().build_hasher().finish()
}

/// The value a setting takes before the freeze: the last one the command line gives, else its
/// declared default, its rule played on `facts`.
fn early_value(
    decl: &'static SettingSetDecl,
    name: &str,
    launched: &Launched,
    facts: &FactSet,
    context: DefaultContext,
) -> Option<SettingValue> {
    if let Some(given) = launched
        .read
        .settings
        .iter()
        .rev()
        .find(|setting| &*setting.target == name)
        && let t3dd_settings::EntryValue::Value(value) = &given.value
    {
        return Some(value.clone());
    }
    let (rank, setting) = decl
        .settings
        .iter()
        .enumerate()
        .find(|(_, setting)| setting.name == name)?;
    Some(match setting.default {
        DefaultRule::Derived { rule, reads } => rule(&FactView::of_facts(facts, reads)),
        DefaultRule::Fixed | DefaultRule::ByHost => {
            (decl.new_default)(&context).read(t3dd_settings::FieldIndex(u16::try_from(rank).ok()?))
        }
    })
}

/// The place of the file of the player: the file `setting.user_file` names for a shipped game;
/// one file per project under `setting.dev_user_dir` for every other host, the project named
/// by its folder until the manifest of a project gives its identity.
fn player_place(
    project: &Path,
    launched: &Launched,
    facts: &FactSet,
    context: DefaultContext,
) -> Option<UserFilePlace> {
    let text = |name| {
        early_value(FileSettings::DECL, name, launched, facts, context)
            .and_then(|value| value.as_text().map(str::to_owned))
            .filter(|text| !text.is_empty())
    };
    if context.profile == HostProfile::ShippedGame {
        let file = text("setting.user_file")?;
        return StoragePath::new(StorageRoot::User, &file).map(UserFilePlace::at);
    }
    let folder = text("setting.dev_user_dir").unwrap_or_else(|| DEV_USER_FOLDER.to_owned());
    let identity = project.file_name()?.to_str()?;
    UserFilePlace::development(&folder, identity)
}

/// Applies `facts` to the registry, after its freeze: the derived defaults that read them
/// follow.
fn apply_facts(registry: &mut SettingsRegistry, facts: FactSet) {
    let mut batch = SettingsBatch::new();
    batch.push(NO_INVOCATION, SettingsEntry::Facts(facts));
    let mut out = VersionOut::new();
    let _version = registry.apply_batch(&mut batch, &mut out);
    out.free_released();
}

/// The facts of the text of a file of given facts: one fact per line, `name=value`, as
/// `--fact` takes it; `#` opens a comment.
fn facts_of_text(
    text: &str,
    path: &StoragePath,
    index: &t3dd_settings::DeclIndex,
) -> Result<FactSet, EngineError> {
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| format!("--fact={line}"))
        .collect();
    let arguments: Vec<&str> = lines.iter().map(String::as_str).collect();
    let read =
        t3dd_settings::file::read_command_line(&arguments, index, &RegistrySettings::default());
    if let Some(refused) = read.errors.first() {
        return Err(error::fact(format!(
            "{path}: {}: {}",
            refused.code, refused.message
        )));
    }
    let mut facts = FactSet::new();
    for (name, value) in read.facts {
        facts.set(&name, value);
    }
    Ok(facts)
}

/// The machine as the start reads it: once, and its readings counted.
struct Machine {
    memory: MachineMemoryFacts,
    topology: CpuTopology,
    given_topology: bool,
    energy: EnergyState,
    facts: FactSet,
    resolution_ns: u64,
    reads: MachineReads,
}

/// Reads the machine: the memory, the topology, the energy, the folders, the clock.
fn read_machine(clock: &MonotonicClock, host: &HostFacts) -> Result<Machine, EngineError> {
    let memory = read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    // The line read, else the alignment the engine is compiled with: the most cautious.
    let line = memory
        .cache_line_bytes
        .unwrap_or(t3dd_alloc::CACHE_ALIGNMENT_BYTES);
    let topology = read_topology(line, memory.page_bytes, FIRST_SAME_LEVEL_RATIO)
        .map_err(|refused| error::scheduler(&refused))?;
    let energy = read_energy_state();
    let folders = read_user_folders();
    let resolution_ns = clock_resolution(clock);
    let facts = machine_facts(&memory, &topology, &energy, &folders, resolution_ns, host);
    Ok(Machine {
        memory,
        topology,
        given_topology: false,
        energy,
        facts,
        resolution_ns,
        reads: MachineReads {
            memory: ONE_READING,
            topology: ONE_READING,
            energy: ONE_READING,
        },
    })
}

impl Machine {
    /// Takes `given`, facts given by the launch: when they give the levels of the cores, the
    /// scheduler starts on them, and the units the process may use follow them; every fact
    /// given wins over what the levels give.
    fn take_given(&mut self, given: &FactSet) {
        if let Some(topology) = given_topology(
            given.get(LEVELS),
            self.topology.line_bytes(),
            self.topology.page_bytes(),
        ) {
            topology_facts(&mut self.facts, &topology);
            self.topology = topology;
            self.given_topology = true;
        }
        for (name, value) in given.iter() {
            self.facts.set(name, value.clone());
        }
    }
}

/// The memory a rule of the memory reads, from the facts.
fn rule_facts(facts: &FactSet, memory: &MachineMemoryFacts) -> MemoryRuleFacts {
    let allowed = match facts.get(facts::ALLOWED) {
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

/// The fact of the class of the device.
const DEVICE_CLASS: &str = "device.class";
/// The fact of the folder of configuration of the user: the root `user` of the storage.
const USER_CONFIG_FACT: &str = "os.user_config_dir";

/// The working folder of the process: the root `local` of the storage. Empty where the system
/// gives none: no path of the root `local` is then found.
fn working_folder() -> PathBuf {
    std::env::current_dir().unwrap_or_default()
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
}

/// The start up to the freeze of the registry of settings, and the facts given or read again
/// after it.
fn freeze(launch: &HostLaunch, steps: &mut Vec<BootStep>) -> Result<Frozen, EngineError> {
    let clock = MonotonicClock::start();
    ThreadStopwatch::calibrate();
    // The journal keeps the first clock given: a second host of the process shares it.
    let _first = t3dd_journal::set_clock(clock);
    steps.push(BootStep::Clocks);
    install_hash_seed(drawn_bits());
    steps.push(BootStep::HashSeed);
    // Asked once of the provider of threads the scheduler is made with.
    let host = HostFacts {
        kind: launch.kind,
        profile: launch.profile,
        caller_may_wait: t3dd_tasks::ThreadProvider::caller_may_block(&t3dd_tasks::NativeThreads),
    };
    let mut machine = read_machine(&clock, &host)?;
    steps.push(BootStep::FactsRead);
    let mut builder = SettingsBuilder::new(&[], launch.kind, launch.profile);
    inscribe_every_set(&mut builder, launch.sets)?;
    steps.push(BootStep::SetsInscribed);
    let own = RegistrySettings::default();
    let launched = read_arguments(&launch.arguments, builder.decl_index(), &own)?;
    let mut given = FactSet::new();
    for (name, value) in &launched.read.facts {
        given.set(name, value.clone());
    }
    let given_device_class = !matches!(given.get(DEVICE_CLASS), FactValue::Absent);
    machine.take_given(&given);
    builder.add_facts(machine.facts.clone());
    // The files: of the project, of the player, of the session, through the storage.
    let project = project_given(&launched.read).map_or_else(working_folder, PathBuf::from);
    let user = match machine.facts.get(USER_CONFIG_FACT) {
        FactValue::Text(folder) => Some(PathBuf::from(&**folder)),
        _ => None,
    };
    let working = working_folder();
    let early = early_roots(&project, user.as_deref(), &working);
    let storage = host_storage(early.clone());
    let context = DefaultContext {
        host: launch.kind,
        profile: launch.profile,
    };
    let place = player_place(&project, &launched, &machine.facts, context);
    let mut files = FilesRead::default();
    {
        let reader = Reader {
            storage: &*storage,
            working: &working,
            index: builder.decl_index(),
            own: &own,
            limits: FileLimits::default(),
        };
        reader.check_project(&project)?;
        reader.project_files(&mut files);
        if let Some(place) = &place {
            reader.player_file(place, &mut files);
        }
        reader.session_files(&launched.read.files, &mut files);
    }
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
    let refused_files: Vec<(String, String)> = files
        .unreadable
        .into_iter()
        .chain(report.file_errors.iter().map(|(path, refused)| {
            (
                path.to_string(),
                format!(
                    "{}: line {}, column {}: {}",
                    refused.code, refused.at.line, refused.at.column, refused.message
                ),
            )
        }))
        .collect();
    if let Some((path, why)) = refused_files.first() {
        if file_settings.strict_files {
            return Err(error::file(path, why));
        }
        for (path, why) in &refused_files {
            // The standard output belongs to the server: what the start says goes to the
            // standard error.
            eprintln!("warning: {path}: {why}");
        }
    }
    // Facts given by a file, the memory read again, the topology read again: once each, at
    // most, after the freeze.
    if !file_settings.facts_override.is_empty() {
        let path = session_path(&file_settings.facts_override, &working).ok_or_else(|| {
            error::fact(format!(
                "{}: a file of given facts is a logical path, or a path of the working folder",
                file_settings.facts_override
            ))
        })?;
        let reader = Reader {
            storage: &*storage,
            working: &working,
            index: registry.decl_index(),
            own: &own,
            limits: FileLimits::default(),
        };
        let text = reader
            .text(&path)?
            .ok_or_else(|| error::fact(format!("{path}: no such file")))?;
        let given = facts_of_text(&text, &path, registry.decl_index())?;
        machine.take_given(&given);
        let mut pushed = given;
        if machine.given_topology {
            topology_facts(&mut pushed, &machine.topology);
        }
        apply_facts(&mut registry, pushed);
        steps.push(BootStep::FactsGiven);
    }
    let memory = memory_sets(&registry);
    if machine.memory.total_bytes.is_none()
        && memory.memory.unread_total_bytes != t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES
    {
        machine.memory = read_machine_memory_facts(memory.memory.unread_total_bytes);
        machine.reads.memory += ONE_READING;
        apply_facts(
            &mut registry,
            FactSet::new().with(
                facts::ALLOWED,
                FactValue::Unsigned(machine.memory.allowed_bytes),
            ),
        );
        steps.push(BootStep::MemoryReread);
    }
    if let Some(topology) = topology_after_freeze(
        &registry,
        machine.given_topology,
        machine.topology.line_bytes(),
        machine.topology.page_bytes(),
    ) {
        machine.reads.topology += ONE_READING;
        let mut read = FactSet::new();
        topology_facts(&mut read, &topology);
        apply_facts(&mut registry, read);
        machine.topology = topology;
        steps.push(BootStep::TopologyReread);
    }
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
    })
}

/// The start of a host: the steps of §3.7 in the order of docs/design/core.md amendment 25
/// point 16 (a).
///
/// # Errors
///
/// A refusal of the start: an argument, a key declared twice, a file under
/// `setting.strict_files`, a fact given wrong, the folder of the project, the memory under the
/// lowest budget, the scheduler; its code, its message and its hint.
pub fn start(launch: HostLaunch) -> Result<RunningHost, EngineError> {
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
    } = freeze(&launch, &mut steps)?;
    let allowed = rule_facts(registry.facts(), &machine.memory).allowed_bytes;
    if allowed < BUDGET_BYTES_LOWEST {
        return Err(error::memory_too_small(allowed, BUDGET_BYTES_LOWEST));
    }
    check_stacks(&registry)?;
    if !given_device_class {
        t3dd_journal::journal!(
            info,
            "engine",
            "device.class is not read on this system: the host takes {}",
            UNREAD_DEVICE_CLASS.as_str()
        );
    }
    let catalog = SettingsCatalog::freeze(&registry);
    let commands_values = command_sets(&registry).values();
    let search = SettingsSearch::freeze(&registry, &catalog, &commands_values.search);
    steps.push(BootStep::CatalogFrozen);
    // The crates of layer 0 take their values before any thread of the scheduler.
    let mut socle =
        SocleInForce::resolved(&registry, rule_facts(registry.facts(), &machine.memory));
    socle.apply_layer_zero(&registry, ChangedParts::ALL);
    steps.push(BootStep::LayerZeroApplied);
    let config = scheduler_config(
        &registry,
        &memory_sets(&registry),
        &command_sets(&registry),
        machine.resolution_ns,
    );
    let scheduler = start_scheduler(&config, &machine.topology)?;
    steps.push(BootStep::SchedulerStarted);
    let base = foundation(&registry);
    let seed = SessionSeed::from_drawn_bits(base.id.session_seed.unwrap_or_else(drawn_bits));
    let rate = lot_rate(base.service_only.lot_budget_us);
    let state = Arc::new(HostState::new(launch.sets.len()));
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
            // The whole steps of a second of lots: what the registry counts its bounds on.
            steps_per_second: rate.num().checked_div(rate.den()).unwrap_or(u32::MAX),
            project_fingerprint: fingerprint(&project),
        },
    );
    for set in [
        &t3dd_command::CORE_SET,
        &SETTING_COMMANDS,
        &TASK_SET,
        &HOST_SET,
    ] {
        builder
            .add_set(set)
            .map_err(|refused| error::freeze("commands", &refused))?;
    }
    builder.with_storage(host_storage(storage_roots(early, &commands_values)));
    let published: Vec<Box<dyn core::any::Any + Send + Sync>> = vec![
        Box::new(catalog),
        Box::new(search),
        Box::new(SchedulerHandle::new(&scheduler)),
        Box::new(HostStateHandle(Arc::clone(&state))),
    ];
    for state in published {
        builder
            .publish(state)
            .map_err(|refused| error::freeze("commands", &refused))?;
    }
    if let Some(place) = place {
        builder
            .publish(Box::new(place))
            .map_err(|refused| error::freeze("commands", &refused))?;
    }
    let commands = Arc::new(
        builder
            .freeze()
            .map_err(|refused| error::freeze("commands", &refused))?,
    );
    steps.push(BootStep::CommandsFrozen);
    commands.set_runner(Box::new(scheduler.job_runner(Arc::downgrade(&commands))));
    // The main track, without a world.
    let (budget, play) = (BOUNDARY_READER.read)(
        registry
            .current(CommandSettings::DECL, None)
            .ok_or_else(|| error::freeze("settings", &"command.* is not inscribed"))?,
        registry
            .current(CommandPlaySettings::DECL, None)
            .ok_or_else(|| error::freeze("settings", &"command.play.* is not inscribed"))?,
        rate,
    );
    let main = commands
        .open_track(MAIN_TRACK, &play)
        .map_err(|refused| error::freeze("commands", &refused))?;
    let mut players =
        PlayerTable::new(&play).map_err(|refused| error::freeze("commands", &refused))?;
    let _local = players.add(true);
    let world = ServiceOnlyWorld {
        reads: BoundaryReads::new(main.inbound_places()),
        players,
    };
    let resolved_sets: Vec<Box<dyn Reflect>> = launch
        .sets
        .iter()
        .filter_map(|set| registry.current(set, None))
        .map(|values| {
            let copy: Box<dyn Reflect> = values.clone_set();
            copy
        })
        .collect();
    let compiler = registry.profile_compiler();
    let mut saves = CallSource::interface(SAVES_SOURCE);
    saves.set_grants(Grants::NONE.grant(Effect::Persist));
    let service = SettingsService::new(registry, compiler, saves.id());
    steps.push(BootStep::ServiceBuilt);
    socle.apply_commands(service.registry(), &commands);
    let energy = EnergyFollower::started(&scheduler, service.registry().facts(), machine.energy);
    steps.push(BootStep::CommandValuesApplied);
    let waker = Arc::new(LoopWaker::new(Arc::clone(&state)));
    commands.set_service_waker(Box::new(RegistryWaker(Arc::clone(&waker))));
    // The journal wakes the loop asleep. Once in a process: a second host of the same process
    // is woken by its own registry and its dues only.
    let _first_host =
        t3dd_journal::set_idle_waker(Waker::from(Arc::new(JournalWaker(Arc::clone(&waker)))));
    let memory_values = socle.memory_values(service.registry());
    let pressure = PressureWatcher::new(
        &memory_values,
        machine.memory.total_bytes,
        machine.memory.allowed_bytes,
    )
    .map_err(|refused| error::freeze("settings", &refused))?;
    let next_pressure =
        (memory_values.pressure_poll_interval_ms != PRESSURE_READING_OFF).then(|| clock.now());
    let record = commands.open_global_record();
    let ids =
        IdSource::new(seed, FIRST_STEP).map_err(|refused| error::freeze("commands", &refused))?;
    let service_loop = ServiceOnlyLoop {
        throttle: ThrottleEvents::new(&commands),
        task_events: TaskEvents::new(&commands, &scheduler),
        commands,
        lent: Lent {
            service,
            scheduler: SchedulerHandle::new(&scheduler),
        },
        world,
        main,
        history: NoDocuments,
        tick: FIRST_STEP,
        waiting: VecDeque::new(),
        ids,
        record,
        saves,
        budget,
        play,
        lot_budget: ServiceOnlyLoop::lot_budget_us(base.service_only.lot_budget_us),
        clock,
        waker,
        facts: SchedulerFacts::default(),
        energy,
        pressure,
        next_pressure,
        socle,
        scheduler,
        topology: machine.topology,
        resolution_ns: machine.resolution_ns,
        state,
        host_sets: launch.sets,
        pending_facts: None,
        flush: false,
        active_since_poll: false,
        reread: None,
        drain_refused: false,
    };
    Ok(RunningHost {
        service_loop,
        grants: launched.grants,
        sets: launch.sets,
        resolved: resolved_sets,
        steps,
        reads: machine.reads,
        threads: Arc::new(Mutex::new(Vec::new())),
    })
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

/// The stack of a thread that checks a reflected value holds at least the lower bound of its
/// own setting and the room of a pattern (docs/design/core.md amendment 25 point 12).
fn check_stacks(registry: &SettingsRegistry) -> Result<(), EngineError> {
    let room = resolved::<crate::settings::build::PatternSettings>(
        registry,
        crate::settings::build::PatternSettings::DECL,
    )
    .stack_room_bytes;
    let tasks = task_sets(registry);
    let stacks = [
        (
            "task.stack_bytes.frame",
            tasks.stack.frame,
            *t3dd_tasks::TaskStackSettings::FRAME_RANGE.start(),
        ),
        (
            "task.stack_bytes.service",
            tasks.stack.service,
            *t3dd_tasks::TaskStackSettings::SERVICE_RANGE.start(),
        ),
        (
            "task.stack_bytes.dedicated.link",
            tasks.dedicated_stack.link,
            *t3dd_tasks::TaskDedicatedStackSettings::LINK_RANGE.start(),
        ),
    ];
    for (name, bytes, least) in stacks {
        if bytes < least.saturating_add(room) {
            return Err(error::combination(
                name,
                "reflect.pattern.stack_room_bytes",
                "the stack of a thread that checks a reflected value holds the lower bound of its own setting and the room of a pattern",
            ));
        }
    }
    Ok(())
}
