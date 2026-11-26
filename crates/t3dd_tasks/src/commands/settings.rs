//! The settings `task.*` (`docs/design/ordonnanceur.md` §9, « Réglages », and amendments 5
//! point 3, 7 point 1, 16 point 5, 21 point 15, 24 point 14): declared by the derivation of
//! `t3dd_settings`, one set per domain of names (`task`, `task.throttle`, `task.service`…),
//! since a name of setting is the domain of its set followed by the name of its field.
//!
//! A setting whose right value depends on the machine has a derived default, a pure rule of
//! the facts it declares, written here once: the rules of the numbers of workers are those of
//! `t3dd_topology` (`plan_workers`, `placement_rule`, `level_ratio_rule`…), fed with a
//! topology made of the facts. The scheduler resolves the same rules on the topology it reads
//! itself (amendment 5 point 6): the facade passes it an author's value, never the value of a
//! rule, through `TaskSettingSets::apply_to`.

use t3dd_base::{HostKind, NanoDuration};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    CombinationError, FactView, SettingSetValue, SettingType, SettingValue, Settings,
    SettingsBuilder, SettingsError,
};
use t3dd_topology::{
    CpuTopology, FAST_LEVEL_MIN_CAPACITY, LevelDescription, LevelLabel, Placement, SystemKind,
    ThermalLevel, ThreadClass, TopologyDescription, WorkerPlan, WorkerRules, level_ratio_rule,
    placement_rule, plan_workers, release_factor_rule, throttle_factor_rule,
};

use crate::graph::{MOST_GRAPHS, PanicPolicy};
use crate::job::{JOB_SLOTS_MIN, JOB_SLOTS_PER_PARTICIPANT};
use crate::participant::{
    Choice, Count, DEFAULT_FACTOR_MARGIN, DEFAULT_REREAD_INTERVAL_MS, FIXED_TASKS_MIN,
    FIXED_TASKS_PER_PARTICIPANT, FrameHelpsBackground, GLOBAL_SLOTS_MIN,
    GLOBAL_SLOTS_PER_PARTICIPANT, ProbeValue, SchedulerConfig, WakePolicy, probe_age_rule_ms,
};

/// The module that declares the settings `task.*`: the foundation's domain `task`.
pub const TASK_MODULE: t3dd_base::ModuleName = t3dd_base::ModuleName("task");

// ----- the facts the rules read ------------------------------------------------------------

/// The levels of cores, from the fastest.
const LEVELS: &str = "cpu.levels";
/// The units the process may use, said as a count.
const ALLOWED_UNITS: &str = "cpu.allowed_units";
/// The share of processor time given to the process.
const QUOTA: &str = "cpu.quota";
/// The units engine threads occupy during the frame.
const OCCUPIED_UNITS: &str = "cpu.occupied_units";
/// The ratio of the levels measured at start.
const LEVEL_RATIO_FACT: &str = "cpu.level_ratio";
/// The system.
const OS: &str = "os";

/// The topology the facts describe: each level with the units the process may use on it, one
/// thread per core, no capacity (the fact does not carry it), the count of units allowed and
/// the share of processor time. `None` when the facts give no level.
fn topology_of_facts(view: &FactView<'_>) -> Option<CpuTopology> {
    let levels = view.levels(LEVELS);
    if levels.is_empty() {
        return None;
    }
    let described = levels
        .iter()
        .map(|level| {
            let max = u16::try_from(level.max).unwrap_or(u16::MAX);
            LevelDescription {
                label: LevelLabel::from_system_name(level.name.as_str()),
                capacity: None,
                cores: u16::try_from(level.available).unwrap_or(u16::MAX).min(max),
                cores_max: max,
                threads_per_core: 1,
                cores_per_l2: u16::try_from(level.cores_per_l2).unwrap_or(u16::MAX),
                l1d_bytes: u32::try_from(level.l1d_bytes).unwrap_or(u32::MAX),
                l2_bytes: level.l2_bytes,
            }
        })
        .collect();
    // The line and the page are not read by the rules: a description needs them, zero says
    // « not given ».
    let mut description = TopologyDescription::of_levels(described, 0, 0);
    description.units_bound = view
        .unsigned(ALLOWED_UNITS)
        .and_then(|units| u32::try_from(units).ok());
    description.quota = view
        .float(QUOTA)
        .filter(|share| *share > 0.0 && *share < 1.0)
        .map(|share| {
            // Summed without overflow, whatever a fact given by hand says.
            let units = levels
                .iter()
                .fold(0_u32, |units, level| units.saturating_add(level.available));
            super::quota_of(f64::from(units) * share)
        });
    CpuTopology::from_description(&description).ok()
}

/// What the rule of §3.3 gives on the facts; on a machine that tells nothing, the least
/// machine: one level of one unit.
fn plan_of_facts(view: &FactView<'_>) -> WorkerPlan {
    let occupying = view
        .unsigned(OCCUPIED_UNITS)
        .and_then(|units| u32::try_from(units).ok())
        .unwrap_or(0);
    let topology = topology_of_facts(view).or_else(least_machine);
    match topology {
        Some(topology) => plan_workers(&topology, occupying, &WorkerRules::default()),
        None => least_plan(),
    }
}

/// The least machine: one level of one unit, when the facts describe none.
fn least_machine() -> Option<CpuTopology> {
    CpuTopology::from_description(&TopologyDescription::of_levels(
        vec![LevelDescription::cores("unnamed", LEAST_MACHINE_CORES)],
        0,
        0,
    ))
    .ok()
}

/// The cores of the least machine, as `LevelDescription::cores` takes them: one.
const LEAST_MACHINE_CORES: u16 = 1;

/// The units of the least machine: its cores, of one thread each.
const LEAST_MACHINE_UNITS: u32 = LEAST_MACHINE_CORES as u32;

/// The workers of each family, and the blocking tasks at once, that the rule of §3.3 gives
/// on the least machine: one of each, the frame worker and the service worker sharing the
/// unit.
const LEAST_MACHINE_WORKERS: u32 = 1;

/// The plan of the least machine, written out for the one case where even its description
/// is refused: the numbers `plan_workers` gives on one level of one unit, without placing
/// anyone (a test keeps the numbers equal).
fn least_plan() -> WorkerPlan {
    WorkerPlan {
        frame: LEAST_MACHINE_WORKERS,
        service: LEAST_MACHINE_WORKERS,
        blocking: LEAST_MACHINE_WORKERS,
        oversubscribed: true,
        units: LEAST_MACHINE_UNITS,
        fast_units: LEAST_MACHINE_UNITS,
        frame_domains: Vec::new(),
        service_domains: Vec::new(),
        frame_units: t3dd_topology::UnitSet::default(),
        kept_free: t3dd_topology::UnitSet::default(),
    }
}

/// The levels the process may use, as `topology_of_facts` describes them: at least one core
/// permitted.
fn levels_in_use(view: &FactView<'_>) -> u32 {
    let used = view
        .levels(LEVELS)
        .iter()
        .filter(|level| level.available.min(level.max) > 0)
        .count();
    u32::try_from(used).unwrap_or(u32::MAX)
}

/// The participants the process may ever have: the most units of every level.
fn participants_possible(view: &FactView<'_>) -> u32 {
    view.levels(LEVELS)
        .iter()
        .fold(0_u32, |sum, level| sum.saturating_add(level.max))
}

/// The system the fact `os` names.
fn system_of(view: &FactView<'_>) -> SystemKind {
    match view.text(OS) {
        Some("macos") => SystemKind::MacOs,
        Some("ios" | "ipados" | "tvos" | "visionos" | "watchos") => SystemKind::AppleMobile,
        Some("linux") => SystemKind::Linux,
        Some("android") => SystemKind::Android,
        Some("windows") => SystemKind::Windows,
        Some("web") => SystemKind::Web,
        _ => SystemKind::Other,
    }
}

/// `task.frame_workers`: `f` of §3.3.
fn frame_workers_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(plan_of_facts(view).frame))
}

/// `task.service_workers`: `s` of §3.3.
fn service_workers_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(plan_of_facts(view).service))
}

/// `task.service.max_blocking`: max(1, ⌊s × `BLOCKING_SHARE`⌋).
fn blocking_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(plan_of_facts(view).blocking.max(1)))
}

/// `task.max_participants`: the sum of the most units of the levels.
fn participants_max_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(participants_possible(view)))
}

/// `per` places per participant possible, at least `least`.
fn per_participant(view: &FactView<'_>, per: u32, least: u32) -> SettingValue {
    SettingValue::Unsigned(u64::from(
        participants_possible(view).saturating_mul(per).max(least),
    ))
}

