//! The settings `task.*` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/010-ordonnanceur-surface-de-commande.md` §9, « Réglages », and `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
//! point 3, 7 point 1, 16 point 5, 21 point 15, 24 point 14): declared by the derivation of
//! `t3dd_settings`, one set per domain of names (`task`, `task.throttle`, `task.service`…),
//! since a name of setting is the domain of its set followed by the name of its field.
//!
//! A setting whose right value depends on the machine has a derived default, a pure rule of
//! the facts it declares, written here once: the rules of the numbers of workers are those of
//! `t3dd_topology` (`plan_workers`, `placement_rule`, `level_ratio_rule`…), fed with a
//! topology made of the facts. The scheduler resolves the same rules on the topology it reads
//! itself (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6): the facade passes it an author's value, never the value of a
//! rule, through `TaskSettingSets::apply_to`.

use core::ops::RangeInclusive;

use t3dd_base::noise::{NOISE_IQRS, NoiseRule, ONE_STEP_FACTOR};
use t3dd_base::{GIB, HostKind, KIB, MIB, NS_PER_US, NanoDuration};
use t3dd_command::settings::bounds::JOB_WAIT_MAX_MS_MOST;
use t3dd_reflect::Reflect;
// The facts the rules read, by the names of the catalogue of the facts.
use t3dd_settings::fact_names::{
    CPU_ALLOWED_UNITS, CPU_LEVEL_RATIO, CPU_LEVELS, CPU_OCCUPIED_UNITS, CPU_QUOTA, HOST_KIND, OS,
};
use t3dd_settings::{
    CombinationError, CpuLevel, FactView, FieldIndex, SettingSetDecl, SettingSetValue, SettingType,
    SettingValue, Settings, SettingsBuilder, SettingsError,
};
use t3dd_topology::{
    CpuTopology, LevelDescription, LevelLabel, Placement, SystemKind, ThermalLevel, ThreadClass,
    TopologyDescription, UnitDescription, UnitSet, WorkerPlan, WorkerRules, level_ratio_rule,
    placement_rule, plan_workers, release_factor_rule, throttle_factor_rule,
};

use crate::graph::{GraphConfig, MOST_GRAPHS, PanicPolicy};
use crate::job::JobConfig;
use crate::lane::LaneConfig;
use crate::participant::{
    Choice, Count, FrameHelpsBackground, ProbeValue, ReserveRule, SchedulerConfig, ThrottleConfig,
    WakePolicy, probe_age_rule_ms,
};
use crate::preparation::{GuardConfig, InPlayMode, PreparationConfig};
use crate::sleep::{
    SPIN_CLOCK_READ_EVERY, SPIN_CLOCK_READ_EVERY_DEFAULT, SPIN_CLOCK_READ_EVERY_LEAST,
    SPIN_CLOCK_READ_EVERY_MOST,
};
use crate::timer::TimerConfig;

/// The module that declares the settings `task.*`: the foundation's domain `task`.
pub const TASK_MODULE: t3dd_base::ModuleName = t3dd_base::ModuleName("task");

// ----- the facts the rules read ------------------------------------------------------------

/// The machine the levels `levels` of `cpu.levels` describe: each level with the units the
/// process may use on it, on the cores that hold them (`CpuLevel::cores_in_use`; one thread per
/// core where the level does not say), and no capacity (the fact does not carry it); the line and
/// the page as given. The one reading of these levels, for the rules of the settings and for the
/// scheduler a person starts on them. `None` when they have more units than a machine numbers.
pub fn machine_of_levels(
    levels: &[CpuLevel],
    line_bytes: u32,
    page_bytes: u32,
) -> Option<TopologyDescription> {
    // The units are listed one by one: a mask may leave a core with fewer units than the others.
    let mut units: Vec<UnitDescription> = Vec::new();
    let mut allowed = UnitSet::new();
    let mut first_core = 0_u32;
    let mut described = Vec::with_capacity(levels.len());
    for (rank, level) in levels.iter().enumerate() {
        let rank = u8::try_from(rank).ok()?;
        let open = level.units_in_use();
        let cores = level.cores_in_use();
        // A level closed to the process stays a level of the machine: one unit stands for it,
        // never allowed.
        let spread = cores.max(1);
        for unit in 0..open.max(1) {
            let os_id = u16::try_from(units.len()).ok()?;
            units.push(UnitDescription {
                os_id,
                level: rank,
                core: first_core.saturating_add(unit % spread),
                memory_node: 0,
            });
            if unit < open {
                allowed.insert(os_id);
            }
        }
        first_core = first_core.saturating_add(spread);
        let threads = level.threads_per_core.max(1);
        described.push(LevelDescription {
            label: LevelLabel::from_system_name(level.name.as_str()),
            capacity: None,
            cores: t3dd_base::saturated_u16_of_u32(cores),
            cores_max: t3dd_base::saturated_u16_of_u32(level.max.div_ceil(threads).max(cores)),
            threads_per_core: t3dd_base::saturated_u8_of_u32(threads),
            cores_per_l2: t3dd_base::saturated_u16_of_u32(level.cores_per_l2),
            l1d_bytes: t3dd_base::saturated_u32_of(level.l1d_bytes),
            l2_bytes: level.l2_bytes,
        });
    }
    let mut description = TopologyDescription::of_levels(described, line_bytes, page_bytes);
    description.units = units;
    description.allowed = Some(allowed);
    description.hardware_threads_told = levels.iter().all(|level| level.threads_per_core > 0);
    Some(description)
}

/// The topology the facts describe: its levels (`machine_of_levels`), the count of units allowed
/// and the share of processor time. `None` when the facts give no level the process may use.
fn topology_of_facts(view: &FactView<'_>) -> Option<CpuTopology> {
    let levels = view.levels(CPU_LEVELS);
    // The line and the page are not read by the rules: zero says « not given ».
    let mut description = machine_of_levels(levels, 0, 0)?;
    description.units_bound = view
        .unsigned(CPU_ALLOWED_UNITS)
        .and_then(|units| u32::try_from(units).ok());
    description.quota = view
        .float(CPU_QUOTA)
        .filter(|share| *share > 0.0 && *share < 1.0)
        .map(|share| {
            // Summed without overflow, whatever a fact given by hand says.
            let units = levels.iter().fold(0_u32, |units, level| {
                units.saturating_add(level.units_in_use())
            });
            super::quota_of(f64::from(units) * share)
        });
    CpuTopology::from_description(&description).ok()
}

/// The values of the rule of §3.3 (`task.rule.*`) that `value` gives by the name of each
/// setting, each its declared default where `value` gives none: the one reading of the five,
/// from a view (`rules_of`) or from a registry (`rules_in`).
fn rules_by<'a>(value: impl Fn(&str) -> Option<&'a SettingValue>) -> WorkerRules {
    type R = TaskRuleSettings;
    let named =
        |setting: t3dd_settings::SettingRef| setting.decl().and_then(|decl| value(decl.name));
    let real = |setting, default| {
        named(setting)
            .and_then(SettingValue::as_float)
            .unwrap_or(default)
    };
    WorkerRules {
        frame_min_share: real(R::FRAME_MIN_SHARE, R::FRAME_MIN_SHARE_DEFAULT),
        service_min_share: real(R::SERVICE_MIN_SHARE, R::SERVICE_MIN_SHARE_DEFAULT),
        fast_level_min_capacity: real(
            R::FAST_LEVEL_MIN_CAPACITY,
            R::FAST_LEVEL_MIN_CAPACITY_DEFAULT,
        ),
        blocking_share: real(R::BLOCKING_SHARE, R::BLOCKING_SHARE_DEFAULT),
        count_hardware_threads: named(R::COUNT_HARDWARE_THREADS)
            .and_then(SettingValue::as_bool)
            .unwrap_or(R::COUNT_HARDWARE_THREADS_DEFAULT),
    }
}

/// The values of the rule of §3.3 the view gives (`task.rule.*`), each its declared default
/// when the view does not give it.
fn rules_of(view: &FactView<'_>) -> WorkerRules {
    rules_by(move |name| view.setting(name))
}

/// The values of the rule of §3.3 the registry `registry` resolved (`task.rule.*`), each its
/// declared default where the registry has none: what `task.topology.simulate` plays without
/// a scheduler published.
pub(crate) fn rules_in(registry: &t3dd_settings::SettingsRegistry) -> WorkerRules {
    rules_by(move |name| {
        let t3dd_settings::Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
            return None;
        };
        registry.effective(key, t3dd_settings::Address::Common)
    })
}

/// What the rule of §3.3 gives on the facts, with the values of the rule the view gives; on
/// a machine that tells nothing, the least machine: one level of one unit.
fn plan_of_facts(view: &FactView<'_>) -> WorkerPlan {
    let occupying = view
        .unsigned(CPU_OCCUPIED_UNITS)
        .and_then(|units| u32::try_from(units).ok())
        .unwrap_or(0);
    let topology = topology_of_facts(view).or_else(least_machine);
    match topology {
        Some(topology) => plan_workers(&topology, occupying, &rules_of(view)),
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

/// Fixed (structure): the cores of the least machine, as `LevelDescription::cores` takes
/// them: one, the fewest a machine has.
const LEAST_MACHINE_CORES: u16 = 1;

/// Fixed (structure): the units of the least machine: its cores, of one thread each.
const LEAST_MACHINE_UNITS: u32 = LEAST_MACHINE_CORES as u32;

/// Fixed (structure): the workers of each family, and the blocking tasks at once, that the
/// rule of §3.3 gives on the least machine: one of each, the frame worker and the service
/// worker sharing the unit.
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
        .levels(CPU_LEVELS)
        .iter()
        .filter(|level| level.units_in_use() > 0)
        .count();
    t3dd_base::saturated_u32(used)
}

/// The participants the process may ever have: the most units of every level.
fn participants_possible(view: &FactView<'_>) -> u32 {
    view.levels(CPU_LEVELS)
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

/// `task.frame_workers`: `f` of §3.3, within the range of the setting and beside the service
/// workers retained, written or of the rule.
fn frame_workers_rule(view: &FactView<'_>) -> SettingValue {
    let plan = plan_of_facts(view);
    let service = service_retained(view, || &plan);
    SettingValue::Unsigned(u64::from(frame_workers_within(plan.frame, service)))
}

/// The service workers retained: the count the view gives, written or derived, or else the
/// rule on the plan `plan` gives, asked only then.
fn service_retained<'p>(view: &FactView<'_>, plan: impl FnOnce() -> &'p WorkerPlan) -> u32 {
    view.setting_u32(TaskSettings::SERVICE_WORKERS_NAME)
        .unwrap_or_else(|| service_workers_within(plan().service))
}

/// The frame workers the rule of §3.3 gives, `frame`, within the range of `task.frame_workers`
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 19 (c)), and within the most places of participant less `service`, the
/// service workers retained — the author's or the rule's (`service_workers_within`): past the
/// most places, the frame family yields and the service keeps its count, so that the frame
/// workers derived always hold beside the service within the places, and a service count
/// written alone is taken; while the two hold within the places, nothing is taken (point
/// 22 (g)). A service written with a `task.max_participants` or a `task.frame_workers` written
/// in disagreement is refused, as two values written in disagreement are.
/// The service does not yield to frame workers written (each rule would read the other, a
/// cycle): frame workers written past the most places less the service retained are refused,
/// the three keys named (`workers_valid`). What the registry shows and what the scheduler
/// resolves, by this one function.
pub(crate) fn frame_workers_within(frame: u32, service: u32) -> u32 {
    let range = TaskSettings::FRAME_WORKERS_RANGE;
    let beside = TaskSettings::MAX_PARTICIPANTS_RANGE
        .end()
        .saturating_sub(service);
    frame.clamp(
        *range.start(),
        (*range.end()).min(beside).max(*range.start()),
    )
}

/// `task.service_workers`: `s` of §3.3.
fn service_workers_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(service_workers_within(
        plan_of_facts(view).service,
    )))
}

/// The service workers the rule of §3.3 gives, `service`, within the range of
/// `task.service_workers`: the registry and the scheduler read it here (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
/// point 22 (a)).
pub(crate) fn service_workers_within(service: u32) -> u32 {
    let range = TaskSettings::SERVICE_WORKERS_RANGE;
    service.clamp(*range.start(), *range.end())
}

/// The blocking tasks the rule of §3.3 gives, `blocking`, within the range of
/// `task.service.max_blocking`: the registry and the scheduler read it here (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
/// point 22 (a)).
pub(crate) fn blocking_within(blocking: u32) -> u32 {
    let range = TaskServiceSettings::MAX_BLOCKING_RANGE;
    blocking.clamp(*range.start(), *range.end())
}

/// `task.service.max_blocking`: max(1, ⌊s × `task.rule.blocking_share`⌋), the floor of the
/// rule kept by `plan_workers` itself.
fn blocking_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(blocking_within(plan_of_facts(view).blocking)))
}

/// `task.max_participants`: the participants possible, the sum of the most units of the
/// levels, and at least one more than the frame workers resolved — the author's or the
/// rule's —, the range of `task.frame_workers` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 19 (d)), and the workers of
/// the two families (point 22 (g)). The plan of the workers, which allocates, is made once at
/// most, and only for a count the view does not give.
fn participants_max_rule(view: &FactView<'_>) -> SettingValue {
    let plan = core::cell::OnceCell::new();
    let plan = || plan.get_or_init(|| plan_of_facts(view));
    let service = service_retained(view, plan);
    let frame = view
        .setting_u32(TaskSettings::FRAME_WORKERS_NAME)
        .unwrap_or_else(|| frame_workers_within(plan().frame, service));
    SettingValue::Unsigned(u64::from(participants_within(
        participants_possible(view),
        frame,
        service,
    )))
}

/// The participants the rule of `task.max_participants` gives for `units` units possible,
/// `frame` frame workers and `service` service workers resolved: the largest of the units,
/// of one more than the frame workers (`frame_workers_valid`) and of the workers of the two
/// families (`workers_valid`), within the range of the setting: a value derived is never
/// refused by either. The registry and the scheduler read it here.
pub(crate) fn participants_within(units: u32, frame: u32, service: u32) -> u32 {
    let range = TaskSettings::MAX_PARTICIPANTS_RANGE;
    units
        .max(frame.saturating_add(1))
        .max(frame.saturating_add(service))
        .clamp(*range.start(), *range.end())
}

/// The rule of a reserve the view gives, its settings named `per_participant` and `least`,
/// each its declared default (`default`) when the view does not give it.
fn reserve_of(
    view: &FactView<'_>,
    per_participant: &str,
    least: &str,
    default: ReserveRule,
) -> ReserveRule {
    ReserveRule {
        per_participant: view.setting_u32_or(per_participant, default.per_participant),
        least: view.setting_u32_or(least, default.least),
    }
}

/// Fixed (structure): the places of participant kept for the thread of the timekeeper, out of
/// the count of `task.attached_participants_max` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): one thread, one place.
pub(crate) const TIMEKEEPER_PLACES: u32 = 1;

/// Fixed (structure): the places of participant kept for the conductor's thread, out of the
/// count of `task.attached_participants_max`, so that a conductor without a worker of a family
/// always finds one to play what has no worker (`002-boucle-d-image` A34): one conductor per
/// scheduler, one place.
pub(crate) const CONDUCTOR_PLAYER_PLACES: u32 = 1;

/// The places of participant kept out of the count of `task.attached_participants_max`: the
/// conductor's player, then the timekeeper.
pub const KEPT_PLACES: u32 = CONDUCTOR_PLAYER_PLACES + TIMEKEEPER_PLACES;

/// The participants the reserves count: `task.max_participants` resolved,
/// `task.attached_participants_max` and the places kept (the conductor's player, the
/// timekeeper), the count of the scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 20 (b)). The registry and the
/// scheduler read it here.
pub(crate) fn reserve_participants(max_participants: u32, attached: u32) -> u32 {
    max_participants
        .saturating_add(attached)
        .saturating_add(KEPT_PLACES)
}

/// The participants the reserves count, as the view gives them: `task.max_participants` and
/// `task.attached_participants_max` resolved. Where the view has no setting (a view of facts
/// alone, in a test), the fewest participants and the default of the attached threads: the
/// registry always gives both.
fn reserved_of(view: &FactView<'_>) -> u32 {
    reserve_participants(
        view.setting_u32_or(
            TaskSettings::MAX_PARTICIPANTS_NAME,
            *TaskSettings::MAX_PARTICIPANTS_RANGE.start(),
        ),
        view.setting_u32_or(
            TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME,
            TaskSettings::ATTACHED_PARTICIPANTS_MAX_DEFAULT,
        ),
    )
}

