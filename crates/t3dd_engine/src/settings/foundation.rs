//! The settings of the journal, the names, the identities, the modules and the engine
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md §9): declared here for `t3dd_journal`,
//! `t3dd_collections` and `t3dd_base`, which cannot see the registry, each default and each
//! bound named by the constant of its crate.

use t3dd_base::{HostProfile, KIB, MIB, NS_PER_US, NameKey, SessionSeed, US_PER_SECOND};
use t3dd_collections::rules::{INTERN_SHARDS_MAX, INTERN_SHARDS_MIN, intern_shards_rule};
use t3dd_collections::settings::{NAME_MAX_BYTES_HIGHEST, NAME_MAX_BYTES_LOWEST};
use t3dd_collections::{DEFAULT_NAME_MAX_BYTES, NameSettingsValues};
use t3dd_frame::settings::FrameSimSettings;
use t3dd_journal::rules::{
    DEFAULT_RINGS_DERIVED_CAP_BYTES, DEFAULT_RINGS_DERIVED_FLOOR_BYTES,
    DEFAULT_RINGS_MEMORY_FRACTION, RINGS_MEMORY_FRACTION_HIGHEST, RINGS_MEMORY_FRACTION_LOWEST,
    journal_budget_rule,
};
use t3dd_journal::settings as journal;
use t3dd_journal::{JournalLevel, JournalSettingsValues};
use t3dd_module::depot::{
    DEFAULT_LOADING_DEPOT_SLOTS, LOADING_DEPOT_SLOTS_LEAST, LOADING_DEPOT_SLOTS_MOST,
};
use t3dd_reflect::Reflect;
use t3dd_settings::fact_names::{CPU_AVAILABLE_TOTAL, MEMORY_ALLOWED_BYTES};
use t3dd_settings::{
    Address, CombinationError, DeclaredKey, FactView, KeyDefault, KeyedSetting, Lookup,
    SettingChoice, SettingSetDecl, SettingSetValue, SettingType, SettingValue, Settings,
    SettingsRegistry,
};

use crate::settings::memory::allowed_of;
use crate::working::working_folder;

/// The set of keys of `journal.level.*`: the channels of the journal, known at the freeze.
pub const JOURNAL_CHANNELS: &str = "journal_channels";

/// Setting bound (id.session_seed): the seed 0, a seed like the others.
pub const SESSION_SEED_LOWEST: u64 = 0;
/// Setting bound (id.session_seed): the highest seed a draw gives, as `t3dd_base` says it.
pub const SESSION_SEED_HIGHEST: u64 = SessionSeed::from_drawn_bits(u64::MAX).0;
/// Setting bound (module.install_budget_fraction): a hundredth of the service lot.
pub const INSTALL_FRACTION_LOWEST: f64 = 0.01;
/// Setting bound (module.install_budget_fraction): the whole lot.
pub const INSTALL_FRACTION_HIGHEST: f64 = 1.0;
/// Setting default (module.install_budget_fraction): a quarter of the service lot; the rest
/// goes to the nodes after it.
pub const DEFAULT_INSTALL_FRACTION: f64 = 0.25;
/// Setting default (module.history_records): a change of state comes at a start, a command or
/// a scene: 1 024 hold far more than a session.
pub const DEFAULT_MODULE_HISTORY_RECORDS: u32 = 1024;
/// Setting bound (module.history_records): 64 records.
pub const MODULE_HISTORY_LOWEST: u32 = 64;
/// Setting bound (module.history_records): 2²⁰ records.
pub const MODULE_HISTORY_HIGHEST: u32 = 1 << 20;
/// Setting default (module.background_per_module): a module holds few works at once — one
/// compilation of a shape per output, one building per batch of meshes, one preparation per group
/// of pipelines —; 16 cover four screens with four works each.
pub const DEFAULT_BACKGROUND_PER_MODULE: u32 = 16;
/// Setting bound (module.background_per_module): one work at a time.
pub const BACKGROUND_PER_MODULE_LOWEST: u32 = 1;
/// Setting bound (module.background_per_module): past it, a module gathers its pieces in one work
/// in steps; the common reserve `task.job_slots` bounds the whole.
pub const BACKGROUND_PER_MODULE_HIGHEST: u32 = 1024;
/// Setting default (engine.loading.warn_after_ms): a window of loading is said late past half a
/// minute; a starting point, measured by `bench/pipelines-chargement`, which publishes the time of
/// the gate when cold.
pub const DEFAULT_LOADING_WARN_AFTER_MS: u32 = 30_000;
/// Setting bound (engine.loading.warn_after_ms): a tenth of a second.
pub const LOADING_WARN_AFTER_MS_LOWEST: u32 = 100;
/// Setting bound (engine.loading.warn_after_ms): an hour.
pub const LOADING_WARN_AFTER_MS_HIGHEST: u32 = 3_600_000;
/// Setting default (engine.module_prepare_warn_ms): a wait longer than what a person takes as
/// at once deserves to be explained; a threshold of warning, not a budget.
pub const DEFAULT_PREPARE_WARN_MS: u32 = 100;
/// Setting bound (engine.module_prepare_warn_ms): a minute.
pub const PREPARE_WARN_MS_HIGHEST: u32 = 60_000;
/// Setting bound (engine.module_prepare_warn_ms): a millisecond, the shortest preparation
/// said slow.
pub const PREPARE_WARN_MS_LOWEST: u32 = 1;
/// Setting bound (engine.service_only.lot_budget_us): a microsecond.
pub const LOT_BUDGET_US_LOWEST: u64 = 1;
/// Setting bound (engine.service_only.lot_budget_us): a second; past it an answer would wait
/// longer than a person bears.
pub const LOT_BUDGET_US_HIGHEST: u64 = US_PER_SECOND;
/// Setting default (engine.service_only.lot_budget_us): the period of one step at the rate of
/// a new game, 120 steps a second (DEC-116), rounded down, taken by the rule while no set
/// declares `frame.sim.rate_hz`: the rule reads that setting once it is declared.
pub const LOT_BUDGET_US_UNTIL_RATE: u64 = 8_333;
/// Setting bound (engine.post_retry_us): a tenth of a millisecond; the floor of its rule too, so
/// that a lot budget of a microsecond keeps the rule within its bounds.
pub const POST_RETRY_US_LOWEST: u64 = 100;
/// Setting bound (engine.post_retry_us): a second, as the longest lot.
pub const POST_RETRY_US_HIGHEST: u64 = US_PER_SECOND;