/// `task.global_queue_slots` and `task.boxed_task_slots` (amendment 5 point 3).
fn global_queue_rule(view: &FactView<'_>) -> SettingValue {
    per_participant(view, GLOBAL_SLOTS_PER_PARTICIPANT, GLOBAL_SLOTS_MIN)
}

/// `task.fixed_task_slots`.
fn fixed_slots_rule(view: &FactView<'_>) -> SettingValue {
    per_participant(view, FIXED_TASKS_PER_PARTICIPANT, FIXED_TASKS_MIN)
}

/// `task.job_slots` (amendment 21 point 15).
fn job_slots_rule(view: &FactView<'_>) -> SettingValue {
    per_participant(view, JOB_SLOTS_PER_PARTICIPANT, JOB_SLOTS_MIN)
}

/// The class of the service family on `system` with `levels` levels in use (`service_class_rule`,
/// TM-1): `standard` on one level; with slower levels, `idle` under macOS, where the measure
/// read it, `economy` elsewhere (designed, not measured).
pub fn service_class_rule(system: SystemKind, levels: u32) -> ThreadClass {
    if levels <= 1 {
        ThreadClass::Standard
    } else if system == SystemKind::MacOs {
        ThreadClass::Idle
    } else {
        ThreadClass::Economy
    }
}

/// `task.service_class`, on the facts.
fn service_class_setting_rule(view: &FactView<'_>) -> SettingValue {
    ServiceClass::of(service_class_rule(system_of(view), levels_in_use(view))).to_value()
}

/// Whether the service family steals in the bands of a frame on `topology`: its cores are
/// fast — one level, or levels of known capacity all near the fastest. One rule for the
/// setting and for the scheduler.
pub(crate) fn service_helps_on(topology: &CpuTopology) -> bool {
    topology.levels_in_use() <= 1
        || topology
            .levels()
            .iter()
            .filter(|level| level.cores_permitted > 0)
            .all(|level| {
                level
                    .capacity
                    .is_some_and(|capacity| capacity >= FAST_LEVEL_MIN_CAPACITY)
            })
}

/// `task.service_helps_frame`: `steal` where the cores of the service are fast; the facts
/// carry no capacity yet, so several levels give `never`.
fn service_helps_rule(view: &FactView<'_>) -> SettingValue {
    let helps = topology_of_facts(view).map_or(levels_in_use(view) <= 1, |topology| {
        service_helps_on(&topology)
    });
    if helps {
        ServiceHelps::Steal.to_value()
    } else {
        ServiceHelps::Never.to_value()
    }
}

/// `task.pin_workers`: `placement_rule` of t3dd_topology on the facts.
fn pin_rule(view: &FactView<'_>) -> SettingValue {
    let placement = topology_of_facts(view).map_or(Placement::Off, |topology| {
        placement_rule(system_of(view), &topology)
    });
    PinWorkers::of(placement).to_value()
}

/// The spinning of a service worker before sleep with `levels` levels in use, in calibrated
/// wakes: 0 with slower levels (one sleeps at once there), 1 otherwise (§3.25 point 4). One
/// rule for the setting and for the scheduler.
pub(crate) fn service_spin_ratio(levels: u32) -> f64 {
    if levels >= 2 { 0.0 } else { 1.0 }
}

/// `task.spin_before_sleep_ratio.service`.
fn service_spin_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Float(service_spin_ratio(levels_in_use(view)))
}

/// The name of `task.throttle.level_ratio`.
const LEVEL_RATIO: &str = "task.throttle.level_ratio";
/// The name of `task.throttle.factor_margin`.
const FACTOR_MARGIN: &str = "task.throttle.factor_margin";
/// The name of `task.throttle.slowdown_factor`.
const SLOWDOWN_FACTOR: &str = "task.throttle.slowdown_factor";
/// The name of `task.throttle.release_factor`.
const RELEASE_FACTOR: &str = "task.throttle.release_factor";
/// The name of `task.topology.reread_interval_ms`.
const REREAD_INTERVAL: &str = "task.topology.reread_interval_ms";

/// An optional real as a value: empty for none.
fn optional_float(value: Option<f64>) -> SettingValue {
    value.map_or(SettingValue::Empty, SettingValue::Float)
}

/// `task.throttle.level_ratio`: the ratio of capacity, 1 on one level, the fact
/// `cpu.level_ratio` on levels without capacity; empty when that fact is absent (§3.25
/// point 3: no number replaces the measure).
fn level_ratio_setting_rule(view: &FactView<'_>) -> SettingValue {
    let measured = view.float(LEVEL_RATIO_FACT);
    optional_float(
        topology_of_facts(view).and_then(|topology| level_ratio_rule(&topology, measured)),
    )
}

/// `task.throttle.slowdown_factor`: the ratio of the levels times one plus the margin; empty
/// when the ratio is.
fn slowdown_factor_rule(view: &FactView<'_>) -> SettingValue {
    let ratio = view.setting(LEVEL_RATIO).and_then(SettingValue::as_float);
    let margin = view
        .setting(FACTOR_MARGIN)
        .and_then(SettingValue::as_float)
        .unwrap_or(DEFAULT_FACTOR_MARGIN);
    optional_float(throttle_factor_rule(ratio, margin))
}

/// `task.throttle.release_factor`: halfway between 1 and the factor; empty when it is.
fn release_factor_setting_rule(view: &FactView<'_>) -> SettingValue {
    let factor = view
        .setting(SLOWDOWN_FACTOR)
        .and_then(SettingValue::as_float);
    optional_float(release_factor_rule(factor))
}

/// `task.throttle.max_probe_age_ms`: ten intervals of rereading, within the bounds of the
/// setting — what the scheduler applies (`ThrottleConfig::probe_age_limit`).
fn probe_age_rule(view: &FactView<'_>) -> SettingValue {
    let interval = view
        .setting(REREAD_INTERVAL)
        .and_then(SettingValue::as_unsigned)
        .unwrap_or(u64::from(DEFAULT_REREAD_INTERVAL_MS));
    SettingValue::Unsigned(probe_age_rule_ms(interval))
}

/// A value of the probe as the author left it: to the rule when not authored, or its number,
/// or empty — the probe blocked.
fn probe_value(authored: bool, value: Option<f64>) -> ProbeValue {
    match (authored, value) {
        (false, _) => ProbeValue::Rule,
        (true, Some(value)) => ProbeValue::Set(value),
        (true, None) => ProbeValue::Empty,
    }
}

// ----- the closed choices ------------------------------------------------------------------

/// The class of the service family (`task.service_class`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.service_class_choice")]
pub enum ServiceClass {
    /// Prompt: a person waits on it.
    Prompt,
    /// The default class of the system.
    #[default]
    Standard,
    /// Below the default: work that may wait.
    Economy,
    /// The lowest: work nobody waits for.
    Idle,
}

impl ServiceClass {
    /// The choice of `class`; a class out of the choice reads as the nearest one in it.
    fn of(class: ThreadClass) -> Self {
        match class {
            ThreadClass::Critical
            | ThreadClass::Prompt
            | ThreadClass::FixedRealtime
            | ThreadClass::RealtimeAudio => Self::Prompt,
            ThreadClass::Standard => Self::Standard,
            ThreadClass::Economy => Self::Economy,
            ThreadClass::Idle => Self::Idle,
        }
    }

    /// The class of the threads.
    pub fn class(self) -> ThreadClass {
        match self {
            Self::Prompt => ThreadClass::Prompt,
            Self::Standard => ThreadClass::Standard,
            Self::Economy => ThreadClass::Economy,
            Self::Idle => ThreadClass::Idle,
        }
    }
}

/// The class of the frame workers and of the conductor (`task.frame_class`,
/// `task.conductor_class`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.frame_class_choice")]
pub enum FrameClass {
    /// The interactive class of the system.
    Critical,
    /// Just below.
    Prompt,
    /// A fixed real-time priority, out of the classes of the system: the author's choice only.
    FixedRealtime,
}

impl FrameClass {
    /// The class of the threads.
    pub fn class(self) -> ThreadClass {
        match self {
            Self::Critical => ThreadClass::Critical,
            Self::Prompt => ThreadClass::Prompt,
            Self::FixedRealtime => ThreadClass::FixedRealtime,
        }
    }
}

/// The class of a dedicated thread (`task.dedicated_class.*`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.dedicated_class_choice")]
pub enum DedicatedClass {
    /// The interactive class.
    Critical,
    /// Prompt.
    Prompt,
    /// The default class.
    Standard,
    /// Below the default.
    Economy,
    /// The lowest.
    Idle,
}

