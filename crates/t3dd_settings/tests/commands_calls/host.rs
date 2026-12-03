//! The host of the tests of the commands `setting.*`: a registry of commands with the domain
//! `setting`, its catalogue and search published, a storage in memory, the main track and its
//! service batch (S1, the boundary, S2, the close of the pass), a runner of jobs the tests step
//! by hand. What the frame and the facade do, and nothing more.

use core::any::{Any, TypeId};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use t3dd_base::{HostKind, HostProfile, IdSource, ModuleName, Nanos, SessionSeed, TickIndex};
use t3dd_collections::NameId;
use t3dd_collections::SequencedRing;
use t3dd_command::persist::StorageLock;
use t3dd_command::{
    BackgroundRunner, BoundaryBudget, BoundaryInput, BoundaryReads, CallRecordEntry, CallRequest,
    CallSource, CallTicket, Capabilities, CommandSettingsChanged, CommandSettingsValues, Envelope,
    GlobalInput, HistoryBounds, HistoryStore, HostFacts, InvocationId, JobPoll, JobTask,
    MAIN_TRACK, MemoryStorage, OpenDocuments, PlayLimits, PlayerTable, Registry, RegistryBuilder,
    ShippedOutput, SpawnRefused, StorageBackend, StorageError, StorageOp, StoragePath,
    StorageResult, StorageRoot, StorageStart, StorageTicket, StorageWake, TrackCommands,
    WorldAccess, WorldRead,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{
    SETTING_COMMANDS, SettingsCatalog, SettingsSearch, SettingsService, declare_sets,
};
use t3dd_settings::file::UserFilePlace;
use t3dd_settings::{
    CombinationError, DeclaredKey, FactView, KeyedSetting, SettingChoice, SettingDecl, SettingList,
    SettingSetDecl, SettingSetValue, SettingValue, Settings, SettingsBuilder,
};

pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// Nanoseconds in a millisecond: a setting in milliseconds turned into the clock of the host.
pub const NS_PER_MS: u64 = 1_000_000;

/// The settings of the tests: a count the player writes everywhere, a title of the author,
/// a step per world, workers by a rule on the machine, the choice of a tier of quality, a free
/// choice.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "calls.settings", version = 1, default)]
#[settings(domain = "calls", group = none)]
pub struct CallSettings {
    /// A count.
    #[reflect(range(0..=100), unit = "count(items)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub count: u32,

    /// A title.
    #[reflect(length(1..=200))]
    #[setting(default = String::from("calls"), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub title: String,

    /// A step per world.
    #[reflect(range(1..=8), unit = "count(steps)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author)]
    pub steps: u8,

    /// Workers, a rule on the machine: half its units.
    #[reflect(range(1..=256), unit = "count(threads)")]
    #[setting(default = derived(half_units, reads = ["cpu.allowed_units"]),
              origin = "fact: cpu.allowed_units", sources = "project, session", writer = author)]
    pub workers: u32,

    /// The tier of quality: the profile of the group `calls_tier` chosen.
    #[setting(default = interned("mid"), machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player,
              selects = group("calls_tier"))]
    pub tier: NameId,

    /// A free choice: the profile `night` applies when on.
    #[setting(default = false, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player,
              selects = free("night"))]
    pub night: bool,
}

/// The name `name`, interned: the tier and the budget chosen when nothing chooses.
fn interned(name: &str) -> NameId {
    match t3dd_collections::intern(name) {
        Ok(id) => id,
        Err(error) => panic!("the name {name} interns: {error:?}"),
    }
}

/// Whether a machine runs the profile `turbo`: with two units or more.
fn turbo_of(view: &FactView<'_>) -> SettingValue {
    SettingValue::Bool(
        view.unsigned("cpu.allowed_units")
            .is_some_and(|units| units >= 2),
    )
}

/// What a tier of quality sets: a group of levels.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "calls.tier_settings", version = 1, default)]
#[settings(domain = "calls", group = "calls_tier")]
pub struct TierSettings {
    /// A quality.
    #[reflect(range(1..=8), unit = "count(levels)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub quality: u32,