/// Setting default (engine.conductor_stack_bytes): 8 MiB, the stack the main thread of macOS
/// and of Linux gives, on which the conductor ran before a loop of the system took that thread.
pub const DEFAULT_CONDUCTOR_STACK_BYTES: u64 = 8 * MIB;
/// Setting bound (engine.conductor_stack_bytes): 256 KiB, the default stack of a dedicated thread
/// of the scheduler (`task.stack_bytes.dedicated.*`), which only waits: the conductor never has
/// less.
pub const CONDUCTOR_STACK_BYTES_LOWEST: u64 = 256 * KIB;
/// Setting bound (engine.conductor_stack_bytes): 64 MiB, the highest stack the settings of the
/// scheduler give its threads (`task.stack_bytes.*`).
pub const CONDUCTOR_STACK_BYTES_HIGHEST: u64 = 64 * MIB;

/// Setting default (engine.track_names): what a session that opens a track under a new name every
/// few seconds for hours asks, for less than a megabyte kept.
pub const DEFAULT_TRACK_NAMES: u32 = 4_096;
/// Setting bound (engine.track_names): one name.
pub const TRACK_NAMES_LOWEST: u32 = 1;
/// Setting bound (engine.track_names): about a million, far under the numbers of the table of
/// names.
pub const TRACK_NAMES_HIGHEST: u32 = 1 << 20;

/// Setting default (engine.stop.user_files_budget_ms): five seconds, the order of the time a
/// system leaves a program to end before it says it is stuck.
pub const DEFAULT_STOP_USER_FILES_BUDGET_MS: u32 = 5_000;
/// Setting bound (engine.stop.user_files_budget_ms): no wait, the files not written at once
/// counted and named.
pub const STOP_USER_FILES_BUDGET_MS_LOWEST: u32 = 0;
/// Setting bound (engine.stop.user_files_budget_ms): ten minutes, past what a person waits for
/// a program to end.
pub const STOP_USER_FILES_BUDGET_MS_HIGHEST: u32 = 600_000;
/// Setting default (engine.stop.first_signal_exit_ms): nine seconds: the files of the player (five
/// seconds), then four for the work of the card and the modules; the journal is written before the ten seconds some supervisors wait before they kill.
pub const DEFAULT_STOP_FIRST_SIGNAL_EXIT_MS: u32 = 9_000;
/// Setting bound (engine.stop.first_signal_exit_ms): no bound, a stop in order takes the time it
/// takes.
pub const STOP_FIRST_SIGNAL_EXIT_MS_LOWEST: u32 = 0;
/// Setting bound (engine.stop.first_signal_exit_ms): an hour, past the longest wait of a supervisor.
pub const STOP_FIRST_SIGNAL_EXIT_MS_HIGHEST: u32 = 3_600_000;
/// Setting default (engine.stop.second_signal_exit_ms): two seconds, long enough for the journal
/// to write what the stop was doing, short enough for a person who sends a signal during a stop
/// to be obeyed.
pub const DEFAULT_STOP_SECOND_SIGNAL_EXIT_MS: u32 = 2_000;
/// Setting bound (engine.stop.second_signal_exit_ms): no wait, a signal during a stop ends the
/// process at once.
pub const STOP_SECOND_SIGNAL_EXIT_MS_LOWEST: u32 = 0;
/// Setting bound (engine.stop.second_signal_exit_ms): ten minutes, as the wait of the files of
/// the player.
pub const STOP_SECOND_SIGNAL_EXIT_MS_HIGHEST: u32 = 600_000;
/// Setting default (engine.stop.last_drain_ms): a fifth of a second, far above what writing the
/// records left in the rings of the journal takes, short enough not to hold an exit forced on a
/// person who asked it.
pub const DEFAULT_STOP_LAST_DRAIN_MS: u32 = 200;
/// Setting bound (engine.stop.last_drain_ms): no wait, the process ends without its last records.
pub const STOP_LAST_DRAIN_MS_LOWEST: u32 = 0;
/// Setting bound (engine.stop.last_drain_ms): ten seconds, past what a forced exit may wait.
pub const STOP_LAST_DRAIN_MS_HIGHEST: u32 = 10_000;

// ----- the closed choices -----------------------------------------------------------------

/// The role a program of the engine plays (`engine.role`, DEC-136): read when the tracks are
/// made, by the facade that makes them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "engine.role_choice")]
pub enum RoleChoice {
    /// One player, one world.
    #[default]
    Solo,
    /// Two worlds paired in one process.
    LocalPair,
    /// A player who hosts the others.
    Host,
    /// A player who joins a host.
    Join,
    /// A server without a player.
    Server,
    /// A player whose actions a script gives.
    ScriptedPlayer,
}

// ----- the rules ---------------------------------------------------------------------------

/// `journal.rings_max_bytes`: its share of the allowed memory, between its floor and its cap.
fn rings_max_bytes(view: &FactView<'_>) -> SettingValue {
    let fraction = view
        .setting_float(JournalSettings::RINGS_MEMORY_FRACTION_NAME)
        .unwrap_or(DEFAULT_RINGS_MEMORY_FRACTION);
    let floor = view
        .setting_unsigned(JournalSettings::RINGS_DERIVED_FLOOR_BYTES_NAME)
        .unwrap_or(DEFAULT_RINGS_DERIVED_FLOOR_BYTES);
    let cap = view
        .setting_unsigned(JournalSettings::RINGS_DERIVED_CAP_BYTES_NAME)
        .unwrap_or(DEFAULT_RINGS_DERIVED_CAP_BYTES);
    SettingValue::Unsigned(journal_budget_rule(allowed_of(view), fraction, floor, cap))
}

/// `name.intern_shards`: the power of two at or above the units the process may use.
fn intern_shards(view: &FactView<'_>) -> SettingValue {
    let units = view
        .unsigned(CPU_AVAILABLE_TOTAL)
        .and_then(|units| u32::try_from(units).ok())
        .unwrap_or(INTERN_SHARDS_MIN);
    SettingValue::Unsigned(u64::from(intern_shards_rule(units)))
}

/// `engine.service_only.lot_budget_us`: the period of one step of `frame.sim.rate_hz`, in
/// microseconds, rounded down; the step of a new game while no set declares the rate.
fn lot_budget_us(view: &FactView<'_>) -> SettingValue {
    let budget = match view.setting(FrameSimSettings::RATE_HZ_NAME) {
        Some(SettingValue::Rate(rate)) => u64::try_from(rate.instant_ns(1) / u128::from(NS_PER_US))
            .unwrap_or(LOT_BUDGET_US_HIGHEST),
        _ => LOT_BUDGET_US_UNTIL_RATE,
    };
    SettingValue::Unsigned(budget)
}