impl DedicatedClass {
    /// The class of the thread.
    pub fn class(self) -> ThreadClass {
        match self {
            Self::Critical => ThreadClass::Critical,
            Self::Prompt => ThreadClass::Prompt,
            Self::Standard => ThreadClass::Standard,
            Self::Economy => ThreadClass::Economy,
            Self::Idle => ThreadClass::Idle,
        }
    }
}

/// Whether the service family steals in the bands of a frame (`task.service_helps_frame`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.service_helps_choice")]
pub enum ServiceHelps {
    /// Never.
    Never,
    /// It steals.
    #[default]
    Steal,
}

/// How the frame workers are placed (`task.pin_workers`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.pin_workers_choice")]
pub enum PinWorkers {
    /// Not placed.
    #[default]
    Off,
    /// On the units of the fast levels.
    Level,
    /// The same preference, soft.
    LevelSoft,
    /// One core per worker.
    Core,
}

impl PinWorkers {
    /// The choice of `placement`.
    fn of(placement: Placement) -> Self {
        match placement {
            Placement::Off => Self::Off,
            Placement::Level => Self::Level,
            Placement::LevelSoft => Self::LevelSoft,
            Placement::Core => Self::Core,
        }
    }

    /// The placement.
    pub fn placement(self) -> Placement {
        match self {
            Self::Off => Placement::Off,
            Self::Level => Placement::Level,
            Self::LevelSoft => Placement::LevelSoft,
            Self::Core => Placement::Core,
        }
    }
}

/// A rule the scheduler applies, or turned off (`task.tail_fast_only`, `task.perf_hint`,
/// `task.throttle.probe`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.auto_off_choice")]
pub enum AutoOff {
    /// The scheduler's rule.
    Auto,
    /// Off: nothing runs.
    Off,
}

/// A rule the scheduler applies, or forced (`task.steal.domain_first`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.auto_on_off_choice")]
pub enum AutoOnOff {
    /// The scheduler's rule.
    Auto,
    /// Always.
    On,
    /// Never.
    Off,
}

impl AutoOnOff {
    /// The choice of the configuration.
    fn choice(self) -> Choice {
        match self {
            Self::Auto => Choice::Auto,
            Self::On => Choice::On,
            Self::Off => Choice::Off,
        }
    }
}

/// How many sleepers a post wakes (`task.wake_policy`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.wake_policy_choice")]
pub enum WakeChoice {
    /// One, and the one that finds work wakes the next.
    Chain,
    /// As many as the tasks posted, up to `task.wake_burst_ratio` of the family.
    Burst,
}

/// When the frame workers take background steps (`task.frame_helps_background`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.frame_helps_background_choice")]
pub enum FrameHelps {
    /// Never.
    Never,
    /// Only while no track simulates.
    LoadingOnly,
    /// Whenever no run of a frame band is open.
    BetweenRuns,
}

/// The class a refused real-time sound thread falls back to
/// (`task.realtime_audio_fallback_class`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.audio_fallback_choice")]
pub enum AudioFallback {
    /// The highest class that stays among the classes of the system.
    Critical,
    /// A fixed real-time priority: the author's choice only.
    FixedRealtime,
}

/// What a panic in a system does (`task.panic.on_system`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.panic_choice")]
pub enum OnPanic {
    /// The system is suspended from the next step; the others go on.
    Suspend,
    /// The engine stops in order at the first panic of a system.
    Stop,
}

/// The thermal state the background gives way at (`task.background.pause_at_thermal`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.thermal_choice")]
pub enum PauseAtThermal {
    /// The system may start to bridle.
    Warm,
    /// The system bridles.
    Hot,
    /// The system does everything it can to cool down.
    Overheat,
}

impl PauseAtThermal {
    /// The level of the engine's scale.
    pub fn level(self) -> ThermalLevel {
        match self {
            Self::Warm => ThermalLevel::Warm,
            Self::Hot => ThermalLevel::Hot,
            Self::Overheat => ThermalLevel::Overheat,
        }
    }
}

/// The class of the editor's frame workers while a child game plays
/// (`task.editor.class_while_playing`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.editor_class_choice")]
pub enum EditorClass {
    /// Prompt.
    Prompt,
    /// The default class: under the child game's conductor, above the background.
    Standard,
    /// Below the default.
    Economy,
}

impl EditorClass {
    /// The class of the threads.
    pub fn class(self) -> ThreadClass {
        match self {
            Self::Prompt => ThreadClass::Prompt,
            Self::Standard => ThreadClass::Standard,
            Self::Economy => ThreadClass::Economy,
        }
    }
}

// ----- the sets ----------------------------------------------------------------------------

