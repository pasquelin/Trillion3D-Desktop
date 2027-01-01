//! The host of the tests of the commands `setting.*`: a registry of commands with the domain
//! `setting`, its catalogue and search published, a storage in memory, the main track and its
//! service batch (S1, the boundary, S2, the close of the pass), a runner of jobs the tests step
//! by hand. What the frame and the facade do, and nothing more.

use std::collections::VecDeque;
use std::sync::Arc;
use t3dd_command::HostFacts;

use t3dd_base::test_support::name_key;
use t3dd_base::{HostKind, HostProfile, IdSource, ModuleName, Nanos, TickIndex, TrackId};
use t3dd_collections::NameId;
use t3dd_collections::SequencedRing;
use t3dd_command::test_support::{HeldJobs, OneResource, ResourceList, test_command_settings};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRecordEntry, CallRequest, CallSource,
    CallTicket, CommandSettingsChanged, CommandSettingsValues, Envelope, GlobalInput,
    HistoryBounds, HistoryStore, InvocationId, MemoryStorage, OpenDocuments, PlayLimits,
    PlayerTable, Registry, RegistryBuilder, StoragePath, StorageRoot, TrackCommands,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::commands::{FileReloadCommand, GetCommand, SetCommand};
use t3dd_settings::commands::{
    SETTING_COMMANDS, SettingsCatalog, SettingsSearch, SettingsService, declare_sets,
};
use t3dd_settings::fact_names;
use t3dd_settings::file::UserFilePlace;
use t3dd_settings::test_support::interned;
use t3dd_settings::{
    CombinationError, DeclaredKey, FactView, FieldIndex, KeyedSetting, SettingDecl, SettingList,
    SettingSetDecl, SettingSetValue, SettingValue, Settings, SettingsBuilder,
};

use t3dd_base::test_support::Outcome;

use crate::pick_choice::PickChoice;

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
    #[setting(default = derived(half_units, reads = [fact_names::CPU_ALLOWED_UNITS]),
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

/// Whether a machine runs the profile `turbo`: with two units or more.
fn turbo_of(view: &FactView<'_>) -> SettingValue {
    SettingValue::Bool(
        view.unsigned(fact_names::CPU_ALLOWED_UNITS)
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
    #[setting(default = derived(turbo_of, reads = [fact_names::CPU_ALLOWED_UNITS]),
              origin = "fact: cpu.allowed_units", sources = "project, platform, user, session",
              writer = player, selects = free("turbo"))]
    pub turbo: bool,
}

/// Half the units the machine allows, one at least.
fn half_units(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(
        view.unsigned(fact_names::CPU_ALLOWED_UNITS)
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

/// A domain whose name begins as that of the ridge.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ridgeline.settings", version = 1, default)]
#[settings(domain = "ridgeline", group = none)]
pub struct RidgelineSettings {
    /// The length.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 3, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub length: u32,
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

/// The keys of the lanes: `fast`, whose default the module `swift` gives, then `slow`, which
/// takes the default of the declaration.
pub fn lane_keys() -> [DeclaredKey; 2] {
    [
        DeclaredKey::with_default(
            name_key("fast"),
            t3dd_settings::key_default!(SWIFT_MODULE, crate::host::FAST_LANE_WEIGHT),
        ),
        DeclaredKey::plain(name_key("slow")),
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
    #[setting(default = derived(trusted_folder, reads = [fact_names::USER_CONFIG_DIR]),
              origin = "fact: os.user_config_dir", sources = "project, session",
              writer = author, admin)]
    pub folder: String,

    /// A tool the engine of the tests would run, which a file of a platform gives.
    #[reflect(length(0..=256))]
    #[setting(default = String::new(), machine = none, origin = "reasoning: a test",
              sources = "platform, session", writer = author, admin)]
    pub tool: String,
}