/// The places a reserve of `rule` holds: its places per participant the reserves count
/// (`reserved_of`), at least its least, within `range`, the range of the setting it stands
/// for.
fn per_participant(
    view: &FactView<'_>,
    rule: ReserveRule,
    range: RangeInclusive<u32>,
) -> SettingValue {
    SettingValue::Unsigned(u64::from(rule.places_within(reserved_of(view), range)))
}

/// The rule of `task.global_queue_slots` and of `task.boxed_task_slots`
/// (`task.global_queue_slots.*`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 3).
fn global_rule_of(view: &FactView<'_>) -> ReserveRule {
    reserve_of(
        view,
        TaskGlobalQueueSlotsSettings::PER_PARTICIPANT_NAME,
        TaskGlobalQueueSlotsSettings::LEAST_NAME,
        TaskGlobalQueueSlotsSettings::default().rule(),
    )
}

/// `task.global_queue_slots`.
fn global_queue_rule(view: &FactView<'_>) -> SettingValue {
    per_participant(
        view,
        global_rule_of(view),
        TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE,
    )
}

/// `task.boxed_task_slots`: the rule of the global queues, within its own range.
fn boxed_slots_rule(view: &FactView<'_>) -> SettingValue {
    per_participant(
        view,
        global_rule_of(view),
        TaskSettings::BOXED_TASK_SLOTS_RANGE,
    )
}

/// `task.fixed_task_slots`.
fn fixed_slots_rule(view: &FactView<'_>) -> SettingValue {
    let rule = reserve_of(
        view,
        TaskFixedTaskSlotsSettings::PER_PARTICIPANT_NAME,
        TaskFixedTaskSlotsSettings::LEAST_NAME,
        TaskFixedTaskSlotsSettings::default().rule(),
    );
    per_participant(view, rule, TaskSettings::FIXED_TASK_SLOTS_RANGE)
}

/// `task.job_slots` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 15).
fn job_slots_rule(view: &FactView<'_>) -> SettingValue {
    let rule = reserve_of(
        view,
        TaskJobSlotsSettings::PER_PARTICIPANT_NAME,
        TaskJobSlotsSettings::LEAST_NAME,
        TaskJobSlotsSettings::default().rule(),
    );
    per_participant(view, rule, TaskSettings::JOB_SLOTS_RANGE)
}

/// The class of the service family of a host that plays images, on `system` with `levels`
/// levels in use: `service_class_of_host` for such a host.
pub fn service_class_rule(system: SystemKind, levels: u32) -> ThreadClass {
    service_class_of_host(system, levels, true)
}

/// The class of the service family on `system` with `levels` levels in use, for a host that
/// plays images or not (`plays_images`; TM-1): `prompt`, the normal priority, under Windows, on
/// any number of levels (`awaited_class`): a person waits for the stop, which waits for the task
/// of service that runs, and a thread kept off the cores there keeps the locks of the process it
/// holds. Elsewhere `standard` on one level; with slower levels, `economy` for a host that plays no
/// image, on every system — nothing then bounds the wait of a task of service, and no speed of
/// image is to keep —; for a host that plays images, `idle` under macOS, where the measure read it,
/// `economy` elsewhere (designed, not measured). The class posed is this one lifted to
/// `service_class_floor_of_system`
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`):
/// at least `economy` under the systems of Apple until the floor is lowered.
pub fn service_class_of_host(system: SystemKind, levels: u32, plays_images: bool) -> ThreadClass {
    let elsewhere = if levels <= 1 {
        DedicatedClass::Standard
    } else if plays_images && system == SystemKind::MacOs {
        DedicatedClass::Idle
    } else {
        DedicatedClass::Economy
    };
    awaited_class(system, elsewhere).class()
}

/// The lowest class of the service family on `system` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`):
/// `economy` under the systems of Apple, for every kind of host — their lowest class, the
/// quality of service `background`, stays mostly on the efficiency cores, where the workers of
/// service waited at least 600 s (the bound of the test) for a core on a loaded machine, and the
/// tasks of the band `Service` wait for these workers alone —; `idle`, no floor, elsewhere:
/// the schedulers of Linux and Android give a thread of the lowest class its share of the cores,
/// and under Windows the rule of the class gives `prompt`, a lower one being a choice written.
pub(crate) fn service_class_floor_of_system(system: SystemKind) -> ThreadClass {
    if matches!(system, SystemKind::MacOs | SystemKind::AppleMobile) {
        ThreadClass::Economy
    } else {
        ThreadClass::Idle
    }
}

/// The class the service family takes: `class`, lifted to `floor` when it is below it.
pub(crate) fn lifted_to_floor(class: ThreadClass, floor: ThreadClass) -> ThreadClass {
    if class.priority() < floor.priority() {
        floor
    } else {
        class
    }
}

/// Whether a waited worker at `waited` gains something beside workers of service at `service`: it
/// is above them, or they are at `prompt`, the highest class under the threads of the image —
/// no class the setting admits under the images is above it, and the worker, whatever its class,
/// still starts the work a person waits for while a long work holds the workers of service.
pub(crate) fn waited_worker_gains(waited: ThreadClass, service: ThreadClass) -> bool {
    waited.priority() > service.priority() || service == ThreadClass::Prompt
}

/// The class, on `system`, of a role whose threads a person waits for, `elsewhere` on the systems
/// that share the cores by weight or by class. Under Windows `prompt`, the normal priority: the
/// system there gives the cores to the highest priority that is ready, so that a thread below the
/// normal one gets nothing while other programs fill the cores, but the rare boosts against
/// starvation; at the normal one it takes its turn among them, still under the threads of the
/// image (`critical`).
fn awaited_class(system: SystemKind, elsewhere: DedicatedClass) -> DedicatedClass {
    if system == SystemKind::Windows {
        DedicatedClass::Prompt
    } else {
        elsewhere
    }
}

/// The class of the waited workers on `system`.
fn waited_class_of_system(system: SystemKind) -> DedicatedClass {
    awaited_class(system, DedicatedClass::Standard)
}

/// The class of the thread of the timekeeper on `system`.
fn timekeeper_class_of_system(system: SystemKind) -> DedicatedClass {
    awaited_class(system, DedicatedClass::Standard)
}

/// The class of the thread of the link on `system`: it carries the requests of a person or of
/// an agent.
fn link_class_of_system(system: SystemKind) -> DedicatedClass {
    awaited_class(system, DedicatedClass::Economy)
}

/// `task.waited_class`, on the facts.
fn waited_class_setting_rule(view: &FactView<'_>) -> SettingValue {
    waited_class_of_system(system_of(view)).to_value()
}

/// `task.timekeeper_class`, on the facts.
fn timekeeper_class_setting_rule(view: &FactView<'_>) -> SettingValue {
    timekeeper_class_of_system(system_of(view)).to_value()
}

/// `task.dedicated_class.link`, on the facts.
fn link_class_setting_rule(view: &FactView<'_>) -> SettingValue {
    link_class_of_system(system_of(view)).to_value()
}

/// Whether a host of `kind` plays images: every kind but `tool` and `server`; a kind unknown
/// reads as a host that plays images.
pub(crate) fn host_plays_images(kind: Option<HostKind>) -> bool {
    !matches!(kind, Some(HostKind::Tool | HostKind::Server))
}

/// Whether the host the facts describe plays images (`host_plays_images`); a fact absent or
/// unreadable is a kind unknown.
fn plays_images(view: &FactView<'_>) -> bool {
    host_plays_images(
        view.text(HOST_KIND)
            .and_then(|kind| HostKind::parse(kind).ok()),
    )
}

/// `task.service_class`, on the facts.
fn service_class_setting_rule(view: &FactView<'_>) -> SettingValue {
    ServiceClass::of(service_class_of_host(
        system_of(view),
        levels_in_use(view),
        plays_images(view),
    ))
    .to_value()
}

/// `task.service_class_floor`, on the facts.
fn service_class_floor_setting_rule(view: &FactView<'_>) -> SettingValue {
    ServiceClass::of(service_class_floor_of_system(system_of(view))).to_value()
}

/// Whether the service family steals in the bands of a frame on `topology`: its cores are
/// fast — one level, or levels of known capacity all at least `fast_level_min_capacity` of
/// the fastest (`task.rule.fast_level_min_capacity`). One rule for the setting and for the
/// scheduler.
pub(crate) fn service_helps_on(topology: &CpuTopology, fast_level_min_capacity: f64) -> bool {
    topology.levels_in_use() <= 1
        || topology
            .levels()
            .iter()
            .filter(|level| level.cores_permitted > 0)
            .all(|level| {
                level
                    .capacity
                    .is_some_and(|capacity| f64::from(capacity) >= fast_level_min_capacity)
            })
}