/// `engine.post_retry_us`: the budget of a lot, the time the workers take to empty a full shelf
/// of the service or a full reserve, never under its lowest bound.
fn post_retry_us(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(post_retry_of(
        view.setting_unsigned(ServiceOnlySettings::LOT_BUDGET_US_NAME),
    ))
}

/// The rule of `engine.post_retry_us` on the budget of a lot read, the step of a new game while
/// none is.
fn post_retry_of(lot_budget_us: Option<u64>) -> u64 {
    lot_budget_us
        .unwrap_or(LOT_BUDGET_US_UNTIL_RATE)
        .clamp(POST_RETRY_US_LOWEST, POST_RETRY_US_HIGHEST)
}

/// `engine.project_dir`: the working folder of the process at its launch (`working_folder`,
/// read once), as text; empty where the system gives none, or not as text.
fn project_dir_default() -> String {
    working_folder()
        .to_str()
        .map(str::to_owned)
        .unwrap_or_default()
}

// ----- the sets ----------------------------------------------------------------------------

/// The settings `journal.*`: the rings of the threads, their budget, the history, the file and
/// the level of each channel.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "journal.settings", version = 1, default)]
#[settings(domain = "journal", group = none, check = journal_valid)]
pub struct JournalSettings {
    /// The ring of a worker or of a dedicated thread.
    #[reflect(range(journal::THREAD_RING_RECORDS_LOWEST..=journal::THREAD_RING_RECORDS_HIGHEST),
              unit = "count(records)")]
    #[setting(default = journal::DEFAULT_THREAD_RING_RECORDS, machine = none,
              origin = "to_measure: bench/journal, no loss on p1-simulation in a steady state",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("journal_rings"), reason = "a ring takes its size when its thread first writes"))]
    pub thread_ring_records: u32,

    /// The ring of a thread outside the scheduler.
    #[reflect(range(journal::OTHER_THREAD_RING_RECORDS_LOWEST..=journal::OTHER_THREAD_RING_RECORDS_HIGHEST),
              unit = "count(records)")]
    #[setting(default = journal::DEFAULT_OTHER_THREAD_RING_RECORDS, machine = none,
              origin = "reasoning: a thread outside the scheduler writes rarely; a quarter of the ring of a worker",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("journal_rings"), reason = "a ring takes its size when its thread first writes"))]
    pub other_thread_ring_records: u32,

    /// The least a ring is cut down to when the budget is reached.
    #[reflect(range(journal::MIN_RING_RECORDS_LOWEST..=journal::THREAD_RING_RECORDS_HIGHEST),
              unit = "count(records)")]
    #[setting(default = journal::DEFAULT_MIN_RING_RECORDS, machine = none,
              origin = "reasoning: a ring cut down still holds a burst of writes between two drains",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("journal_rings"), reason = "a ring takes its size when its thread first writes"))]
    pub min_ring_records: u32,

    /// The budget of every ring together: a share of the allowed memory.
    #[reflect(range(journal::RINGS_MAX_BYTES_LOWEST..=journal::RINGS_MAX_BYTES_HIGHEST),
              unit = "bytes")]
    #[setting(default = derived(rings_max_bytes,
                                reads = [MEMORY_ALLOWED_BYTES, JournalSettings::RINGS_MEMORY_FRACTION_NAME,
                                         JournalSettings::RINGS_DERIVED_FLOOR_BYTES_NAME,
                                         JournalSettings::RINGS_DERIVED_CAP_BYTES_NAME]),
              origin = "fact: memory.allowed_bytes: the journal never weighs on the memory of the game",
              sources = "project, session", writer = author)]
    pub rings_max_bytes: u64,

    /// The share of the allowed memory of the rule of `rings_max_bytes`.
    #[reflect(range(RINGS_MEMORY_FRACTION_LOWEST..=RINGS_MEMORY_FRACTION_HIGHEST),
              unit = "ratio")]
    #[setting(default = DEFAULT_RINGS_MEMORY_FRACTION, machine = none,
              origin = "reasoning: a thousandth of the memory the process may use",
              sources = "project", writer = author)]
    pub rings_memory_fraction: f64,

    /// The floor of the rule of `rings_max_bytes`.
    #[reflect(range(journal::RINGS_MAX_BYTES_LOWEST..=journal::RINGS_MAX_BYTES_HIGHEST),
              unit = "bytes")]
    #[setting(default = DEFAULT_RINGS_DERIVED_FLOOR_BYTES, machine = none,
              origin = "reasoning: a small machine still keeps a few hundred records a thread",
              sources = "project", writer = author)]
    pub rings_derived_floor_bytes: u64,

    /// The cap of the rule of `rings_max_bytes`; never under its floor.
    #[reflect(range(journal::RINGS_MAX_BYTES_LOWEST..=journal::RINGS_MAX_BYTES_HIGHEST),
              unit = "bytes")]
    #[setting(default = DEFAULT_RINGS_DERIVED_CAP_BYTES, machine = none,
              origin = "reasoning: a large machine does not hold more journal than a reader reads",
              sources = "project", writer = author)]
    pub rings_derived_cap_bytes: u64,

    /// The records of the history a reader reads back.
    #[reflect(range(journal::HISTORY_RECORDS_LOWEST..=journal::HISTORY_RECORDS_HIGHEST),
              unit = "count(records)")]
    #[setting(default = journal::DEFAULT_HISTORY_RECORDS, machine = none,
              origin = "to_measure: bench/journal, the flow of records in development",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the history takes its size at its first drain"))]
    pub history_records: u32,

    /// The file the journal is written to; empty: none.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: no file unless asked",
              sources = "project, user, session", writer = author, admin)]
    pub file: String,

    /// The level of each channel.
    #[setting(default = by_host(development = journal::level_for_host(HostProfile::Development),
                                shipped = journal::level_for_host(HostProfile::ShippedGame)),
              machine = none,
              origin = "reasoning: everything a developer needs in development, the problems only in a shipped game",
              sources = "project, user, session", writer = author, keys = "journal_channels")]
    pub level: KeyedSetting<JournalLevel>,
}