/// `"gate"` when the machine has a folder of configuration, whatever it is; empty without one.
fn trusted_folder(view: &FactView<'_>) -> SettingValue {
    SettingValue::Text(Box::from(
        view.text(fact_names::USER_CONFIG_DIR)
            .map_or("", |_| "gate"),
    ))
}

/// The module of a setting of the simulation.
pub const SIM_MODULE: ModuleName = ModuleName("sim");

/// The module of the settings of the build.
pub const FORGED_MODULE: ModuleName = ModuleName("forged");

/// Two settings of the build: one whose build compiled another value than its default, one at
/// its default.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "forged.settings", version = 1, default)]
#[settings(domain = "forged", group = none)]
pub struct ForgedSettings {
    /// The room the build kept.
    #[reflect(range(1..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test", writer = author,
              takes_effect = build(value = 9, reason = "the room is an array"))]
    pub room: u32,
    /// The depth the build left at its default.
    #[reflect(range(1..=64), unit = "none")]
    #[setting(default = 3, machine = none, origin = "reasoning: a test", writer = author,
              takes_effect = build(value = 3, reason = "the depth is an array"))]
    pub depth: u32,
}

/// The module of a pace imposed by the authority of a world under a cap of the person.
pub const TILT_MODULE: ModuleName = ModuleName("tilt");

/// A pace of the simulation, which the authority of a world imposes, under a cap the file for all
/// the projects may give: the check names both.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tilt.settings", version = 1, default)]
#[settings(domain = "tilt", group = none, check = tilt_valid)]
pub struct TiltSettings {
    /// The pace.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, session", writer = author, simulation)]
    pub rate: u32,
    /// The cap.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, session", writer = author)]
    pub cap: u32,
}

/// The pace at most the cap.
fn tilt_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match (
        set.read(TiltSettings::RATE.field).as_unsigned(),
        set.read(TiltSettings::CAP.field).as_unsigned(),
    ) {
        (Some(rate), Some(cap)) if rate > cap => Err(CombinationError {
            settings: &["tilt.rate", "tilt.cap"],
            reason: "the pace stays at most the cap",
        }),
        _ => Ok(()),
    }
}

/// A setting of the simulation, per world: what the file for all the projects never gives
/// (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 7).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "sim.settings", version = 1, default)]
#[settings(domain = "sim", group = none)]
pub struct SimSettings {
    /// Whether the worlds fall.
    #[setting(default = true, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, session", writer = author, simulation)]
    pub gravity: bool,
}

/// The module of the value that waits for its reload.
pub const ROOM_MODULE: ModuleName = ModuleName("room");

/// The resource `room.lots` waits for.
#[cfg(feature = "author-files")]
pub const ROOM_RELOAD: t3dd_settings::ReloadTarget = t3dd_settings::ReloadTarget::Resource("room");

/// A value of the project that takes effect at the reload of its resource, as a room reserved
/// again: until the host says it reloaded, the value waits.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "room.settings", version = 1, default)]
#[settings(domain = "room", group = none)]
pub struct RoomSettings {
    /// The lots the room holds.
    #[reflect(range(1..=64), unit = "count(lots)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player,
              takes_effect = reload(resource("room"), reason = "the room is reserved again"))]
    pub lots: u32,
    /// The shelves of the room of each track.
    #[reflect(range(1..=64), unit = "count(shelves)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, session", writer = author,
              takes_effect = reload(resource("room_shelves"), reason = "the shelves are reserved again"))]
    pub shelves: u32,
}

/// The resource `room.shelves` waits for, in each track.
#[cfg(feature = "author-files")]
pub const SHELVES_RELOAD: t3dd_settings::ReloadTarget =
    t3dd_settings::ReloadTarget::Resource("room_shelves");

/// The module of the value a fact of the machine limits.
pub const POOL_MODULE: ModuleName = ModuleName("pool");

/// A budget under the memory allowed to the process, as the memory of the engine is.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "pool.settings", version = 1, default)]
#[settings(domain = "pool", group = none)]
pub struct PoolSettings {
    /// The budget of the pool.
    #[reflect(range(64..=1_000_000_000_000_000), unit = "bytes")]
    #[setting(default = 100, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player,
              fact_limit(max = "memory.allowed_bytes"))]
    pub budget_bytes: u64,
}