/// `task.service_helps_frame`: `steal` where the cores of the service are fast; the facts
/// carry no capacity yet, so several levels give `never`.
fn service_helps_rule(view: &FactView<'_>) -> SettingValue {
    let least = rules_of(view).fast_level_min_capacity;
    let helps = topology_of_facts(view).map_or(levels_in_use(view) <= 1, |topology| {
        service_helps_on(&topology, least)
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
    placement.to_value()
}

/// The spinning of a service worker before sleep with `levels` levels in use, in calibrated
/// wakes: 0 with slower levels (one sleeps at once there), 1 otherwise (§3.25 point 4). One
/// rule for the setting and for the scheduler.
pub(crate) fn service_spin_ratio(levels: u32) -> f64 {
    if levels > 1 { 0.0 } else { 1.0 }
}

/// `task.spin_before_sleep_ratio.service`.
fn service_spin_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Float(service_spin_ratio(levels_in_use(view)))
}

/// An optional real as a value: empty for none.
fn optional_float(value: Option<f64>) -> SettingValue {
    value.map_or(SettingValue::Empty, SettingValue::Float)
}

/// `task.throttle.level_ratio`: the ratio of capacity, 1 on one level, the fact
/// `cpu.level_ratio` on levels without capacity; empty when that fact is absent (§3.25
/// point 3: no number replaces the measure).
fn level_ratio_setting_rule(view: &FactView<'_>) -> SettingValue {
    let measured = view.float(CPU_LEVEL_RATIO);
    optional_float(
        topology_of_facts(view).and_then(|topology| level_ratio_rule(&topology, measured)),
    )
}

/// `task.throttle.slowdown_factor`: the ratio of the levels times one plus the margin; empty
/// when the ratio is.
fn slowdown_factor_rule(view: &FactView<'_>) -> SettingValue {
    let ratio = view.setting_float(TaskThrottleSettings::LEVEL_RATIO_NAME);
    // The declared default where the view does not give it (a test of a rule on facts alone).
    let margin = view
        .setting_float(TaskThrottleSettings::FACTOR_MARGIN_NAME)
        .unwrap_or(TaskThrottleSettings::FACTOR_MARGIN_DEFAULT);
    optional_float(throttle_factor_rule(ratio, margin))
}

/// `task.throttle.release_factor`: halfway between 1 and the factor; empty when it is.
fn release_factor_setting_rule(view: &FactView<'_>) -> SettingValue {
    let factor = view.setting_float(TaskThrottleSettings::SLOWDOWN_FACTOR_NAME);
    optional_float(release_factor_rule(factor))
}

/// `task.throttle.max_probe_age_ms`: `task.throttle.max_probe_age_intervals` intervals of
/// rereading, within the bounds of the setting — what the scheduler applies
/// (`ThrottleConfig::probe_age_limit`).
fn probe_age_rule(view: &FactView<'_>) -> SettingValue {
    let interval = view.setting_u32_or(
        TaskTopologySettings::REREAD_INTERVAL_MS_NAME,
        TaskTopologySettings::REREAD_INTERVAL_MS_DEFAULT,
    );
    let intervals = view.setting_u32_or(
        TaskThrottleSettings::MAX_PROBE_AGE_INTERVALS_NAME,
        TaskThrottleSettings::MAX_PROBE_AGE_INTERVALS_DEFAULT,
    );
    SettingValue::Unsigned(probe_age_rule_ms(u64::from(interval), intervals))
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

/// A class of the service family: the choices of `task.service_class` and of its floor
/// `task.service_class_floor`.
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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.dedicated_class_choice")]
pub enum DedicatedClass {
    /// The interactive class.
    Critical,
    /// Prompt.
    Prompt,
    /// The default class.
    #[default]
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

impl AutoOff {
    /// The choice of the scheduler it gives: the configuration and its check read it here.
    pub(crate) fn choice(self) -> Choice {
        match self {
            Self::Auto => Choice::Auto,
            Self::Off => Choice::Off,
        }
    }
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

impl AudioFallback {
    /// The class of the choice: the configuration and its check read it here.
    pub(crate) fn class(self) -> ThreadClass {
        match self {
            Self::Critical => ThreadClass::Critical,
            Self::FixedRealtime => ThreadClass::FixedRealtime,
        }
    }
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
#[settings(domain = "task", group = none, check = task_valid, outweighs = task_outweighs)]
pub struct TaskSettings {
    /// The workers of the frame family; 0: the calling thread alone.
    #[reflect(range(0..=4095), unit = "count(workers)")]
    #[setting(default = derived(frame_workers_rule, reads = [CPU_LEVELS, CPU_ALLOWED_UNITS, CPU_QUOTA, CPU_OCCUPIED_UNITS, "task.rule.*", TaskSettings::SERVICE_WORKERS_NAME]),
              origin = "fact: cpu.levels", sources = "project, platform, user, session", writer = author)]
    pub frame_workers: u32,

    /// The workers of the service family; 0: the service runs on the caller between two images.
    #[reflect(range(0..=4095), unit = "count(workers)")]
    #[setting(default = derived(service_workers_rule, reads = [CPU_LEVELS, CPU_ALLOWED_UNITS, CPU_QUOTA, CPU_OCCUPIED_UNITS, "task.rule.*"]),
              origin = "fact: cpu.levels", sources = "project, platform, session", writer = author)]
    pub service_workers: u32,

    /// The workers that may ever exist: the most hardware threads of every level, at least
    /// one more than the frame workers, and at least the workers of the two families.
    #[reflect(range(2..=4096), unit = "count(participants)")]
    #[setting(default = derived(participants_max_rule, reads = [CPU_LEVELS, TaskSettings::FRAME_WORKERS_NAME, TaskSettings::SERVICE_WORKERS_NAME]),
              origin = "fact: cpu.levels", sources = "project, platform, session", writer = author,
              takes_effect = reload(host, reason = "the places of the participants are reserved at start"))]
    pub max_participants: u32,

    /// The attached threads that may take part: the facade, a tool, two tests side by side. The
    /// thread of the timekeeper and the conductor, when it plays what has no worker, each have a
    /// place of their own, out of this count.
    #[reflect(range(0..=64), unit = "count(threads)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: the attached threads come from the engine, not from the hardware",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the places of the participants are reserved at start"))]
    pub attached_participants_max: u32,

    /// The places of each global queue: `task.global_queue_slots.per_participant` per
    /// participant counted (`task.max_participants` and `task.attached_participants_max`), at
    /// least `task.global_queue_slots.least`.
    #[reflect(range(GLOBAL_QUEUE_SLOTS_LEAST..=GLOBAL_QUEUE_SLOTS_MOST), unit = "count(slots)")]
    #[setting(default = derived(global_queue_rule, reads = [TaskSettings::MAX_PARTICIPANTS_NAME, TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME, "task.global_queue_slots.*"]),
              origin = "fact: cpu.levels", sources = "project", writer = author,
              takes_effect = reload(host, reason = "the global queues are made at start"))]
    pub global_queue_slots: u32,

    /// The tasks of fixed payload in flight: `task.fixed_task_slots.per_participant` per
    /// participant counted (`task.max_participants` and `task.attached_participants_max`), at
    /// least `task.fixed_task_slots.least`.
    #[reflect(range(FIXED_TASK_SLOTS_LEAST..=4194304), unit = "count(tasks)")]
    #[setting(default = derived(fixed_slots_rule, reads = [TaskSettings::MAX_PARTICIPANTS_NAME, TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME, "task.fixed_task_slots.*"]),
              origin = "fact: cpu.levels", sources = "project", writer = author,
              takes_effect = reload(host, reason = "the reserve of tasks is made at start"))]
    pub fixed_task_slots: u32,

    /// The boxed tasks in flight: the rule of the global queues, within their range.
    #[reflect(range(GLOBAL_QUEUE_SLOTS_LEAST..=GLOBAL_QUEUE_SLOTS_MOST), unit = "count(tasks)")]
    #[setting(default = derived(boxed_slots_rule, reads = [TaskSettings::MAX_PARTICIPANTS_NAME, TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME, "task.global_queue_slots.*"]),
              origin = "fact: cpu.levels", sources = "project", writer = author,
              takes_effect = reload(host, reason = "the reserve of boxed tasks is made at start"))]
    pub boxed_task_slots: u32,

    /// The places of the jobs in steps of the engine: `task.job_slots.per_participant` per
    /// participant counted (`task.max_participants` and `task.attached_participants_max`), at
    /// least `task.job_slots.least`.
    #[reflect(range(JOB_SLOTS_LEAST..=JOB_SLOTS_MOST), unit = "count(jobs)")]
    #[setting(default = derived(job_slots_rule, reads = [TaskSettings::MAX_PARTICIPANTS_NAME, TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME, "task.job_slots.*"]),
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

    /// The most elements the queue of a lane may hold, all reserved when it opens: a lane
    /// asked larger is refused (`task.lane_too_large`), before anything is allocated. Taken by
    /// the lanes opened after a change; a lane open keeps its queue. The address space of the
    /// target may bound lower.
    #[reflect(range(1..=4294967295), unit = "count(elements)")]
    #[setting(default = 1048576, machine = none,
              origin = "reasoning: the queue of a lane is reserved whole when it opens; a million elements waiting is past the use of a module, the lanes of the repository asking 1 to 64",
              sources = "project", writer = author)]
    pub max_lane_capacity: u32,

    /// The class of the service family: prompt under Windows; elsewhere, with slower levels,
    /// economy for a host that plays no image, idle under macOS for one that plays images (TM-1),
    /// economy on the other systems; standard on one level. Lifted to `task.service_class_floor`
    /// when it is below it: the write then answers `setting.masked`, naming the floor.
    #[setting(default = derived(service_class_setting_rule, reads = [OS, CPU_LEVELS, HOST_KIND]),
              origin = "measure: prep-ordonnanceur A, commit 51bdf39, under foreign load; to be remeasured calm (TM-1); under Windows, reasoning: below the normal priority a thread waits while normal threads fill the cores (Microsoft, Scheduling Priorities), with the locks it holds (Microsoft, Priority Inversion)",
              sources = "project, platform", writer = author)]
    pub service_class: ServiceClass,

    /// The lowest class the service family takes, whatever `task.service_class` says: economy
    /// under macOS and the mobile systems of Apple, for every kind of host, where the lowest
    /// class of the system stays mostly on the efficiency cores — the workers of service waited
    /// at least 600 s (the bound of the test) there for a core on a loaded machine, and the
    /// tasks of service with them —; idle, no
    /// floor, elsewhere. Lowered to idle, the class idle reaches the threads again (the
    /// remeasure of TM-1). Written above the class set, it answers `setting.outweighs`.
    #[setting(default = derived(service_class_floor_setting_rule, reads = [OS]),
              origin = "reasoning: the quality of service background of the systems of Apple stays mostly on the efficiency cores (The Eclectic Light Company, What is Quality of Service, 2025) and has no scheduling guarantees (jmmv, Darwin's QoS service classes and performance, 2019; Bazel then took utility); under load, system resources may be reallocated away from the lower priority work (Apple, Energy Efficiency Guide, Prioritize Work with Quality of Service Classes); threads of low priority waited from a minute to never (Mozilla bug 1883040), and four workers of service at background waited at least 600 s (the bound of the test) on the machine of measure; the scheduler of Linux gives the lowest class its share, and under Windows task.service_class is prompt by default",
              sources = "project, platform", writer = author)]
    pub service_class_floor: ServiceClass,

    /// Whether the service family steals in the bands of a frame: where its cores are fast.
    #[setting(default = derived(service_helps_rule, reads = [CPU_LEVELS, TaskRuleSettings::FAST_LEVEL_MIN_CAPACITY_NAME]),
              origin = "fact: cpu.levels", sources = "project, platform", writer = author)]
    pub service_helps_frame: ServiceHelps,

    /// How the frame workers are placed: off under macOS and on one level, by level under Linux
    /// with capacities, soft under Windows; taken at the next rest of each worker.
    #[setting(default = derived(pin_rule, reads = [OS, CPU_LEVELS]),
              origin = "fact: cpu.levels", sources = "project, platform", writer = author)]
    pub pin_workers: Placement,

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

    /// The class of the thread of the timekeeper, which sleeps until the deadline of the timers
    /// and fires what is due. The thread is made with the first worker of service (at the start
    /// of the host, or when a first one is added), at the class in force then; a change in play
    /// is taken at its next wake. Standard; prompt under Windows.
    #[setting(default = derived(timekeeper_class_setting_rule, reads = [OS]),
              origin = "reasoning: a timer fires on time at the class standard; the lower classes let the system delay it; under Windows every class below the normal priority waits while normal threads fill the cores (Microsoft, Scheduling Priorities)",
              sources = "project, platform", writer = author)]
    pub timekeeper_class: DedicatedClass,

    /// The class of the waited workers, which play the work a person waits for: the steps of the
    /// commands declared `interactive`, and the work of the engine marked so (a module switched
    /// on, its graphs, an application of `task.*`); taken at the next wake of each. Standard;
    /// prompt under Windows.
    #[setting(default = derived(waited_class_setting_rule, reads = [OS]),
              origin = "reasoning: the normal class, which the system neither holds back nor raises above the images, for the work whose result the user waits for (maintainer, 2026-12-09); under Windows that class is prompt, the normal priority: below it a thread waits while normal threads fill the cores (Microsoft, Scheduling Priorities); elsewhere prompt if TM-14 (bench/ordonnanceur, waited part, standard against prompt) finds standard too slow",
              sources = "project, platform", writer = author)]
    pub waited_class: DedicatedClass,

    /// The waited workers of the service family, apart from its other workers: each holds a
    /// place of participant of its own, reserved at the start beside those of
    /// `task.max_participants`; 0 runs the work a person waits for on the workers of service.
    #[reflect(range(0..=4095), unit = "count(workers)")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: one thread at a class that is not held back is enough for a write a person waits for; when it is held, the workers of service take the work",
              sources = "project", writer = author)]
    pub waited_workers: u32,

    /// The time a job a person waits for spends on the waited workers before its next steps go
    /// back to the workers of service, until its end; read at each step.
    #[reflect(range(1..=JOB_WAIT_MAX_MS_MOST), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "measure: the largest write of persist (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md 3.4.1), 256 files of 1 MiB in 1.29 s on the machine of measure, taken one and a half times and rounded up to the thousand; provisional until TM-15, to measure again on each machine",
              sources = "project", writer = author)]
    pub waited_job_budget_ms: u32,

    /// The cap of the spinning before sleep, a fraction of the period of the image aimed at.
    #[reflect(range(0.0..=0.0625), unit = "ratio")]
    #[setting(default = 1.0 / 256.0, machine = none,
              origin = "measure: prep-ordonnanceur B, commit 51bdf39: 32.55 us against a wake p99 of 29.38 us",
              sources = "platform", writer = author)]
    pub spin_before_sleep_max_fraction: f64,

    /// How many sleepers a post wakes.
    #[setting(default = WakePolicy::Chain, machine = none,
              origin = "measure: prep-ordonnanceur B, commit 51bdf39: burst within the noise",
              sources = "platform", writer = author)]
    pub wake_policy: WakePolicy,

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

    /// The turns a wait on another thread spins before it gives the hand back: the waits of
    /// the scheduler on another thread last a copy or a few writes of it; past these turns,
    /// the other thread was likely preempted, and spinning on would only hold its core.
    /// Taken at the next rest of each worker.
    #[reflect(range(1..=65536), unit = "count(turns)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: 64 turns of a spin cover a copy or a few writes of another thread on every processor",
              sources = "project, platform", writer = author)]
    pub spins_before_yield: u32,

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
    #[reflect(range(0.0..=64.0), unit = "count(wakes)")]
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
    #[setting(default = FrameHelpsBackground::BetweenRuns, machine = none,
              origin = "to_measure: bench/ordonnanceur, background",
              sources = "project, platform", writer = author)]
    pub frame_helps_background: FrameHelpsBackground,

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

/// The queue of a participant holds a power of two of places, the frame workers stay below
/// the places of participant, and the workers of the two families hold within them.
fn task_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let whole = |field| set.read(field).as_unsigned();
    local_queue_valid(whole(TaskSettings::LOCAL_QUEUE_SLOTS.field))?;
    let (frame, participants) = (
        whole(TaskSettings::FRAME_WORKERS.field),
        whole(TaskSettings::MAX_PARTICIPANTS.field),
    );
    frame_workers_valid(frame, participants)?;
    workers_valid(
        frame,
        whole(TaskSettings::SERVICE_WORKERS.field),
        participants,
    )
}

/// Which setting `task.*` acts in place of the value of `field` (REG-14,
/// `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): `task.service_class_floor` for a
/// `task.service_class` below it, which the scheduler lifts to the floor (`lifted_to_floor`,
/// the one rule, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`); nothing for any other field, nor for a class at or above its
/// floor.
fn task_outweighs(set: &dyn SettingSetValue, field: FieldIndex) -> Option<FieldIndex> {
    let (class, floor) = (
        TaskSettings::SERVICE_CLASS.field,
        TaskSettings::SERVICE_CLASS_FLOOR.field,
    );
    if field != class {
        return None;
    }
    let read = |field| ServiceClass::from_value(&set.read(field)).ok();
    let (written, lowest) = (read(class)?.class(), read(floor)?.class());
    (lifted_to_floor(written, lowest) != written).then_some(floor)
}

/// The combinations of the settings `task.*` (REG-6), written once: the check of the set in
/// the registry and the check of a configuration written by hand (`Scheduler::start`,
/// `Scheduler::apply`) both call them. A value absent is not judged here.
///
/// `task.local_queue_slots`: a power of two.
pub(crate) fn local_queue_valid(slots: Option<u64>) -> Result<(), CombinationError> {
    if slots.is_some_and(|slots| !slots.is_power_of_two()) {
        return Err(CombinationError {
            settings: &[TaskSettings::LOCAL_QUEUE_SLOTS_NAME],
            reason: "the queue of a participant holds a power of two of places",
        });
    }
    Ok(())
}

/// `task.frame_workers` ≤ `task.max_participants` − 1: the range §9 declares for
/// `task.frame_workers` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 15 (c)).
pub(crate) fn frame_workers_valid(
    frame: Option<u64>,
    participants: Option<u64>,
) -> Result<(), CombinationError> {
    if let (Some(frame), Some(participants)) = (frame, participants)
        && frame >= participants
    {
        return Err(CombinationError {
            settings: &[
                TaskSettings::FRAME_WORKERS_NAME,
                TaskSettings::MAX_PARTICIPANTS_NAME,
            ],
            reason: "the frame workers stay below the places of participant",
        });
    }
    Ok(())
}

/// `task.frame_workers` + `task.service_workers` ≤ `task.max_participants`: the workers take
/// places of participant, which nothing raises past what is written (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point
/// 22 (g)).
pub(crate) fn workers_valid(
    frame: Option<u64>,
    service: Option<u64>,
    participants: Option<u64>,
) -> Result<(), CombinationError> {
    if let (Some(frame), Some(service), Some(participants)) = (frame, service, participants)
        && frame.saturating_add(service) > participants
    {
        return Err(CombinationError {
            settings: &[
                TaskSettings::FRAME_WORKERS_NAME,
                TaskSettings::SERVICE_WORKERS_NAME,
                TaskSettings::MAX_PARTICIPANTS_NAME,
            ],
            reason: "the workers of the two families hold within the places of participant",
        });
    }
    Ok(())
}

/// The settings of the domain `task.rule`: the values of the rule of the numbers of workers
/// (§3.3, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4), which the derived defaults of the numbers read and the
/// scheduler applies on the topology it reads. Read at start.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.rule_settings", version = 1, default)]
#[settings(domain = "task.rule", group = none)]
pub struct TaskRuleSettings {
    /// The least share of the units the frame family takes, whatever the shape of the
    /// machine: where the system gives only the names of its levels, a machine of 2 fast
    /// cores and 8 slow ones would otherwise leave the image to 2 workers.
    #[reflect(range(0.0..=1.0), unit = "ratio")]
    #[setting(default = 1.0 / 2.0, machine = none,
              origin = "to_measure: bench/ordonnanceur, parts help and D2",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the rule of the workers is read at start"))]
    pub frame_min_share: f64,

    /// The least share of the units the service family takes: one worker of background work
    /// for each sixteen units, so that it moves on a very large machine without taking more
    /// than a sixteenth from the image.
    #[reflect(range(0.0..=0.5), unit = "ratio")]
    #[setting(default = 1.0 / 16.0, machine = none,
              origin = "to_measure: bench/ordonnanceur, part background",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the rule of the workers is read at start"))]
    pub service_min_share: f64,

    /// A level whose capacity is known and at least this share of the fastest level's is
    /// fast: it finishes its batches without lengthening the end of a stage by more than the
    /// gap between batches. Read only where the capacity is given.
    #[reflect(range(0.0..=1.0), unit = "ratio")]
    #[setting(default = 0.6, machine = none,
              origin = "reasoning: a level past six tenths of the fastest ends its batches within the gap between batches; designed, not measured",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the rule of the workers is read at start"))]
    pub fast_level_min_capacity: f64,

    /// The share of the service workers that may run blocking tasks: the others stay free
    /// for the tasks that do not block.
    #[reflect(range(0.0..=1.0), unit = "ratio")]
    #[setting(default = 1.0 / 2.0, machine = none,
              origin = "to_measure: bench/ordonnanceur, part background with file reads",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the rule of the workers is read at start"))]
    pub blocking_share: f64,

    /// Whether the rule counts hardware threads rather than cores: a worker per core is right
    /// everywhere; counting threads is decided only on a measure, on a machine that has them.
    #[setting(default = false, machine = none,
              origin = "to_measure: bench/ordonnanceur, part hardware threads",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the rule of the workers is read at start"))]
    pub count_hardware_threads: bool,
}

impl TaskRuleSettings {
    /// The values of the rule, as `plan_workers` reads them.
    pub fn rules(&self) -> WorkerRules {
        WorkerRules {
            frame_min_share: self.frame_min_share,
            service_min_share: self.service_min_share,
            fast_level_min_capacity: self.fast_level_min_capacity,
            blocking_share: self.blocking_share,
            count_hardware_threads: self.count_hardware_threads,
        }
    }
}

/// Setting bound (task.fixed_task_slots): the fewest tasks of fixed payload in flight, the
/// least of `task.fixed_task_slots.least` too. Seen in the crate only: its module is private,
/// and the crate does not export it.
pub const FIXED_TASK_SLOTS_LEAST: u32 = 64;

/// Setting bound (task.global_queue_slots): the fewest places of each global queue, the
/// least of `task.global_queue_slots.least` too. Seen in the crate only: its module is
/// private, and the crate does not export it.
pub const GLOBAL_QUEUE_SLOTS_LEAST: u32 = 64;

/// Setting bound (task.global_queue_slots): the most places of each global queue, the most
/// of `task.global_queue_slots.least` too. Seen in the crate only.
pub const GLOBAL_QUEUE_SLOTS_MOST: u32 = 1_048_576;

/// Setting bound (task.job_slots): the fewest places of the jobs in steps, the least of
/// `task.job_slots.least` too. Seen in the crate only: its module is private, and the crate
/// does not export it.
pub const JOB_SLOTS_LEAST: u32 = 16;

/// Setting bound (task.job_slots): the most places of the jobs in steps, the most of
/// `task.job_slots.least` too. Seen in the crate only: its module is private, and the crate
/// does not export it.
pub const JOB_SLOTS_MOST: u32 = 65_536;