/// The cap of the rule of the rings is at least its floor; the least ring is at most the ring
/// of a worker.
fn journal_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CombinationError::unless_at_most(
        set,
        (
            JournalSettings::RINGS_DERIVED_FLOOR_BYTES.field,
            JournalSettings::RINGS_DERIVED_CAP_BYTES.field,
        ),
        CombinationError {
            settings: &[
                JournalSettings::RINGS_DERIVED_CAP_BYTES_NAME,
                JournalSettings::RINGS_DERIVED_FLOOR_BYTES_NAME,
            ],
            reason: "the cap of the budget of the rings is at least its floor",
        },
    )?;
    CombinationError::unless_at_most(
        set,
        (
            JournalSettings::MIN_RING_RECORDS.field,
            JournalSettings::THREAD_RING_RECORDS.field,
        ),
        CombinationError {
            settings: &[
                JournalSettings::MIN_RING_RECORDS_NAME,
                JournalSettings::THREAD_RING_RECORDS_NAME,
            ],
            reason: "the least ring is at most the ring of a worker",
        },
    )
}

impl JournalSettings {
    /// The plain values `t3dd_journal` takes.
    pub fn values(&self) -> JournalSettingsValues {
        JournalSettingsValues {
            thread_ring_records: self.thread_ring_records,
            other_thread_ring_records: self.other_thread_ring_records,
            min_ring_records: self.min_ring_records,
            rings_max_bytes: self.rings_max_bytes,
            history_records: self.history_records,
            unlisted_level: *self.level.default_value(),
        }
    }
}

/// The settings `name.*`: the interned names.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "name.settings", version = 1, default)]
#[settings(domain = "name", group = none)]
pub struct NameSettings {
    /// The longest name, in bytes; in force at once, for the names interned after it changes.
    #[reflect(range(NAME_MAX_BYTES_LOWEST..=NAME_MAX_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = DEFAULT_NAME_MAX_BYTES, machine = none,
              origin = "reasoning: a name is an identifier, never a path; the longest component of a file name the three desktop systems accept",
              sources = "project, session", writer = author)]
    pub max_bytes: u32,

    /// The shards of the interning table.
    #[reflect(range(INTERN_SHARDS_MIN..=INTERN_SHARDS_MAX), unit = "count(shards)")]
    #[setting(default = derived(intern_shards, reads = [CPU_AVAILABLE_TOTAL]),
              origin = "fact: cpu.available_total: a shard per worker makes the loaders meet rarely",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the table takes its shards at the first name"))]
    pub intern_shards: u32,
}

impl NameSettings {
    /// The plain values `t3dd_collections` takes.
    pub fn values(&self) -> NameSettingsValues {
        NameSettingsValues {
            max_bytes: self.max_bytes,
            intern_shards: self.intern_shards,
        }
    }
}

/// The settings `id.*`: the identities of the session.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "id.settings", version = 1, default)]
#[settings(domain = "id", group = none)]
pub struct IdSettings {
    /// The seed of the identities of the session; empty: drawn from the entropy of the system.
    #[reflect(range(SESSION_SEED_LOWEST..=SESSION_SEED_HIGHEST), unit = "none")]
    #[setting(default = None, machine = none,
              origin = "reasoning: drawn at the start, unless a replayed script gives it",
              sources = "session", writer = author,
              takes_effect = reload(host, reason = "the seed is drawn when the host starts"))]
    pub session_seed: Option<u64>,
}

/// The settings `module.*`: the steps of the modules in the service lot.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "module.settings", version = 1, default)]
#[settings(domain = "module", group = none)]
pub struct ModuleSettings {
    /// The share of the service lot `install`, `settings_changed` and `stop` take. The first lot
    /// installs every module of the launch that is ready, and plays the services they asked,
    /// whatever this share.
    #[reflect(range(INSTALL_FRACTION_LOWEST..=INSTALL_FRACTION_HIGHEST), unit = "ratio")]
    #[setting(default = DEFAULT_INSTALL_FRACTION, machine = none,
              origin = "to_measure: bench/demarrage",
              sources = "project, session", writer = author)]
    pub install_budget_fraction: f64,

    /// The changes of state of the modules kept.
    #[reflect(range(MODULE_HISTORY_LOWEST..=MODULE_HISTORY_HIGHEST), unit = "count(records)")]
    #[setting(default = DEFAULT_MODULE_HISTORY_RECORDS, machine = none,
              origin = "reasoning: a change of state comes at a start, a command or a scene",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the history of the modules is made when the host starts"))]
    pub history_records: u32,

    /// The works of the background a module holds at once, posted and not taken back yet: past
    /// it, a post is refused `module.background_busy`.
    #[reflect(range(BACKGROUND_PER_MODULE_LOWEST..=BACKGROUND_PER_MODULE_HIGHEST),
              unit = "count(works)")]
    #[setting(default = DEFAULT_BACKGROUND_PER_MODULE, machine = none,
              origin = "reasoning: a module holds few works at once, one compilation of a shape per output, one building per batch of meshes, one preparation per group of pipelines; 16 cover four screens with four works each, and a module gathers more pieces in one work in steps",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the shelves of the works of the background are made with the host"))]
    pub background_per_module: u32,

    /// The places of a depot of loading (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the values
    /// posted its taker has not taken yet; past it, a post is given back to its poster, which
    /// posts it again. The registry takes a new value at once, but a depot reads it only at the
    /// installation of its taker: a depot keeps its places until its taker is switched on, or
    /// started, again; a host that is not lent the registry then gives the default.
    #[reflect(range(LOADING_DEPOT_SLOTS_LEAST..=LOADING_DEPOT_SLOTS_MOST), unit = "count(values)")]
    #[setting(default = DEFAULT_LOADING_DEPOT_SLOTS, machine = none,
              origin = "reasoning: one shape compiled per output and per variant kept, a few tens per loading, with a margin of ten",
              sources = "project, session", writer = author)]
    pub loading_depot_slots: u32,
}