    /// A detail.
    #[reflect(range(1..=8), unit = "count(levels)")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub detail: u32,

    /// A budget, chosen in its own group, which each tier chooses in turn.
    #[setting(default = interned("mid"), machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player,
              selects = group("calls_budget"))]
    pub budget: NameId,

    /// A free choice by a rule on the machine, which a tier may leave to its rule (`auto`).
    #[setting(default = derived(turbo_of, reads = ["cpu.allowed_units"]),
              origin = "fact: cpu.allowed_units", sources = "project, platform, user, session",
              writer = player, selects = free("turbo"))]
    pub turbo: bool,
}

/// Half the units the machine allows, one at least.
fn half_units(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(
        view.unsigned("cpu.allowed_units")
            .map_or(1, |units| (units / 2).max(1)),
    )
}

/// Two bounds that hold together: the low one under the high one, written by the player in
/// its file and in the session, and by the author in the project and in a platform file.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "duo.settings", version = 1, default)]
#[settings(domain = "duo", group = none, check = duo_valid)]
pub struct DuoSettings {
    /// The low bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub low: u32,
    /// The high bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub high: u32,
}

/// The low bound under the high one.
fn duo_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match (
        set.read(DuoSettings::LOW.field).as_unsigned(),
        set.read(DuoSettings::HIGH.field).as_unsigned(),
    ) {
        (Some(low), Some(high)) if low >= high => Err(CombinationError {
            settings: &["duo.low", "duo.high"],
            reason: "the low bound must stay under the high bound",
        }),
        _ => Ok(()),
    }
}

/// The module of the bounds that hold together.
pub const DUO_MODULE: ModuleName = ModuleName("duo");

/// A step, a base its rule derives from it, and a top over the base: an `auto` judged by the
/// value its rule gives.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "rise.settings", version = 1, default)]
#[settings(domain = "rise", group = none, check = rise_valid)]
pub struct RiseSettings {
    /// The step.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub step: u32,
    /// Twice the step, by its rule.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = derived(twice_step, reads = ["rise.step"]),
              origin = "reasoning: a test", sources = "project, session", writer = player)]
    pub base: u32,
    /// The top.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = 10, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub top: u32,
}

/// How many steps the base holds.
const STEPS_IN_BASE: u64 = 2;

/// The base the step gives.
fn twice_step(view: &FactView<'_>) -> SettingValue {
    let step = view
        .setting("rise.step")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or_default();
    SettingValue::Unsigned(STEPS_IN_BASE * step)
}

/// The base under the top; the step is in cause, since the base follows it.
fn rise_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match (
        set.read(RiseSettings::BASE.field).as_unsigned(),
        set.read(RiseSettings::TOP.field).as_unsigned(),
    ) {
        (Some(base), Some(top)) if base >= top => Err(CombinationError {
            settings: &["rise.step", "rise.base", "rise.top"],
            reason: "the base must stay under the top",
        }),
        _ => Ok(()),
    }
}

/// The module of the step and its base.
pub const RISE_MODULE: ModuleName = ModuleName("rise");

/// Two bounds per world that hold together, under a cap common to every world.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ridge.settings", version = 1, default)]
#[settings(domain = "ridge", group = none, check = ridge_valid)]
pub struct RidgeSettings {
    /// The low bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub low: u32,
    /// The high bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub high: u32,
    /// The cap, one value for every world.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 16, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub cap: u32,
}

/// The low bound under the high one, and the high one at most the cap, in each world.
fn ridge_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match (
        set.read(RidgeSettings::LOW.field).as_unsigned(),
        set.read(RidgeSettings::HIGH.field).as_unsigned(),
        set.read(RidgeSettings::CAP.field).as_unsigned(),
    ) {
        (Some(low), Some(high), _) if low >= high => Err(CombinationError {
            settings: &["ridge.low", "ridge.high"],
            reason: "the low bound must stay under the high bound",
        }),
        (_, Some(high), Some(cap)) if high > cap => Err(CombinationError {
            settings: &["ridge.high", "ridge.cap"],
            reason: "the high bound must stay at most the cap",
        }),
        _ => Ok(()),
    }
}