/// The settings of the domain `task`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.settings", version = 1, default)]
#[settings(domain = "task", group = none, check = task_valid)]
pub struct TaskSettings {
    /// The workers of the frame family; 0: the calling thread alone.
    #[reflect(range(0..=4095), unit = "count(workers)")]
    #[setting(default = derived(frame_workers_rule, reads = ["cpu.levels", "cpu.allowed_units", "cpu.quota", "cpu.occupied_units"]),
              origin = "fact: cpu.levels", sources = "project, platform, user, session", writer = author)]
    pub frame_workers: u32,

    /// The workers of the service family; 0: the service runs on the caller between two images.
    #[reflect(range(0..=4095), unit = "count(workers)")]
    #[setting(default = derived(service_workers_rule, reads = ["cpu.levels", "cpu.allowed_units", "cpu.quota", "cpu.occupied_units"]),
              origin = "fact: cpu.levels", sources = "project, platform, session", writer = author)]
    pub service_workers: u32,

    /// The workers that may ever exist: the most hardware threads of every level.
    #[reflect(range(2..=4096), unit = "count(participants)")]
    #[setting(default = derived(participants_max_rule, reads = ["cpu.levels"]),
              origin = "fact: cpu.levels", sources = "project, platform, session", writer = author,
              takes_effect = reload(host, reason = "the places of the participants are reserved at start"))]
    pub max_participants: u32,

    /// The attached threads that may take part: the facade, a tool, two tests side by side.
    #[reflect(range(0..=64), unit = "count(threads)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: the attached threads come from the engine, not from the hardware",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the places of the participants are reserved at start"))]
    pub attached_participants_max: u32,

    /// The places of each global queue: 16 per possible participant, at least 1 024.
    #[reflect(range(64..=1048576), unit = "count(slots)")]
    #[setting(default = derived(global_queue_rule, reads = ["cpu.levels"]),
              origin = "fact: cpu.levels", sources = "project", writer = author,
              takes_effect = reload(host, reason = "the global queues are made at start"))]
    pub global_queue_slots: u32,

    /// The tasks of fixed payload in flight: 64 per possible participant, at least 4 096.
    #[reflect(range(64..=4194304), unit = "count(tasks)")]
    #[setting(default = derived(fixed_slots_rule, reads = ["cpu.levels"]),
              origin = "fact: cpu.levels", sources = "project", writer = author,
              takes_effect = reload(host, reason = "the reserve of tasks is made at start"))]
    pub fixed_task_slots: u32,

    /// The boxed tasks in flight: the rule of the global queues.
    #[reflect(range(64..=1048576), unit = "count(tasks)")]
    #[setting(default = derived(global_queue_rule, reads = ["cpu.levels"]),
              origin = "fact: cpu.levels", sources = "project", writer = author,
              takes_effect = reload(host, reason = "the reserve of boxed tasks is made at start"))]
    pub boxed_task_slots: u32,

    /// The places of the jobs in steps of the engine: 16 per possible participant, at least 256.
    #[reflect(range(16..=65536), unit = "count(jobs)")]
    #[setting(default = derived(job_slots_rule, reads = ["cpu.levels"]),
              origin = "fact: cpu.levels", sources = "project", writer = author,
              takes_effect = reload(host, reason = "the places of the jobs are made at start"))]
    pub job_slots: u32,

    /// The lanes open at once: they come from the modules, not from the hardware.
    #[reflect(range(1..=4096), unit = "count(lanes)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: the lanes come from the modules, not from the hardware",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the table of the lanes is made at start"))]
    pub max_lanes: u32,

    /// The class of the service family: idle under macOS with slower levels (TM-1), economy on
    /// the other systems with slower levels, standard on one level.
    #[setting(default = derived(service_class_setting_rule, reads = ["os", "cpu.levels"]),
              origin = "measure: prep-ordonnanceur A, commit 51bdf39, under foreign load; to be remeasured calm (TM-1)",
              sources = "project, platform", writer = author)]
    pub service_class: ServiceClass,

    /// Whether the service family steals in the bands of a frame: where its cores are fast.
    #[setting(default = derived(service_helps_rule, reads = ["cpu.levels"]),
              origin = "fact: cpu.levels", sources = "project, platform", writer = author)]
    pub service_helps_frame: ServiceHelps,

    /// How the frame workers are placed: off under macOS and on one level, by level under Linux
    /// with capacities, soft under Windows; taken at the next rest of each worker.
    #[setting(default = derived(pin_rule, reads = ["os", "cpu.levels"]),
              origin = "fact: cpu.levels", sources = "project, platform", writer = author)]
    pub pin_workers: PinWorkers,

    /// The class of the frame workers; taken at the next rest of each thread.
    #[setting(default = FrameClass::Critical, machine = none,
              origin = "reasoning: one request to the system per role; the classes of the system are kept",
              sources = "project, platform", writer = author)]
    pub frame_class: FrameClass,

    /// The class of the conductor and of the attached threads that take part.
    #[setting(default = FrameClass::Critical, machine = none,
              origin = "reasoning: one request to the system per role",
              sources = "project", writer = author)]
    pub conductor_class: FrameClass,

    /// The cap of the spinning before sleep, a fraction of the period of the image aimed at.
    #[reflect(range(0.0..=0.0625), unit = "ratio")]
    #[setting(default = 1.0 / 256.0, machine = none,
              origin = "measure: prep-ordonnanceur B, commit 51bdf39: 32.55 us against a wake p99 of 29.38 us",
              sources = "platform", writer = author)]
    pub spin_before_sleep_max_fraction: f64,

    /// How many sleepers a post wakes.
    #[setting(default = WakeChoice::Chain, machine = none,
              origin = "measure: prep-ordonnanceur B, commit 51bdf39: burst within the noise",
              sources = "platform", writer = author)]
    pub wake_policy: WakeChoice,

    /// The part of a family a burst wakes at most.
    #[reflect(range(0.05..=1.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none,
              origin = "reasoning: a part of the family, the cap of the searchers",
              sources = "platform", writer = author)]
    pub wake_burst_ratio: f64,

    /// The part of the participants that search for work at once at most.
    #[reflect(range(0.1..=1.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none,
              origin = "to_measure: bench/ordonnanceur, balance",
              sources = "platform", writer = author)]
    pub max_searching_ratio: f64,

    /// The tries of a steal lost to another thief.
    #[reflect(range(0..=16), unit = "count(tries)")]
    #[setting(default = 1, machine = none,
              origin = "to_measure: bench/ordonnanceur, balance",
              sources = "platform", writer = author)]
    pub steal_retries: u32,

    /// The batches of a node per participant.
    #[reflect(range(1..=64), unit = "count(batches)")]
    #[setting(default = 4, machine = none,
              origin = "to_measure: bench/ordonnanceur, balance",
              sources = "project", writer = author)]
    pub batches_per_participant: u32,

    /// The fewest blocks of a batch.
    #[reflect(range(1..=65535), unit = "count(blocks)")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: a block is already cut for the cache by the world",
              sources = "project", writer = author)]
    pub min_blocks_per_batch: u32,

    /// Past this many successors released at once, the rest form a range others steal.
    #[reflect(range(1..=65535), unit = "count(nodes)")]
    #[setting(default = 64, machine = none,
              origin = "to_measure: bench/ordonnanceur, empty step",
              sources = "project", writer = author)]
    pub inline_plans_max: u32,

    /// A wake is worth it past this many times its calibrated cost.
    #[reflect(range(0.0..=64.0), unit = "none")]
    #[setting(default = 2.0, machine = none,
              origin = "to_measure: bench/ordonnanceur, balance",
              sources = "project, platform", writer = author)]
    pub wake_worth_ratio: f64,

    /// The weight of a new reading in the cost learnt per row.
    #[reflect(range(0.00390625..=1.0), unit = "ratio")]
    #[setting(default = 1.0 / 8.0, machine = none,
              origin = "reasoning: a change of load forgotten in about fifteen readings",
              sources = "project", writer = author)]
    pub cost_learning_weight: f64,

    /// One batch timed out of this many when `task.node_timing` is off.
    #[reflect(range(1..=65536), unit = "count(batches)")]
    #[setting(default = 64, machine = none,
              origin = "to_measure: bench/ordonnanceur, cost of the counters",
              sources = "project", writer = author)]
    pub cost_sample_period: u32,

    /// Whether exclusive nodes chain on one worker by the slot of continuation.
    #[setting(default = true, machine = none,
              origin = "reasoning: cut only by the bench, to measure what it gains",
              sources = "session", writer = author)]
    pub chain_exclusive: bool,

    /// The budget of a batch, a fraction of the period of the image aimed at.
    #[reflect(range(0.0009765625..=0.5), unit = "ratio")]
    #[setting(default = 1.0 / 16.0, machine = none,
              origin = "to_measure: bench/ordonnanceur, inversion",
              sources = "project, platform", writer = author)]
    pub batch_budget_fraction: f64,

    /// The budget of a background step, a fraction of the period of the image aimed at.
    #[reflect(range(0.0009765625..=0.5), unit = "ratio")]
    #[setting(default = 1.0 / 16.0, machine = none,
              origin = "to_measure: bench/ordonnanceur, background",
              sources = "project, platform", writer = author)]
    pub background_step_budget_fraction: f64,

    /// The overruns in a row past which a job in steps goes to the service family.
    #[reflect(range(1..=1000), unit = "count(overruns)")]
    #[setting(default = 3, machine = none,
              origin = "to_measure: bench/ordonnanceur, background",
              sources = "project", writer = author)]
    pub step_overruns_before_demotion: u32,

    /// When the frame workers take background steps.
    #[setting(default = FrameHelps::BetweenRuns, machine = none,
              origin = "to_measure: bench/ordonnanceur, background",
              sources = "project, platform", writer = author)]
    pub frame_helps_background: FrameHelps,

    /// The places of the queue of a participant, a power of two.
    #[reflect(range(64..=65536), unit = "count(slots)")]
    #[setting(default = 256, machine = none,
              origin = "measure: prep-ordonnanceur C, commit 51bdf39: the queues of the engine confirmed",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the queues of the participants are made at start"))]
    pub local_queue_slots: u32,

    /// The places of the inbox of an attached thread; taken at the next attach.
    #[reflect(range(16..=65536), unit = "count(slots)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: it follows the nodes bound to a thread, not the cores",
              sources = "project", writer = author)]
    pub attached_inbox_slots: u32,

    /// The cases of the table of the timers.
    #[reflect(range(1..=1024), unit = "count(timers)")]
    #[setting(default = 32, machine = none,
              origin = "reasoning: the timers come from the modules, not from the hardware",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the table of the timers is made at start"))]
    pub max_timers: u32,

    /// The dedicated threads at most.
    #[reflect(range(0..=256), unit = "count(threads)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: the dedicated threads come from the modules",
              sources = "project", writer = author)]
    pub max_dedicated_threads: u32,

    /// Whether the counters of the participants count.
    #[setting(default = true, machine = none,
              origin = "to_measure: bench/ordonnanceur, off by default past 1 ns per task",
              sources = "project", writer = author)]
    pub counters: bool,

    /// Whether every batch and every exclusive node is timed, and `task.graph.get` gives the
    /// time of each node; a run keeps what it read at its start: on for development, off in a
    /// shipped game.
    #[setting(default = by_host(development = true, shipped = false), machine = none,
              origin = "reasoning: it depends on the profile of launch, not on the hardware",
              sources = "project, session", writer = author)]
    pub node_timing: bool,

    /// At most one event per topic in this interval (`task.overflowed`, `task.batch_overran`,
    /// `task.step_overran`).
    #[reflect(range(0..=60000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: a delay of reading for a person",
              sources = "session", writer = author)]
    pub overflow_report_interval_ms: u32,

    /// The performance hint of the system: off closes the session.
    #[setting(default = AutoOff::Auto, machine = none,
              origin = "reasoning: the session opens where a sink other than the empty one is plugged",
              sources = "project, platform", writer = author)]
    pub perf_hint: AutoOff,

    /// Whether the last batches of a node go to the fast family: the scheduler's rule, or off.
    #[setting(default = AutoOff::Auto, machine = none,
              origin = "to_measure: bench/ordonnanceur, tail; the rule reads the levels at run time",
              sources = "project, platform", writer = author)]
    pub tail_fast_only: AutoOff,

    /// The class a refused real-time sound thread falls back to.
    #[setting(default = AudioFallback::Critical, machine = none,
              origin = "reasoning: the highest class that stays among the classes of the system",
              sources = "project, platform", writer = author)]
    pub realtime_audio_fallback_class: AudioFallback,
}