/// The settings `engine.*`: the project, the role, the warning of a slow preparation, the delay
/// of a post refused, the stack of the thread of the conductor, the names of the tracks.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "engine.settings", version = 1, default)]
#[settings(domain = "engine", group = none)]
pub struct EngineSettings {
    /// The folder of the project whose files of settings are read.
    #[setting(default = project_dir_default(), machine = none,
              origin = "reasoning: a host launched in its project finds it without an option",
              sources = "session", writer = author,
              takes_effect = reload(host, reason = "the files of the project are read when the host starts"))]
    pub project_dir: String,

    /// The time past which a preparation of a module is said slow in the journal.
    #[reflect(range(PREPARE_WARN_MS_LOWEST..=PREPARE_WARN_MS_HIGHEST), unit = "ms")]
    #[setting(default = DEFAULT_PREPARE_WARN_MS, machine = none,
              origin = "reasoning: a wait longer than what a person takes as at once deserves to be explained",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the modules are prepared when the host starts"))]
    pub module_prepare_warn_ms: u32,

    /// The role the program plays.
    #[setting(default = RoleChoice::Solo, machine = none,
              origin = "reasoning: a game starts alone, the network opens by a command",
              sources = "project, platform, session", writer = author,
              takes_effect = reload(host, reason = "the tracks are made with the role"))]
    pub role: RoleChoice,

    /// The delay after which work the scheduler refused to take is posted again without a lot:
    /// in a host without a track, a drain of the journal, where the loop decided to sleep; in a
    /// host with a conductor, a compilation of the graphs of the modules or an application of
    /// `task.*`. In force at the next refusal, in both hosts.
    #[reflect(range(POST_RETRY_US_LOWEST..=POST_RETRY_US_HIGHEST), unit = "us")]
    #[setting(default = derived(post_retry_us, reads = [ServiceOnlySettings::LOT_BUDGET_US_NAME]),
              machine = none,
              origin = "reasoning: a refusal comes from a full shelf of the service or a full reserve, which the workers empty in the period of a lot; shorter, the host wakes for another refusal",
              sources = "project, session", writer = author,
              renamed_from = ["engine.service_only.drain_retry_us"])]
    pub post_retry_us: u64,

    /// The stack of the thread of the conductor, when a loop of the system takes the main thread
    /// and the conductor runs on a thread of its own (the module `window` present and on, a
    /// profile with a window).
    #[reflect(range(CONDUCTOR_STACK_BYTES_LOWEST..=CONDUCTOR_STACK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = DEFAULT_CONDUCTOR_STACK_BYTES, machine = none,
              origin = "reasoning: the stack the conductor had on the main thread of macOS and of Linux",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the thread of the conductor is made when the host starts"))]
    pub conductor_stack_bytes: u64,

    /// The names new to the process that `world.track.open` may give in the life of a host: the
    /// table of names keeps each for the process. Past it, a birth under a new name is refused
    /// `world.track_names_full`; a name already known, and a birth without a name, are not.
    #[reflect(range(TRACK_NAMES_LOWEST..=TRACK_NAMES_HIGHEST), unit = "count(names)")]
    #[setting(default = DEFAULT_TRACK_NAMES, machine = none,
              origin = "reasoning: a tool names its tracks from a few names; thousands of new ones tell a caller that makes one up at each birth, whose names would fill the memory",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the count starts with the host"))]
    pub track_names: u32,
}

/// The settings `engine.loading.*`: the window of loading (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "engine.loading_settings", version = 1, default)]
#[settings(domain = "engine.loading", group = none)]
pub struct LoadingSettings {
    /// The time past which a window of loading still open is said late, once, in the journal and
    /// by `engine.loading_opened`, naming the modules that hold it. The window never closes for
    /// it. The registry takes a new value at once, but the facade reads it only when a window
    /// opens, at a lot that lends it the registry: a window open keeps the delay it opened with,
    /// and a window opened at a lot without the registry keeps the last delay read.
    #[reflect(range(LOADING_WARN_AFTER_MS_LOWEST..=LOADING_WARN_AFTER_MS_HIGHEST), unit = "ms")]
    #[setting(default = DEFAULT_LOADING_WARN_AFTER_MS, machine = none,
              origin = "to_measure: bench/pipelines-chargement",
              sources = "project, session", writer = author)]
    pub warn_after_ms: u32,
}

/// The settings `engine.service_only.*`: the loop of a host without a track.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "engine.service_only_settings", version = 1, default)]
#[settings(domain = "engine.service_only", group = none)]
pub struct ServiceOnlySettings {
    /// The budget of one lot of a host without a track, and the step its commands read; without a
    /// worker of service, that of a slice of the service its loop plays.
    #[reflect(range(LOT_BUDGET_US_LOWEST..=LOT_BUDGET_US_HIGHEST), unit = "us")]
    #[setting(default = derived(lot_budget_us, reads = [FrameSimSettings::RATE_HZ_NAME]),
              origin = "reasoning: a host without a track serves its commands at the rhythm of a host that has one",
              sources = "project, session", writer = author)]
    pub lot_budget_us: u64,
}

