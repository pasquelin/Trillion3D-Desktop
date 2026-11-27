//! The start of a host (docs/design/core.md §3.7, amendment 25 point 2): steps 1, 2, 4, 5 and
//! 6 of the order of the whole engine. (1) The clocks before any thread, the seed of the
//! tables, the facts of the machine read once, replaced by the facts given; (2) the registry
//! built with every set; (3) the files read, then the command line; (4) the registry of
//! settings frozen, its catalogue and its search published with the registry of commands,
//! which freezes after the scheduler is made, the service built, the place of the files of the
//! player published; (5) the scheduler; (6) the values of the foundation put in force. A start
//! refused says its error, its code and its hint; nothing is served.

pub mod arguments;
pub mod error;
pub mod facts;
pub mod files;
pub mod folders;

use std::collections::VecDeque;
use std::hash::{BuildHasher, Hasher as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use t3dd_alloc::rules::BUDGET_BYTES_LOWEST;
use t3dd_alloc::{MachineMemoryFacts, MemoryRuleFacts, PressureWatcher, read_machine_memory_facts};
use t3dd_base::{
    HostKind, HostProfile, IdSource, MonotonicClock, Rate, SessionSeed, ThreadStopwatch,
};
use t3dd_collections::{ContentHash, install_hash_seed};
use t3dd_command::{
    BoundaryReads, CallSource, Capabilities, Effect, Grants, HostFacts as CommandHostFacts,
    MAIN_TRACK, NativeFiles, NoDocuments, PlayerTable, RegistryBuilder, ShippedOutput, StoragePath,
    StorageRoot,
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
use t3dd_topology::{CpuTopology, read_energy_state, read_topology};

use self::arguments::{Launched, project_given, read_arguments};
use self::error::EngineError;
use self::facts::{HostFacts, LEVELS, clock_resolution, given_topology, machine_facts};
use self::files::{FilesRead, Reader};
use self::folders::read_user_folders;
use crate::host::{HOST_SET, HostState, HostStateHandle, LaunchGrants};
use crate::service_only::{
    Lent, LoopWaker, RegistryWaker, SAVES_SOURCE, ServiceOnlyLoop, ServiceOnlyWorld,
};
use crate::settings::apply::{ChangedParts, SocleInForce};
use crate::settings::boundary::BOUNDARY_READER;
use crate::settings::command::{CommandPlaySettings, CommandSettings};
use crate::settings::foundation::US_PER_SECOND;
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

/// A step of the start, in the order it came: what `boot_order_holds` reads.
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
    /// The facts of the memory read again, the physical memory unread and its setting changed.
    MemoryReread,
    /// The topology read again, its setting changed.
    TopologyReread,
    /// The facts given by `setting.facts_override` applied.
    FactsGiven,
    /// The scheduler started.
    SchedulerStarted,
    /// The registry of commands frozen.
    CommandsFrozen,
    /// The values of the foundation put in force.
    SocleApplied,
}

/// A host started, before it serves.
pub struct RunningHost {
    pub(crate) service_loop: ServiceOnlyLoop,
    pub(crate) grants: LaunchGrants,
    pub(crate) sets: &'static [&'static SettingSetDecl],
    pub(crate) resolved: Vec<Box<dyn Reflect>>,
    pub(crate) steps: Vec<BootStep>,
    pub(crate) threads: Arc<Mutex<Vec<t3dd_tasks::DedicatedThread>>>,
}

impl RunningHost {
    /// The steps of the start, in their order.
    pub fn boot_steps(&self) -> &[BootStep] {
        &self.steps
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
/// one file per project under `setting.dev_user_dir` for every other host.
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
    batch.push(0, SettingsEntry::Facts(facts));
    let mut out = VersionOut::new();
    let _version = registry.apply_batch(&mut batch, &mut out);
    out.free_released();
}

/// The facts of a file of given facts: one fact per line, `name=value`, as `--fact` takes it;
/// `#` opens a comment.
fn facts_of_file(path: &Path, index: &t3dd_settings::DeclIndex) -> Result<FactSet, EngineError> {
    let text = std::fs::read_to_string(path)
        .map_err(|why| error::fact(format!("{}: {why}", path.display())))?;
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
            "{}: {}: {}",
            path.display(),
            refused.code,
            refused.message
        )));
    }
    let mut facts = FactSet::new();
    for (name, value) in read.facts {
        facts.set(&name, value);
    }
    Ok(facts)
}

/// The machine as the start reads it: once.
struct Machine {
    memory: MachineMemoryFacts,
    topology: CpuTopology,
    given_topology: bool,
    energy: t3dd_topology::EnergyState,
    facts: FactSet,
    resolution_ns: u64,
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
    })
}