/// The queue of a participant holds a power of two of places.
fn task_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let slots = set
        .read(TaskSettings::LOCAL_QUEUE_SLOTS.field)
        .as_unsigned();
    if slots.is_some_and(|slots| !slots.is_power_of_two()) {
        return Err(CombinationError {
            settings: &["task.local_queue_slots"],
            reason: "the queue of a participant holds a power of two of places",
        });
    }
    Ok(())
}

/// The settings of the domain `task.service`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.service_settings", version = 1, default)]
#[settings(domain = "task.service", group = none)]
pub struct TaskServiceSettings {
    /// The blocking tasks the service family runs at once.
    #[reflect(range(1..=4096), unit = "count(tasks)")]
    #[setting(default = derived(blocking_rule, reads = ["cpu.levels", "cpu.allowed_units", "cpu.quota", "cpu.occupied_units"]),
              origin = "fact: cpu.levels", sources = "project, platform", writer = author)]
    pub max_blocking: u32,

    /// The timer slack a worker of service poses on itself under Linux and Android; 0 keeps
    /// the system's. Taken when the thread is made.
    #[reflect(range(0..=100000), unit = "us")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: the inherited slack suffices until the bench of rest shows better",
              sources = "platform", writer = author)]
    pub timer_slack_us: u32,
}

/// The settings of the domain `task.spin_before_sleep_ratio`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.spin_ratio_settings", version = 1, default)]
#[settings(domain = "task.spin_before_sleep_ratio", group = none)]
pub struct TaskSpinRatioSettings {
    /// The spinning of a frame worker before sleep, in calibrated wakes.
    #[reflect(range(0.0..=16.0), unit = "none")]
    #[setting(default = 1.0, machine = none,
              origin = "measure: prep-ordonnanceur B, commit 51bdf39: the spinning stays under its cap",
              sources = "platform", writer = author)]
    pub frame: f64,

    /// The spinning of a service worker before sleep, in calibrated wakes: 0 with slower levels.
    #[reflect(range(0.0..=16.0), unit = "none")]
    #[setting(default = derived(service_spin_rule, reads = ["cpu.levels"]),
              origin = "measure: prep-ordonnanceur B, commit 51bdf39: service latency p50 at worst 13.1 us",
              sources = "platform", writer = author)]
    pub service: f64,
}

/// The settings of the domain `task.spin_calibration`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.spin_calibration_settings", version = 1, default)]
#[settings(domain = "task.spin_calibration", group = none)]
pub struct TaskSpinCalibrationSettings {
    /// The round trips of the calibration of a wake.
    #[reflect(range(20..=10000), unit = "count(round_trips)")]
    #[setting(default = 200, machine = none,
              origin = "measure: B4, commit 51bdf39: a stable median",
              sources = "platform", writer = author,
              takes_effect = reload(host, reason = "the calibration runs at start"))]
    pub round_trips: u32,

    /// The ratio p90 over median past which the median no longer tells the cost of a wake.
    #[reflect(range(1.0..=100.0), unit = "none")]
    #[setting(default = 4.0, machine = none,
              origin = "measure: B4, commit 51bdf39",
              sources = "platform", writer = author,
              takes_effect = reload(host, reason = "the calibration runs at start"))]
    pub max_dispersion: f64,

    /// The percentile kept when the calibration is too dispersed.
    #[reflect(range(1..=50), unit = "percent")]
    #[setting(default = 10, machine = none,
              origin = "measure: B4, commit 51bdf39",
              sources = "platform", writer = author,
              takes_effect = reload(host, reason = "the calibration runs at start"))]
    pub fallback_percentile: u32,
}

/// The settings of the domain `task.stack_bytes`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.stack_settings", version = 1, default)]
#[settings(domain = "task.stack_bytes", group = none)]
pub struct TaskStackSettings {
    /// The stack of a frame worker; taken when the thread is made.
    #[reflect(range(65536..=67108864), unit = "bytes")]
    #[setting(default = 2 * MIB, machine = none,
              origin = "to_measure: deepest stack seen on p1-simulation, times four",
              sources = "project", writer = author)]
    pub frame: u64,

    /// The stack of a service worker; taken when the thread is made.
    #[reflect(range(65536..=67108864), unit = "bytes")]
    #[setting(default = MIB, machine = none,
              origin = "to_measure: the same reading, on the tasks of service and of background",
              sources = "project", writer = author)]
    pub service: u64,
}

/// A mebibyte.
const MIB: u64 = 1 << 20;
/// A kibibyte.
const KIB: u64 = 1 << 10;

/// The settings of the domain `task.stack_bytes.dedicated`, one per role.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.dedicated_stack_settings", version = 1, default)]
#[settings(domain = "task.stack_bytes.dedicated", group = none)]
pub struct TaskDedicatedStackSettings {
    /// The stack of the thread of the link; taken when the thread is made.
    #[reflect(range(65536..=67108864), unit = "bytes")]
    #[setting(default = 256 * KIB, machine = none,
              origin = "reasoning: a small stack for the thread of the link",
              sources = "project", writer = author)]
    pub link: u64,
}

/// The settings of the domain `task.dedicated_class`, one per role.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.dedicated_class_settings", version = 1, default)]
#[settings(domain = "task.dedicated_class", group = none)]
pub struct TaskDedicatedClassSettings {
    /// The class of the thread of the link; taken when the thread is made.
    #[setting(default = DedicatedClass::Economy, machine = none,
              origin = "reasoning: one request to the system per role",
              sources = "project", writer = author)]
    pub link: DedicatedClass,

    /// The class of a thread of a peripheral that waits for an answer.
    #[setting(default = DedicatedClass::Prompt, machine = none,
              origin = "reasoning: a device that waits for an answer",
              sources = "project", writer = author)]
    pub peripheral: DedicatedClass,

    /// The class of a thread of a peripheral clock that drives the loop.
    #[setting(default = DedicatedClass::Critical, machine = none,
              origin = "reasoning: its delay delays every image",
              sources = "project", writer = author)]
    pub peripheral_clock: DedicatedClass,
}

/// The settings of the domain `task.graphs`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.graphs_settings", version = 1, default)]
#[settings(domain = "task.graphs", group = none)]
pub struct GraphTableSettings {
    /// The slots of graph made at start; the table then grows by segments of double size.
    #[reflect(range(2..=MOST_GRAPHS), unit = "count(graphs)")]
    #[setting(default = 32, machine = none,
              origin = "reasoning: two graphs per track, a few tracks at start",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the table of the graphs is made at start"))]
    pub initial: u32,

    /// A guard against a loop that would make worlds without end.
    #[reflect(range(2..=MOST_GRAPHS), unit = "count(graphs)")]
    #[setting(default = MOST_GRAPHS, machine = none,
              origin = "reasoning: the ceiling of structure is that of a reference of a task",
              sources = "project, session", writer = author)]
    pub limit: u32,
}

/// The settings of the domain `task.ports`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.ports_settings", version = 1, default)]
#[settings(domain = "task.ports", group = none)]
pub struct TaskPortsSettings {
    /// The places of port of end.
    #[reflect(range(1..=1024), unit = "count(ports)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: the ports come from the components of the engine",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the table of the ports is made at start"))]
    pub max: u32,
}

/// The settings of the domain `task.timer`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.timer_settings", version = 1, default)]
#[settings(domain = "task.timer", group = none)]
pub struct TaskTimerSettings {
    /// The tolerance of a timer that gives none, a part of its period.
    #[reflect(range(0.0..=0.5), unit = "ratio")]
    #[setting(default = 1.0 / 8.0, machine = none,
              origin = "to_measure: the bench of rest",
              sources = "project", writer = author)]
    pub tolerance_fraction: f64,
}

/// The settings of the domain `task.background`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.background_settings", version = 1, default)]
#[settings(domain = "task.background", group = none)]
pub struct TaskBackgroundSettings {
    /// Whether the background jobs give way to the energy of the machine.
    #[setting(default = true, machine = none,
              origin = "reasoning: background work never heats a machine that says so",
              sources = "project, platform, user", writer = author)]
    pub respect_energy: bool,

    /// The thermal state the background jobs give way at.
    #[setting(default = PauseAtThermal::Hot, machine = none,
              origin = "reasoning: at hot the system already bridles; the background gives way first",
              sources = "project, platform", writer = author)]
    pub pause_at_thermal: PauseAtThermal,
}

/// The settings of the domain `task.steal`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.steal_settings", version = 1, default)]
#[settings(domain = "task.steal", group = none)]
pub struct TaskStealSettings {
    /// Whether a thief steals in its domain of cache first: the scheduler's rule (two domains
    /// or more, workers placed), or forced.
    #[setting(default = AutoOnOff::Auto, machine = none,
              origin = "to_measure: bench/ordonnanceur, domains; the rule reads the domains at run time",
              sources = "project, platform", writer = author)]
    pub domain_first: AutoOnOff,
}