/// The settings `engine.stop.*`: the stop of a host.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "engine.stop_settings", version = 1, default)]
#[settings(domain = "engine.stop", group = none)]
pub struct StopSettings {
    /// How long the stop waits for the files of the player being written; past it, each file
    /// not written is counted and named in the journal, its former file whole, and the stop
    /// goes on. Read at the stop. What is left of it bounds the wait for a thread stuck
    /// inside the hook of panics, before the last stacks of panics are written.
    #[reflect(range(STOP_USER_FILES_BUDGET_MS_LOWEST..=STOP_USER_FILES_BUDGET_MS_HIGHEST),
              unit = "ms")]
    #[setting(default = DEFAULT_STOP_USER_FILES_BUDGET_MS, machine = none,
              origin = "to_measure: the order of the time a system leaves a program to end before it says it is stuck",
              sources = "project, platform, session", writer = author)]
    pub user_files_budget_ms: u32,

    /// Whether a stop signal of the system asks the stop in order, as `engine.stop`: `SIGTERM`,
    /// `SIGINT` and `SIGHUP` on the systems of the Unix family; Ctrl+C, Ctrl+Break and the close
    /// of the console under Windows. Off, the program that holds the engine handles them, and
    /// the system's default ends the process.
    #[setting(default = true, machine = none,
              origin = "reasoning: a server, a game or a tool ended by its system or its terminal saves what it can and stops in order",
              sources = "project, platform, session", writer = author,
              takes_effect = reload(host, reason = "the signals are listened to from the start of the host"))]
    pub system_signals: bool,

    /// How long a stop asked by one signal of the system may take: past it, the journal says so and
    /// the process ends, with the code a shell gives a process ended by that signal, its stop not
    /// done. The files of the player keep their whole `engine.stop.user_files_budget_ms` all the
    /// same, when it lasts longer. At 0, no bound: the stop takes the time it takes. A program that outlives its engine
    /// (the editor) closes in its own time: this bound never ends it.
    #[reflect(range(STOP_FIRST_SIGNAL_EXIT_MS_LOWEST..=STOP_FIRST_SIGNAL_EXIT_MS_HIGHEST), unit = "ms")]
    #[setting(default = DEFAULT_STOP_FIRST_SIGNAL_EXIT_MS, machine = none,
              origin = "reasoning: a supervisor sends one signal; a stop held by the system, as by its compiler of shaders, must end all the same",
              sources = "project, platform, session", writer = author,
              takes_effect = reload(host, reason = "the watch of the signals is made when the host starts"))]
    pub first_signal_exit_ms: u32,

    /// How long a stop may still take once a signal of the system comes during it — after a
    /// first signal, after `engine.stop` or a panic, or once the stop has begun: past it, the
    /// journal says so and the process ends, with the code a shell gives a process ended by that
    /// signal. At 0, a signal during a stop ends the process at once.
    #[reflect(range(STOP_SECOND_SIGNAL_EXIT_MS_LOWEST..=STOP_SECOND_SIGNAL_EXIT_MS_HIGHEST), unit = "ms")]
    #[setting(default = DEFAULT_STOP_SECOND_SIGNAL_EXIT_MS, machine = none,
              origin = "reasoning: a person who sends a signal during a stop wants the program gone, once the journal has said what the stop was doing",
              sources = "project, platform, session", writer = author,
              takes_effect = reload(host, reason = "the watch of the signals is made when the host starts"))]
    pub second_signal_exit_ms: u32,

    /// How long a process forced out by a signal during a stop waits for the last records of its
    /// journal, and the last lines of its stream of errors and of its standard output, to be written,
    /// before it ends all the same. At 0, it ends at once: what is not yet written is lost.
    #[reflect(range(STOP_LAST_DRAIN_MS_LOWEST..=STOP_LAST_DRAIN_MS_HIGHEST), unit = "ms")]
    #[setting(default = DEFAULT_STOP_LAST_DRAIN_MS, machine = none,
              origin = "reasoning: the last records say why the process was forced out; a drain that hangs must not hold the exit",
              sources = "project, platform, session", writer = author,
              takes_effect = reload(host, reason = "the watch of the signals is made when the host starts"))]
    pub last_drain_ms: u32,
}

/// Every set of the journal, the names, the identities, the modules and the engine.
pub const FOUNDATION_SETS: &[&SettingSetDecl] = &[
    JournalSettings::DECL,
    NameSettings::DECL,
    IdSettings::DECL,
    ModuleSettings::DECL,
    EngineSettings::DECL,
    LoadingSettings::DECL,
    ServiceOnlySettings::DECL,
    StopSettings::DECL,
];

/// Fixed (structure): the channels the crates of the foundation write, each with the module that
/// owns it: the facade, the frame, the scheduler, the ECS, the settings, the commands, the host
/// of the modules, and the journal itself.
pub const FOUNDATION_CHANNELS: [(&str, &str); 8] = [
    (crate::CHANNEL, super::FACADE_MODULE.0),
    (t3dd_frame::CHANNEL, t3dd_frame::step::FRAME_MODULE.0),
    (t3dd_tasks::CHANNEL, t3dd_tasks::TASK_MODULE.0),
    (t3dd_ecs::CHANNEL, t3dd_ecs::MODULE_NAME.0),
    (
        t3dd_settings::CHANNEL,
        t3dd_settings::commands::SETTING_MODULE.0,
    ),
    (t3dd_command::codes::CHANNEL, "command"),
    (t3dd_module::CHANNEL, "module"),
    (t3dd_journal::JOURNAL_CHANNEL, "journal"),
];

/// The channels of the journal of a host of `profile`: those of the foundation, at the default
/// of `journal.level.*` for the host, then `modules`, the channels the modules present declared,
/// with their own defaults: what the facade freezes before the sets are inscribed, so that each
/// is a key of `journal.level.*`.
pub fn journal_channels(
    profile: HostProfile,
    modules: &[t3dd_journal::ChannelDeclaration],
) -> Vec<t3dd_journal::ChannelDeclaration> {
    let level = journal::level_for_host(profile);
    FOUNDATION_CHANNELS
        .iter()
        .map(|&(name, module)| t3dd_journal::ChannelDeclaration {
            name,
            module: t3dd_base::ModuleName(module),
            level,
            origin: None,
        })
        .chain(modules.iter().copied())
        .collect()
}

/// The default of the host for a shipped game, with the path of its constant, both taken from
/// the same tokens: what a channel of a module takes in a shipped game when the host is the
/// quieter (`journal_level_keys`).
const SHIPPED_HOST_LEVEL: t3dd_module::ChannelLevel =
    t3dd_module::channel_level!(t3dd_journal::settings::DEFAULT_SHIPPED_LEVEL);

/// The level a channel its module declares at `declared` (named by the constant `origin`) takes
/// by default in a host of `profile`, with the constant that gives it: in development (and
/// without window, which takes the defaults of development, `by_host`), the level declared; in
/// a shipped game, the quieter of the level declared and the default of the host: a module never
/// makes a shipped game more talkative than the host, it may make it quieter.
fn module_channel_level(
    profile: HostProfile,
    declared: JournalLevel,
    origin: &'static str,
) -> (JournalLevel, &'static str) {
    match profile {
        HostProfile::Development | HostProfile::Headless => (declared, origin),
        HostProfile::ShippedGame => {
            if declared >= SHIPPED_HOST_LEVEL.level {
                (declared, origin)
            } else {
                (SHIPPED_HOST_LEVEL.level, SHIPPED_HOST_LEVEL.origin)
            }
        }
    }
}

/// The keys of `journal.level.*` of a host of `profile`, one per channel of `channels`, in their
/// order: a channel its module
/// declares (with the constant of its level) takes by default the level `module_channel_level`
/// gives, which names its constant; a channel of the foundation, the default of the setting for
/// the host. A channel whose name is no key has none: the birth of the modules refuses it
/// (`module.channel_name_refused`). The one writing of those keys, for the facade (the channels frozen in the journal,
/// as they were declared) and for the editor (`journal_channels`).
pub fn journal_level_keys(
    profile: HostProfile,
    channels: &[t3dd_journal::ChannelDeclaration],
) -> Vec<DeclaredKey> {
    channels
        .iter()
        .filter_map(|channel| {
            let key = NameKey::new(channel.name).ok()?;
            Some(channel.origin.map_or(DeclaredKey::plain(key), |origin| {
                let (level, text) = module_channel_level(profile, channel.level, origin);
                DeclaredKey::with_default(
                    key,
                    KeyDefault {
                        value: SettingType::to_value(&level),
                        module: channel.module,
                        text,
                    },
                )
            }))
        })
        .collect()
}