/// The memory a rule of the memory reads, from the facts.
fn rule_facts(facts: &FactSet, memory: &MachineMemoryFacts) -> MemoryRuleFacts {
    let allowed = match facts.get(facts::ALLOWED) {
        FactValue::Unsigned(bytes) => *bytes,
        _ => memory.allowed_bytes,
    };
    let device_class = match facts.get("device.class") {
        FactValue::Text(text) => t3dd_alloc::DeviceClass::parse(text).ok(),
        _ => None,
    }
    .or_else(facts::device_class)
    .unwrap_or(t3dd_alloc::DeviceClass::Desktop);
    MemoryRuleFacts {
        page_bytes: memory.page_bytes,
        allowed_bytes: allowed,
        device_class,
        os: std::env::consts::OS,
    }
}

/// Steps 1 to 6 of §3.7: clocks, facts, registry, files, freeze, scheduler, values of the
/// foundation.
///
/// # Errors
///
/// A refusal of the start: an argument, a key declared twice, a file under
/// `setting.strict_files`, a fact given wrong, the folder of the project, the memory under the
/// lowest budget, the scheduler; its code, its message and its hint.
pub fn start(launch: HostLaunch) -> Result<RunningHost, EngineError> {
    let mut steps = Vec::new();
    // (1) The clocks, before any thread of the engine.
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
    // (2) The registry, every set inscribed.
    let mut builder = SettingsBuilder::new(&[], launch.kind, launch.profile);
    inscribe_every_set(&mut builder, launch.sets)?;
    steps.push(BootStep::SetsInscribed);
    let own = RegistrySettings::default();
    let launched = read_arguments(&launch.arguments, builder.decl_index(), &own)?;
    // The facts given replace those read.
    for (name, value) in &launched.read.facts {
        machine.facts.set(name, value.clone());
    }
    if let Some(topology) = given_topology(
        machine.facts.get(LEVELS),
        machine.topology.line_bytes(),
        machine.topology.page_bytes(),
    ) && launched
        .read
        .facts
        .iter()
        .any(|(name, _)| &**name == LEVELS)
    {
        machine.topology = topology;
        machine.given_topology = true;
    }
    builder.add_facts(machine.facts.clone());
    // (3) The files: of the project, of the player, of the session.
    let project = PathBuf::from(
        project_given(&launched.read)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .ok()
                    .and_then(|folder| folder.to_str().map(str::to_owned))
                    .unwrap_or_default()
            }),
    );
    std::fs::read_dir(&project)
        .map_err(|why| error::project(&project.display().to_string(), &why))?;
    let context = DefaultContext {
        host: launch.kind,
        profile: launch.profile,
    };
    let reader = Reader {
        index: builder.decl_index(),
        own: &own,
        limits: FileLimits::default(),
    };
    let mut files = FilesRead::default();
    reader.project_files(&project, &mut files);
    let place = player_place(&project, &launched, &machine.facts, context);
    let user_root = match machine.facts.get("os.user_config_dir") {
        FactValue::Text(folder) => Some(PathBuf::from(&**folder)),
        _ => None,
    };
    if let Some(place) = &place {
        reader.player_file(user_root.as_deref(), place, &mut files);
    }
    reader.session_files(&launched.read.files, &mut files);
    for parsed in files.parsed {
        builder.add_source_file(parsed);
    }
    steps.push(BootStep::FilesRead);
    builder.add_command_line(&launched.read.settings);
    // (4) The freeze.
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
    // Given facts of a file, the memory read again, the topology read again: once each, at
    // most, after the freeze.
    if !file_settings.facts_override.is_empty() {
        let given = facts_of_file(
            Path::new(&file_settings.facts_override),
            registry.decl_index(),
        )?;
        if let Some(topology) = given_topology(
            given.get(LEVELS),
            machine.topology.line_bytes(),
            machine.topology.page_bytes(),
        ) {
            machine.topology = topology;
            machine.given_topology = true;
        }
        for (name, value) in given.iter() {
            machine.facts.set(name, value.clone());
        }
        apply_facts(&mut registry, given);
        steps.push(BootStep::FactsGiven);
    }
    let memory = memory_sets(&registry);
    if machine.memory.total_bytes.is_none()
        && memory.memory.unread_total_bytes != t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES
    {
        machine.memory = read_machine_memory_facts(memory.memory.unread_total_bytes);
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
        apply_facts(
            &mut registry,
            FactSet::new().with(LEVELS, facts::levels_of(&topology)),
        );
        machine.topology = topology;
        steps.push(BootStep::TopologyReread);
    }
    let allowed = rule_facts(registry.facts(), &machine.memory).allowed_bytes;
    if allowed < BUDGET_BYTES_LOWEST {
        return Err(error::memory_too_small(allowed, BUDGET_BYTES_LOWEST));
    }
    check_stacks(&registry)?;
    let catalog = SettingsCatalog::freeze(&registry);
    let commands_values = command_sets(&registry).values();
    let search = SettingsSearch::freeze(&registry, &catalog, &commands_values.search);
    // (5) The scheduler, before the registry of commands freezes: the registry publishes it.
    let memory = memory_sets(&registry);
    let mut socle =
        SocleInForce::resolved(&registry, rule_facts(registry.facts(), &machine.memory));
    // (6, first) The crates of layer 0 take their values before any thread of the scheduler.
    socle.apply_layer_zero(&registry, ChangedParts::ALL);
    let config = scheduler_config(
        &registry,
        &memory,
        &command_sets(&registry),
        machine.resolution_ns,
    );
    let scheduler = start_scheduler(&config, &machine.topology)?;
    steps.push(BootStep::SchedulerStarted);
    let base = foundation(&registry);
    let seed = SessionSeed::from_drawn_bits(base.id.session_seed.unwrap_or_else(drawn_bits));
    let lot_budget =
        crate::service_only::ServiceOnlyLoop::lot_budget_us(base.service_only.lot_budget_us);
    let steps_per_second = u32::try_from(
        US_PER_SECOND
            .checked_div(base.service_only.lot_budget_us)
            .unwrap_or(US_PER_SECOND),
    )
    .unwrap_or(u32::MAX);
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
            steps_per_second,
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
    builder.with_storage(Box::new(NativeFiles::new(storage_roots(
        &project,
        user_root.as_deref(),
        &commands_values,
        machine.facts.get("os.user_cache_dir"),
    ))));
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
    // The service and the main track, without a world.
    let (budget, play) = (BOUNDARY_READER.read)(
        registry
            .current(CommandSettings::DECL, None)
            .ok_or_else(|| error::freeze("settings", &"command.* is not inscribed"))?,
        registry
            .current(CommandPlaySettings::DECL, None)
            .ok_or_else(|| error::freeze("settings", &"command.play.* is not inscribed"))?,
        Rate::whole(steps_per_second),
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
    // (6) The values of the commands, the scheduler's energy.
    socle.apply_commands(service.registry(), &commands);
    let energy = EnergyFollower::started(&scheduler, service.registry().facts(), machine.energy);
    steps.push(BootStep::SocleApplied);
    let waker = Arc::new(LoopWaker::new(Arc::clone(&state)));
    commands.set_service_waker(Box::new(RegistryWaker(Arc::clone(&waker))));
    let pressure = PressureWatcher::new(
        &socle.memory_values(service.registry()),
        machine.memory.total_bytes,
        machine.memory.allowed_bytes,
    )
    .map_err(|refused| error::freeze("settings", &refused))?;
    let clock_now = clock.now();
    let next_pressure = (socle
        .memory_values(service.registry())
        .pressure_poll_interval_ms
        != u32::MIN)
        .then_some(clock_now);
    let record = commands.open_global_record();
    let ids =
        IdSource::new(seed, u64::MIN).map_err(|refused| error::freeze("commands", &refused))?;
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
        tick: u64::MIN,
        waiting: VecDeque::new(),
        ids,
        record,
        saves,
        budget,
        play,
        lot_budget,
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
    };
    Ok(RunningHost {
        service_loop,
        grants: launched.grants,
        sets: launch.sets,
        resolved: resolved_sets,
        steps,
        threads: Arc::new(Mutex::new(Vec::new())),
    })
}