/// The most places of participant the settings admit: the most participants, or the workers
/// past them, the places of the most waited workers (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1),
/// the places of the helpers of preparation — two sets of the most of
/// `task.preparation.max_helpers` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) —, the attached threads and
/// the two places kept (`KEPT_PLACES`): that of the conductor's player and that of the
/// timekeeper. What names a place in a word holds it.
pub(crate) const MOST_PARTICIPANT_PLACES: u64 = {
    let (most, frame, service) = (
        *TaskSettings::MAX_PARTICIPANTS_RANGE.end() as u64,
        *TaskSettings::FRAME_WORKERS_RANGE.end() as u64,
        *TaskSettings::SERVICE_WORKERS_RANGE.end() as u64,
    );
    let workers = if most > frame + service {
        most
    } else {
        frame + service
    };
    workers
        + *TaskSettings::WAITED_WORKERS_RANGE.end() as u64
        + crate::preparation::HELPER_SETS as u64 * PREPARATION_HELPERS_MOST as u64
        + *TaskSettings::ATTACHED_PARTICIPANTS_MAX_RANGE.end() as u64
        + KEPT_PLACES as u64
};

/// The settings of the domain `task.job_slots`: the rule of the places of the jobs in steps
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4). Read at start.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.job_slots_settings", version = 1, default)]
#[settings(domain = "task.job_slots", group = none)]
pub struct TaskJobSlotsSettings {
    /// The places per possible participant: a job in steps is a piece of parallel work,
    /// sixteen per participant keep each core busy with room to spare.
    #[reflect(range(1..=4096), unit = "count(jobs)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: sixteen pieces of parallel work per participant keep each core busy",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the places of the jobs are made at start"))]
    pub per_participant: u32,

    /// The fewest places, whatever the machine.
    #[reflect(range(JOB_SLOTS_LEAST..=JOB_SLOTS_MOST), unit = "count(jobs)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: the jobs a start posts, whatever the machine",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the places of the jobs are made at start"))]
    pub least: u32,
}

impl TaskJobSlotsSettings {
    /// The rule of the reserve.
    pub fn rule(&self) -> ReserveRule {
        ReserveRule {
            per_participant: self.per_participant,
            least: self.least,
        }
    }
}

/// The settings of the domain `task.global_queue_slots`: the rule of the places of a global
/// queue and of the boxed tasks (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4). Read at start.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.global_queue_slots_settings", version = 1, default)]
#[settings(domain = "task.global_queue_slots", group = none)]
pub struct TaskGlobalQueueSlotsSettings {
    /// The places per possible participant: the global queue takes the overflow of a local
    /// queue, and this covers the overflow of every participant at once.
    #[reflect(range(1..=4096), unit = "count(slots)")]
    #[setting(default = 16, machine = none,
              origin = "to_measure: bench/ordonnanceur, refusals task.queue_full at 0 on its loads",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the global queues are made at start"))]
    pub per_participant: u32,

    /// The fewest places, whatever the machine: the posts of a start (the modules of a rank).
    #[reflect(range(GLOBAL_QUEUE_SLOTS_LEAST..=GLOBAL_QUEUE_SLOTS_MOST), unit = "count(slots)")]
    #[setting(default = 1_024, machine = none,
              origin = "to_measure: bench/ordonnanceur, refusals task.queue_full at 0 on its loads",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the global queues are made at start"))]
    pub least: u32,
}

impl TaskGlobalQueueSlotsSettings {
    /// The rule of the reserve.
    pub fn rule(&self) -> ReserveRule {
        ReserveRule {
            per_participant: self.per_participant,
            least: self.least,
        }
    }
}

/// The settings of the domain `task.fixed_task_slots`: the rule of the reserve of the tasks
/// of fixed payload (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4). Read at start.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.fixed_task_slots_settings", version = 1, default)]
#[settings(domain = "task.fixed_task_slots", group = none)]
pub struct TaskFixedTaskSlotsSettings {
    /// The tasks in flight per possible participant: sixteen children per batch at four
    /// batches per participant.
    #[reflect(range(1..=65536), unit = "count(tasks)")]
    #[setting(default = 64, machine = none,
              origin = "to_measure: bench/ordonnanceur, counter task.pool_full",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the reserve of tasks is made at start"))]
    pub per_participant: u32,

    /// The fewest tasks in flight, whatever the machine.
    #[reflect(range(FIXED_TASK_SLOTS_LEAST..=1048576), unit = "count(tasks)")]
    #[setting(default = 4_096, machine = none,
              origin = "to_measure: bench/ordonnanceur, counter task.pool_full",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the reserve of tasks is made at start"))]
    pub least: u32,
}

impl TaskFixedTaskSlotsSettings {
    /// The rule of the reserve.
    pub fn rule(&self) -> ReserveRule {
        ReserveRule {
            per_participant: self.per_participant,
            least: self.least,
        }
    }
}

/// The settings of the domain `task.noise`: the factors of the rule of the noise (DEC-103,
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 8) that the measure of the ratio of the levels
/// reads while it runs; their defaults are the constants of `t3dd_base::noise`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.noise_settings", version = 1, default)]
#[settings(domain = "task.noise", group = none)]
pub struct TaskNoiseSettings {
    /// A gap is read only past this many times the larger interquartile range of the two.
    #[reflect(range(0.5..=10.0), unit = "count(interquartile_ranges)")]
    #[setting(default = NOISE_IQRS, machine = none,
              origin = "reasoning: the rule of the noise of DEC-103",
              sources = "project, platform", writer = author)]
    pub iqrs: f64,

    /// Two medians whose ranges are both zero part only past this many steps of the clock
    /// that timed them.
    #[reflect(range(0.0..=16.0), unit = "count(clock_steps)")]
    #[setting(default = ONE_STEP_FACTOR, machine = none,
              origin = "reasoning: the case of the clock of the rule of DEC-103",
              sources = "project, platform", writer = author)]
    pub clock_steps: f64,
}

impl TaskNoiseSettings {
    /// The rule of the noise.
    pub fn rule(&self) -> NoiseRule {
        NoiseRule {
            iqrs: self.iqrs,
            clock_steps: self.clock_steps,
        }
    }
}

/// The settings of the domain `task.spin`: the spinning before sleep, a setting of the build
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.spin_settings", version = 1, default)]
#[settings(domain = "task.spin", group = none)]
pub struct TaskSpinSettings {
    /// The turns of spinning between two reads of the clock: it changes only the cost of the
    /// spinning, whose duration is `task.spin_before_sleep_ratio.*`. The build gives it
    /// (`T3DD_TASK_SPIN_CLOCK_READ_EVERY`); the loop of the spinning reads it as a constant.
    #[reflect(range(SPIN_CLOCK_READ_EVERY_LEAST..=SPIN_CLOCK_READ_EVERY_MOST), unit = "count(turns)")]
    #[setting(default = SPIN_CLOCK_READ_EVERY_DEFAULT, machine = none,
              origin = "reasoning: a read of the clock every few tens of turns costs nothing beside them and keeps the spinning within a few turns of its end",
              writer = author,
              takes_effect = build(value = u64::from(SPIN_CLOCK_READ_EVERY),
                                   reason = "the period is a constant of the loop of the spinning"))]
    pub clock_read_every: u64,
}

/// The settings of the domain `task.service`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.service_settings", version = 1, default)]
#[settings(domain = "task.service", group = none)]
pub struct TaskServiceSettings {
    /// The blocking tasks the service family runs at once.
    #[reflect(range(1..=4096), unit = "count(tasks)")]
    #[setting(default = derived(blocking_rule, reads = [CPU_LEVELS, CPU_ALLOWED_UNITS, CPU_QUOTA, CPU_OCCUPIED_UNITS, "task.rule.*"]),
              origin = "fact: cpu.levels", sources = "project, platform", writer = author)]
    pub max_blocking: u32,

    /// The timer slack a worker of service poses on itself under Linux and Android; 0 keeps
    /// the system's. Taken when the thread is made.
    #[reflect(range(0..=100000), unit = "us")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: the inherited slack suffices until the bench of rest shows better",
              sources = "platform", writer = author)]
    pub timer_slack_us: u32,

    /// The longest the start of the scheduler waits for its workers of service to make what
    /// they keep — the ring of the journal, the arena, the cache of the graphs — before they
    /// pose their class, then for its waited workers to come into their turns, within the same
    /// bound, so that the first work a person waits for finds one of them; past it, the start
    /// goes on and says so once to the journal. 0 waits for none.
    #[reflect(range(0..=10000), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "measure: commit a637bde98, Apple M2 Max (macOS), a temporary instrumentation of the birth of the workers of service run by cargo test -p t3dd_tasks (40 starts of 4 workers of service, 200 births each time), from the spawn to what they keep: machine loaded by other work (load 76 to 104) median 0.09 ms, worst 0.80 ms; 24 more busy loops (load 126) median 0.07 ms, worst 7.2 ms; the default holds more than ten times the worst; the wait for the waited workers to come into their turns, within the same bound (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md amendment 56): a temporary test on branch lot/lancement-travail-attendu at 0136c608e, 40 whole starts of one worker of service at economy and one waited worker, load 54 to 110: median 3.1 ms, worst 13.3 ms; 24 more busy loops (load 72 to 110): median 2.4 ms, worst 4.5 ms — the whole start, both waits included, under the default",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the start waits once"))]
    pub start_wait_ms: u32,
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
    #[setting(default = derived(service_spin_rule, reads = [CPU_LEVELS]),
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

    /// The longest the calibration of the spinning lasts at start: past it, it stops with
    /// what it measured.
    #[reflect(range(1..=1000), unit = "ms")]
    #[setting(default = 20, machine = none,
              origin = "reasoning: a bound of the start, a few hundred round trips of a wake hold in it",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the calibration runs at start"))]
    pub max_ms: u32,
}

/// Setting default (task.stack_bytes.frame): 2 MiB.
pub const FRAME_STACK_DECLARED: u64 = 2 * MIB;
/// Setting default (task.stack_bytes.service): 1 MiB.
pub const SERVICE_STACK_DECLARED: u64 = MIB;
/// Setting default (task.stack_bytes.dedicated.link): 256 KiB; that of
/// `task.stack_bytes.dedicated.peripheral` and `task.stack_bytes.dedicated.peripheral_clock` too.
pub const DEDICATED_STACK_DECLARED: u64 = 256 * KIB;

/// The settings of the domain `task.stack_bytes`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.stack_settings", version = 1, default)]
#[settings(domain = "task.stack_bytes", group = none)]
pub struct TaskStackSettings {
    /// The stack of a frame worker; taken when the thread is made.
    #[reflect(range(65536..=67108864), unit = "bytes")]
    #[setting(default = FRAME_STACK_DECLARED,
              machine = none,
              origin = "to_measure: deepest stack seen on p1-simulation, times four",
              sources = "project", writer = author)]
    pub frame: u64,

    /// The stack of a service worker; taken when the thread is made.
    #[reflect(range(65536..=67108864), unit = "bytes")]
    #[setting(default = SERVICE_STACK_DECLARED,
              machine = none,
              origin = "to_measure: the same reading, on the tasks of service and of background",
              sources = "project", writer = author)]
    pub service: u64,
}

/// The settings of the domain `task.stack_bytes.dedicated`, one per role.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.dedicated_stack_settings", version = 1, default)]
#[settings(domain = "task.stack_bytes.dedicated", group = none)]
pub struct TaskDedicatedStackSettings {
    /// The stack of the thread of the link; taken when the thread is made.
    #[reflect(range(65536..=67108864), unit = "bytes")]
    #[setting(default = DEDICATED_STACK_DECLARED,
              machine = none,
              origin = "reasoning: a small stack for the thread of the link",
              sources = "project", writer = author)]
    pub link: u64,

    /// The stack of a thread that waits for a device; taken when the thread is made.
    #[reflect(range(65536..=67108864), unit = "bytes")]
    #[setting(default = DEDICATED_STACK_DECLARED,
              machine = none,
              origin = "reasoning: a thread of a device waits for it and plays neither systems nor a recursion of the scene, as the link",
              sources = "project, platform", writer = author)]
    pub peripheral: u64,

    /// The stack of a thread of a device whose clock leads the loop; taken when the thread
    /// is made.
    #[reflect(range(65536..=67108864), unit = "bytes")]
    #[setting(default = DEDICATED_STACK_DECLARED,
              machine = none,
              origin = "reasoning: a thread of a device waits for it and plays neither systems nor a recursion of the scene, as the link",
              sources = "project, platform", writer = author)]
    pub peripheral_clock: u64,
}

/// The settings of the domain `task.dedicated_class`, one per role.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.dedicated_class_settings", version = 1, default)]
#[settings(domain = "task.dedicated_class", group = none)]
pub struct TaskDedicatedClassSettings {
    /// The class of the thread of the link; taken when the thread is made. Economy; prompt under
    /// Windows.
    #[setting(default = derived(link_class_setting_rule, reads = [OS]),
              origin = "reasoning: one request to the system per role, asleep at rest; under Windows a thread below the normal priority waits while normal threads fill the cores, and a person waits for the answers of the link (Microsoft, Scheduling Priorities)",
              sources = "project, platform", writer = author)]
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

/// The settings of the domain `task.priming`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.priming_settings", version = 1, default)]
#[settings(domain = "task.priming", group = none)]
pub struct TaskPrimingSettings {
    /// The cases of the table of the priming tasks, made at start; 0: no table, every
    /// enlistment refused (`task.priming_table_full`). A case takes 120 bytes on a 64-bit
    /// target: 30 KiB at 256.
    #[reflect(range(0..=256), unit = "count(enlistments)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: one module enlists one in this generation (the graphics card, one boundary active at once); 8 leaves room for the modules that would keep a state per thread too",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the table of the priming tasks is made at start, and nothing allocates after"))]
    pub max_entries: u32,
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
    #[setting(default = Choice::Auto, machine = none,
              origin = "to_measure: bench/ordonnanceur, domains; the rule reads the domains at run time",
              sources = "project, platform", writer = author)]
    pub domain_first: Choice,
}

/// The settings of the domain `task.perf_hint`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.perf_hint_settings", version = 1, default)]
#[settings(domain = "task.perf_hint", group = none, check = perf_hint_valid)]
pub struct TaskPerfHintSettings {
    /// The places of the queue of the reports to the owner of the session.
    #[reflect(range(8..=4096), unit = "count(slots)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: half full wakes its owner within a few lots",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the queue is made at start"))]
    pub queue_slots: u32,

    /// The part of the queue of the reports filled that wakes its owner: never a wake per
    /// lot; at least one place of the queue (REG-6).
    #[reflect(range(0.0..=1.0), unit = "ratio")]
    #[setting(default = 1.0 / 2.0, machine = none,
              origin = "reasoning: at half the queue the owner passes the reports on before it fills",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the queue is made at start"))]
    pub wake_fill_fraction: f64,
}

/// The fill that wakes the owner of the session holds at least one place of its queue
/// (REG-6): a fraction under one place would wake it at every lot.
fn perf_hint_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    wake_fill_valid(
        set.read(TaskPerfHintSettings::QUEUE_SLOTS.field).as_float(),
        set.read(TaskPerfHintSettings::WAKE_FILL_FRACTION.field)
            .as_float(),
    )
}