/// The settings of the domain `task.perf_hint`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.perf_hint_settings", version = 1, default)]
#[settings(domain = "task.perf_hint", group = none)]
pub struct TaskPerfHintSettings {
    /// The places of the queue of the reports to the owner of the session.
    #[reflect(range(8..=4096), unit = "count(slots)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: half full wakes its owner within a few lots",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the queue is made at start"))]
    pub queue_slots: u32,
}

/// The settings of the domain `task.editor`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.editor_settings", version = 1, default)]
#[settings(domain = "task.editor", group = none)]
pub struct TaskEditorSettings {
    /// The class of the editor's frame workers while a child game plays: read by the editor
    /// host only, at the start and at the end of a child game.
    #[setting(default = EditorClass::Standard, machine = none,
              origin = "reasoning: under the child game's conductor, above the background",
              sources = "project, user", writer = author, only_in = development)]
    pub class_while_playing: EditorClass,
}

/// The settings of the domain `task.throttle`: the speed probe and the measure of the ratio
/// of the levels (§3.25 point 3).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.throttle_settings", version = 1, default)]
#[settings(domain = "task.throttle", group = none, check = throttle_valid)]
pub struct TaskThrottleSettings {
    /// The speed probe: off runs nothing and the fact `cpu.throttled` is absent.
    #[setting(default = AutoOff::Auto, machine = none,
              origin = "reasoning: it runs on a frame worker about to sleep; off runs nothing",
              sources = "project, platform, session", writer = author)]
    pub probe: AutoOff,

    /// The length of the loop of the probe; empty: calibrated at start to last at least
    /// `min_resolution_multiple` steps of the clock, up to the ceiling of the bounds.
    #[reflect(range(256..=1048576), unit = "count(iterations)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: calibrated at start on the clock of the machine, a measure and not a fact",
              sources = "platform", writer = author,
              takes_effect = reload(host, reason = "the loop is calibrated at start"))]
    pub probe_iterations: Option<u32>,

    /// The steps of the clock a run of the loop lasts at least.
    #[reflect(range(10..=10000), unit = "none")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: one step of the clock more or less weighs 1 percent",
              sources = "platform", writer = author,
              takes_effect = reload(host, reason = "the loop is calibrated at start"))]
    pub min_resolution_multiple: u32,

    /// The ratio of the probe to its reference past which it is slow; empty: blocked.
    #[reflect(range(1.1..=100.0), unit = "none")]
    #[setting(default = derived(slowdown_factor_rule, reads = ["task.throttle.level_ratio", "task.throttle.factor_margin"]),
              origin = "to_measure: remeasure of A5 calm, false alarms in six cases",
              sources = "platform", writer = author)]
    pub slowdown_factor: Option<f64>,

    /// The margin of the factor above the ratio of the levels.
    #[reflect(range(0.1..=4.0), unit = "ratio")]
    #[setting(default = DEFAULT_FACTOR_MARGIN, machine = none,
              origin = "to_measure: TM-3, false alarms without bridle",
              sources = "platform", writer = author)]
    pub factor_margin: f64,

    /// The ratio of the fastest level of cores to the slowest; empty: unmeasured, the probe is
    /// blocked.
    #[reflect(range(1.0..=50.0), unit = "none")]
    #[setting(default = derived(level_ratio_setting_rule, reads = ["cpu.levels", "cpu.level_ratio"]),
              origin = "fact: cpu.level_ratio", sources = "platform", writer = author)]
    pub level_ratio: Option<f64>,

    /// The length of the saturated measure of the ratio of the levels; at the next measure.
    #[reflect(range(5..=1000), unit = "ms")]
    #[setting(default = 20, machine = none,
              origin = "to_measure: TM-2, five measures of 20 ms against one of 10 s",
              sources = "platform", writer = author)]
    pub level_calibration_ms: u32,

    /// Past this many times the duration expected, a loop of the measure was interrupted;
    /// strictly above 1.
    #[reflect(range(1.0..=1000000.0), unit = "none")]
    #[setting(default = 2.0, machine = none,
              origin = "to_measure: prep-ordonnanceur, Aprobe",
              sources = "project, platform", writer = author)]
    pub level_interrupt_factor: f64,

    /// The fewest durations a participant keeps for its median to set the duration expected.
    #[reflect(range(1..=1048576), unit = "count(durations)")]
    #[setting(default = 64, machine = none,
              origin = "to_measure: prep-ordonnanceur, Aprobe",
              sources = "project, platform", writer = author)]
    pub level_least_durations: u32,

    /// The third sign: past this many probes in a row above the threshold of return, the
    /// process is bridled; 0 is off.
    #[reflect(range(0..=1000), unit = "count(probes)")]
    #[setting(default = 0, machine = none,
              origin = "to_measure: TM-4, commands 6 and 7 of prep-ordonnanceur",
              sources = "platform", writer = author)]
    pub confined_probes: u32,

    /// The threshold of return, under the factor; empty when the factor is.
    #[reflect(range(1.0..=100.0), unit = "none")]
    #[setting(default = derived(release_factor_setting_rule, reads = ["task.throttle.slowdown_factor"]),
              origin = "reasoning: halfway between 1 and the factor",
              sources = "platform", writer = author)]
    pub release_factor: Option<f64>,

    /// The probes in a row that change the fact.
    #[reflect(range(1..=64), unit = "count(probes)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: three slow probes in a row rarely come from a healthy thread",
              sources = "platform", writer = author)]
    pub confirmations: u32,

    /// Past this age of the last probe, the fact `cpu.throttled` is absent: ten intervals of
    /// rereading.
    #[reflect(range(1000..=3600000), unit = "ms")]
    #[setting(default = derived(probe_age_rule, reads = ["task.topology.reread_interval_ms"]),
              origin = "reasoning: ten intervals of rereading", sources = "platform", writer = author)]
    pub max_probe_age_ms: u32,
}

/// The threshold of return stays under the factor, and an interrupted loop lasts more than
/// the duration expected (§3.25 point 3, REG-6).
fn throttle_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let slowdown = set
        .read(TaskThrottleSettings::SLOWDOWN_FACTOR.field)
        .as_float();
    let release = set
        .read(TaskThrottleSettings::RELEASE_FACTOR.field)
        .as_float();
    if let (Some(slowdown), Some(release)) = (slowdown, release)
        && release >= slowdown
    {
        return Err(CombinationError {
            settings: &[RELEASE_FACTOR, SLOWDOWN_FACTOR],
            reason: "the threshold of return must stay under the factor of the probe",
        });
    }
    let interrupt = set
        .read(TaskThrottleSettings::LEVEL_INTERRUPT_FACTOR.field)
        .as_float();
    if interrupt.is_some_and(|factor| factor <= 1.0) {
        return Err(CombinationError {
            settings: &["task.throttle.level_interrupt_factor"],
            reason: "an interrupted loop lasts strictly more than the duration expected",
        });
    }
    Ok(())
}

/// The settings of the domain `task.panic` (§3.24 point 1).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.panic_settings", version = 1, default)]
#[settings(domain = "task.panic", group = none)]
pub struct TaskPanicSettings {
    /// Whether the stack of a panic is captured, unresolved; at the next panic.
    #[setting(default = true, machine = none,
              origin = "to_measure: prep-panne-systeme, part R",
              sources = "project, session", writer = author)]
    pub capture_backtrace: bool,

    /// What a panic in a system does: suspend it, or stop the engine in order.
    #[setting(default = OnPanic::Suspend, machine = none,
              origin = "reasoning: a faulty system is suspended and the game goes on",
              sources = "project, session", writer = author)]
    pub on_system: OnPanic,
}

/// The settings of the domain `task.topology`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.topology_settings", version = 1, default)]
#[settings(domain = "task.topology", group = none, check = topology_valid)]
pub struct TaskTopologySettings {
    /// The interval of the rereading of the topology and of the speed probe; 0 runs neither.
    #[reflect(range(0..=600000), unit = "ms")]
    #[setting(default = DEFAULT_REREAD_INTERVAL_MS, machine = none,
              origin = "measure: prep-ordonnanceur E, commit 51bdf39: a reread in 2.96 us at p99",
              sources = "platform", writer = author)]
    pub reread_interval_ms: u32,
}

/// The least interval of rereading but 0 (§9: 0, or 500 to 600 000).
const REREAD_INTERVAL_LEAST_MS: u64 = 500;