/// Puts in force the level `registry` resolved of each channel of the journal, by the name of its
/// key: the channels are those the first host of the process froze, the keys those of this one. A
/// channel without a key here keeps its level. Off the frame: it allocates, only when a level
/// changed.
pub fn apply_channel_levels(registry: &SettingsRegistry) {
    for channel in t3dd_journal::channels() {
        if let Some(level) = channel_level(registry, channel.name()) {
            // A channel of the table: it is always known.
            let _known = t3dd_journal::set_channel_level(channel.name(), level);
        }
    }
}

/// The level `registry` resolved of the channel `channel`; `None` for a channel without a key
/// there.
fn channel_level(registry: &SettingsRegistry, channel: &str) -> Option<JournalLevel> {
    let family = JournalSettings::LEVEL.decl()?.name.trim_end_matches('*');
    let Lookup::Found { key, .. } = registry.decl_index().lookup(&format!("{family}{channel}"))
    else {
        return None;
    };
    JournalLevel::from_value(registry.effective(key, Address::Common)?).ok()
}

// The names `t3dd_collections` and `t3dd_journal` give the settings declared here that they
// name (their refusals, their records), each beside the name of its declaration.
t3dd_base::named_below! {
    NameSettings::MAX_BYTES_NAME => t3dd_collections::settings::names::NAME_MAX_BYTES,
    JournalSettings::RINGS_MAX_BYTES_NAME => journal::names::JOURNAL_RINGS_MAX_BYTES,
    ModuleSettings::BACKGROUND_PER_MODULE_NAME => t3dd_module::background::names::BACKGROUND_PER_MODULE,
    ModuleSettings::LOADING_DEPOT_SLOTS_NAME => t3dd_module::loading::names::LOADING_DEPOT_SLOTS,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hosts of the tests of the modules hold as many works of the background per module as
    /// the facade declares by default (`module.background_per_module`): their copy of the default
    /// never drifts from it.
    #[test]
    fn the_hosts_of_the_tests_hold_the_declared_background_per_module() {
        let tests = t3dd_module::test_support::host_values(1).background_per_module;
        assert_eq!(
            u32::try_from(tests.get()).ok(),
            Some(DEFAULT_BACKGROUND_PER_MODULE)
        );
    }

    /// A registry of a host of `profile` whose channels are those of the foundation and
    /// `modules`.
    fn registry_of(
        profile: HostProfile,
        modules: &[t3dd_journal::ChannelDeclaration],
    ) -> SettingsRegistry {
        use t3dd_settings::SettingsBuilder;
        let keys = journal_level_keys(profile, &journal_channels(profile, modules));
        let mut builder = SettingsBuilder::new(&[], t3dd_base::HostKind::Game, profile);
        builder.declare_keys(JOURNAL_CHANNELS, &keys);
        let added = builder.add_set(crate::settings::FACADE_MODULE, JournalSettings::DECL);
        assert!(added.is_ok(), "{added:?}");
        match builder.freeze() {
            Ok((registry, _)) => registry,
            Err(error) => panic!("the registry freezes: {error}"),
        }
    }

    /// The level of each channel is that of the key of its own name, whatever the channels the
    /// host declared before it: two hosts of a process, of other modules, each name the channels
    /// the first one froze. A channel this host has no key for keeps its level.
    #[test]
    fn the_level_of_a_channel_is_the_one_of_its_name() {
        let quiet = module_channel("quiet", JournalLevel::Error, "QUIET_LEVEL");
        let talkative = module_channel("talkative", JournalLevel::Info, "TALKATIVE_LEVEL");
        let profile = HostProfile::Development;
        for modules in [vec![quiet, talkative], vec![talkative, quiet], vec![quiet]] {
            let registry = registry_of(profile, &modules);
            assert_eq!(channel_level(&registry, "quiet"), Some(JournalLevel::Error));
            assert_eq!(
                channel_level(&registry, "talkative"),
                (modules.len() == 2).then_some(JournalLevel::Info)
            );
        }
    }

    /// The level of `journal.level.<name>` in a registry of a host of `profile` whose channels
    /// are those of the foundation and `modules`.
    fn level_of(
        profile: HostProfile,
        modules: &[t3dd_journal::ChannelDeclaration],
        name: &str,
    ) -> Option<SettingValue> {
        let registry = registry_of(profile, modules);
        match registry.decl_index().lookup(name) {
            Lookup::Found { key, .. } => registry.effective(key, Address::Common).cloned(),
            Lookup::ModuleAbsent(_) | Lookup::Unknown => None,
        }
    }

    /// A channel of a module at `level`, named by the constant `origin`.
    fn module_channel(
        name: &'static str,
        level: JournalLevel,
        origin: &'static str,
    ) -> t3dd_journal::ChannelDeclaration {
        t3dd_journal::ChannelDeclaration {
            name,
            module: t3dd_base::ModuleName(name),
            level,
            origin: Some(origin),
        }
    }

    /// The default of the key of a channel of a module, by profile: in development and without
    /// window, the level its module declares; in a shipped game, the quieter of that level and
    /// the default of the host. A channel declared at info (the GPU's) is at info in development,
    /// at warning in a shipped game; one declared at error, at error everywhere; a channel of the
    /// foundation, at the default of the host. Each key names the constant that gives it.
    #[test]
    fn the_level_a_module_declares_for_its_channel_is_the_default_of_its_key_by_profile() {
        let of = |level: JournalLevel| Some(SettingType::to_value(&level));
        let modules = [
            module_channel("talkative", JournalLevel::Info, "TALKATIVE_LEVEL"),
            module_channel("quiet", JournalLevel::Error, "QUIET_LEVEL"),
        ];
        for (profile, talks, host) in [
            (
                HostProfile::Development,
                JournalLevel::Info,
                JournalLevel::Info,
            ),
            (
                HostProfile::Headless,
                JournalLevel::Info,
                JournalLevel::Info,
            ),
            (
                HostProfile::ShippedGame,
                JournalLevel::Warning,
                JournalLevel::Warning,
            ),
        ] {
            assert_eq!(
                level_of(profile, &modules, "journal.level.talkative"),
                of(talks),
                "{profile:?}"
            );
            assert_eq!(
                level_of(profile, &modules, "journal.level.quiet"),
                of(JournalLevel::Error),
                "{profile:?}"
            );
            assert_eq!(
                level_of(profile, &modules, "journal.level.engine"),
                of(host),
                "{profile:?}"
            );
        }
        // Each key names the constant that gives its default; the foundation's, none.
        let texts = |profile| {
            journal_level_keys(profile, &journal_channels(profile, &modules))
                .into_iter()
                .map(|key| {
                    (
                        key.key.as_str().to_owned(),
                        key.default.map(|given| given.text),
                    )
                })
                .filter(|(name, _)| ["engine", "talkative", "quiet"].contains(&name.as_str()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            texts(HostProfile::Development),
            [
                ("engine".to_owned(), None),
                ("talkative".to_owned(), Some("TALKATIVE_LEVEL")),
                ("quiet".to_owned(), Some("QUIET_LEVEL")),
            ]
        );
        assert_eq!(
            texts(HostProfile::ShippedGame),
            [
                ("engine".to_owned(), None),
                ("talkative".to_owned(), Some(SHIPPED_HOST_LEVEL.origin)),
                ("quiet".to_owned(), Some("QUIET_LEVEL")),
            ]
        );
        // The level of the host the key takes is the one the setting gives a shipped game.
        assert_eq!(
            SHIPPED_HOST_LEVEL.level,
            journal::level_for_host(HostProfile::ShippedGame)
        );
    }

    #[test]
    fn journal_values_are_the_crate_defaults() {
        let set = JournalSettings::default();
        let mut expected = JournalSettingsValues::with_rules(0, HostProfile::Development);
        // The rule with no fact: its floor, as the registry resolves it on a machine that
        // tells nothing.
        expected.rings_max_bytes = set.rings_max_bytes;
        assert_eq!(set.values(), expected);
    }

    #[test]
    fn the_cap_of_the_rings_stays_at_least_its_floor() {
        let mut set = JournalSettings::default();
        assert!(journal_valid(&set).is_ok());
        set.rings_derived_cap_bytes = set.rings_derived_floor_bytes - 1;
        assert!(journal_valid(&set).is_err());
        let mut set = JournalSettings::default();
        set.min_ring_records = set.thread_ring_records + 1;
        assert!(journal_valid(&set).is_err());
    }

    #[test]
    fn the_budget_of_a_lot_is_a_step_of_a_new_game_until_the_rate_is_declared() {
        let facts = t3dd_settings::FactSet::new();
        let view = FactView::of_facts(&facts, &[]);
        assert_eq!(
            lot_budget_us(&view),
            SettingValue::Unsigned(LOT_BUDGET_US_UNTIL_RATE)
        );
    }

    #[test]
    fn a_drain_is_tried_again_after_a_lot_never_under_its_floor() {
        let facts = t3dd_settings::FactSet::new();
        let view = FactView::of_facts(&facts, &[]);
        assert_eq!(
            post_retry_us(&view),
            SettingValue::Unsigned(LOT_BUDGET_US_UNTIL_RATE)
        );
        for (lot, retry) in [
            (LOT_BUDGET_US_LOWEST, POST_RETRY_US_LOWEST),
            (POST_RETRY_US_LOWEST + 1, POST_RETRY_US_LOWEST + 1),
            (LOT_BUDGET_US_HIGHEST, POST_RETRY_US_HIGHEST),
        ] {
            assert_eq!(post_retry_of(Some(lot)), retry, "a lot of {lot} us");
        }
    }

    /// The rule as the registry resolves it, on the budget of a lot it reads: its own rule's
    /// value when none is written; under the floor, the floor; above, the budget; and the loop
    /// takes that delay.
    #[test]
    fn the_registry_tries_a_drain_again_after_the_lot_it_reads() {
        for (written, lot, retry) in [
            (None, LOT_BUDGET_US_UNTIL_RATE, LOT_BUDGET_US_UNTIL_RATE),
            (Some(50), 50, POST_RETRY_US_LOWEST),
            (Some(20_000), 20_000, 20_000),
        ] {
            let set = written.map(|lot| format!("--set=engine.service_only.lot_budget_us={lot}"));
            let more: Vec<&str> = set.iter().map(String::as_str).collect();
            let mut test = crate::service_only::test_host::host(&more);
            let own = crate::settings::resolved::<ServiceOnlySettings>(
                test.host.settings(),
                ServiceOnlySettings::DECL,
            );
            let engine = crate::settings::resolved::<EngineSettings>(
                test.host.settings(),
                EngineSettings::DECL,
            );
            assert_eq!(own.lot_budget_us, lot, "the budget of a lot is read");
            assert_eq!(engine.post_retry_us, retry, "a lot of {lot} us");
            assert_eq!(
                test.host.service_loop().drain_retry.0,
                t3dd_base::NanoDuration::from_micros(retry).0,
                "the loop takes the delay"
            );
        }
    }

    /// A host launched with the former name of the delay, `engine.service_only.drain_retry_us`:
    /// the value goes to `engine.post_retry_us`, and to the loop without a track; the start is
    /// not refused (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn the_post_retry_reads_its_former_name() {
        let test = crate::service_only::test_host::host(&[
            "--set=engine.service_only.drain_retry_us=2000",
        ]);
        let engine =
            crate::settings::resolved::<EngineSettings>(test.host.settings(), EngineSettings::DECL);
        assert_eq!(engine.post_retry_us, 2_000, "the value of the former name");
        let mut test = test;
        assert_eq!(
            test.host.service_loop().drain_retry.0,
            t3dd_base::NanoDuration::from_micros(2_000).0,
            "the loop takes it"
        );
    }

    /// The channels of the journal are frozen at the start, those of the foundation among them:
    /// `journal.level.<channel>` is a key, written on the command line, read back resolved, and
    /// put in force on its channel (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.5).
    #[test]
    fn a_key_of_the_journal_levels_is_read() {
        let test = crate::service_only::test_host::host(&["--set=journal.level.frame=warning"]);
        let journal = crate::settings::resolved::<JournalSettings>(
            test.host.settings(),
            JournalSettings::DECL,
        );
        let at = t3dd_journal::channels()
            .iter()
            .position(|channel| channel.name() == t3dd_frame::CHANNEL);
        let Some(at) = at else {
            panic!("the channel {} is frozen", t3dd_frame::CHANNEL);
        };
        assert_eq!(*journal.level.get(at), JournalLevel::Warning);
        assert!(
            t3dd_journal::channels()
                .iter()
                .any(|channel| channel.name() == crate::CHANNEL),
            "every channel of the foundation is a key"
        );
    }
}