/// The fill that wakes the owner of the session of the performance hint: one place of its
/// queue at least. The product is read after the tolerance of the rounding of the engine
/// (`t3dd_base::noise::whole_of`, the one `whole_rounded_up` shares, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point
/// 19 (e)): a part of exactly one place in reals, 1/49 of 49 places, is one place, as the
/// engine takes it.
pub(crate) fn wake_fill_valid(
    slots: Option<f64>,
    fraction: Option<f64>,
) -> Result<(), CombinationError> {
    if let (Some(slots), Some(fraction)) = (slots, fraction)
        && t3dd_base::noise::whole_of(fraction * slots) == 0
    {
        return Err(CombinationError {
            settings: &[
                TaskPerfHintSettings::WAKE_FILL_FRACTION_NAME,
                TaskPerfHintSettings::QUEUE_SLOTS_NAME,
            ],
            reason: "the fill that wakes the owner of the session is one place of its queue at least",
        });
    }
    Ok(())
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
    #[setting(default = derived(slowdown_factor_rule, reads = [TaskThrottleSettings::LEVEL_RATIO_NAME, TaskThrottleSettings::FACTOR_MARGIN_NAME]),
              origin = "to_measure: remeasure of A5 calm, false alarms in six cases",
              sources = "platform", writer = author)]
    pub slowdown_factor: Option<f64>,

    /// The margin of the factor above the ratio of the levels.
    #[reflect(range(0.1..=4.0), unit = "ratio")]
    #[setting(default = 0.25, machine = none,
              origin = "to_measure: TM-3, false alarms without bridle",
              sources = "platform", writer = author)]
    pub factor_margin: f64,

    /// The ratio of the fastest level of cores to the slowest; empty: unmeasured, the probe is
    /// blocked.
    #[reflect(range(1.0..=50.0), unit = "none")]
    #[setting(default = derived(level_ratio_setting_rule, reads = [CPU_LEVELS, CPU_LEVEL_RATIO]),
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
    #[setting(default = derived(release_factor_setting_rule, reads = [TaskThrottleSettings::SLOWDOWN_FACTOR_NAME]),
              origin = "reasoning: halfway between 1 and the factor",
              sources = "platform", writer = author)]
    pub release_factor: Option<f64>,

    /// The probes in a row that change the fact.
    #[reflect(range(1..=64), unit = "count(probes)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: three slow probes in a row rarely come from a healthy thread",
              sources = "platform", writer = author)]
    pub confirmations: u32,

    /// Past this age of the last probe, the fact `cpu.throttled` is absent:
    /// `task.throttle.max_probe_age_intervals` intervals of rereading.
    #[reflect(range(1000..=3600000), unit = "ms")]
    #[setting(default = derived(probe_age_rule, reads = [TaskTopologySettings::REREAD_INTERVAL_MS_NAME, TaskThrottleSettings::MAX_PROBE_AGE_INTERVALS_NAME]),
              origin = "reasoning: the intervals of rereading task.throttle.max_probe_age_intervals counts", sources = "platform", writer = author)]
    pub max_probe_age_ms: u32,

    /// The intervals of rereading past which the probe is too old: what the derived default
    /// of `task.throttle.max_probe_age_ms` counts.
    #[reflect(range(1..=1000), unit = "count(intervals)")]
    #[setting(default = 10, machine = none,
              origin = "reasoning: ten intervals of rereading without a probe say it stopped",
              sources = "project, platform", writer = author)]
    pub max_probe_age_intervals: u32,

    /// The runs timed at each length tried while the loop of the probe is calibrated, the
    /// median of which must reach the length asked: an odd count, so that the median is a
    /// duration measured (REG-6).
    #[reflect(range(1..=63), unit = "count(runs)")]
    #[setting(default = 5, machine = none,
              origin = "reasoning: five runs keep one interruption from deciding, at five runs of a loop of microseconds",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the loop of the probe is calibrated at start, and when the probe is turned on again; a rereading never calibrates it again: its length follows the resolution of the clock, which does not change"))]
    pub calibration_runs: u32,

    /// The pieces a run of the loop of the probe is cut in, to read the clock between them
    /// and stop past the cut: the turns between two reads of the clock. The build gives it
    /// (`T3DD_TASK_THROTTLE_PROBE_PIECES`); the loop reads it as a constant.
    #[reflect(range(t3dd_topology::PROBE_PIECES_LEAST..=t3dd_topology::PROBE_PIECES_MOST), unit = "count(pieces)")]
    #[setting(default = t3dd_topology::PROBE_PIECES_DEFAULT, machine = none,
              origin = "reasoning: the pieces of the bench of the probe, so that the durations of the engine and of the bench compare",
              writer = author,
              takes_effect = build(value = u64::from(t3dd_topology::PROBE_PIECES),
                                   reason = "the pieces are a constant of the loop of the probe"))]
    pub probe_pieces: u64,
}

// The most pieces of a run of the probe a build admits read the clock once per step at most
// on the shortest length `task.throttle.probe_iterations` admits (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 19 (h)).
const _: () = assert!(
    t3dd_topology::PROBE_PIECES_MOST
        <= *TaskThrottleSettings::PROBE_ITERATIONS_RANGE.start() as u64
);

/// The settings of the domain `task.threads`: the list of the threads (§3.24).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.threads_settings", version = 1, default)]
#[settings(domain = "task.threads", group = none)]
pub struct TaskThreadsSettings {
    /// The threads the list keeps per place of participant: past them, a thread that asks
    /// to attach is refused, and the refusal names this setting.
    #[reflect(range(1..=16), unit = "count(threads)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: the thread that holds the place and one attached thread that holds none (a conductor)",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the list of the threads is made at the start of the scheduler"))]
    pub per_place: u32,
}

// ----- the window of preparation ---------------------------------------------------------

/// Setting bound (task.preparation.max_helpers): the most helpers of preparation of a set, the
/// bound of `task.preparation.helpers` too.
pub const PREPARATION_HELPERS_MOST: u32 = 4096;

/// `P` on the facts (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (a)): the hardware threads permitted,
/// bounded by the quota rounded down; the least machine when the facts tell nothing.
fn hardware_threads_of_facts(view: &FactView<'_>) -> u32 {
    topology_of_facts(view)
        .or_else(least_machine)
        .map_or(LEAST_MACHINE_UNITS, |topology| {
            crate::preparation::hardware_threads_permitted(&topology)
        })
}

/// `task.preparation.helpers`: the rule of the screen of loading, `P − s`, at least one from two
/// hardware threads (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (c)).
fn preparation_helpers_rule(view: &FactView<'_>) -> SettingValue {
    let hardware = hardware_threads_of_facts(view);
    let plan = plan_of_facts(view);
    let service = service_retained(view, || &plan);
    let least = crate::preparation::least_helpers(hardware);
    SettingValue::Unsigned(u64::from(
        hardware
            .saturating_sub(service)
            .max(least)
            .min(PREPARATION_HELPERS_MOST),
    ))
}

/// `task.preparation.max_helpers`: `P`.
fn preparation_max_helpers_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(
        hardware_threads_of_facts(view).min(PREPARATION_HELPERS_MOST),
    ))
}

/// The class of the helpers of the screen of loading (`task.preparation.helper_class`): never
/// above the class of the workers of service.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.preparation_helper_class_choice")]
pub enum PreparationClass {
    /// The class of the workers of service (`task.service_class`).
    #[default]
    Service,
    /// Below the default: work that may wait.
    Economy,
    /// The lowest class: work nobody waits for.
    Idle,
}

impl PreparationClass {
    /// The class asked; `None`: the class of the workers of service.
    pub(crate) fn class(self) -> Option<ThreadClass> {
        match self {
            Self::Service => None,
            Self::Economy => Some(ThreadClass::Economy),
            Self::Idle => Some(ThreadClass::Idle),
        }
    }
}

/// The priority of the helpers of play (`task.preparation.in_play_class`): never above the class
/// of the helpers of the screen of loading.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "task.preparation_in_play_class_choice")]
pub enum InPlayClass {
    /// The lowest priority the system lets pose without `unsafe`: `SCHED_IDLE` under Linux and
    /// Android, the class `idle` under macOS and Windows, the lowest of the normal policy under
    /// iOS and iPadOS (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 ter).
    #[default]
    Lowest,
    /// The class `idle`.
    Idle,
    /// The class `economy`.
    Economy,
}

impl InPlayClass {
    /// The class asked; `None`: the lowest of the system.
    pub(crate) fn class(self) -> Option<ThreadClass> {
        match self {
            Self::Lowest => None,
            Self::Idle => Some(ThreadClass::Idle),
            Self::Economy => Some(ThreadClass::Economy),
        }
    }
}

/// Setting default (task.preparation.helper_stack_bytes): 8 MiB, the stack of the main thread by
/// default under Linux and macOS.
pub const PREPARATION_STACK_DECLARED: u64 = 8 * MIB;
/// Setting default (task.preparation.creation_bytes): 2 GiB, what a thread of compilation may use
/// at most (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6 (a)).
pub const CREATION_BYTES_DECLARED: u64 = 2 * GIB;
/// Setting default (task.preparation.creation_floor_bytes): 256 MiB.
pub const CREATION_FLOOR_DECLARED: u64 = 256 * MIB;
/// Setting bound (task.preparation.creation_bytes): 16 MiB at least, the bound of
/// `task.preparation.creation_floor_bytes` too.
pub const CREATION_BYTES_LEAST: u64 = 16 * MIB;
/// Setting bound (task.preparation.creation_bytes): 16 GiB at most, the bound of
/// `task.preparation.creation_floor_bytes` too.
pub const CREATION_BYTES_MOST: u64 = 16 * GIB;

/// The settings of the domain `task.preparation`: the window of preparation, its helpers, the
/// bound of memory and the guard of the image (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7). Each takes
/// effect at the next window but where it says otherwise.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "task.preparation_settings", version = 1, default)]
#[settings(domain = "task.preparation", group = none, check = preparation_valid)]
pub struct TaskPreparationSettings {
    /// The helpers of preparation at the screen of loading: `P − s` by the rule — every hardware
    /// thread permitted the workers of service leave —, at least one from two.
    #[reflect(range(0..=PREPARATION_HELPERS_MOST), unit = "count(threads)")]
    #[setting(default = derived(preparation_helpers_rule, reads = [CPU_LEVELS, CPU_ALLOWED_UNITS, CPU_QUOTA, CPU_OCCUPIED_UNITS, "task.rule.*", TaskSettings::SERVICE_WORKERS_NAME]),
              origin = "fact: cpu.levels", sources = "project, platform, session", writer = author)]
    pub helpers: u32,

    /// The most helpers of a set: `P`, the hardware threads permitted, by the rule. The places of
    /// the helpers are reserved at the start, at least `P`: a ceiling raised past them takes
    /// effect at the next start.
    #[reflect(range(0..=PREPARATION_HELPERS_MOST), unit = "count(threads)")]
    #[setting(default = derived(preparation_max_helpers_rule, reads = [CPU_LEVELS, CPU_ALLOWED_UNITS, CPU_QUOTA]),
              origin = "fact: cpu.levels", sources = "project, platform, session", writer = author)]
    pub max_helpers: u32,

    /// The class of the helpers of the screen of loading: that of the workers of service by
    /// default, never above it; taken at the birth of the set, which a change makes again. Under
    /// Windows, `prompt` with them: a person looks at that screen.
    #[setting(default = PreparationClass::Service, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation, the class of the screen of loading against the utility class under macOS",
              sources = "project, platform", writer = author)]
    pub helper_class: PreparationClass,

    /// The stack of a helper; taken at the birth of its set.
    #[reflect(range(262144..=67108864), unit = "bytes")]
    #[setting(default = PREPARATION_STACK_DECLARED, machine = none,
              origin = "reasoning: the stack of the main thread by default under Linux and macOS, for a driver that compiles on the calling thread",
              sources = "project, platform", writer = author)]
    pub helper_stack_bytes: u64,

    /// The prudent cost of one creation, until a measure lowers it.
    #[reflect(range(CREATION_BYTES_LEAST..=CREATION_BYTES_MOST), unit = "bytes")]
    #[setting(default = CREATION_BYTES_DECLARED, machine = none,
              origin = "reasoning: a thread that compiles pipelines may hold up to 2 GB; no public source gives one per platform",
              sources = "project, platform", writer = author)]
    pub creation_bytes: u64,

    /// The least the measure brings the cost of a creation down to.
    #[reflect(range(CREATION_BYTES_LEAST..=CREATION_BYTES_MOST), unit = "bytes")]
    #[setting(default = CREATION_FLOOR_DECLARED, machine = none,
              origin = "to_measure: bench/pipelines-chargement",
              sources = "project, platform", writer = author)]
    pub creation_floor_bytes: u64,

    /// The creations the measured peak per creation is a p95 of.
    #[reflect(range(4..=4096), unit = "count(creations)")]
    #[setting(default = 32, machine = none,
              origin = "reasoning: a few seconds of creations at a screen of loading",
              sources = "project, platform", writer = author)]
    pub measure_window: u32,

    /// The margin added to the measured p95, in thousandths.
    #[reflect(range(0..=4000), unit = "count(thousandths)")]
    #[setting(default = 500, machine = none,
              origin = "reasoning: the peak of /proc/self/status is said inaccurate by proc_pid_status(5); half again covers the gap",
              sources = "project, platform", writer = author)]
    pub measure_margin_permille: u32,

    /// The period of the samples of the resident memory, only while creations are in flight.
    #[reflect(range(1..=1000), unit = "ms")]
    #[setting(default = 10, machine = none,
              origin = "reasoning: a creation lasts from 1 to more than 100 ms",
              sources = "project, platform", writer = author)]
    pub memory_sample_ms: u32,

    /// The share of the memory allowed the creations may hold, in thousandths.
    #[reflect(range(100..=1000), unit = "count(thousandths)")]
    #[setting(default = 500, machine = none,
              origin = "reasoning: half the memory allowed, the rest to the game",
              sources = "project, platform", writer = author)]
    pub memory_share_permille: u32,

    /// The share of the helpers kept under the pressure `warning`, in thousandths.
    #[reflect(range(0..=1000), unit = "count(thousandths)")]
    #[setting(default = 500, machine = none,
              origin = "reasoning: half, until the pressure falls",
              sources = "project, platform", writer = author)]
    pub warning_share_permille: u32,

    /// How many helpers take steps in play: `off` on every platform the bench did not measure.
    #[setting(default = InPlayMode::Off, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation: a mode is turned on per platform where C-6 holds and the image is not worse than helpers off",
              sources = "project, platform", writer = author)]
    pub in_play_mode: InPlayMode,

    /// The share of the hardware threads `guarded_all` takes at most, in thousandths.
    #[reflect(range(0..=1000), unit = "count(thousandths)")]
    #[setting(default = 1000, machine = none,
              origin = "reasoning: every hardware thread, the guard setting the number",
              sources = "project, platform", writer = author)]
    pub in_play_share_permille: u32,

    /// The priority of the helpers of play: the lowest of the system by default, never above
    /// the class of the helpers of the screen of loading; taken at the birth of the set.
    #[setting(default = InPlayClass::Lowest, machine = none,
              origin = "reasoning: in play, the image passes first",
              sources = "project, platform", writer = author)]
    pub in_play_class: InPlayClass,

    /// The slack past the period after which the guard says a stage late.
    #[reflect(range(0..=10000), unit = "us")]
    #[setting(default = 500, machine = none,
              origin = "reasoning: the margin of C-6 (docs/regles/05-criteres-chiffres.md)",
              sources = "project, platform", writer = author)]
    pub guard_slack_us: u32,

    /// The measures the trend « helpers off » of a stage is a p95 of.
    #[reflect(range(8..=4096), unit = "count(images)")]
    #[setting(default = 240, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation",
              sources = "project, platform", writer = author)]
    pub guard_baseline_images: u32,

    /// How far past its trend a late stage must be to be blamed on the helpers, in thousandths.
    #[reflect(range(0..=10000), unit = "count(thousandths)")]
    #[setting(default = 100, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation",
              sources = "project, platform", writer = author)]
    pub guard_blame_permille: u32,

    /// How long the guard keeps a level that failed, and the calm it waits for before it tries
    /// above the last level held.
    #[reflect(range(1000..=3600000), unit = "ms")]
    #[setting(default = 60000, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation",
              sources = "project, platform", writer = author)]
    pub guard_memory_ms: u32,

    /// The factor a failure repeated at the level that failed lowers it by, in thousandths.
    #[reflect(range(1..=999), unit = "count(thousandths)")]
    #[setting(default = 750, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation",
              sources = "project, platform", writer = author)]
    pub guard_fail_factor_permille: u32,

    /// The calm measures after which the guard climbs.
    #[reflect(range(1..=4096), unit = "count(images)")]
    #[setting(default = 60, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation",
              sources = "project, platform", writer = author)]
    pub guard_climb_images: u32,

    /// The share of the ceiling the guard climbs by under the last level held, in thousandths.
    #[reflect(range(1..=1000), unit = "count(thousandths)")]
    #[setting(default = 125, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation",
              sources = "project, platform", writer = author)]
    pub guard_climb_permille: u32,

    /// How far the mean work of the stage of output must move from the load of the last probe
    /// or blame, in thousandths, for the guard to read a change of the load — a change of the
    /// stages that report is one too —: converged, it probes above the last level held only on
    /// such a change.
    #[reflect(range(0..=10000), unit = "count(thousandths)")]
    #[setting(default = 200, machine = none,
              origin = "to_measure: bench/ordonnanceur, part preparation",
              sources = "project, platform", writer = author)]
    pub guard_load_change_permille: u32,

    /// Under Linux, where the group of control is delegated to the process, the helpers of play
    /// join a threaded sub-group of `cpu.idle = 1`; `off` keeps `SCHED_IDLE` alone.
    #[setting(default = AutoOff::Auto, machine = none,
              origin = "reasoning: cpu.idle is the pendant of SCHED_IDLE for a group (Control Group v2)",
              sources = "project, platform", writer = author)]
    pub linux_cgroup_idle: AutoOff,
}