/// The module of the bounds per world.
pub const RIDGE_MODULE: ModuleName = ModuleName("ridge");

/// The module of the settings of the tests.
pub const CALLS_MODULE: ModuleName = ModuleName("calls");

/// The weight of each lane, one per key of [`LANE_KINDS`]. Declared as derived, `lane.weight.*`;
/// the host takes it renamed by [`LANE_SET`], the key in the middle of the name.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "lane.settings", version = 1, default)]
#[settings(domain = "lane", group = none)]
pub struct LaneSettings {
    /// The weight of a lane.
    #[reflect(range(1..=50), unit = "none")]
    #[setting(default = 5, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player, keys = "lane_kinds")]
    pub weight: KeyedSetting<u32>,
}

/// The set of keys of the lanes.
pub const LANE_KINDS: &str = "lane_kinds";

/// The module of the lanes.
pub const LANE_MODULE: ModuleName = ModuleName("lane");

/// The module that gives the fast lane its default.
pub const SWIFT_MODULE: ModuleName = ModuleName("swift");

/// Setting default (lane.fast.weight): the fast lane weighs more than the others.
pub const FAST_LANE_WEIGHT: u32 = 9;

/// The weight of the lanes, as a declaration by hand names it: the key in the middle
/// (`lane.<kind>.weight`), as `frame.family.*.budget_permille` is.
static LANE_WEIGHT: [SettingDecl; 1] = [SettingDecl {
    name: "lane.*.weight",
    ..LaneSettings::DECL.settings[0]
}];

/// The set of the lanes the host declares, a global one: its value is that of [`LaneSettings`].
pub static LANE_SET: SettingSetDecl = SettingSetDecl {
    settings: &LANE_WEIGHT,
    ..*LaneSettings::DECL
};

/// The key of the lane `text`.
pub fn lane_key(text: &str) -> t3dd_base::NameKey {
    match t3dd_base::NameKey::new(text) {
        Ok(key) => key,
        Err(error) => panic!("{text} is a key: {error:?}"),
    }
}

/// The keys of the lanes: `fast`, whose default the module `swift` gives, then `slow`, which
/// takes the default of the declaration.
pub fn lane_keys() -> [DeclaredKey; 2] {
    [
        DeclaredKey::with_default(
            lane_key("fast"),
            t3dd_settings::key_default!(SWIFT_MODULE, crate::host::FAST_LANE_WEIGHT),
        ),
        DeclaredKey::plain(lane_key("slow")),
    ]
}

/// The module of the settings marked `admin` of the tests.
pub const GATE_MODULE: ModuleName = ModuleName("gate");

/// Settings marked `admin`, as a module declares them: a list of scopes the player's file and
/// the session give, under a former name too; and a folder of the project the engine trusts,
/// its default a rule on the folder of configuration of the machine.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gate.settings", version = 1, default)]
#[settings(domain = "gate", group = none)]
pub struct GateSettings {
    /// The scopes a connection of the tests is granted.
    #[reflect(length(0..=8))]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "user, session", writer = author, renamed_from = ["gate.grants"],
              admin)]
    pub scopes: SettingList<String>,

    /// A folder the engine of the tests reads back and believes.
    #[reflect(length(0..=256))]
    #[setting(default = derived(trusted_folder, reads = ["os.user_config_dir"]),
              origin = "fact: os.user_config_dir", sources = "project, session",
              writer = author, admin)]
    pub folder: String,
}

/// `"gate"` when the machine has a folder of configuration, whatever it is; empty without one.
fn trusted_folder(view: &FactView<'_>) -> SettingValue {
    SettingValue::Text(Box::from(
        view.text("os.user_config_dir").map_or("", |_| "gate"),
    ))
}