/// The fingerprint of the project: the head of the hash of its folder.
fn fingerprint(project: &Path) -> u64 {
    let hash = ContentHash::of(project.to_string_lossy().as_bytes());
    let mut head = [0_u8; core::mem::size_of::<u64>()];
    head.copy_from_slice(&hash.0[..core::mem::size_of::<u64>()]);
    u64::from_le_bytes(head)
}

/// The folders of the roots of the storage: the project, the user, the kept copies, the
/// checkpoints, the local files; a root whose folder the system does not give refuses its
/// paths.
fn storage_roots(
    project: &Path,
    user: Option<&Path>,
    commands: &t3dd_command::CommandSettingsValues,
    cache: &FactValue,
) -> Vec<(StorageRoot, PathBuf)> {
    let mut roots = vec![(StorageRoot::Project, project.to_path_buf())];
    if let Some(user) = user {
        roots.push((StorageRoot::User, user.to_path_buf()));
    }
    if let Some(backup) = &commands.persist_backup_dir {
        roots.push((StorageRoot::Backup, backup.clone()));
    }
    if let Some(checkpoints) = &commands.job_checkpoint_dir {
        roots.push((StorageRoot::Checkpoint, checkpoints.clone()));
    }
    if let FactValue::Text(cache) = cache {
        roots.push((StorageRoot::Local, PathBuf::from(&**cache)));
    }
    roots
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