/// The module of the value and its floor.
pub const FLOOR_MODULE: ModuleName = ModuleName("floor");

/// A value and the least value that acts, as `task.service_class` and its floor: a value under
/// the floor is posed, and the floor acts in its place (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "floor.settings", version = 1, default)]
#[settings(domain = "floor", group = none, outweighs = floor_outweighs)]
pub struct FloorSettings {
    /// The value asked.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub wanted: u32,
    /// The least value that acts.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub least: u32,
}

/// `floor.least` acts in place of a `floor.wanted` under it.
fn floor_outweighs(set: &dyn SettingSetValue, field: FieldIndex) -> Option<FieldIndex> {
    let (wanted, least) = (FloorSettings::WANTED.field, FloorSettings::LEAST.field);
    let whole = |field| set.read(field).as_unsigned();
    (field == wanted && whole(wanted)? < whole(least)?).then_some(least)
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

pub use t3dd_settings::test_support::project_path;

/// The relative path, in the project, of the platform file or the file of profiles `name`:
/// `settings/platforms/<name>.toml` or `settings/profiles/<name>.toml`, joined at compile time.
macro_rules! settings_file {
    (platform $name:literal) => {
        t3dd_base::joined_text!(
            t3dd_settings::PLATFORMS_FOLDER,
            "/",
            $name,
            t3dd_settings::AUTHOR_EXTENSION
        )
    };
    (profiles $name:literal) => {
        t3dd_base::joined_text!(
            t3dd_settings::PROFILES_FOLDER,
            "/",
            $name,
            t3dd_settings::AUTHOR_EXTENSION
        )
    };
}
pub(crate) use settings_file;

/// The file `relative` of the project, as `root:path`: how the commands name it.
pub fn file_text(relative: &str) -> String {
    project_path(relative).to_text()
}

/// The file of the project, as `root:path`.
pub fn project_file_text() -> String {
    file_text(t3dd_settings::PROJECT_FILE)
}

/// The arguments of a command that names one file: `{"path": path}`.
pub fn path_args(path: &str) -> String {
    serde_json::json!({ "path": path }).to_string()
}

/// A world of the main track: what its boundary reads.
pub type MainWorld = ResourceList;

/// What the service batch of the main track lends: the settings service, as the frame loop lends
/// it, shared with the threads that read it (`WorldRead: Sync`), without a lock.
pub type Lent = OneResource<SettingsService>;

/// The number of the source the service calls `setting.user.save` by.
const SAVES_SOURCE: u32 = 90;

/// The service batches and the steps of jobs a test settles within: past them, something
/// never calms, and the test fails.
const SETTLE_ROUNDS: usize = 64;

/// The host of the tests.
pub struct Host {
    pub commands: Registry,
    pub storage: Arc<MemoryStorage>,
    pub jobs: Arc<HeldJobs>,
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
    /// Whether the host declares a value and its floor (`FloorSettings`).
    pub floored: bool,
    /// Whether the host declares a domain whose name begins as another one
    /// (`RidgelineSettings`).
    pub ridgeline: bool,
    /// Whether the host declares a setting of the simulation (`SimSettings`).
    pub simulated: bool,
    /// Whether the host declares a pace imposed under a cap (`TiltSettings`).
    pub tilted: bool,
    /// Whether the host declares settings of the build (`ForgedSettings`).
    pub forged: bool,
    /// Whether the host declares a value that waits for its reload (`RoomSettings`).
    pub room: bool,
    /// The memory allowed to the process, for a host that declares a budget under it
    /// (`PoolSettings`); zero for a machine that does not give the fact.
    pub pool: Option<u64>,
    /// The profile of the host; development when not said.
    pub profile: Option<HostProfile>,
    /// Whether the system gives a folder of configuration (`os.user_config_dir`): the place of
    /// the file for all the projects (`setting.all_projects_file`) follows it.
    pub config_folder: bool,
    /// The text of the file for all the projects, in that folder: read before the freeze by a
    /// host of development, as the facade reads it; left unread by any other.
    pub all_projects: Option<&'static str>,
}

/// The folder of configuration the system of the tests gives: a folder of the temporary folder
/// of the system, made at run time, never the one of the person running the tests. The storage of
/// the tests is in memory: nothing is written there.
pub fn config_folder() -> String {
    std::env::temp_dir()
        .join("t3dd-settings-tests-config")
        .display()
        .to_string()
}

/// The file for all the projects in the storage of the user, where its setting puts it by
/// default.
#[cfg(feature = "author-files")]
pub fn all_projects_path() -> StoragePath {
    match StoragePath::new(
        StorageRoot::User,
        t3dd_settings::commands::ALL_PROJECTS_FILE_PATH,
    ) {
        Some(path) => path,
        None => panic!("the file for all the projects has a path"),
    }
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

    fn try_new(start: Start) -> Outcome<Self> {
        let storage = Arc::new(MemoryStorage::new());
        let profile = start.profile.unwrap_or(HostProfile::Development);
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
        declare_sets(&mut builder)?;
        if start.config_folder || start.all_projects.is_some() {
            builder.add_facts(t3dd_settings::FactSet::new().with(
                fact_names::USER_CONFIG_DIR,
                t3dd_settings::FactValue::Text(config_folder().into_boxed_str()),
            ));
        }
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
        if start.floored {
            builder.add_set(FLOOR_MODULE, FloorSettings::DECL)?;
        }
        if start.ridgeline {
            builder.add_set(RIDGE_MODULE, RidgelineSettings::DECL)?;
        }
        if start.simulated {
            builder.add_set(SIM_MODULE, SimSettings::DECL)?;
        }
        if start.tilted {
            builder.add_set(TILT_MODULE, TiltSettings::DECL)?;
        }
        if start.forged {
            builder.add_set(FORGED_MODULE, ForgedSettings::DECL)?;
        }
        if let Some(allowed) = start.pool {
            builder.add_set(POOL_MODULE, PoolSettings::DECL)?;
            if allowed > 0 {
                builder.add_facts(t3dd_settings::test_support::memory_facts(allowed));
            }
        }
        if start.room {
            builder.add_set(ROOM_MODULE, RoomSettings::DECL)?;
        }
        // The files of the author, read as the facade reads them at the start; a build
        // without them has none.
        #[cfg(feature = "author-files")]
        {
            use t3dd_settings::{FileLayer, PLATFORMS_FOLDER, PROFILES_FOLDER, PROJECT_FILE};
            let mut files: Vec<(FileLayer, &str, &str)> = Vec::new();
            if let Some(text) = start.project {
                files.push((FileLayer::Project, PROJECT_FILE, text));
            }
            for (relative, text) in start.files {
                let platform = relative
                    .strip_prefix(PLATFORMS_FOLDER)
                    .and_then(|rest| rest.strip_prefix('/'))
                    .and_then(|name| name.strip_suffix(t3dd_settings::AUTHOR_EXTENSION));
                let layer = match platform {
                    Some(name) => FileLayer::Platform(t3dd_base::NameKey::new(name)?),
                    None if relative
                        .strip_prefix(PROFILES_FOLDER)
                        .is_some_and(|rest| rest.starts_with('/')) =>
                    {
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
            let mut files: Vec<(FileLayer, StoragePath, &str)> = files
                .into_iter()
                .map(|(layer, relative, text)| (layer, project_path(relative), text))
                .collect();
            if let Some(text) = start.all_projects {
                if profile == HostProfile::Development {
                    files.insert(0, (FileLayer::AllProjects, all_projects_path(), text));
                } else {
                    // Written where it lies, never read: the facade reads it for a host of
                    // development alone.
                    t3dd_settings::test_support::put_text(&storage, &all_projects_path(), text);
                }
            }
            for (layer, path, text) in files {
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
        let settings = test_command_settings();
        let search = SettingsSearch::freeze(&registry, &catalog, &settings.search);
        let mut commands =
            RegistryBuilder::new(super::order::DIRECTORY, &settings, HostFacts::for_tests());
        commands.add_set(&t3dd_command::CORE_SET)?;
        commands.add_set(&SETTING_COMMANDS)?;
        commands.add_set(&super::order::ORDER_SET)?;
        commands.with_storage(Box::new(Arc::clone(&storage)));
        commands.publish(Box::new(catalog))?;
        commands.publish(Box::new(search))?;
        commands.publish(Box::new(t3dd_settings::commands::PUT_BACK_READER))?;
        // No root has a folder here: each keeps its own files by their names.
        commands.publish(Box::new(t3dd_command::FilesGuard::of(&[], &[])))?;
        if start.user_place
            && let Some(file) = StoragePath::new(
                StorageRoot::User,
                start.user_file.unwrap_or("player/settings.json"),
            )
        {
            commands.publish(Box::new(UserFilePlace::at(file)))?;
        }
        let commands = commands.freeze()?;
        let jobs = Arc::new(HeldJobs::default());
        commands.set_runner(Box::new(Arc::clone(&jobs)));
        let limits = PlayLimits::with_rules(
            core::num::NonZeroU32::new(HostFacts::for_tests().steps_per_second)
                .ok_or("a rate of steps")?,
        );
        let main = commands.open_track(TrackId::MAIN, &limits)?;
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
        let saves = t3dd_command::test_support::interface_person_numbered(SAVES_SOURCE);
        let service = SettingsService::new(registry, compiler, saves.id());
        let record = commands.open_global_record();
        let source = t3dd_command::test_support::interface_person();
        Ok(Self {
            commands,
            storage,
            jobs,
            lent: OneResource(service),
            saves,
            main,
            world,
            history: HistoryStore::new(HistoryBounds {
                max_steps: 100,
                max_slices: t3dd_command::settings::defaults::HISTORY_MAX_SLICES,
                max_bytes: 1 << 20,
            }),
            limits,
            budget: BoundaryBudget::with_defaults(
                1_000_000_000 / u64::from(HostFacts::for_tests().steps_per_second),
            ),
            tick: 0,
            waiting: VecDeque::new(),
            ids: IdSource::new(HostFacts::for_tests().session_seed, 1)?,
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
        if refused != CommandSettingsChanged::NONE {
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
        let service = &mut self.lent.0;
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
                track: TrackId::MAIN,
                budget: self.budget,
                play_limits: self.limits,
                commands: &mut self.main,
                hook: None,
                owner_state: None,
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
        let service = &mut self.lent.0;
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
        self.jobs.run_once(&self.commands)
    }

    /// Service batches, the operations of storage answered later and the jobs, until nothing
    /// moves: every call answered. A test that never calms fails.
    pub fn settle(&mut self) {
        self.settle_watching(&mut |_| {});
    }

    /// [`Host::settle`], `watch` shown the service after each of its service batches: what a
    /// batch said, which the next one releases.
    pub fn settle_watching(&mut self, watch: &mut dyn FnMut(&SettingsService)) {
        for _ in 0..SETTLE_ROUNDS {
            self.lot();
            watch(&self.lent.0);
            let released = self.storage.release();
            self.answered_later += released;
            let woken = self.commands.service_storage();
            let ran = self.run_jobs();
            if ran == 0
                && released == 0
                && woken == 0
                && self.storage.held() == 0
                && !self.commands.global_work()
                && self.jobs.held() == 0
            {
                return;
            }
        }
        panic!("the host does not calm within {SETTLE_ROUNDS} rounds");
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

    /// Calls, settles with `watch` shown the service after each service batch
    /// ([`Host::settle_watching`]), and gives the final answer.
    #[cfg(feature = "author-files")]
    pub fn run_watching(
        &mut self,
        name: &str,
        args: &str,
        watch: &mut dyn FnMut(&SettingsService),
    ) -> Envelope {
        let ticket = self.call(name, args);
        self.settled_watching(ticket, watch)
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
        self.settled_watching(ticket, &mut |_| {})
    }

    /// [`Host::settled`], `watch` shown the service after each service batch.
    pub fn settled_watching(
        &mut self,
        ticket: CallTicket,
        watch: &mut dyn FnMut(&SettingsService),
    ) -> Envelope {
        match ticket {
            CallTicket::Ready(envelope) => *envelope,
            CallTicket::Queued(invocation) => {
                self.settle_watching(watch);
                self.answer(invocation)
            }
        }
    }

    /// The text of a file of the storage, if it exists.
    pub fn file(&self, path: &StoragePath) -> Option<String> {
        t3dd_settings::test_support::text_at(&self.storage, path)
    }

    /// The copies of former versions the storage keeps.
    pub fn kept_copies(&self) -> usize {
        backup_copies(&self.storage)
    }

    /// Writes `text` at `path`, as a person editing the file by hand.
    pub fn put(&self, path: &StoragePath, text: &str) {
        t3dd_settings::test_support::put_text(&self.storage, path, text);
    }

    /// The world of the main track born in the registry of the settings: `name@0` names it.
    pub fn main_world_born(&mut self) {
        let _copies = self
            .lent
            .0
            .registry_mut()
            .track_born(TrackId::MAIN, None, None);
    }

    /// The jobs spawned of `name`.
    pub fn spawned(&self, name: &str) -> usize {
        self.jobs.given_of(name)
    }

    /// A source made from a script replayed: what replays a recorded call.
    pub fn replay_source(&self) -> CallSource {
        CallSource::replay(1, t3dd_command::Grants::interface().grant_all())
    }
}

/// The value of `name` the registry runs, as text: the first state `setting.get` answers.
pub fn value(host: &mut Host, name: &str) -> Outcome<String> {
    let envelope = host.run(GetCommand::NAME, &format!(r#"{{"names":["{name}"]}}"#));
    let states = envelope
        .result_as::<t3dd_settings::commands::forms::GetResult>()
        .ok_or("a state")?;
    Ok(states.states.first().ok_or("one state")?.value.clone())
}

/// A host started at its defaults, whose `setting.schema_path` is set to
/// `tools/settings.schema.json` in the session.
#[track_caller]
pub fn schema_path_host() -> Host {
    let mut host = Host::new(Start::default());
    let set = host.run(
        SetCommand::NAME,
        r#"{"name":"setting.schema_path","value":"tools/settings.schema.json"}"#,
    );
    assert_eq!(set.status, t3dd_command::Status::Done, "{set:?}");
    host
}

/// Every file read again as it is: done, and nothing taken as changed.
#[track_caller]
pub fn reloaded_unchanged(host: &mut Host) -> Outcome {
    let reload = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, t3dd_command::Status::Done, "{reload:?}");
    let reload = reload
        .result_as::<t3dd_settings::commands::forms::FileWritten>()
        .ok_or("the files")?;
    assert_eq!(reload.changed, 0, "{reload:?}");
    Ok(())
}

/// The invocation of a queued call.
pub use t3dd_command::test_support::queued;

/// The copies of former versions `storage` keeps: the one count of the hosts and tools of these
/// tests (`MemoryStorage::snapshot` is opened by the test option of `t3dd_command`, which this
/// program has and the test option of this crate does not ask; `001-socle-du-moteur-et-reglages/250-reglages-decision-070-le-texte-dun-fichier-du-stockage-dun-essai-et.md`).
pub fn backup_copies(storage: &MemoryStorage) -> usize {
    storage
        .snapshot()
        .keys()
        .filter(|path| path.root == StorageRoot::Backup)
        .count()
}