/// A choice without a starting value, as the scopes of the link are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "pick.choice")]
pub enum PickChoice {
    /// The first.
    Alpha,
    /// The second.
    Beta,
    /// The third.
    Gamma,
}

/// The module of the lists of choices.
pub const PICK_MODULE: ModuleName = ModuleName("pick");

/// Lists of choices and a choice that may be absent, which every path writes by name.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "pick.settings", version = 1, default)]
#[settings(domain = "pick", group = none)]
pub struct PickSettings {
    /// The choices taken, in order.
    #[reflect(length(0..=8))]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub choices: SettingList<PickChoice>,

    /// Known color spaces, by their names.
    #[reflect(length(0..=8))]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub spaces: SettingList<t3dd_base::ColorSpace>,

    /// One choice, or none.
    #[setting(default = None, machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub first: Option<PickChoice>,

    /// Notes, a list without a length of its own: `setting.max_list_items` bounds it alone.
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub notes: SettingList<String>,

    /// Marks per world, a list a scene gives: `setting.max_list_items` bounds it alone.
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              scope = track, sources = "project, scene, session", writer = player)]
    pub marks: SettingList<String>,
}

/// The file of the project.
#[cfg(feature = "author-files")]
pub const PROJECT_FILE: &str = "settings/project.toml";

/// A path of the project.
#[cfg(feature = "author-files")]
pub fn project_path(relative: &str) -> StoragePath {
    match StoragePath::new(StorageRoot::Project, relative) {
        Some(path) => path,
        None => panic!("{relative} is a path"),
    }
}

/// A storage in memory shared between the registry of commands and the test.
pub struct Shared(pub Arc<MemoryStorage>);

impl StorageBackend for Shared {
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
        self.0.begin(op, wake)
    }
    fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
        self.0.take(ticket)
    }
    fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
        self.0.woken(out);
    }
    fn answers_at_once(&self) -> bool {
        self.0.answers_at_once()
    }
    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        self.0.try_lock(path)
    }
    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<Option<StorageLock>, StorageError> {
        self.0.write_locked(path, bytes, sync)
    }
    fn create_locked(
        &self,
        path: &StoragePath,
        attempts: u32,
    ) -> Result<StorageLock, StorageError> {
        self.0.create_locked(path, attempts)
    }
    fn pending_names(&self) -> Option<&t3dd_command::persist::PendingNames> {
        self.0.pending_names()
    }
}

/// A runner of jobs that keeps them for the test to step.
#[derive(Default)]
pub struct Jobs {
    pub waiting: Mutex<VecDeque<JobTask>>,
    pub spawned: Mutex<Vec<&'static str>>,
}

/// The runner, shared between the registry and the test.
pub struct SharedJobs(pub Arc<Jobs>);

impl BackgroundRunner for SharedJobs {
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>> {
        locked(&self.0.spawned).push(job.command());
        locked(&self.0.waiting).push_back(job);
        Ok(())
    }
}

/// What `mutex` holds; a lock poisoned fails the test, never loses a job.
fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(_) => panic!("a lock of the jobs of the test is poisoned"),
    }
}

/// A world of the main track: what its boundary reads.
pub struct MainWorld {
    resources: Vec<Box<dyn Any + Send + Sync>>,
}