/// The reason a class of play above the class of the screen of loading is refused.
const IN_PLAY_CLASS_REASON: &str =
    "the helpers of play never take a class above the helpers of the screen of loading";

/// The class of play never above the class of the screen of loading (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (b)):
/// the rule of the classes asked written once, for the set and for the scheduler.
pub(crate) fn in_play_class_valid(
    loading: Option<ThreadClass>,
    in_play: Option<ThreadClass>,
) -> Result<(), CombinationError> {
    match (loading, in_play) {
        (Some(loading), Some(in_play)) if in_play.priority() > loading.priority() => {
            Err(CombinationError {
                settings: &[
                    TaskPreparationSettings::HELPER_CLASS_NAME,
                    TaskPreparationSettings::IN_PLAY_CLASS_NAME,
                ],
                reason: IN_PLAY_CLASS_REASON,
            })
        }
        _ => Ok(()),
    }
}

/// The set `task.preparation`: the class of play not above that of the screen of loading.
fn preparation_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let loading =
        PreparationClass::from_value(&set.read(TaskPreparationSettings::HELPER_CLASS.field))
            .unwrap_or_default();
    let in_play = InPlayClass::from_value(&set.read(TaskPreparationSettings::IN_PLAY_CLASS.field))
        .unwrap_or_default();
    in_play_class_valid(loading.class(), in_play.class())?;
    creation_floor_valid(
        set.read(TaskPreparationSettings::CREATION_FLOOR_BYTES.field)
            .as_unsigned(),
        set.read(TaskPreparationSettings::CREATION_BYTES.field)
            .as_unsigned(),
    )
}

/// The reason a floor of the cost of a creation past that cost is refused.
const CREATION_FLOOR_REASON: &str =
    "the floor of the cost of a creation never passes its prudent cost";

/// `task.preparation.creation_floor_bytes` never past `task.preparation.creation_bytes`: the
/// measure lowers the estimate between the two (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13). A value absent is not judged.
pub(crate) fn creation_floor_valid(
    floor: Option<u64>,
    cost: Option<u64>,
) -> Result<(), CombinationError> {
    match (floor, cost) {
        (Some(floor), Some(cost)) if floor > cost => Err(CombinationError {
            settings: &[
                TaskPreparationSettings::CREATION_FLOOR_BYTES_NAME,
                TaskPreparationSettings::CREATION_BYTES_NAME,
            ],
            reason: CREATION_FLOOR_REASON,
        }),
        _ => Ok(()),
    }
}

/// The threshold of return stays under the factor, and an interrupted loop lasts more than
/// the duration expected (§3.25 point 3, REG-6).
fn throttle_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let real = |field| set.read(field).as_float();
    factors_valid(
        real(TaskThrottleSettings::SLOWDOWN_FACTOR.field),
        real(TaskThrottleSettings::RELEASE_FACTOR.field),
    )?;
    interrupt_valid(real(TaskThrottleSettings::LEVEL_INTERRUPT_FACTOR.field))?;
    calibration_runs_valid(
        set.read(TaskThrottleSettings::CALIBRATION_RUNS.field)
            .as_unsigned(),
    )
}

/// The threshold of return under the factor of the probe.
pub(crate) fn factors_valid(
    slowdown: Option<f64>,
    release: Option<f64>,
) -> Result<(), CombinationError> {
    if let (Some(slowdown), Some(release)) = (slowdown, release)
        && release >= slowdown
    {
        return Err(CombinationError {
            settings: &[
                TaskThrottleSettings::RELEASE_FACTOR_NAME,
                TaskThrottleSettings::SLOWDOWN_FACTOR_NAME,
            ],
            reason: "the threshold of return must stay under the factor of the probe",
        });
    }
    Ok(())
}

/// An interrupted loop lasts strictly more than the duration expected.
pub(crate) fn interrupt_valid(factor: Option<f64>) -> Result<(), CombinationError> {
    if factor.is_some_and(|factor| factor <= 1.0) {
        return Err(CombinationError {
            settings: &[TaskThrottleSettings::LEVEL_INTERRUPT_FACTOR_NAME],
            reason: "an interrupted loop lasts strictly more than the duration expected",
        });
    }
    Ok(())
}

/// The runs of a length of the probe: an odd count, which has a middle (an even one, a
/// multiple of the two halves of a median, has none).
pub(crate) fn calibration_runs_valid(runs: Option<u64>) -> Result<(), CombinationError> {
    if runs.is_some_and(|runs| runs.is_multiple_of(u64::from(t3dd_base::noise::MEDIAN_HALVES))) {
        return Err(CombinationError {
            settings: &[TaskThrottleSettings::CALIBRATION_RUNS_NAME],
            reason: "the runs of a length are an odd count, so that their median is a duration measured",
        });
    }
    Ok(())
}

/// The lengths of the loop of the probe a calibration chooses among: the least no longer
/// than the most. The registry gives both from the one setting `task.throttle.probe_iterations`
/// (one length, or its whole range), which never breaks this; a configuration written by
/// hand holds two values, judged here (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22).
pub(crate) fn iterations_valid(least: u32, most: u32) -> Result<(), CombinationError> {
    if least > most {
        return Err(CombinationError {
            settings: &[TaskThrottleSettings::PROBE_ITERATIONS_NAME],
            reason: "the least length of the loop of the probe is no longer than the most",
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
    #[setting(default = 2_000, machine = none,
              origin = "measure: prep-ordonnanceur E, commit 51bdf39: a reread in 2.96 us at p99",
              sources = "platform", writer = author)]
    pub reread_interval_ms: u32,

    /// Two cores whose capacities (or highest frequencies) are within this ratio of each
    /// other share a level, where the system gives numbers and not the names of its levels
    /// (Linux, Android): the cores of one level stand a few hundredths apart, the levels of a
    /// hybrid processor a quarter or more.
    #[reflect(range(0.5..=0.99), unit = "ratio")]
    #[setting(default = 0.9, machine = none,
              origin = "reasoning: the favoured cores of one level stand a few hundredths apart, the levels of a hybrid processor a quarter or more",
              sources = "project, platform", writer = author,
              takes_effect = reload(resource("topology"), reason = "read when the topology is read: at start, then at each reread"))]
    pub same_level_ratio: f64,
}

/// Setting bound (task.topology.reread_interval_ms): the least interval of rereading but 0
/// (§9), held by the check of the set (REG-6). Seen in the crate only:
/// its module is private, and the crate gives it as `ThrottleConfig::SHORTEST_INTERVAL`.
pub const REREAD_INTERVAL_LEAST_MS: u64 = 500;

/// The refusal of a shorter interval of rereading, with the range it admits, the number read
/// from `REREAD_INTERVAL_LEAST_MS` when this compiles: the text never copies it (REG-6,
/// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (b)).
const REREAD_INTERVAL_REASON: &str = {
    match core::str::from_utf8(&REREAD_REASON_BYTES) {
        Ok(reason) => reason,
        Err(_) => panic!("the refusal of the interval is text"),
    }
};

/// The words of the refusal before the number.
const REREAD_REASON_HEAD: &[u8] = b"the interval of rereading is 0, or at least ";
/// The words of the refusal after the number.
const REREAD_REASON_TAIL: &[u8] = b" ms";

/// The digits of `REREAD_INTERVAL_LEAST_MS` in decimal, by the one writer of the decimals of
/// the engine (`t3dd_base::write_unsigned_decimal`).
const REREAD_LEAST_DIGITS: usize = {
    let mut digits = [0; t3dd_base::DECIMAL_64_BYTES];
    t3dd_base::write_unsigned_decimal(REREAD_INTERVAL_LEAST_MS, &mut digits)
};

/// The bytes of the refusal of a shorter interval.
const REREAD_REASON_LENGTH: usize =
    REREAD_REASON_HEAD.len() + REREAD_LEAST_DIGITS + REREAD_REASON_TAIL.len();

/// The refusal of a shorter interval, in bytes: its head, the number, its tail.
const REREAD_REASON_BYTES: [u8; REREAD_REASON_LENGTH] = {
    let mut bytes = [0; REREAD_REASON_LENGTH];
    let mut at = 0;
    while at < REREAD_REASON_HEAD.len() {
        bytes[at] = REREAD_REASON_HEAD[at];
        at += 1;
    }
    let (_, number) = bytes.split_at_mut(REREAD_REASON_HEAD.len());
    let digits = t3dd_base::write_unsigned_decimal(REREAD_INTERVAL_LEAST_MS, number);
    let mut tail = 0;
    while tail < REREAD_REASON_TAIL.len() {
        bytes[REREAD_REASON_HEAD.len() + digits + tail] = REREAD_REASON_TAIL[tail];
        tail += 1;
    }
    bytes
};

/// An interval of rereading is 0 or at least `REREAD_INTERVAL_LEAST_MS`.
fn topology_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    reread_interval_valid(
        set.read(TaskTopologySettings::REREAD_INTERVAL_MS.field)
            .as_unsigned()
            .map(|ms| NanoDuration::from_millis(ms).0),
    )
}