/// An interval of rereading is 0 or at least `REREAD_INTERVAL_LEAST_MS`.
fn topology_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let interval = set
        .read(TaskTopologySettings::REREAD_INTERVAL_MS.field)
        .as_unsigned();
    if interval.is_some_and(|ms| ms != 0 && ms < REREAD_INTERVAL_LEAST_MS) {
        return Err(CombinationError {
            settings: &[REREAD_INTERVAL],
            reason: "the interval of rereading is 0, or at least 500 ms",
        });
    }
    Ok(())
}

/// The settings of the domain `task.test`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.test_settings", version = 1, default)]
#[settings(domain = "task.test", group = none)]
pub struct TaskTestSettings {
    /// The seed that mixes the order of the nodes ready together; empty: no mixing.
    #[reflect(range(0..=18446744073709551615), unit = "none")]
    #[setting(default = None, machine = none,
              origin = "reasoning: development and tests only",
              sources = "session", writer = author, only_in = development)]
    pub shuffle_seed: Option<u64>,
}

// ----- the whole -------------------------------------------------------------------------

/// Every set of settings `task.*`, the values the facade resolved.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TaskSettingSets {
    /// `task.*`.
    pub task: TaskSettings,
    /// `task.service.*`.
    pub service: TaskServiceSettings,
    /// `task.spin_before_sleep_ratio.*`.
    pub spin_ratio: TaskSpinRatioSettings,
    /// `task.spin_calibration.*`.
    pub spin_calibration: TaskSpinCalibrationSettings,
    /// `task.stack_bytes.*`.
    pub stack: TaskStackSettings,
    /// `task.stack_bytes.dedicated.*`.
    pub dedicated_stack: TaskDedicatedStackSettings,
    /// `task.dedicated_class.*`.
    pub dedicated_class: TaskDedicatedClassSettings,
    /// `task.graphs.*`.
    pub graphs: GraphTableSettings,
    /// `task.ports.*`.
    pub ports: TaskPortsSettings,
    /// `task.timer.*`.
    pub timer: TaskTimerSettings,
    /// `task.background.*`.
    pub background: TaskBackgroundSettings,
    /// `task.steal.*`.
    pub steal: TaskStealSettings,
    /// `task.perf_hint.*`.
    pub perf_hint: TaskPerfHintSettings,
    /// `task.editor.*`.
    pub editor: TaskEditorSettings,
    /// `task.throttle.*`.
    pub throttle: TaskThrottleSettings,
    /// `task.panic.*`.
    pub panic: TaskPanicSettings,
    /// `task.topology.*`.
    pub topology: TaskTopologySettings,
    /// `task.test.*`.
    pub test: TaskTestSettings,
}

/// Declares every set `task.*` in `builder`: the facade calls it with the sets of the
/// foundation.
///
/// # Errors
///
/// What the builder refuses (a name declared twice).
pub fn declare_sets(builder: &mut SettingsBuilder) -> Result<(), SettingsError> {
    for decl in [
        TaskSettings::DECL,
        TaskServiceSettings::DECL,
        TaskSpinRatioSettings::DECL,
        TaskSpinCalibrationSettings::DECL,
        TaskStackSettings::DECL,
        TaskDedicatedStackSettings::DECL,
        TaskDedicatedClassSettings::DECL,
        GraphTableSettings::DECL,
        TaskPortsSettings::DECL,
        TaskTimerSettings::DECL,
        TaskBackgroundSettings::DECL,
        TaskStealSettings::DECL,
        TaskPerfHintSettings::DECL,
        TaskEditorSettings::DECL,
        TaskThrottleSettings::DECL,
        TaskPanicSettings::DECL,
        TaskTopologySettings::DECL,
        TaskTestSettings::DECL,
    ] {
        builder.add_set(TASK_MODULE, decl)?;
    }
    Ok(())
}

/// Milliseconds in nanoseconds.
const MS: u64 = 1_000_000;

/// A count the author set, or the scheduler's rule.
fn count(authored: bool, value: u32) -> Count {
    if authored {
        Count::Set(value)
    } else {
        Count::Auto
    }
}

/// A value the author set, or the scheduler's rule.
fn authored_or<T>(authored: bool, value: T) -> Option<T> {
    authored.then_some(value)
}