impl WorldRead for MainWorld {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        for resource in &self.resources {
            let any: &dyn Any = resource.as_ref();
            if any.type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for MainWorld {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        for resource in &mut self.resources {
            let any: &mut dyn Any = resource.as_mut();
            if (*any).type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// What the service batch of the main track lends: the settings service, as the frame loop lends
/// it, shared with the threads that read it (`WorldRead: Sync`), without a lock.
pub struct Lent {
    service: SettingsService,
}

impl Lent {
    /// The service, to read or write between two batches.
    pub fn service(&mut self) -> &mut SettingsService {
        &mut self.service
    }
}

impl WorldRead for Lent {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id != TypeId::of::<SettingsService>() {
            return false;
        }
        f(&self.service);
        true
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for Lent {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id != TypeId::of::<SettingsService>() {
            return false;
        }
        f(&mut self.service);
        true
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The facts of the host of the tests.
pub fn host_facts() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0xca11),
        steps_per_second: STEPS_PER_SECOND,
        project_fingerprint: 0xca11,
    }
}

/// The steps per second of the main track.
const STEPS_PER_SECOND: u32 = 120;

/// The number of the source the service calls `setting.user.save` by.
const SAVES_SOURCE: u32 = 90;

/// The service batches and the steps of jobs a test settles within: past them, something
/// never calms, and the test fails.
const SETTLE_ROUNDS: usize = 64;

/// The host of the tests.
pub struct Host {
    pub commands: Registry,
    pub storage: Arc<MemoryStorage>,
    pub jobs: Arc<Jobs>,
    pub lent: Lent,
    /// The local source the facade keeps for the writes of the player's files.
    saves: CallSource,
    main: TrackCommands,
    world: MainWorld,
    history: HistoryStore,
    limits: PlayLimits,
    budget: BoundaryBudget,
    tick: u64,
    waiting: VecDeque<Box<Envelope>>,
    ids: IdSource,
    record: Option<SequencedRing<CallRecordEntry>>,
    /// The envelopes answered so far, not yet read by the test.
    pub answers: Vec<Envelope>,
    pub now: Nanos,
    source: CallSource,
    /// The operations of storage answered later, since the host started.
    answered_later: usize,
    /// The settings of the registry of commands, as last applied.
    command_settings: CommandSettingsValues,
}

/// What a host starts from: the text of the project file, other files of the project (a path
/// under the project, its text), a file of profiles of the engine, the place of the files of
/// the player, and the name of the player's file there (`player/settings.json` by default).
#[derive(Default)]
pub struct Start {
    pub project: Option<&'static str>,
    pub files: &'static [(&'static str, &'static str)],
    pub engine: Option<&'static str>,
    pub user_place: bool,
    pub user_file: Option<&'static str>,
    /// Whether the host declares the lanes, a setting per key whose keys have defaults of
    /// their own or not.
    pub keyed: bool,
    /// Whether the host declares the settings marked `admin` of the tests of the writes that
    /// wait for a person.
    pub marked: bool,
    /// Whether the host declares the lists of choices (`PickSettings`).
    pub choices: bool,
}

/// Where the profiles of the engine of the tests are read from.
#[cfg(feature = "author-files")]
pub const ENGINE_PROFILES: &str = "engine/calls.toml";

impl Host {
    /// A host with a project file when given, the place of the player's files published.
    pub fn new(start: Start) -> Self {
        match Self::try_new(start) {
            Ok(host) => host,
            Err(error) => panic!("the host of the tests starts: {error}"),
        }
    }

    fn try_new(start: Start) -> Result<Self, Box<dyn std::error::Error>> {
        let storage = Arc::new(MemoryStorage::new());
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        declare_sets(&mut builder)?;
        builder.add_set(CALLS_MODULE, CallSettings::DECL)?;
        builder.add_set(CALLS_MODULE, TierSettings::DECL)?;
        builder.add_set(DUO_MODULE, DuoSettings::DECL)?;
        builder.add_set(RISE_MODULE, RiseSettings::DECL)?;
        builder.add_set(RIDGE_MODULE, RidgeSettings::DECL)?;
        if start.keyed {
            builder.declare_keys(LANE_KINDS, &lane_keys());
            builder.add_set(LANE_MODULE, &LANE_SET)?;
        }
        if start.marked {
            builder.add_set(GATE_MODULE, GateSettings::DECL)?;
        }
        if start.choices {
            builder.add_set(PICK_MODULE, PickSettings::DECL)?;
        }
        // The files of the author, read as the facade reads them at the start; a build
        // without them has none.
        #[cfg(feature = "author-files")]
        {
            use t3dd_settings::FileLayer;
            let mut files: Vec<(FileLayer, &str, &str)> = Vec::new();
            if let Some(text) = start.project {
                files.push((FileLayer::Project, PROJECT_FILE, text));
            }
            for (relative, text) in start.files {
                let platform = relative
                    .strip_prefix("settings/platforms/")
                    .and_then(|name| name.strip_suffix(".toml"));
                let layer = match platform {
                    Some(name) => FileLayer::Platform(t3dd_base::NameKey::new(name)?),
                    None if relative.starts_with("settings/profiles/") => {
                        FileLayer::ProjectProfiles
                    }
                    None => panic!("{relative}: neither a platform nor a file of profiles"),
                };
                files.push((layer, relative, text));
            }
            if let Some(text) = start.engine {
                files.push((FileLayer::EngineProfiles, ENGINE_PROFILES, text));
            }
            // The index read once for every file.
            let index = builder.decl_index().clone();
            for (layer, relative, text) in files {
                let path = project_path(relative);
                storage
                    .write(&path, text.as_bytes())
                    .map_err(|error| error.path)?;
                let origin = t3dd_settings::FileOrigin {
                    layer,
                    path: path.to_text().into_boxed_str(),
                    content: t3dd_collections::ContentHash::of(text.as_bytes()),
                };
                let parsed = t3dd_settings::file::parse_settings_file(
                    text,
                    origin,
                    &index,
                    &t3dd_settings::RegistrySettings::default(),
                );
                builder.add_source_file(parsed);
            }
        }
        #[cfg(not(feature = "author-files"))]
        let _ = (start.project, start.files, start.engine);
        let (registry, _) = builder.freeze()?;
        let catalog = SettingsCatalog::freeze(&registry);
        let settings = CommandSettingsValues::with_rules(None, 1 << 30);
        let search = SettingsSearch::freeze(&registry, &catalog, &settings.search);
        let mut commands = RegistryBuilder::new(super::order::DIRECTORY, &settings, host_facts());
        commands.add_set(&t3dd_command::CORE_SET)?;
        commands.add_set(&SETTING_COMMANDS)?;
        commands.add_set(&super::order::ORDER_SET)?;
        commands.with_storage(Box::new(Shared(Arc::clone(&storage))));
        commands.publish(Box::new(catalog))?;
        commands.publish(Box::new(search))?;
        if start.user_place
            && let Some(file) = StoragePath::new(
                StorageRoot::User,
                start.user_file.unwrap_or("player/settings.json"),
            )
        {
            commands.publish(Box::new(UserFilePlace::at(file)))?;
        }
        let commands = commands.freeze()?;
        let jobs = Arc::new(Jobs::default());
        commands.set_runner(Box::new(SharedJobs(Arc::clone(&jobs))));
        let limits = PlayLimits::with_rules(
            core::num::NonZeroU32::new(STEPS_PER_SECOND).ok_or("a rate of steps")?,
        );
        let main = commands.open_track(MAIN_TRACK, &limits)?;
        let mut players = PlayerTable::new(&limits)?;
        players.add(true);
        let world = MainWorld {
            resources: vec![
                Box::new(BoundaryReads::new(&main)),
                Box::new(players),
                Box::new(OpenDocuments::default()),
            ],
        };
        let compiler = registry.profile_compiler();
        let mut saves = CallSource::interface(SAVES_SOURCE);
        saves.set_grants(t3dd_command::Grants::interface().grant_all());
        let service = SettingsService::new(registry, compiler, saves.id());
        let record = commands.open_global_record();
        let mut source = CallSource::interface(1);
        source.set_grants(t3dd_command::Grants::interface().grant_all());
        Ok(Self {
            commands,
            storage,
            jobs,
            lent: Lent { service },
            saves,
            main,
            world,
            history: HistoryStore::new(HistoryBounds {
                max_steps: 100,
                max_bytes: 1 << 20,
            }),
            limits,
            budget: BoundaryBudget::with_defaults(1_000_000_000 / u64::from(STEPS_PER_SECOND)),
            tick: 0,
            waiting: VecDeque::new(),
            ids: IdSource::new(SessionSeed(0xca11), 1)?,
            record,
            answers: Vec::new(),
            now: Nanos(1_000),
            source,
            answered_later: 0,
            command_settings: settings,
        })
    }

    /// Gives the registry of commands its settings with `change` made, the way a host applies
    /// them live; a field the registry refuses fails.
    pub fn apply_command_settings(
        &mut self,
        change: impl FnOnce(&mut CommandSettingsValues),
    ) -> Outcome {
        let mut after = self.command_settings.clone();
        change(&mut after);
        let changed = CommandSettingsChanged::between(&self.command_settings, &after);
        let refused = self.commands.apply_settings(&after, &changed);
        if refused != CommandSettingsChanged::default() {
            return Err(format!("the registry refused the fields {refused:?}").into());
        }
        self.command_settings = after;
        Ok(())
    }

    /// The calls of `source` a person approved, taken again: their answers kept.
    pub fn service_waits(&mut self, source: &mut CallSource) {
        let answered = self.commands.service_waits(source);
        self.answers
            .extend(answered.into_iter().map(|envelope| *envelope));
    }

    /// Calls `name` with `args` from the source of the test; the call is queued, or answered.
    pub fn call(&mut self, name: &str, args: &str) -> CallTicket {
        self.commands
            .call(&mut self.source, CallRequest::json(name, args))
    }

    /// Calls `name` in a dry run.
    pub fn dry(&mut self, name: &str, args: &str) -> CallTicket {
        self.commands
            .call(&mut self.source, CallRequest::json(name, args).dry_run())
    }

    /// Calls `name` from `source`.
    pub fn call_from(&mut self, source: &mut CallSource, name: &str, args: &str) -> CallTicket {
        self.commands.call(source, CallRequest::json(name, args))
    }

    /// One service batch of the main track: S1, the boundary of the main track, S2, the close
    /// of the pass; the envelopes answered kept.
    pub fn lot(&mut self) {
        let service = self.lent.service();
        service.begin_lot(self.now, &self.commands);
        service.apply_waiting();
        service.start_due_saves(&self.commands, &mut self.saves, self.now);
        t3dd_command::apply_surface_writes(
            &self.commands,
            BoundaryInput {
                world: &mut self.world,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: MAIN_TRACK,
                budget: self.budget,
                play_limits: self.limits,
                commands: &mut self.main,
                hook: None,
            },
        );
        // Node S2 runs for the step the boundary played, never the next one.
        t3dd_command::apply_global_writes(
            &self.commands,
            GlobalInput {
                lent: &mut self.lent,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                waiting: &mut self.waiting,
                ids: &mut self.ids,
                record: self.record.as_mut(),
                budget: None,
            },
        );
        self.tick += 1;
        let service = self.lent.service();
        if let Some(version) = service.close_pass(&self.commands) {
            service.give_back_version(version);
        }
        service.free_released();
        while let Some(envelope) = self.commands.take_outbound() {
            self.answers.push(*envelope);
        }
    }

    /// Steps every job that waits, once each; how many ran.
    pub fn run_jobs(&mut self) -> usize {
        let taken: Vec<JobTask> = locked(&self.jobs.waiting).drain(..).collect();
        let ran = taken.len();
        for task in taken {
            if let JobPoll::Continue(task) = self.commands.step_job(task) {
                locked(&self.jobs.waiting).push_back(task);
            }
        }
        ran
    }

    /// Service batches, the operations of storage answered later and the jobs, until nothing
    /// moves: every call answered. A test that never calms fails.
    pub fn settle(&mut self) {
        for _ in 0..SETTLE_ROUNDS {
            self.lot();
            let released = self.storage.release();
            self.answered_later += released;
            let woken = self.commands.service_storage();
            let ran = self.run_jobs();
            if ran == 0
                && released == 0
                && woken == 0
                && self.storage.held() == 0
                && !self.commands.global_work()
                && self.jobs_waiting() == 0
            {
                return;
            }
        }
        panic!("the host does not calm within {SETTLE_ROUNDS} rounds");
    }

    /// The jobs that wait for a step.
    fn jobs_waiting(&self) -> usize {
        locked(&self.jobs.waiting).len()
    }

    /// Calls `name` while every operation of storage answers later (a job runs each step
    /// again from its start until its reads are answered), settles, and gives the final
    /// answer.
    pub fn run_later(&mut self, name: &str, args: &str) -> Envelope {
        self.storage.answer_later(true);
        let before = self.answered_later;
        let ticket = self.call(name, args);
        let envelope = self.settled(ticket);
        self.storage.answer_later(false);
        assert!(
            self.answered_later > before,
            "{name}: no operation of storage answered later"
        );
        envelope
    }

    /// The final answer of `invocation`, taken from those kept.
    pub fn answer(&mut self, invocation: InvocationId) -> Envelope {
        let last = self.answers.iter().rposition(|envelope| {
            envelope.invocation == invocation && envelope.status != t3dd_command::Status::Pending
        });
        match last {
            Some(at) => self.answers.remove(at),
            None => panic!("no final answer for {invocation:?}: {:?}", self.answers),
        }
    }

    /// Calls, settles, and gives the final answer.
    pub fn run(&mut self, name: &str, args: &str) -> Envelope {
        let ticket = self.call(name, args);
        self.settled(ticket)
    }

    /// A dry run, settled, and its final answer.
    pub fn run_dry(&mut self, name: &str, args: &str) -> Envelope {
        let ticket = self.dry(name, args);
        self.settled(ticket)
    }

    /// The final answer of a call: at once, or once everything settled.
    pub fn settled(&mut self, ticket: CallTicket) -> Envelope {
        match ticket {
            CallTicket::Ready(envelope) => *envelope,
            CallTicket::Queued(invocation) => {
                self.settle();
                self.answer(invocation)
            }
        }
    }

    /// The text of a file of the storage, if it exists.
    pub fn file(&self, path: &StoragePath) -> Option<String> {
        self.storage
            .read(path)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }

    /// The copies of former versions the storage keeps.
    pub fn kept_copies(&self) -> usize {
        self.storage
            .snapshot()
            .keys()
            .filter(|path| path.root == StorageRoot::Backup)
            .count()
    }

    /// Writes `text` at `path`, as a person editing the file by hand.
    #[cfg(feature = "author-files")]
    pub fn put(&self, path: &StoragePath, text: &str) {
        if let Err(error) = self.storage.write(path, text.as_bytes()) {
            panic!("{} written: {error:?}", path.to_text());
        }
    }

    /// The world of the main track born in the registry of the settings: `name@0` names it.
    pub fn main_world_born(&mut self) {
        let _copies = self
            .lent
            .service()
            .registry_mut()
            .track_born(MAIN_TRACK, None, None);
    }

    /// The jobs spawned of `name`.
    pub fn spawned(&self, name: &str) -> usize {
        locked(&self.jobs.spawned)
            .iter()
            .filter(|held| **held == name)
            .count()
    }

    /// A source made from a script replayed: what replays a recorded call.
    pub fn replay_source(&self) -> CallSource {
        CallSource::replay(
            1,
            t3dd_command::SourceId::live(7),
            t3dd_command::Grants::interface().grant_all(),
        )
    }
}

/// The value of `name` the registry runs, as text: the first state `setting.get` answers.
pub fn value(host: &mut Host, name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let envelope = host.run("setting.get", &format!(r#"{{"names":["{name}"]}}"#));
    let states = envelope
        .result_as::<t3dd_settings::commands::forms::GetResult>()
        .ok_or("a state")?;
    Ok(states.states.first().ok_or("one state")?.value.clone())
}

/// The invocation of a queued call.
pub fn queued(ticket: CallTicket) -> InvocationId {
    match ticket {
        CallTicket::Queued(invocation) => invocation,
        CallTicket::Ready(envelope) => panic!("answered at once: {envelope:?}"),
    }
}