/// The interval of rereading, in nanoseconds, compared without rounding: 0, or at least
/// `REREAD_INTERVAL_LEAST_MS`.
pub(crate) fn reread_interval_valid(interval_ns: Option<u64>) -> Result<(), CombinationError> {
    let least = NanoDuration::from_millis(REREAD_INTERVAL_LEAST_MS).0;
    if interval_ns.is_some_and(|ns| ns != 0 && ns < least) {
        return Err(CombinationError {
            settings: &[TaskTopologySettings::REREAD_INTERVAL_MS_NAME],
            reason: REREAD_INTERVAL_REASON,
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
    /// `task.priming.*`.
    pub priming: TaskPrimingSettings,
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
    /// `task.rule.*`.
    pub rule: TaskRuleSettings,
    /// `task.job_slots.*`.
    pub job_slots: TaskJobSlotsSettings,
    /// `task.global_queue_slots.*`.
    pub global_queue_slots: TaskGlobalQueueSlotsSettings,
    /// `task.fixed_task_slots.*`.
    pub fixed_task_slots: TaskFixedTaskSlotsSettings,
    /// `task.noise.*`.
    pub noise: TaskNoiseSettings,
    /// `task.spin.*`, fixed by the build.
    pub spin: TaskSpinSettings,
    /// `task.threads.*`.
    pub threads: TaskThreadsSettings,
    /// `task.preparation.*`.
    pub preparation: TaskPreparationSettings,
}

/// Declares every set `task.*` in `builder`: the facade calls it with the sets of the
/// foundation.
///
/// # Errors
///
/// What the builder refuses (a name declared twice).
pub fn declare_sets(builder: &mut SettingsBuilder) -> Result<(), SettingsError> {
    for decl in TASK_SETS {
        builder.add_set(TASK_MODULE, decl)?;
    }
    Ok(())
}

/// Every set `task.*` this crate declares, in the order `declare_sets` inscribes them: the
/// list a host reads, never copied.
pub const TASK_SETS: &[&SettingSetDecl] = &[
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
    TaskPrimingSettings::DECL,
    TaskBackgroundSettings::DECL,
    TaskStealSettings::DECL,
    TaskPerfHintSettings::DECL,
    TaskEditorSettings::DECL,
    TaskThrottleSettings::DECL,
    TaskPanicSettings::DECL,
    TaskTopologySettings::DECL,
    TaskTestSettings::DECL,
    TaskRuleSettings::DECL,
    TaskJobSlotsSettings::DECL,
    TaskGlobalQueueSlotsSettings::DECL,
    TaskFixedTaskSlotsSettings::DECL,
    TaskNoiseSettings::DECL,
    TaskSpinSettings::DECL,
    TaskThreadsSettings::DECL,
    TaskPreparationSettings::DECL,
];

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

/// A setting in milliseconds, as a duration.
fn millis(value: u32) -> NanoDuration {
    NanoDuration::from_millis(u64::from(value))
}

/// What the scheduler runs with that is no setting of this crate (§9): the arena of each
/// participant (`memory.arena.*`), the facts `clock.resolution_ns` and `host.kind`, the
/// period of the image and `job.max_running`. The facade gives them; `apply_to` keeps those a
/// configuration holds.
#[derive(Clone, Copy)]
struct OtherDomains {
    arena_initial_bytes: Option<usize>,
    arena_retention: t3dd_alloc::settings::ArenaRetention,
    arena_high_water_window: NanoDuration,
    clock_resolution: NanoDuration,
    host_kind: Option<HostKind>,
    initial_frame_period: Option<NanoDuration>,
    command_places: u32,
}

impl OtherDomains {
    /// Their values before the facade gives any: the rule of the arena on the page read,
    /// the policy of the arenas in force, a clock of one nanosecond, no kind of host, no
    /// period of the image, the default of `job.max_running`.
    fn before_the_facade() -> Self {
        let arena = t3dd_alloc::settings::arena_policy_in_force();
        Self {
            arena_initial_bytes: None,
            arena_retention: arena.retention,
            arena_high_water_window: arena.high_water_window,
            clock_resolution: NanoDuration(1),
            host_kind: None,
            initial_frame_period: None,
            command_places: t3dd_command::settings::defaults::JOB_MAX_RUNNING,
        }
    }

    /// The values `config` holds.
    fn of(config: &SchedulerConfig) -> Self {
        Self {
            arena_initial_bytes: config.arena_initial_bytes,
            arena_retention: config.arena_retention,
            arena_high_water_window: config.arena_high_water_window,
            clock_resolution: config.clock_resolution,
            host_kind: config.host_kind,
            initial_frame_period: config.initial_frame_period,
            command_places: config.jobs.command_places,
        }
    }
}

impl TaskSettingSets {
    /// Writes the settings `task.*` into `config` (§9, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6): a setting whose
    /// default is a rule of the machine reaches the scheduler only when `authored(name)` says
    /// a source other than the declared default gave it — the scheduler resolves the rule
    /// itself, on the topology it reads, otherwise. `task.service_class` reaches it as the
    /// registry resolved it, authored or not — its rule reads the fact `host.kind` —, lifted to
    /// `task.service_class_floor`. What is not a setting of this crate (`memory.arena.*`, the
    /// facts `clock.resolution_ns` and `host.kind`, the period of the image, `job.max_running`)
    /// is left as `config` holds it.
    pub fn apply_to(&self, config: &mut SchedulerConfig, authored: &dyn Fn(&str) -> bool) {
        *config = self.config(authored, OtherDomains::of(config));
    }

    /// The configuration of these values, none written by an author, the values of the other
    /// domains at theirs: what `SchedulerConfig::default()` gives on the declared defaults.
    /// No registry resolved the class of service: the scheduler takes the rule of its host
    /// (`service_class_of_host`, lifted to `service_class_floor_of_system`), the ones the settings
    /// derive. Nor the classes that follow the system: their rules are applied here.
    pub(crate) fn defaults_config(&self) -> SchedulerConfig {
        let system = SystemKind::current();
        SchedulerConfig {
            service_class: None,
            timekeeper_class: timekeeper_class_of_system(system).class(),
            waited_class: waited_class_of_system(system).class(),
            dedicated_class: link_class_of_system(system).class(),
            ..self.config(&|_| false, OtherDomains::before_the_facade())
        }
    }

    /// The whole configuration: every field written here, once, from the settings and from
    /// `other`.
    fn config(&self, authored: &dyn Fn(&str) -> bool, other: OtherDomains) -> SchedulerConfig {
        let task = &self.task;
        SchedulerConfig {
            frame_workers: count(
                authored(TaskSettings::FRAME_WORKERS_NAME),
                task.frame_workers,
            ),
            service_workers: count(
                authored(TaskSettings::SERVICE_WORKERS_NAME),
                task.service_workers,
            ),
            max_blocking: count(
                authored(TaskServiceSettings::MAX_BLOCKING_NAME),
                self.service.max_blocking,
            ),
            max_participants: count(
                authored(TaskSettings::MAX_PARTICIPANTS_NAME),
                task.max_participants,
            ),
            attached_participants_max: task.attached_participants_max,
            worker_rules: self.rule.rules(),
            global_queue_slots: count(
                authored(TaskSettings::GLOBAL_QUEUE_SLOTS_NAME),
                task.global_queue_slots,
            ),
            global_queue_rule: self.global_queue_slots.rule(),
            fixed_task_slots: count(
                authored(TaskSettings::FIXED_TASK_SLOTS_NAME),
                task.fixed_task_slots,
            ),
            fixed_task_rule: self.fixed_task_slots.rule(),
            boxed_task_slots: count(
                authored(TaskSettings::BOXED_TASK_SLOTS_NAME),
                task.boxed_task_slots,
            ),
            pin_workers: authored_or(authored(TaskSettings::PIN_WORKERS_NAME), task.pin_workers),
            local_queue_slots: task.local_queue_slots,
            attached_inbox_slots: task.attached_inbox_slots,
            frame_class: task.frame_class.class(),
            conductor_class: task.conductor_class.class(),
            timekeeper_class: task.timekeeper_class.class(),
            waited_workers: task.waited_workers,
            waited_class: task.waited_class.class(),
            waited_job_budget_ms: task.waited_job_budget_ms,
            // The class the registry resolved, authored or not, lifted to its floor
            // (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
            service_class: Some(lifted_to_floor(
                task.service_class.class(),
                task.service_class_floor.class(),
            )),
            dedicated_class: self.dedicated_class.link.class(),
            peripheral_class: self.dedicated_class.peripheral.class(),
            peripheral_clock_class: self.dedicated_class.peripheral_clock.class(),
            realtime_audio_fallback_class: task.realtime_audio_fallback_class.class(),
            service_helps_frame: if authored(TaskSettings::SERVICE_HELPS_FRAME_NAME) {
                match task.service_helps_frame {
                    ServiceHelps::Steal => Choice::On,
                    ServiceHelps::Never => Choice::Off,
                }
            } else {
                Choice::Auto
            },
            tail_fast_only: task.tail_fast_only.choice(),
            steal_domain_first: self.steal.domain_first,
            spin_ratio_frame: self.spin_ratio.frame,
            spin_ratio_service: authored_or(
                authored(TaskSpinRatioSettings::SERVICE_NAME),
                self.spin_ratio.service,
            ),
            spin_max_fraction: task.spin_before_sleep_max_fraction,
            spin_round_trips: self.spin_calibration.round_trips,
            spin_max_dispersion: self.spin_calibration.max_dispersion,
            spin_fallback_percentile: self.spin_calibration.fallback_percentile,
            spin_calibration_max: millis(self.spin_calibration.max_ms),
            service_start_wait: millis(self.service.start_wait_ms),
            spins_before_yield: task.spins_before_yield,
            wake_policy: task.wake_policy,
            wake_burst_ratio: task.wake_burst_ratio,
            max_searching_ratio: task.max_searching_ratio,
            steal_retries: task.steal_retries,
            batch_budget_fraction: task.batch_budget_fraction,
            background_step_budget_fraction: task.background_step_budget_fraction,
            frame_helps_background: task.frame_helps_background,
            counters: task.counters,
            overflow_report_interval: millis(task.overflow_report_interval_ms),
            stack_bytes_frame: bytes(self.stack.frame),
            stack_bytes_service: bytes(self.stack.service),
            stack_bytes_dedicated: bytes(self.dedicated_stack.link),
            stack_bytes_peripheral: bytes(self.dedicated_stack.peripheral),
            stack_bytes_peripheral_clock: bytes(self.dedicated_stack.peripheral_clock),
            max_dedicated_threads: task.max_dedicated_threads,
            threads_per_place: self.threads.per_place,
            perf_hint: task.perf_hint == AutoOff::Auto,
            perf_hint_queue_slots: self.perf_hint.queue_slots,
            perf_hint_wake_fill_fraction: self.perf_hint.wake_fill_fraction,
            same_level_ratio: self.topology.same_level_ratio,
            arena_initial_bytes: other.arena_initial_bytes,
            arena_retention: other.arena_retention,
            arena_high_water_window: other.arena_high_water_window,
            clock_resolution: other.clock_resolution,
            host_kind: other.host_kind,
            initial_frame_period: other.initial_frame_period,
            throttle: self.throttle_config(authored),
            graph: self.graph_config(),
            lanes: LaneConfig {
                max_lanes: task.max_lanes,
                max_lane_capacity: task.max_lane_capacity,
            },
            timers: TimerConfig {
                max_timers: task.max_timers,
                tolerance_fraction: self.timer.tolerance_fraction,
                service_timer_slack_us: self.service.timer_slack_us,
            },
            priming_max_entries: self.priming.max_entries,
            jobs: JobConfig {
                job_slots: count(authored(TaskSettings::JOB_SLOTS_NAME), task.job_slots),
                job_slots_rule: self.job_slots.rule(),
                command_places: other.command_places,
                step_overruns_before_demotion: task.step_overruns_before_demotion,
                respect_energy: self.background.respect_energy,
                pause_at_thermal: self.background.pause_at_thermal.level(),
            },
            preparation: self.preparation_config(authored),
        }
    }

    /// The window of preparation (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7).
    fn preparation_config(&self, authored: &dyn Fn(&str) -> bool) -> PreparationConfig {
        let preparation = &self.preparation;
        PreparationConfig {
            helpers: count(
                authored(TaskPreparationSettings::HELPERS_NAME),
                preparation.helpers,
            ),
            max_helpers: count(
                authored(TaskPreparationSettings::MAX_HELPERS_NAME),
                preparation.max_helpers,
            ),
            helper_class: preparation.helper_class.class(),
            helper_stack_bytes: bytes(preparation.helper_stack_bytes),
            creation_bytes: preparation.creation_bytes,
            creation_floor_bytes: preparation.creation_floor_bytes,
            measure_window: preparation.measure_window,
            measure_margin_permille: preparation.measure_margin_permille,
            memory_sample: millis(preparation.memory_sample_ms),
            memory_share_permille: preparation.memory_share_permille,
            warning_share_permille: preparation.warning_share_permille,
            in_play_mode: preparation.in_play_mode,
            in_play_mode_written: authored(TaskPreparationSettings::IN_PLAY_MODE_NAME),
            in_play_share_permille: preparation.in_play_share_permille,
            in_play_class: preparation.in_play_class.class(),
            guard: GuardConfig {
                slack: NanoDuration(u64::from(preparation.guard_slack_us) * NS_PER_US),
                baseline_images: preparation.guard_baseline_images,
                blame_permille: preparation.guard_blame_permille,
                memory: millis(preparation.guard_memory_ms),
                fail_factor_permille: preparation.guard_fail_factor_permille,
                climb_images: preparation.guard_climb_images,
                climb_permille: preparation.guard_climb_permille,
                load_change_permille: preparation.guard_load_change_permille,
            },
            linux_cgroup_idle: preparation.linux_cgroup_idle == AutoOff::Auto,
        }
    }

    /// The speed probe and the measure of the ratio of the levels.
    fn throttle_config(&self, authored: &dyn Fn(&str) -> bool) -> ThrottleConfig {
        let throttle = &self.throttle;
        // An author's length: the calibration takes it as it is; none, it calibrates within
        // the bounds of the setting.
        let lengths = TaskThrottleSettings::PROBE_ITERATIONS_RANGE;
        let (least_iterations, most_iterations) = match throttle.probe_iterations {
            Some(iterations) => (iterations, iterations),
            None => (*lengths.start(), *lengths.end()),
        };
        ThrottleConfig {
            probe: throttle.probe == AutoOff::Auto,
            interval: millis(self.topology.reread_interval_ms),
            most_iterations,
            least_iterations,
            min_resolution_multiple: throttle.min_resolution_multiple,
            calibration_runs: throttle.calibration_runs,
            slowdown_factor: probe_value(
                authored(TaskThrottleSettings::SLOWDOWN_FACTOR_NAME),
                throttle.slowdown_factor,
            ),
            release_factor: probe_value(
                authored(TaskThrottleSettings::RELEASE_FACTOR_NAME),
                throttle.release_factor,
            ),
            factor_margin: throttle.factor_margin,
            level_ratio: probe_value(
                authored(TaskThrottleSettings::LEVEL_RATIO_NAME),
                throttle.level_ratio,
            ),
            level_calibration: millis(throttle.level_calibration_ms),
            level_interrupt_factor: throttle.level_interrupt_factor,
            level_least_durations: throttle.level_least_durations,
            noise: self.noise.rule(),
            confirmations: throttle.confirmations,
            max_probe_age: authored_or(
                authored(TaskThrottleSettings::MAX_PROBE_AGE_MS_NAME),
                millis(throttle.max_probe_age_ms),
            ),
            max_probe_age_intervals: throttle.max_probe_age_intervals,
            confined_probes: throttle.confined_probes,
        }
    }

    /// The graphs.
    fn graph_config(&self) -> GraphConfig {
        let task = &self.task;
        GraphConfig {
            graphs_initial: self.graphs.initial,
            graphs_limit: self.graphs.limit,
            ports_max: self.ports.max,
            inline_plans_max: task.inline_plans_max,
            batches_per_participant: task.batches_per_participant,
            min_blocks_per_batch: task.min_blocks_per_batch,
            chain_exclusive: task.chain_exclusive,
            wake_worth_ratio: task.wake_worth_ratio,
            cost_learning_weight: task.cost_learning_weight,
            cost_sample_period: task.cost_sample_period,
            node_timing: task.node_timing,
            panic_on_system: match self.panic.on_system {
                OnPanic::Suspend => PanicPolicy::Suspend,
                OnPanic::Stop => PanicPolicy::Stop,
            },
            capture_backtrace: self.panic.capture_backtrace,
            shuffle_seed: self.test.shuffle_seed,
        }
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
    use t3dd_settings::{FactSet, FactValue};

    use super::*;

    fn level(name: &str, available: u32, max: u32) -> CpuLevel {
        CpuLevel {
            name: t3dd_base::test_support::name_key(name),
            available,
            max,
            l1d_bytes: 0,
            l2_bytes: 0,
            cores_per_l2: 0,
            threads_per_core: 0,
            available_cores: 0,
            frame_workers: 0,
        }
    }

    fn facts(levels: Vec<CpuLevel>, os: &str) -> FactSet {
        FactSet::new()
            .with(CPU_LEVELS, FactValue::Levels(levels.into_boxed_slice()))
            .with(OS, FactValue::Text(os.into()))
    }

    /// The two settings of the build say the constants the loops were built with, whatever the
    /// defaults. Fault seen failing, on a build at `T3DD_TASK_SPIN_CLOCK_READ_EVERY=most` and
    /// `T3DD_TASK_THROTTLE_PROBE_PIECES=most`: they said the defaults. The step `build-settings`
    /// of `tools/check.sh` plays it at both bounds of both variables, the second because this
    /// crate shows the setting `t3dd_topology` compiles (issue 55); the default build compiles
    /// the defaults, and
    /// `a_setting_of_the_build_answers_the_value_compiled` of `t3dd_settings` proves there that a
    /// setting of the build shows its value compiled.
    #[test]
    fn the_settings_of_the_build_say_the_constants_compiled() {
        let spin = TaskSpinSettings::default().clock_read_every;
        assert_eq!(spin, u64::from(SPIN_CLOCK_READ_EVERY));
        let pieces = TaskThrottleSettings::default().probe_pieces;
        assert_eq!(pieces, u64::from(t3dd_topology::PROBE_PIECES));
    }

    /// The cores permitted and the units of each level of the machine `levels` describe.
    fn cores_and_units(levels: Vec<CpuLevel>) -> Vec<(u16, u16)> {
        let facts = facts(levels, "linux");
        let Some(topology) = topology_of_facts(&FactView::of_facts(&facts, READS)) else {
            panic!("these levels describe a machine");
        };
        topology
            .levels()
            .iter()
            .map(|level| (level.cores_permitted, level.units_permitted))
            .collect()
    }

    /// Levels described by hand count their cores, each by its own threads per core, and the
    /// rule of the workers counts those cores. Fault seen failing: every unit was a core, eight
    /// cores of two threads giving the workers of sixteen cores.
    #[test]
    fn levels_given_count_their_cores_by_their_threads() {
        let of = |name, available, max, threads_per_core| CpuLevel {
            threads_per_core,
            ..level(name, available, max)
        };
        assert_eq!(cores_and_units(vec![of("all", 16, 16, 2)]), [(8, 16)]);
        // A machine of two kinds of cores: those of the first level alone have two threads.
        let mixed = vec![of("fast", 16, 16, 2), of("slow", 8, 8, 1)];
        assert_eq!(cores_and_units(mixed.clone()), [(8, 16), (8, 8)]);
        let mixed = facts(mixed, "linux");
        let plan = plan_of_facts(&FactView::of_facts(&mixed, READS));
        assert_eq!((plan.units, plan.fast_units), (16, 8));
        // An odd count of units: a core of which one thread alone is permitted is a core.
        assert_eq!(cores_and_units(vec![of("all", 5, 16, 2)]), [(3, 5)]);
        // Not said, a unit is a core, as in a fact written before this field.
        assert_eq!(cores_and_units(vec![of("all", 16, 16, 0)]), [(16, 16)]);
    }

    /// A mask that leaves one thread of each core leaves as many cores as units: the level says
    /// so, the units alone do not.
    #[test]
    fn a_mask_of_one_thread_per_core_keeps_its_cores() {
        let masked = CpuLevel {
            threads_per_core: 2,
            available_cores: 4,
            ..level("all", 4, 8)
        };
        assert_eq!(cores_and_units(vec![masked]), [(4, 4)]);
    }

    /// A level the process may not use stays described, with no core of it counted, and leaves the
    /// others as they are. Fault seen failing: the whole machine fell back to one unit.
    #[test]
    fn a_level_closed_to_the_process_leaves_the_others() {
        let levels = || vec![level("fast", 0, 8), level("slow", 4, 4)];
        assert_eq!(cores_and_units(levels()), [(0, 0), (4, 4)]);
        let facts = facts(levels(), "linux");
        assert_eq!(plan_of_facts(&FactView::of_facts(&facts, READS)).units, 4);
    }

    const READS: &[&str] = &[
        CPU_LEVELS,
        CPU_ALLOWED_UNITS,
        CPU_QUOTA,
        CPU_OCCUPIED_UNITS,
        OS,
        CPU_LEVEL_RATIO,
        HOST_KIND,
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

    /// The share of the quota is taken of the units in use, those the levels are described with.
    /// Fault seen failing: a level said with more units available than it has gave half of the
    /// units said, so no limit at all.
    #[test]
    fn a_quota_is_a_share_of_the_units_in_use() {
        let halved =
            facts(vec![level("all", 16, 8)], "linux").with(CPU_QUOTA, FactValue::Float(0.5));
        assert_eq!(plan_of_facts(&FactView::of_facts(&halved, READS)).units, 4);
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
        .with(CPU_QUOTA, FactValue::Float(0.5));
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
            SettingValue::Unsigned(u64::from(TaskGlobalQueueSlotsSettings::LEAST_DEFAULT))
        );
        assert_eq!(level_ratio_setting_rule(&view), SettingValue::Empty);
    }

    #[test]
    fn service_class_follows_system_and_levels() {
        let systems = [
            ("macos", SystemKind::MacOs),
            ("ios", SystemKind::AppleMobile),
            ("linux", SystemKind::Linux),
            ("android", SystemKind::Android),
            ("windows", SystemKind::Windows),
            ("web", SystemKind::Web),
        ];
        for (os, system) in systems {
            for host in HostKind::ALL {
                let images = matches!(host, HostKind::Game | HostKind::Editor);
                let one = facts(vec![level("all", 8, 8)], os)
                    .with(HOST_KIND, FactValue::Text(host.as_str().into()));
                let two = facts(vec![level("p", 4, 4), level("e", 4, 4)], os)
                    .with(HOST_KIND, FactValue::Text(host.as_str().into()));
                let alone = if system == SystemKind::Windows {
                    ServiceClass::Prompt
                } else {
                    ServiceClass::Standard
                };
                let slower = if system == SystemKind::Windows {
                    ServiceClass::Prompt
                } else if images && system == SystemKind::MacOs {
                    ServiceClass::Idle
                } else {
                    ServiceClass::Economy
                };
                assert_eq!(
                    service_class_setting_rule(&FactView::of_facts(&one, READS)),
                    alone.to_value(),
                    "{os}, {host:?}, one level"
                );
                assert_eq!(
                    service_class_setting_rule(&FactView::of_facts(&two, READS)),
                    slower.to_value(),
                    "{os}, {host:?}, two levels"
                );
            }
        }
        // The kind of the host absent: a host that plays images.
        let unknown = facts(vec![level("p", 4, 4), level("e", 4, 4)], "macos");
        assert_eq!(
            service_class_setting_rule(&FactView::of_facts(&unknown, READS)),
            ServiceClass::Idle.to_value()
        );
        assert_eq!(service_class_rule(SystemKind::MacOs, 2), ThreadClass::Idle);
    }

    #[test]
    fn a_host_without_frames_never_takes_idle() {
        let systems = [
            SystemKind::MacOs,
            SystemKind::AppleMobile,
            SystemKind::Linux,
            SystemKind::Android,
            SystemKind::Windows,
            SystemKind::Web,
            SystemKind::Other,
        ];
        for system in systems {
            for levels in 1..=4 {
                assert_ne!(
                    service_class_of_host(system, levels, false),
                    ThreadClass::Idle,
                    "{system:?}, {levels} levels"
                );
            }
        }
    }

    /// The classes the rules of each system give leave the waited worker its thread, whatever the
    /// kind of the host, on a machine with slower levels; under Windows on one level too. Fault
    /// seen failing: the service at `prompt` taken off `waited_worker_gains`. Nor does a class an
    /// author writes for it take its thread away there.
    #[test]
    fn the_rules_of_each_system_keep_the_waited_worker() {
        for system in [
            SystemKind::MacOs,
            SystemKind::AppleMobile,
            SystemKind::Linux,
            SystemKind::Android,
            SystemKind::Windows,
            SystemKind::Web,
            SystemKind::Other,
        ] {
            for levels in 1..=2 {
                for images in [false, true] {
                    let service = lifted_to_floor(
                        service_class_of_host(system, levels, images),
                        service_class_floor_of_system(system),
                    );
                    assert_eq!(
                        waited_worker_gains(waited_class_of_system(system).class(), service),
                        levels > 1 || system == SystemKind::Windows,
                        "{system:?}, {levels} levels, images: {images}"
                    );
                    for class in [
                        DedicatedClass::Critical,
                        DedicatedClass::Prompt,
                        DedicatedClass::Standard,
                        DedicatedClass::Economy,
                        DedicatedClass::Idle,
                    ] {
                        assert!(
                            system != SystemKind::Windows
                                || waited_worker_gains(class.class(), service),
                            "{class:?} written, {levels} levels, images: {images}"
                        );
                    }
                }
            }
        }
    }

    /// The floor of the class of service (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): `economy` under the systems of Apple,
    /// for every kind of host and a kind unknown; `idle`, no floor, on every other system.
    /// Fault seen failing: the floor `idle` everywhere.
    #[test]
    fn the_floor_of_the_service_class_follows_the_system() {
        let floors = [
            ("macos", ServiceClass::Economy),
            ("ios", ServiceClass::Economy),
            ("linux", ServiceClass::Idle),
            ("android", ServiceClass::Idle),
            ("windows", ServiceClass::Idle),
            ("web", ServiceClass::Idle),
        ];
        for (os, floor) in floors {
            let unknown = facts(vec![level("p", 4, 4), level("e", 4, 4)], os);
            assert_eq!(
                service_class_floor_setting_rule(&FactView::of_facts(&unknown, READS)),
                floor.to_value(),
                "{os}, kind unknown"
            );
            for host in HostKind::ALL {
                let given = facts(vec![level("p", 4, 4), level("e", 4, 4)], os)
                    .with(HOST_KIND, FactValue::Text(host.as_str().into()));
                assert_eq!(
                    service_class_floor_setting_rule(&FactView::of_facts(&given, READS)),
                    floor.to_value(),
                    "{os}, {host:?}"
                );
            }
        }
    }

    /// No thread a person waits for is left under the normal priority under Windows, which serves
    /// the highest priority ready first; the other systems keep the classes they had, and no such
    /// thread reaches the class of the images. Fault seen failing: the rule without Windows.
    #[test]
    fn a_thread_a_person_waits_for_takes_its_turn_on_every_system() {
        use DedicatedClass::{Economy, Prompt, Standard};
        for (os, waited, timekeeper, link) in [
            ("windows", Prompt, Prompt, Prompt),
            ("macos", Standard, Standard, Economy),
            ("ios", Standard, Standard, Economy),
            ("linux", Standard, Standard, Economy),
            ("android", Standard, Standard, Economy),
            ("web", Standard, Standard, Economy),
        ] {
            let given = facts(vec![level("all", 8, 8)], os);
            let view = FactView::of_facts(&given, READS);
            let told = [
                waited_class_setting_rule(&view),
                timekeeper_class_setting_rule(&view),
                link_class_setting_rule(&view),
            ];
            assert_eq!(
                told,
                [waited.to_value(), timekeeper.to_value(), link.to_value()],
                "{os}"
            );
            for class in [waited, timekeeper, link] {
                assert!(
                    class.class().priority() < ThreadClass::Critical.priority(),
                    "{os}"
                );
            }
        }
    }

    /// The class of service reaches the scheduler lifted to its floor, never lowered by it: the
    /// class `idle` written under a floor `economy` gives `economy`; a class at or above the
    /// floor is kept; the floor lowered to `idle` lets `idle` through. Fault seen failing: the
    /// class resolved passed without its floor.
    #[test]
    fn the_class_of_service_reaches_the_scheduler_lifted_to_its_floor() {
        let lifted = |class: ServiceClass, floor: ServiceClass| {
            let mut sets = TaskSettingSets::default();
            sets.task.service_class = class;
            sets.task.service_class_floor = floor;
            sets.config(&|_| true, OtherDomains::before_the_facade())
                .service_class
        };
        assert_eq!(
            lifted(ServiceClass::Idle, ServiceClass::Economy),
            Some(ThreadClass::Economy)
        );
        assert_eq!(
            lifted(ServiceClass::Standard, ServiceClass::Economy),
            Some(ThreadClass::Standard)
        );
        assert_eq!(
            lifted(ServiceClass::Idle, ServiceClass::Idle),
            Some(ThreadClass::Idle)
        );
        assert_eq!(
            lifted(ServiceClass::Economy, ServiceClass::Prompt),
            Some(ThreadClass::Prompt)
        );
    }

    /// The floor outweighs a class of service below it, and only then (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): `idle` under `economy` names the floor; a class at or above it, the floor
    /// itself and any other field name nothing. Fault seen failing: the rule that named the floor
    /// for a class equal to it.
    #[test]
    fn the_floor_outweighs_a_class_below_it() {
        let outweighed = |class: ServiceClass, floor: ServiceClass, field: FieldIndex| {
            let set = TaskSettings {
                service_class: class,
                service_class_floor: floor,
                ..TaskSettings::default()
            };
            task_outweighs(&set, field)
        };
        let (class, floor) = (
            TaskSettings::SERVICE_CLASS.field,
            TaskSettings::SERVICE_CLASS_FLOOR.field,
        );
        assert_eq!(
            outweighed(ServiceClass::Idle, ServiceClass::Economy, class),
            Some(floor)
        );
        assert_eq!(
            outweighed(ServiceClass::Economy, ServiceClass::Prompt, class),
            Some(floor)
        );
        for (written, lowest) in [
            (ServiceClass::Economy, ServiceClass::Economy),
            (ServiceClass::Standard, ServiceClass::Economy),
            (ServiceClass::Idle, ServiceClass::Idle),
        ] {
            assert_eq!(outweighed(written, lowest, class), None, "{written:?}");
        }
        assert_eq!(
            outweighed(ServiceClass::Idle, ServiceClass::Economy, floor),
            None
        );
        assert_eq!(
            outweighed(
                ServiceClass::Idle,
                ServiceClass::Economy,
                TaskSettings::FRAME_WORKERS.field
            ),
            None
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
            .with(CPU_LEVEL_RATIO, FactValue::Float(1.36));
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
        let rule = plan_workers(&one, 0, &TaskRuleSettings::default().rules());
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

    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (g): the workers of the two families hold within the places of
    /// participant written: four workers of service and two of frame on four places are
    /// refused, the three keys named; as many workers as places are taken.
    #[test]
    fn the_workers_hold_within_the_participants() {
        let Err(refused) = task_valid(&set_of(4, 2, 4)) else {
            panic!("more workers than places is refused");
        };
        for key in [
            TaskSettings::FRAME_WORKERS_NAME,
            TaskSettings::SERVICE_WORKERS_NAME,
            TaskSettings::MAX_PARTICIPANTS_NAME,
        ] {
            assert!(refused.settings.contains(&key), "{key}");
        }
        assert_eq!(task_valid(&set_of(4, 2, 2)), Ok(()));
    }

    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (g): with every count left to its rule, up to the most places of
    /// participant, the counts derived are those of before the workers of service were
    /// counted — the frame workers of the plan, the participants the larger of the units and of
    /// one more than the frame workers — on the least machine, the machine of measure, a very
    /// large one and one at the most places: no default changes. Past the most places, the
    /// workers of the two families fill them, the service at the count of its rule. No value
    /// derived is refused.
    #[test]
    fn the_participants_derived_do_not_change() {
        let range = TaskSettings::MAX_PARTICIPANTS_RANGE;
        let most = *range.end();
        for levels in [
            vec![level("performance", 1, 1)],
            vec![level("performance", 8, 8), level("efficiency", 4, 4)],
            vec![
                level("performance", 2_048, 2_048),
                level("efficiency", 1_024, 1_024),
            ],
            vec![level("performance", most, most)],
            vec![level("performance", 5_000, 5_000)],
            vec![level("performance", 8_192, 8_192)],
        ] {
            let facts = facts(levels, "linux");
            let view = FactView::of_facts(&facts, READS);
            let plan = plan_of_facts(&view);
            let unsigned = |value: SettingValue| {
                value
                    .as_unsigned()
                    .and_then(|count| u32::try_from(count).ok())
            };
            let (Some(frame), Some(service), Some(participants)) = (
                unsigned(frame_workers_rule(&view)),
                unsigned(service_workers_rule(&view)),
                unsigned(participants_max_rule(&view)),
            ) else {
                panic!("a count derived is not a whole number: {plan:?}");
            };
            let units = participants_possible(&view);
            if units <= most {
                assert_eq!(frame, plan.frame, "{plan:?}");
                let before = units.max(plan.frame + 1).clamp(*range.start(), most);
                assert_eq!(participants, before, "{plan:?}");
            } else {
                assert_eq!(frame + service, most, "{plan:?}");
                assert_eq!(service, service_workers_within(plan.service), "{plan:?}");
                assert_eq!(participants, most, "{plan:?}");
            }
            let derived = set_of(participants, frame, service);
            assert_eq!(task_valid(&derived), Ok(()), "{plan:?}");
        }
    }

    /// Where the view gives neither count, the rule of `task.max_participants` makes the plan
    /// of the workers once, not once per count: it allocates as one plan does.
    #[test]
    fn the_rule_of_the_participants_makes_one_plan() {
        let facts = facts(
            vec![level("performance", 8, 8), level("efficiency", 4, 4)],
            "linux",
        );
        let view = FactView::of_facts(&facts, READS);
        let one_plan = t3dd_base::test_support::allocations_of!(|| {
            let _ = plan_of_facts(&view);
        });
        let rule = t3dd_base::test_support::allocations_of!(|| {
            let _ = participants_max_rule(&view);
        });
        assert!(one_plan > 0);
        assert_eq!(rule, one_plan);
    }

    /// The set `task` with `participants`, `frame` and `service` workers.
    fn set_of(participants: u32, frame: u32, service: u32) -> TaskSettings {
        TaskSettings {
            frame_workers: frame,
            service_workers: service,
            max_participants: participants,
            ..TaskSettings::default()
        }
    }

    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 19 (c) and zone 1 N13: on a machine past the most units the counts
    /// admit, the rules of `task.frame_workers` and `task.max_participants` stop at the most
    /// of their ranges, by the functions the scheduler reads too.
    #[test]
    fn the_counts_of_the_rules_stay_within_their_ranges() {
        let (frame, participants) = (
            TaskSettings::FRAME_WORKERS_RANGE,
            TaskSettings::MAX_PARTICIPANTS_RANGE,
        );
        let past = participants.end().saturating_mul(2);
        assert_eq!(frame_workers_within(past, 0), *frame.end());
        // `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (g): beside the service workers, within the most places.
        assert_eq!(frame_workers_within(past, past), *frame.start());
        assert_eq!(
            frame_workers_within(past, *frame.end()),
            participants.end() - frame.end()
        );
        assert_eq!(participants_within(past, past, past), *participants.end());
        // At the bottom: none told, the least participants.
        assert_eq!(participants_within(0, 0, 0), *participants.start());
        // One more than the frame workers, past the units.
        assert_eq!(participants_within(4, 8, 1), 9);
        // The workers of the two families past the units and one more than the frame workers.
        assert_eq!(participants_within(4, 2, 4), 6);
        // On a machine past the most places, the frame workers of the rule leave their places
        // to the service workers of the rule (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (g)).
        let wide = facts(vec![level("performance", past, past)], "linux");
        let view = FactView::of_facts(&wide, READS);
        let service_of_rule = service_workers_within(plan_of_facts(&view).service);
        assert_eq!(
            frame_workers_rule(&view),
            SettingValue::Unsigned(u64::from(participants.end() - service_of_rule))
        );
        // `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (a): the service and its blocking tasks on two levels of
        // three times the most blocking tasks, the machine of
        // `the_counts_resolved_stay_within_their_ranges`, stop at the most of their ranges.
        let (service, blocking) = (
            TaskSettings::SERVICE_WORKERS_RANGE,
            TaskServiceSettings::MAX_BLOCKING_RANGE,
        );
        let each = blocking.end() * 3;
        let two = facts(
            vec![
                level("performance", each, each),
                level("efficiency", each, each),
            ],
            "linux",
        );
        let view = FactView::of_facts(&two, READS);
        assert_eq!(
            service_workers_rule(&view),
            SettingValue::Unsigned(u64::from(*service.end()))
        );
        assert_eq!(
            blocking_rule(&view),
            SettingValue::Unsigned(u64::from(*blocking.end()))
        );
    }

    /// REG-6 and `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (b): the refusal of a shorter interval of rereading
    /// gives the range it admits, its number read from the bound.
    #[test]
    fn the_refusal_of_an_interval_gives_its_range() {
        let shorter = NanoDuration::from_millis(REREAD_INTERVAL_LEAST_MS).0 - 1;
        let Err(refused) = reread_interval_valid(Some(shorter)) else {
            panic!("a shorter interval is refused");
        };
        assert_eq!(
            refused.reason,
            format!("the interval of rereading is 0, or at least {REREAD_INTERVAL_LEAST_MS} ms")
        );
    }

    /// Zone 2 F4: without a scheduler, `task.topology.simulate` reads the values of the rule
    /// the registry resolved (`rules_in`), not the declared defaults.
    #[test]
    fn the_rules_in_a_registry_are_those_it_resolved() {
        use t3dd_settings::SettingsBuilder;
        use t3dd_settings::test_support::project_file;

        let mut builder =
            SettingsBuilder::new(&[], HostKind::Game, t3dd_base::HostProfile::Development);
        if let Err(error) = super::super::declare_sets(&mut builder) {
            panic!("the sets are taken: {error}");
        }
        let written = *TaskRuleSettings::FRAME_MIN_SHARE_RANGE.end();
        let project = project_file(
            builder.decl_index(),
            &[(
                TaskRuleSettings::FRAME_MIN_SHARE_NAME,
                SettingValue::Float(written),
            )],
        );
        builder.add_source_file(project);
        let registry = match builder.freeze() {
            Ok((registry, _)) => registry,
            Err(error) => panic!("the registry freezes: {error}"),
        };
        let rules = rules_in(&registry);
        assert_eq!(rules.frame_min_share, written);
        assert_ne!(written, TaskRuleSettings::FRAME_MIN_SHARE_DEFAULT);
        assert_eq!(
            rules.service_min_share,
            TaskRuleSettings::SERVICE_MIN_SHARE_DEFAULT
        );
    }
}