/// A size in bytes, within what an address holds.
fn bytes(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

impl TaskSettingSets {
    /// Writes the settings `task.*` into `config` (§9, amendment 5 point 6): a setting whose
    /// default is a rule of the machine reaches the scheduler only when `authored(name)` says
    /// a source other than the declared default gave it — the scheduler resolves the rule
    /// itself, on the topology it reads, otherwise. What is not a setting of this crate
    /// (`memory.arena.initial_bytes`, the fact `clock.resolution_ns`, the period of the image,
    /// `job.max_running`) is left as `config` holds it.
    pub fn apply_to(&self, config: &mut SchedulerConfig, authored: &dyn Fn(&str) -> bool) {
        let task = &self.task;
        config.frame_workers = count(authored("task.frame_workers"), task.frame_workers);
        config.service_workers = count(authored("task.service_workers"), task.service_workers);
        config.max_blocking = count(
            authored("task.service.max_blocking"),
            self.service.max_blocking,
        );
        config.max_participants = count(authored("task.max_participants"), task.max_participants);
        config.attached_participants_max = task.attached_participants_max;
        config.global_queue_slots =
            count(authored("task.global_queue_slots"), task.global_queue_slots);
        config.fixed_task_slots = count(authored("task.fixed_task_slots"), task.fixed_task_slots);
        config.boxed_task_slots = count(authored("task.boxed_task_slots"), task.boxed_task_slots);
        config.pin_workers =
            authored_or(authored("task.pin_workers"), task.pin_workers.placement());
        config.local_queue_slots = task.local_queue_slots;
        config.attached_inbox_slots = task.attached_inbox_slots;
        config.frame_class = task.frame_class.class();
        config.conductor_class = task.conductor_class.class();
        config.service_class =
            authored_or(authored("task.service_class"), task.service_class.class());
        config.dedicated_class = self.dedicated_class.link.class();
        config.peripheral_class = self.dedicated_class.peripheral.class();
        config.peripheral_clock_class = self.dedicated_class.peripheral_clock.class();
        config.realtime_audio_fallback_class = match task.realtime_audio_fallback_class {
            AudioFallback::Critical => ThreadClass::Critical,
            AudioFallback::FixedRealtime => ThreadClass::FixedRealtime,
        };
        config.service_helps_frame = if authored("task.service_helps_frame") {
            match task.service_helps_frame {
                ServiceHelps::Steal => Choice::On,
                ServiceHelps::Never => Choice::Off,
            }
        } else {
            Choice::Auto
        };
        config.tail_fast_only = match task.tail_fast_only {
            AutoOff::Auto => Choice::Auto,
            AutoOff::Off => Choice::Off,
        };
        config.steal_domain_first = self.steal.domain_first.choice();
        config.spin_ratio_frame = self.spin_ratio.frame;
        config.spin_ratio_service = authored_or(
            authored("task.spin_before_sleep_ratio.service"),
            self.spin_ratio.service,
        );
        config.spin_max_fraction = task.spin_before_sleep_max_fraction;
        config.spin_round_trips = self.spin_calibration.round_trips;
        config.spin_max_dispersion = self.spin_calibration.max_dispersion;
        config.spin_fallback_percentile = self.spin_calibration.fallback_percentile;
        config.wake_policy = match task.wake_policy {
            WakeChoice::Chain => WakePolicy::Chain,
            WakeChoice::Burst => WakePolicy::Burst,
        };
        config.wake_burst_ratio = task.wake_burst_ratio;
        config.max_searching_ratio = task.max_searching_ratio;
        config.steal_retries = task.steal_retries;
        config.batch_budget_fraction = task.batch_budget_fraction;
        config.background_step_budget_fraction = task.background_step_budget_fraction;
        config.frame_helps_background = match task.frame_helps_background {
            FrameHelps::Never => FrameHelpsBackground::Never,
            FrameHelps::LoadingOnly => FrameHelpsBackground::LoadingOnly,
            FrameHelps::BetweenRuns => FrameHelpsBackground::BetweenRuns,
        };
        config.counters = task.counters;
        config.overflow_report_interval =
            NanoDuration(u64::from(task.overflow_report_interval_ms) * MS);
        config.stack_bytes_frame = bytes(self.stack.frame);
        config.stack_bytes_service = bytes(self.stack.service);
        config.stack_bytes_dedicated = bytes(self.dedicated_stack.link);
        config.max_dedicated_threads = task.max_dedicated_threads;
        config.perf_hint = task.perf_hint == AutoOff::Auto;
        config.perf_hint_queue_slots = self.perf_hint.queue_slots;
        self.apply_throttle(config, authored);
        self.apply_graphs(config);
        config.lanes.max_lanes = task.max_lanes;
        config.timers.max_timers = task.max_timers;
        config.timers.tolerance_fraction = self.timer.tolerance_fraction;
        config.timers.service_timer_slack_us = self.service.timer_slack_us;
        config.jobs.job_slots = count(authored("task.job_slots"), task.job_slots);
        config.jobs.step_overruns_before_demotion = task.step_overruns_before_demotion;
        config.jobs.respect_energy = self.background.respect_energy;
        config.jobs.pause_at_thermal = self.background.pause_at_thermal.level();
    }

    /// The speed probe and the measure of the ratio of the levels.
    fn apply_throttle(&self, config: &mut SchedulerConfig, authored: &dyn Fn(&str) -> bool) {
        let throttle = &self.throttle;
        let probe = &mut config.throttle;
        probe.probe = throttle.probe == AutoOff::Auto;
        probe.interval = NanoDuration(u64::from(self.topology.reread_interval_ms) * MS);
        if let Some(iterations) = throttle.probe_iterations {
            // An author's length: the calibration takes it as it is.
            probe.least_iterations = iterations;
            probe.most_iterations = iterations;
        }
        probe.min_resolution_multiple = throttle.min_resolution_multiple;
        probe.slowdown_factor = probe_value(authored(SLOWDOWN_FACTOR), throttle.slowdown_factor);
        probe.release_factor = probe_value(authored(RELEASE_FACTOR), throttle.release_factor);
        probe.factor_margin = throttle.factor_margin;
        probe.level_ratio = probe_value(authored(LEVEL_RATIO), throttle.level_ratio);
        probe.level_calibration = NanoDuration(u64::from(throttle.level_calibration_ms) * MS);
        probe.level_interrupt_factor = throttle.level_interrupt_factor;
        probe.level_least_durations = throttle.level_least_durations;
        probe.confirmations = throttle.confirmations;
        probe.max_probe_age = authored_or(
            authored("task.throttle.max_probe_age_ms"),
            NanoDuration(u64::from(throttle.max_probe_age_ms) * MS),
        );
        probe.confined_probes = throttle.confined_probes;
    }

    /// The graphs.
    fn apply_graphs(&self, config: &mut SchedulerConfig) {
        let task = &self.task;
        let graph = &mut config.graph;
        graph.graphs_initial = self.graphs.initial;
        graph.graphs_limit = self.graphs.limit;
        graph.ports_max = self.ports.max;
        graph.inline_plans_max = task.inline_plans_max;
        graph.batches_per_participant = task.batches_per_participant;
        graph.min_blocks_per_batch = task.min_blocks_per_batch;
        graph.chain_exclusive = task.chain_exclusive;
        graph.wake_worth_ratio = task.wake_worth_ratio;
        graph.cost_learning_weight = task.cost_learning_weight;
        graph.cost_sample_period = task.cost_sample_period;
        graph.node_timing = task.node_timing;
        graph.capture_backtrace = self.panic.capture_backtrace;
        graph.panic_on_system = match self.panic.on_system {
            OnPanic::Suspend => PanicPolicy::Suspend,
            OnPanic::Stop => PanicPolicy::Stop,
        };
        graph.shuffle_seed = self.test.shuffle_seed;
    }

    /// The class of the frame workers of `host` (§3.24 point 4): in the editor host, while a
    /// child game plays, `task.editor.class_while_playing`, under the child's conductor;
    /// `task.frame_class` everywhere else. The editor host passes it to the scheduler at the
    /// start and at the end of a child game (`SchedulerConfig::frame_class`, then `apply`);
    /// no other host reads the setting.
    pub fn frame_class_of(&self, host: HostKind, child_playing: bool) -> ThreadClass {
        if host == HostKind::Editor && child_playing {
            self.editor.class_while_playing.class()
        } else {
            self.task.frame_class.class()
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_settings::{CpuLevel, FactSet, FactValue};

    use super::*;

    fn level(name: &str, available: u32, max: u32) -> CpuLevel {
        CpuLevel {
            name: match t3dd_base::NameKey::new(name) {
                Ok(key) => key,
                Err(error) => panic!("{name}: {error:?}"),
            },
            available,
            max,
            l1d_bytes: 0,
            l2_bytes: 0,
            cores_per_l2: 0,
        }
    }

    fn facts(levels: Vec<CpuLevel>, os: &str) -> FactSet {
        FactSet::new()
            .with(LEVELS, FactValue::Levels(levels.into_boxed_slice()))
            .with(OS, FactValue::Text(os.into()))
    }

    const READS: &[&str] = &[
        LEVELS,
        ALLOWED_UNITS,
        QUOTA,
        OCCUPIED_UNITS,
        OS,
        LEVEL_RATIO_FACT,
    ];

    #[test]
    fn worker_rules_follow_plan_workers() {
        let facts = facts(
            vec![level("performance", 8, 8), level("efficiency", 4, 4)],
            "macos",
        );
        let view = FactView::of_facts(&facts, READS);
        let plan = plan_of_facts(&view);
        assert_eq!(
            frame_workers_rule(&view),
            SettingValue::Unsigned(u64::from(plan.frame))
        );
        assert_eq!(
            service_workers_rule(&view),
            SettingValue::Unsigned(u64::from(plan.service))
        );
        assert_eq!(participants_max_rule(&view), SettingValue::Unsigned(12));
        assert!(plan.frame >= 1);
    }

    #[test]
    fn a_quota_of_absurd_levels_does_not_overflow() {
        // Facts given by hand, out of any machine: the units are summed without overflow.
        let absurd = facts(
            vec![
                level("p", u32::MAX, u32::MAX),
                level("e", u32::MAX, u32::MAX),
            ],
            "linux",
        )
        .with(QUOTA, FactValue::Float(0.5));
        let view = FactView::of_facts(&absurd, READS);
        // No machine has them: the rules fall back to the least machine, without a panic.
        drop(topology_of_facts(&view));
        assert!(matches!(
            frame_workers_rule(&view),
            SettingValue::Unsigned(workers) if workers >= 1
        ));
    }

    #[test]
    fn a_machine_that_tells_nothing_is_the_least_machine() {
        let empty = FactSet::new();
        let view = FactView::of_facts(&empty, READS);
        assert_eq!(frame_workers_rule(&view), SettingValue::Unsigned(1));
        assert_eq!(
            global_queue_rule(&view),
            SettingValue::Unsigned(u64::from(GLOBAL_SLOTS_MIN))
        );
        assert_eq!(level_ratio_setting_rule(&view), SettingValue::Empty);
    }

    #[test]
    fn service_class_follows_system_and_levels() {
        assert_eq!(service_class_rule(SystemKind::MacOs, 2), ThreadClass::Idle);
        assert_eq!(
            service_class_rule(SystemKind::Linux, 2),
            ThreadClass::Economy
        );
        assert_eq!(
            service_class_rule(SystemKind::MacOs, 1),
            ThreadClass::Standard
        );
        let hybrid = facts(vec![level("p", 4, 4), level("e", 4, 4)], "windows");
        assert_eq!(
            service_class_setting_rule(&FactView::of_facts(&hybrid, READS)),
            ServiceClass::Economy.to_value()
        );
    }

    #[test]
    fn level_ratio_rule_reads_the_measure_on_levels_without_capacity() {
        let one = facts(vec![level("all", 8, 8)], "linux");
        assert_eq!(
            level_ratio_setting_rule(&FactView::of_facts(&one, READS)),
            SettingValue::Float(1.0)
        );
        let two = facts(vec![level("p", 4, 4), level("e", 4, 4)], "macos")
            .with(LEVEL_RATIO_FACT, FactValue::Float(1.36));
        assert_eq!(
            level_ratio_setting_rule(&FactView::of_facts(&two, READS)),
            SettingValue::Float(1.36)
        );
        let unmeasured = facts(vec![level("p", 4, 4), level("e", 4, 4)], "macos");
        assert_eq!(
            level_ratio_setting_rule(&FactView::of_facts(&unmeasured, READS)),
            SettingValue::Empty
        );
    }

    /// The plan written out for the least machine gives the numbers the rule gives on one
    /// level of one unit.
    #[test]
    fn the_least_plan_is_the_rule_on_one_unit() {
        let Some(one) = least_machine() else {
            panic!("the least machine is described");
        };
        let rule = plan_workers(&one, 0, &WorkerRules::default());
        let least = least_plan();
        assert_eq!(
            (
                least.frame,
                least.service,
                least.blocking,
                least.oversubscribed,
                least.units,
                least.fast_units
            ),
            (
                rule.frame,
                rule.service,
                rule.blocking,
                rule.oversubscribed,
                rule.units,
                rule.fast_units
            )
        );
    }
}
