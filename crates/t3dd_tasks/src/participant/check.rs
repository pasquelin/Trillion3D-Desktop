//! The check of a configuration written by hand (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
//! points 3 and 15): `Scheduler::start` and `Scheduler::apply` refuse a value outside the
//! range its declaration admits, and a combination the declaration refuses, by
//! `task.setting_out_of_range`; they never bring a value back. The ranges are the associated
//! constants of the declarations, the combinations the rules the checks of the sets call:
//! each written once. Off the frame: at start and at each `apply`, never per task.

use core::ops::RangeInclusive;

use t3dd_base::{NS_PER_MS, NanoDuration};
use t3dd_settings::{CombinationError, SettingRef};

use t3dd_topology::ThreadClass;

use super::{
    Choice, Count, ProbeValue, ReserveRule, SchedulerConfig, SettingNumber, TaskError,
    ThrottleConfig,
};
use crate::commands::{
    GraphTableSettings, TaskDedicatedStackSettings, TaskFixedTaskSlotsSettings,
    TaskGlobalQueueSlotsSettings, TaskJobSlotsSettings, TaskNoiseSettings, TaskPerfHintSettings,
    TaskPortsSettings, TaskPreparationSettings, TaskPrimingSettings, TaskRuleSettings,
    TaskServiceSettings, TaskSettings, TaskSpinCalibrationSettings, TaskSpinRatioSettings,
    TaskStackSettings, TaskThreadsSettings, TaskThrottleSettings, TaskTimerSettings,
    TaskTopologySettings, calibration_runs_valid, factors_valid, frame_workers_valid,
    interrupt_valid, local_queue_valid, reread_interval_valid, wake_fill_valid,
};
use crate::graph::GraphConfig;
use crate::job::JobConfig;
use crate::lane::LaneConfig;
use crate::timer::TimerConfig;

/// A number a setting holds, as a refusal says it.
trait Number: Copy + PartialOrd {
    fn number(self) -> SettingNumber;
}

impl Number for u32 {
    fn number(self) -> SettingNumber {
        SettingNumber::Whole(u64::from(self))
    }
}

impl Number for u64 {
    fn number(self) -> SettingNumber {
        SettingNumber::Whole(self)
    }
}

impl Number for f64 {
    fn number(self) -> SettingNumber {
        SettingNumber::real(self)
    }
}

/// The full name of `setting`, from its declaration.
fn name_of(setting: SettingRef) -> &'static str {
    setting.decl().map_or(setting.set.domain, |decl| decl.name)
}

/// `value` within `range`, the range of `setting`; a real that is not a number is outside.
fn within<T: Number>(
    setting: SettingRef,
    value: T,
    range: RangeInclusive<T>,
) -> Result<(), TaskError> {
    // The name is read from the declaration at the refusal only.
    within_by(value, range, || name_of(setting))
}

/// `value` within `range`, the range of the setting named `setting`.
fn within_named<T: Number>(
    setting: &'static str,
    value: T,
    range: RangeInclusive<T>,
) -> Result<(), TaskError> {
    within_by(value, range, || setting)
}

/// `value` within `range`; refused out of it, the setting named by `name` at the refusal only.
fn within_by<T: Number>(
    value: T,
    range: RangeInclusive<T>,
    name: impl FnOnce() -> &'static str,
) -> Result<(), TaskError> {
    if range.contains(&value) {
        return Ok(());
    }
    Err(out_of_range(name(), value, range))
}

/// The refusal of `value`, out of `range`, the range of the setting named `setting`.
fn out_of_range<T: Number>(setting: &'static str, value: T, range: RangeInclusive<T>) -> TaskError {
    TaskError::SettingOutOfRange {
        setting,
        value: value.number(),
        lowest: range.start().number(),
        highest: range.end().number(),
    }
}

/// A count an author set within `range`; the rule (`Auto`) is not judged here.
fn count(setting: SettingRef, value: Count, range: RangeInclusive<u32>) -> Result<(), TaskError> {
    match value {
        Count::Set(value) => within(setting, value, range),
        Count::Auto => Ok(()),
    }
}

/// A value of the probe an author set within `range`.
fn probe_value(
    setting: SettingRef,
    value: ProbeValue,
    range: RangeInclusive<f64>,
) -> Result<(), TaskError> {
    match value {
        ProbeValue::Set(value) => within(setting, value, range),
        ProbeValue::Rule | ProbeValue::Empty => Ok(()),
    }
}

/// A duration a setting in milliseconds gives, within its `range` of milliseconds.
fn millis(
    setting: SettingRef,
    value: NanoDuration,
    range: RangeInclusive<u32>,
) -> Result<(), TaskError> {
    let ns = |ms: u32| NanoDuration::from_millis(u64::from(ms)).0;
    if (ns(*range.start())..=ns(*range.end())).contains(&value.0) {
        return Ok(());
    }
    Err(TaskError::SettingOutOfRange {
        setting: name_of(setting),
        value: SettingNumber::real(
            t3dd_base::noise::real(value.0) / t3dd_base::noise::real(NS_PER_MS),
        ),
        lowest: range.start().number(),
        highest: range.end().number(),
    })
}

/// A size in bytes within its `range`.
fn bytes(setting: SettingRef, value: usize, range: RangeInclusive<u64>) -> Result<(), TaskError> {
    within(setting, u64::try_from(value).unwrap_or(u64::MAX), range)
}

/// A combination its declaration refuses.
fn combined(checked: Result<(), CombinationError>) -> Result<(), TaskError> {
    checked.map_err(|refused| TaskError::SettingsRefused {
        settings: refused.settings,
        reason: refused.reason,
    })
}

/// The rule of a reserve within the ranges of its two settings.
fn reserve(
    rule: ReserveRule,
    per_participant: (SettingRef, RangeInclusive<u32>),
    least: (SettingRef, RangeInclusive<u32>),
) -> Result<(), TaskError> {
    within(per_participant.0, rule.per_participant, per_participant.1)?;
    within(least.0, rule.least, least.1)
}

/// The whole number an author set, for a combination.
fn set_value(value: Count) -> Option<u64> {
    match value {
        Count::Set(value) => Some(u64::from(value)),
        Count::Auto => None,
    }
}

/// The real a value of the probe holds, for a combination.
fn probe_real(value: ProbeValue) -> Option<f64> {
    match value {
        ProbeValue::Set(value) => Some(value),
        ProbeValue::Rule | ProbeValue::Empty => None,
    }
}

/// Checks `config` against the declarations of the settings `task.*` (§9): its first value
/// outside its range, or its first combination refused.
///
/// # Errors
///
/// `task.setting_out_of_range`, with the setting, the value and the range, or the settings
/// of the combination and why.
pub(crate) fn check_config(config: &SchedulerConfig) -> Result<(), TaskError> {
    type T = TaskSettings;
    every_field_is_judged(config);
    check_choices(config)?;
    check_preparation(config)?;
    count(
        T::FRAME_WORKERS,
        config.frame_workers,
        T::FRAME_WORKERS_RANGE,
    )?;
    count(
        T::SERVICE_WORKERS,
        config.service_workers,
        T::SERVICE_WORKERS_RANGE,
    )?;
    count(
        TaskServiceSettings::MAX_BLOCKING,
        config.max_blocking,
        TaskServiceSettings::MAX_BLOCKING_RANGE,
    )?;
    count(
        T::MAX_PARTICIPANTS,
        config.max_participants,
        T::MAX_PARTICIPANTS_RANGE,
    )?;
    combined(frame_workers_valid(
        set_value(config.frame_workers),
        set_value(config.max_participants),
    ))?;
    combined(crate::commands::workers_valid(
        set_value(config.frame_workers),
        set_value(config.service_workers),
        set_value(config.max_participants),
    ))?;
    within(
        T::ATTACHED_PARTICIPANTS_MAX,
        config.attached_participants_max,
        T::ATTACHED_PARTICIPANTS_MAX_RANGE,
    )?;
    check_rules(config)?;
    check_reserves(config)?;
    within(
        T::LOCAL_QUEUE_SLOTS,
        config.local_queue_slots,
        T::LOCAL_QUEUE_SLOTS_RANGE,
    )?;
    combined(local_queue_valid(Some(u64::from(config.local_queue_slots))))?;
    within(
        T::ATTACHED_INBOX_SLOTS,
        config.attached_inbox_slots,
        T::ATTACHED_INBOX_SLOTS_RANGE,
    )?;
    // The waited workers (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 10): their class is checked with the classes.
    within(
        T::WAITED_WORKERS,
        config.waited_workers,
        T::WAITED_WORKERS_RANGE,
    )?;
    within(
        T::WAITED_JOB_BUDGET_MS,
        config.waited_job_budget_ms,
        T::WAITED_JOB_BUDGET_MS_RANGE,
    )?;
    check_spinning(config)?;
    within(
        T::WAKE_BURST_RATIO,
        config.wake_burst_ratio,
        T::WAKE_BURST_RATIO_RANGE,
    )?;
    within(
        T::MAX_SEARCHING_RATIO,
        config.max_searching_ratio,
        T::MAX_SEARCHING_RATIO_RANGE,
    )?;
    within(
        T::STEAL_RETRIES,
        config.steal_retries,
        T::STEAL_RETRIES_RANGE,
    )?;
    within(
        T::BATCH_BUDGET_FRACTION,
        config.batch_budget_fraction,
        T::BATCH_BUDGET_FRACTION_RANGE,
    )?;
    within(
        T::BACKGROUND_STEP_BUDGET_FRACTION,
        config.background_step_budget_fraction,
        T::BACKGROUND_STEP_BUDGET_FRACTION_RANGE,
    )?;
    millis(
        T::OVERFLOW_REPORT_INTERVAL_MS,
        config.overflow_report_interval,
        T::OVERFLOW_REPORT_INTERVAL_MS_RANGE,
    )?;
    bytes(
        TaskStackSettings::FRAME,
        config.stack_bytes_frame,
        TaskStackSettings::FRAME_RANGE,
    )?;
    bytes(
        TaskStackSettings::SERVICE,
        config.stack_bytes_service,
        TaskStackSettings::SERVICE_RANGE,
    )?;
    bytes(
        TaskDedicatedStackSettings::LINK,
        config.stack_bytes_dedicated,
        TaskDedicatedStackSettings::LINK_RANGE,
    )?;
    bytes(
        TaskDedicatedStackSettings::PERIPHERAL,
        config.stack_bytes_peripheral,
        TaskDedicatedStackSettings::PERIPHERAL_RANGE,
    )?;
    bytes(
        TaskDedicatedStackSettings::PERIPHERAL_CLOCK,
        config.stack_bytes_peripheral_clock,
        TaskDedicatedStackSettings::PERIPHERAL_CLOCK_RANGE,
    )?;
    within(
        T::MAX_DEDICATED_THREADS,
        config.max_dedicated_threads,
        T::MAX_DEDICATED_THREADS_RANGE,
    )?;
    within(
        TaskThreadsSettings::PER_PLACE,
        config.threads_per_place,
        TaskThreadsSettings::PER_PLACE_RANGE,
    )?;
    within(
        TaskPerfHintSettings::QUEUE_SLOTS,
        config.perf_hint_queue_slots,
        TaskPerfHintSettings::QUEUE_SLOTS_RANGE,
    )?;
    within(
        TaskPerfHintSettings::WAKE_FILL_FRACTION,
        config.perf_hint_wake_fill_fraction,
        TaskPerfHintSettings::WAKE_FILL_FRACTION_RANGE,
    )?;
    combined(wake_fill_valid(
        Some(f64::from(config.perf_hint_queue_slots)),
        Some(config.perf_hint_wake_fill_fraction),
    ))?;
    within(
        TaskTopologySettings::SAME_LEVEL_RATIO,
        config.same_level_ratio,
        TaskTopologySettings::SAME_LEVEL_RATIO_RANGE,
    )?;
    check_throttle(config)?;
    check_graphs(config)?;
    check_tables(config)
}

/// The values of the rule of the numbers of workers (`task.rule.*`).
fn check_rules(config: &SchedulerConfig) -> Result<(), TaskError> {
    type R = TaskRuleSettings;
    let rules = &config.worker_rules;
    within(
        R::FRAME_MIN_SHARE,
        rules.frame_min_share,
        R::FRAME_MIN_SHARE_RANGE,
    )?;
    within(
        R::SERVICE_MIN_SHARE,
        rules.service_min_share,
        R::SERVICE_MIN_SHARE_RANGE,
    )?;
    within(
        R::FAST_LEVEL_MIN_CAPACITY,
        rules.fast_level_min_capacity,
        R::FAST_LEVEL_MIN_CAPACITY_RANGE,
    )?;
    within(
        R::BLOCKING_SHARE,
        rules.blocking_share,
        R::BLOCKING_SHARE_RANGE,
    )
}

/// The reserves of tasks and their rules.
fn check_reserves(config: &SchedulerConfig) -> Result<(), TaskError> {
    type T = TaskSettings;
    type G = TaskGlobalQueueSlotsSettings;
    type F = TaskFixedTaskSlotsSettings;
    count(
        T::GLOBAL_QUEUE_SLOTS,
        config.global_queue_slots,
        T::GLOBAL_QUEUE_SLOTS_RANGE,
    )?;
    reserve(
        config.global_queue_rule,
        (G::PER_PARTICIPANT, G::PER_PARTICIPANT_RANGE),
        (G::LEAST, G::LEAST_RANGE),
    )?;
    count(
        T::FIXED_TASK_SLOTS,
        config.fixed_task_slots,
        T::FIXED_TASK_SLOTS_RANGE,
    )?;
    reserve(
        config.fixed_task_rule,
        (F::PER_PARTICIPANT, F::PER_PARTICIPANT_RANGE),
        (F::LEAST, F::LEAST_RANGE),
    )?;
    count(
        T::BOXED_TASK_SLOTS,
        config.boxed_task_slots,
        T::BOXED_TASK_SLOTS_RANGE,
    )
}

/// The spinning before a sleep, and its calibration.
fn check_spinning(config: &SchedulerConfig) -> Result<(), TaskError> {
    type S = TaskSpinRatioSettings;
    type C = TaskSpinCalibrationSettings;
    within(S::FRAME, config.spin_ratio_frame, S::FRAME_RANGE)?;
    if let Some(service) = config.spin_ratio_service {
        within(S::SERVICE, service, S::SERVICE_RANGE)?;
    }
    within(
        TaskSettings::SPIN_BEFORE_SLEEP_MAX_FRACTION,
        config.spin_max_fraction,
        TaskSettings::SPIN_BEFORE_SLEEP_MAX_FRACTION_RANGE,
    )?;
    within(
        C::ROUND_TRIPS,
        config.spin_round_trips,
        C::ROUND_TRIPS_RANGE,
    )?;
    within(
        C::MAX_DISPERSION,
        config.spin_max_dispersion,
        C::MAX_DISPERSION_RANGE,
    )?;
    within(
        C::FALLBACK_PERCENTILE,
        config.spin_fallback_percentile,
        C::FALLBACK_PERCENTILE_RANGE,
    )?;
    millis(C::MAX_MS, config.spin_calibration_max, C::MAX_MS_RANGE)?;
    within(
        TaskSettings::SPINS_BEFORE_YIELD,
        config.spins_before_yield,
        TaskSettings::SPINS_BEFORE_YIELD_RANGE,
    )
}

/// The speed probe and the measure of the ratio of the levels.
fn check_throttle(config: &SchedulerConfig) -> Result<(), TaskError> {
    type P = TaskThrottleSettings;
    let throttle = &config.throttle;
    millis(
        TaskTopologySettings::REREAD_INTERVAL_MS,
        throttle.interval,
        TaskTopologySettings::REREAD_INTERVAL_MS_RANGE,
    )?;
    // Compared in nanoseconds, without rounding, by the rule of the registry.
    combined(reread_interval_valid(Some(throttle.interval.0)))?;
    within(
        P::PROBE_ITERATIONS,
        throttle.least_iterations,
        P::PROBE_ITERATIONS_RANGE,
    )?;
    within(
        P::PROBE_ITERATIONS,
        throttle.most_iterations,
        P::PROBE_ITERATIONS_RANGE,
    )?;
    combined(crate::commands::iterations_valid(
        throttle.least_iterations,
        throttle.most_iterations,
    ))?;
    within(
        P::MIN_RESOLUTION_MULTIPLE,
        throttle.min_resolution_multiple,
        P::MIN_RESOLUTION_MULTIPLE_RANGE,
    )?;
    within(
        P::CALIBRATION_RUNS,
        throttle.calibration_runs,
        P::CALIBRATION_RUNS_RANGE,
    )?;
    combined(calibration_runs_valid(Some(u64::from(
        throttle.calibration_runs,
    ))))?;
    probe_value(
        P::SLOWDOWN_FACTOR,
        throttle.slowdown_factor,
        P::SLOWDOWN_FACTOR_RANGE,
    )?;
    probe_value(
        P::RELEASE_FACTOR,
        throttle.release_factor,
        P::RELEASE_FACTOR_RANGE,
    )?;
    combined(factors_valid(
        probe_real(throttle.slowdown_factor),
        probe_real(throttle.release_factor),
    ))?;
    within(
        P::FACTOR_MARGIN,
        throttle.factor_margin,
        P::FACTOR_MARGIN_RANGE,
    )?;
    probe_value(P::LEVEL_RATIO, throttle.level_ratio, P::LEVEL_RATIO_RANGE)?;
    millis(
        P::LEVEL_CALIBRATION_MS,
        throttle.level_calibration,
        P::LEVEL_CALIBRATION_MS_RANGE,
    )?;
    within(
        P::LEVEL_INTERRUPT_FACTOR,
        throttle.level_interrupt_factor,
        P::LEVEL_INTERRUPT_FACTOR_RANGE,
    )?;
    combined(interrupt_valid(Some(throttle.level_interrupt_factor)))?;
    within(
        P::LEVEL_LEAST_DURATIONS,
        throttle.level_least_durations,
        P::LEVEL_LEAST_DURATIONS_RANGE,
    )?;
    within(
        TaskNoiseSettings::IQRS,
        throttle.noise.iqrs,
        TaskNoiseSettings::IQRS_RANGE,
    )?;
    within(
        TaskNoiseSettings::CLOCK_STEPS,
        throttle.noise.clock_steps,
        TaskNoiseSettings::CLOCK_STEPS_RANGE,
    )?;
    within(
        P::CONFIRMATIONS,
        throttle.confirmations,
        P::CONFIRMATIONS_RANGE,
    )?;
    if let Some(age) = throttle.max_probe_age {
        millis(P::MAX_PROBE_AGE_MS, age, P::MAX_PROBE_AGE_MS_RANGE)?;
    }
    within(
        P::MAX_PROBE_AGE_INTERVALS,
        throttle.max_probe_age_intervals,
        P::MAX_PROBE_AGE_INTERVALS_RANGE,
    )?;
    within(
        P::CONFINED_PROBES,
        throttle.confined_probes,
        P::CONFINED_PROBES_RANGE,
    )
}

/// The graphs.
fn check_graphs(config: &SchedulerConfig) -> Result<(), TaskError> {
    type T = TaskSettings;
    let graph = &config.graph;
    within(
        GraphTableSettings::INITIAL,
        graph.graphs_initial,
        GraphTableSettings::INITIAL_RANGE,
    )?;
    within(
        GraphTableSettings::LIMIT,
        graph.graphs_limit,
        GraphTableSettings::LIMIT_RANGE,
    )?;
    within(
        TaskPortsSettings::MAX,
        graph.ports_max,
        TaskPortsSettings::MAX_RANGE,
    )?;
    within(
        T::INLINE_PLANS_MAX,
        graph.inline_plans_max,
        T::INLINE_PLANS_MAX_RANGE,
    )?;
    within(
        T::BATCHES_PER_PARTICIPANT,
        graph.batches_per_participant,
        T::BATCHES_PER_PARTICIPANT_RANGE,
    )?;
    within(
        T::MIN_BLOCKS_PER_BATCH,
        graph.min_blocks_per_batch,
        T::MIN_BLOCKS_PER_BATCH_RANGE,
    )?;
    within(
        T::WAKE_WORTH_RATIO,
        graph.wake_worth_ratio,
        T::WAKE_WORTH_RATIO_RANGE,
    )?;
    within(
        T::COST_LEARNING_WEIGHT,
        graph.cost_learning_weight,
        T::COST_LEARNING_WEIGHT_RANGE,
    )?;
    within(
        T::COST_SAMPLE_PERIOD,
        graph.cost_sample_period,
        T::COST_SAMPLE_PERIOD_RANGE,
    )
}

/// The tables of the lanes, the timers and the jobs, with `job.max_running`, which
/// `t3dd_command` declares, within its bounds.
fn check_tables(config: &SchedulerConfig) -> Result<(), TaskError> {
    type T = TaskSettings;
    type J = TaskJobSlotsSettings;
    within(T::MAX_LANES, config.lanes.max_lanes, T::MAX_LANES_RANGE)?;
    within(
        T::MAX_LANE_CAPACITY,
        config.lanes.max_lane_capacity,
        T::MAX_LANE_CAPACITY_RANGE,
    )?;
    within(T::MAX_TIMERS, config.timers.max_timers, T::MAX_TIMERS_RANGE)?;
    within(
        TaskPrimingSettings::MAX_ENTRIES,
        config.priming_max_entries,
        TaskPrimingSettings::MAX_ENTRIES_RANGE,
    )?;
    within(
        TaskTimerSettings::TOLERANCE_FRACTION,
        config.timers.tolerance_fraction,
        TaskTimerSettings::TOLERANCE_FRACTION_RANGE,
    )?;
    within(
        TaskServiceSettings::TIMER_SLACK_US,
        config.timers.service_timer_slack_us,
        TaskServiceSettings::TIMER_SLACK_US_RANGE,
    )?;
    millis(
        TaskServiceSettings::START_WAIT_MS,
        config.service_start_wait,
        TaskServiceSettings::START_WAIT_MS_RANGE,
    )?;
    let jobs = &config.jobs;
    count(T::JOB_SLOTS, jobs.job_slots, T::JOB_SLOTS_RANGE)?;
    reserve(
        jobs.job_slots_rule,
        (J::PER_PARTICIPANT, J::PER_PARTICIPANT_RANGE),
        (J::LEAST, J::LEAST_RANGE),
    )?;
    within(
        T::STEP_OVERRUNS_BEFORE_DEMOTION,
        jobs.step_overruns_before_demotion,
        T::STEP_OVERRUNS_BEFORE_DEMOTION_RANGE,
    )?;
    // `job.max_running`, which `t3dd_command` declares and checks: refused outside its
    // bounds there, never brought back.
    let (fewest, most) = (
        t3dd_command::settings::bounds::JOB_MAX_RUNNING_LEAST,
        t3dd_command::settings::bounds::JOB_MAX_RUNNING_MOST,
    );
    within_named(
        t3dd_command::settings::names::JOB_MAX_RUNNING,
        jobs.command_places,
        fewest..=most,
    )?;
    // One of the levels the declaration offers (`PauseAtThermal`), read from it: its floor
    // and its name follow the declaration.
    chosen(
        crate::commands::TaskBackgroundSettings::PAUSE_AT_THERMAL,
        jobs.pause_at_thermal,
        crate::commands::PauseAtThermal::level,
        |level| level.name(),
    )
}

/// The combinations of `config` judged once its rules are resolved, by the functions of the
/// registry (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` points 19 (d) and 22 (g)): `frame` frame workers and `service`
/// service workers against `participants` participants, and the factor of the probe against
/// its threshold of return, the ratio of the levels `measured` known. Where a side is left to
/// its rule, the registry judges its derived value: so does this, and both verdicts are the
/// same.
///
/// # Errors
///
/// `task.setting_out_of_range` for a combination refused.
pub(crate) fn check_resolved(
    config: &SchedulerConfig,
    frame: u32,
    service: u32,
    participants: u32,
    topology: &t3dd_topology::CpuTopology,
    measured: Option<f64>,
) -> Result<(), TaskError> {
    combined(frame_workers_valid(
        Some(u64::from(frame)),
        Some(u64::from(participants)),
    ))?;
    combined(crate::commands::workers_valid(
        Some(u64::from(frame)),
        Some(u64::from(service)),
        Some(u64::from(participants)),
    ))?;
    let (ratio, _) = super::throttle::level_ratio_of(&config.throttle, topology, measured);
    let (factor, _, release) = super::throttle::factors_of(&config.throttle, ratio);
    combined(factors_valid(factor, release))
}

/// Every choice the declaration of `T` offers, by its ranks, from the first: what a setting
/// of choice admits.
fn choices<T: t3dd_settings::SettingType>() -> impl Iterator<Item = T> {
    (0..=u16::MAX).map_while(|rank| T::from_value(&t3dd_settings::SettingValue::Choice(rank)).ok())
}

/// `value` is one the choices of the declaration give, mapped by `as_value`: refused by the
/// name of `setting` and the name of the value otherwise.
fn chosen<T: t3dd_settings::SettingType, V: PartialEq>(
    setting: SettingRef,
    value: V,
    as_value: impl Fn(T) -> V,
    name: impl FnOnce(&V) -> &'static str,
) -> Result<(), TaskError> {
    if choices::<T>().any(|choice| as_value(choice) == value) {
        return Ok(());
    }
    Err(TaskError::SettingNotAChoice {
        setting: name_of(setting),
        value: name(&value),
    })
}

/// The name of a choice of the scheduler.
fn choice_name(choice: &Choice) -> &'static str {
    match choice {
        Choice::Auto => "auto",
        Choice::On => "on",
        Choice::Off => "off",
    }
}

/// The classes and the choices of `config`, each one of those its declaration offers (a
/// configuration written by hand may hold any `ThreadClass` or `Choice`).
fn check_choices(config: &SchedulerConfig) -> Result<(), TaskError> {
    use crate::commands::{
        AudioFallback, AutoOff, DedicatedClass, FrameClass, ServiceClass,
        TaskDedicatedClassSettings as D,
    };
    type T = TaskSettings;
    let class_name = |class: &ThreadClass| class.name();
    // The class of the frame workers: a choice of `task.frame_class`, or, in the editor host
    // while a child game plays, of `task.editor.class_while_playing` (`frame_class_of`).
    let while_playing = choices::<crate::commands::EditorClass>()
        .any(|choice| choice.class() == config.frame_class);
    if !while_playing {
        chosen(
            T::FRAME_CLASS,
            config.frame_class,
            FrameClass::class,
            class_name,
        )?;
    }
    chosen(
        T::CONDUCTOR_CLASS,
        config.conductor_class,
        FrameClass::class,
        class_name,
    )?;
    chosen(
        T::TIMEKEEPER_CLASS,
        config.timekeeper_class,
        DedicatedClass::class,
        class_name,
    )?;
    chosen(
        T::WAITED_CLASS,
        config.waited_class,
        DedicatedClass::class,
        class_name,
    )?;
    if let Some(service) = config.service_class {
        chosen(T::SERVICE_CLASS, service, ServiceClass::class, class_name)?;
    }
    chosen(
        D::LINK,
        config.dedicated_class,
        DedicatedClass::class,
        class_name,
    )?;
    chosen(
        D::PERIPHERAL,
        config.peripheral_class,
        DedicatedClass::class,
        class_name,
    )?;
    chosen(
        D::PERIPHERAL_CLOCK,
        config.peripheral_clock_class,
        DedicatedClass::class,
        class_name,
    )?;
    chosen(
        T::REALTIME_AUDIO_FALLBACK_CLASS,
        config.realtime_audio_fallback_class,
        AudioFallback::class,
        class_name,
    )?;
    chosen(
        T::TAIL_FAST_ONLY,
        config.tail_fast_only,
        AutoOff::choice,
        choice_name,
    )
}

/// The settings `task.preparation.*` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7): each within its
/// range; the class of the screen of loading never above the class of the workers of service, the
/// class of play never above it.
fn check_preparation(config: &SchedulerConfig) -> Result<(), TaskError> {
    type P = TaskPreparationSettings;
    let preparation = &config.preparation;
    count(P::HELPERS, preparation.helpers, P::HELPERS_RANGE)?;
    count(
        P::MAX_HELPERS,
        preparation.max_helpers,
        P::MAX_HELPERS_RANGE,
    )?;
    within(
        P::HELPER_STACK_BYTES,
        u64::try_from(preparation.helper_stack_bytes).unwrap_or(u64::MAX),
        P::HELPER_STACK_BYTES_RANGE,
    )?;
    within(
        P::CREATION_BYTES,
        preparation.creation_bytes,
        P::CREATION_BYTES_RANGE,
    )?;
    within(
        P::CREATION_FLOOR_BYTES,
        preparation.creation_floor_bytes,
        P::CREATION_FLOOR_BYTES_RANGE,
    )?;
    within(
        P::MEASURE_WINDOW,
        preparation.measure_window,
        P::MEASURE_WINDOW_RANGE,
    )?;
    within(
        P::MEASURE_MARGIN_PERMILLE,
        preparation.measure_margin_permille,
        P::MEASURE_MARGIN_PERMILLE_RANGE,
    )?;
    millis(
        P::MEMORY_SAMPLE_MS,
        preparation.memory_sample,
        P::MEMORY_SAMPLE_MS_RANGE,
    )?;
    within(
        P::MEMORY_SHARE_PERMILLE,
        preparation.memory_share_permille,
        P::MEMORY_SHARE_PERMILLE_RANGE,
    )?;
    within(
        P::WARNING_SHARE_PERMILLE,
        preparation.warning_share_permille,
        P::WARNING_SHARE_PERMILLE_RANGE,
    )?;
    within(
        P::IN_PLAY_SHARE_PERMILLE,
        preparation.in_play_share_permille,
        P::IN_PLAY_SHARE_PERMILLE_RANGE,
    )?;
    let guard = &preparation.guard;
    let slack_us = guard.slack.0 / t3dd_base::NS_PER_US;
    within_named(
        P::GUARD_SLACK_US_NAME,
        slack_us,
        u64::from(*P::GUARD_SLACK_US_RANGE.start())..=u64::from(*P::GUARD_SLACK_US_RANGE.end()),
    )?;
    within(
        P::GUARD_BASELINE_IMAGES,
        guard.baseline_images,
        P::GUARD_BASELINE_IMAGES_RANGE,
    )?;
    within(
        P::GUARD_BLAME_PERMILLE,
        guard.blame_permille,
        P::GUARD_BLAME_PERMILLE_RANGE,
    )?;
    millis(P::GUARD_MEMORY_MS, guard.memory, P::GUARD_MEMORY_MS_RANGE)?;
    within(
        P::GUARD_FAIL_FACTOR_PERMILLE,
        guard.fail_factor_permille,
        P::GUARD_FAIL_FACTOR_PERMILLE_RANGE,
    )?;
    within(
        P::GUARD_CLIMB_IMAGES,
        guard.climb_images,
        P::GUARD_CLIMB_IMAGES_RANGE,
    )?;
    within(
        P::GUARD_CLIMB_PERMILLE,
        guard.climb_permille,
        P::GUARD_CLIMB_PERMILLE_RANGE,
    )?;
    within(
        P::GUARD_LOAD_CHANGE_PERMILLE,
        guard.load_change_permille,
        P::GUARD_LOAD_CHANGE_PERMILLE_RANGE,
    )?;
    combined(crate::commands::creation_floor_valid(
        Some(preparation.creation_floor_bytes),
        Some(preparation.creation_bytes),
    ))?;
    // The class of the screen of loading against that of the workers of service is judged once
    // that class is resolved (`preparation_classes`); here the two classes asked between them.
    combined(crate::commands::in_play_class_valid(
        preparation.helper_class,
        preparation.in_play_class,
    ))
}

/// The classes of the helpers of preparation against `service`, the class of the workers of
/// service resolved — the one written, or the rule of the host —: neither the class of the screen
/// of loading nor that of play above it, the class of play not above that of the screen of loading
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (b); `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 10). A value higher is refused, never brought
/// back.
pub(super) fn preparation_classes(
    config: &SchedulerConfig,
    service: ThreadClass,
) -> Result<(), TaskError> {
    type P = TaskPreparationSettings;
    let preparation = &config.preparation;
    for (setting, asked) in [
        (P::HELPER_CLASS_NAME, preparation.helper_class),
        (P::IN_PLAY_CLASS_NAME, preparation.in_play_class),
    ] {
        if let Some(asked) = asked
            && asked.priority() > service.priority()
        {
            return Err(TaskError::SettingNotAChoice {
                setting,
                value: asked.name(),
            });
        }
    }
    combined(crate::commands::in_play_class_valid(
        preparation.helper_class.or(Some(service)),
        preparation.in_play_class,
    ))
}

/// Every field of a configuration, named here without `..`: a field added to it stops the
/// build until it is named here, judged above or said to be no setting of this crate.
const fn every_field_is_judged(config: &SchedulerConfig) {
    let SchedulerConfig {
        frame_workers: _,
        service_workers: _,
        max_blocking: _,
        max_participants: _,
        attached_participants_max: _,
        worker_rules,
        global_queue_slots: _,
        global_queue_rule,
        fixed_task_slots: _,
        fixed_task_rule,
        boxed_task_slots: _,
        // Every placement is a choice of `task.pin_workers`.
        pin_workers: _,
        local_queue_slots: _,
        attached_inbox_slots: _,
        frame_class: _,
        conductor_class: _,
        timekeeper_class: _,
        service_class: _,
        waited_workers: _,
        waited_class: _,
        waited_job_budget_ms: _,
        dedicated_class: _,
        peripheral_class: _,
        peripheral_clock_class: _,
        realtime_audio_fallback_class: _,
        // `Auto`, `On` and `Off` are all choices of `task.service_helps_frame` and of
        // `task.steal.domain_first`; both policies of `task.wake_policy` and the three of
        // `task.frame_helps_background` are choices too.
        service_helps_frame: _,
        tail_fast_only: _,
        steal_domain_first: _,
        spin_ratio_frame: _,
        spin_ratio_service: _,
        spin_max_fraction: _,
        spin_round_trips: _,
        spin_max_dispersion: _,
        spin_fallback_percentile: _,
        spin_calibration_max: _,
        service_start_wait: _,
        spins_before_yield: _,
        wake_policy: _,
        wake_burst_ratio: _,
        max_searching_ratio: _,
        steal_retries: _,
        batch_budget_fraction: _,
        background_step_budget_fraction: _,
        frame_helps_background: _,
        counters: _,
        overflow_report_interval: _,
        stack_bytes_frame: _,
        stack_bytes_service: _,
        stack_bytes_dedicated: _,
        stack_bytes_peripheral: _,
        stack_bytes_peripheral_clock: _,
        max_dedicated_threads: _,
        threads_per_place: _,
        perf_hint: _,
        perf_hint_queue_slots: _,
        perf_hint_wake_fill_fraction: _,
        same_level_ratio: _,
        // Of other domains: `memory.arena.*`, the facts `clock.resolution_ns` and
        // `host.kind`, the period of the image the conductor gives.
        arena_initial_bytes: _,
        arena_retention: _,
        arena_high_water_window: _,
        clock_resolution: _,
        host_kind: _,
        initial_frame_period: _,
        throttle,
        graph,
        lanes,
        timers,
        priming_max_entries: _,
        jobs,
        preparation,
    } = config;
    let ThrottleConfig {
        probe: _,
        interval: _,
        most_iterations: _,
        least_iterations: _,
        min_resolution_multiple: _,
        calibration_runs: _,
        slowdown_factor: _,
        release_factor: _,
        factor_margin: _,
        level_ratio: _,
        level_calibration: _,
        level_interrupt_factor: _,
        level_least_durations: _,
        noise,
        confirmations: _,
        max_probe_age: _,
        max_probe_age_intervals: _,
        confined_probes: _,
    } = throttle;
    let GraphConfig {
        graphs_initial: _,
        graphs_limit: _,
        ports_max: _,
        inline_plans_max: _,
        batches_per_participant: _,
        min_blocks_per_batch: _,
        chain_exclusive: _,
        wake_worth_ratio: _,
        cost_learning_weight: _,
        cost_sample_period: _,
        node_timing: _,
        panic_on_system: _,
        capture_backtrace: _,
        // Every seed is admitted.
        shuffle_seed: _,
    } = graph;
    let LaneConfig {
        max_lanes: _,
        max_lane_capacity: _,
    } = lanes;
    let TimerConfig {
        max_timers: _,
        tolerance_fraction: _,
        service_timer_slack_us: _,
    } = timers;
    let JobConfig {
        job_slots: _,
        job_slots_rule,
        command_places: _,
        step_overruns_before_demotion: _,
        respect_energy: _,
        pause_at_thermal: _,
    } = jobs;
    let crate::preparation::PreparationConfig {
        helpers: _,
        max_helpers: _,
        helper_class: _,
        helper_stack_bytes: _,
        creation_bytes: _,
        creation_floor_bytes: _,
        measure_window: _,
        measure_margin_permille: _,
        memory_sample: _,
        memory_share_permille: _,
        warning_share_permille: _,
        in_play_mode: _,
        // Every value admitted: whether a source wrote the mode.
        in_play_mode_written: _,
        in_play_share_permille: _,
        in_play_class: _,
        guard,
        linux_cgroup_idle: _,
    } = preparation;
    let crate::preparation::GuardConfig {
        slack: _,
        baseline_images: _,
        blame_permille: _,
        memory: _,
        fail_factor_permille: _,
        climb_images: _,
        climb_permille: _,
        load_change_permille: _,
    } = guard;
    // The structures within, to their last field (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 19 (f)).
    let t3dd_topology::WorkerRules {
        frame_min_share: _,
        service_min_share: _,
        fast_level_min_capacity: _,
        blocking_share: _,
        count_hardware_threads: _,
    } = worker_rules;
    let t3dd_base::noise::NoiseRule {
        iqrs: _,
        clock_steps: _,
    } = noise;
    let ReserveRule {
        per_participant: _,
        least: _,
    } = global_queue_rule;
    let ReserveRule {
        per_participant: _,
        least: _,
    } = fixed_task_rule;
    let ReserveRule {
        per_participant: _,
        least: _,
    } = job_slots_rule;
}

#[cfg(test)]
mod tests {
    use t3dd_base::{NS_PER_MS, NanoDuration};

    use super::check_config;
    use crate::commands::{REREAD_INTERVAL_LEAST_MS, TaskSettings};
    use crate::participant::{Count, SchedulerConfig, SettingNumber, TaskError};

    /// The declared defaults pass; a value outside its range is refused by its name, its
    /// value and its range; a real that is not a number is outside every range.
    #[test]
    fn a_value_outside_its_range_is_refused_with_its_range() {
        assert_eq!(check_config(&SchedulerConfig::default()), Ok(()));
        let mut config = SchedulerConfig::default();
        let range = TaskSettings::MAX_LANES_RANGE;
        config.lanes.max_lanes = *range.end() + 1;
        assert_eq!(
            check_config(&config),
            Err(TaskError::SettingOutOfRange {
                setting: TaskSettings::MAX_LANES_NAME,
                value: SettingNumber::Whole(u64::from(*range.end()) + 1),
                lowest: SettingNumber::Whole(u64::from(*range.start())),
                highest: SettingNumber::Whole(u64::from(*range.end())),
            })
        );
        let mut config = SchedulerConfig::default();
        config.worker_rules.blocking_share = f64::NAN;
        assert!(matches!(
            check_config(&config),
            Err(TaskError::SettingOutOfRange {
                setting: crate::TaskRuleSettings::BLOCKING_SHARE_NAME,
                ..
            })
        ));
    }

    /// The combinations the checks of the sets refuse are refused here too, by the same rule.
    #[test]
    fn a_combination_refused_by_the_registry_is_refused_here() {
        let config = SchedulerConfig {
            frame_workers: Count::Set(4),
            max_participants: Count::Set(4),
            ..SchedulerConfig::default()
        };
        assert!(matches!(
            check_config(&config),
            Err(TaskError::SettingsRefused { settings, .. })
                if settings.contains(&TaskSettings::MAX_PARTICIPANTS_NAME)
        ));
        // The workers of the two families past the places written, the three keys named; as
        // many workers as places are taken (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (g)).
        let workers = |frame, service| SchedulerConfig {
            frame_workers: Count::Set(frame),
            service_workers: Count::Set(service),
            max_participants: Count::Set(4),
            ..SchedulerConfig::default()
        };
        assert!(matches!(
            check_config(&workers(2, 4)),
            Err(TaskError::SettingsRefused { settings, .. })
                if [TaskSettings::FRAME_WORKERS_NAME, TaskSettings::SERVICE_WORKERS_NAME, TaskSettings::MAX_PARTICIPANTS_NAME]
                    .iter()
                    .all(|key| settings.contains(key))
        ));
        assert_eq!(check_config(&workers(2, 2)), Ok(()));
        // A nanosecond under the shortest interval: compared without rounding, refused.
        let mut config = SchedulerConfig::default();
        config.throttle.interval = NanoDuration(REREAD_INTERVAL_LEAST_MS * NS_PER_MS - 1);
        assert!(matches!(
            check_config(&config),
            Err(TaskError::SettingsRefused { settings, .. })
                if settings.contains(&crate::TaskTopologySettings::REREAD_INTERVAL_MS_NAME)
        ));
        config.throttle.interval = NanoDuration(REREAD_INTERVAL_LEAST_MS * NS_PER_MS);
        assert_eq!(check_config(&config), Ok(()));
        // `job.max_running` is judged by the bounds `t3dd_command` declares.
        let (fewest, most) = (
            t3dd_command::settings::bounds::JOB_MAX_RUNNING_LEAST,
            t3dd_command::settings::bounds::JOB_MAX_RUNNING_MOST,
        );
        for refused in [fewest - 1, most + 1, u32::MAX] {
            let mut config = SchedulerConfig::default();
            config.jobs.command_places = refused;
            assert!(
                matches!(
                    check_config(&config),
                    Err(TaskError::SettingOutOfRange {
                        setting: t3dd_command::settings::names::JOB_MAX_RUNNING,
                        ..
                    })
                ),
                "{refused}"
            );
        }
        let mut config = SchedulerConfig::default();
        config.jobs.command_places = most;
        assert_eq!(check_config(&config), Ok(()));
        // The least length of the loop of the probe past the most (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22).
        let range = crate::commands::TaskThrottleSettings::PROBE_ITERATIONS_RANGE;
        let mut config = SchedulerConfig::default();
        config.throttle.least_iterations = *range.end();
        config.throttle.most_iterations = *range.start();
        assert!(matches!(
            check_config(&config),
            Err(TaskError::SettingsRefused { settings, .. })
                if settings.contains(&crate::TaskThrottleSettings::PROBE_ITERATIONS_NAME)
        ));
        config.throttle.most_iterations = *range.end();
        assert_eq!(check_config(&config), Ok(()));
    }

    /// Each setting the scheduler once brought back to its range is refused out of it, by
    /// its name (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 15 (d)).
    #[test]
    fn each_setting_once_brought_back_is_refused() {
        type T = TaskSettings;
        let refused = |config: &SchedulerConfig, name: &str| {
            assert!(
                matches!(
                    check_config(config),
                    Err(TaskError::SettingOutOfRange { setting, .. }) if setting == name
                ),
                "{name}: {:?}",
                check_config(config)
            );
        };
        let mut config = SchedulerConfig::default();
        config.jobs.step_overruns_before_demotion =
            *T::STEP_OVERRUNS_BEFORE_DEMOTION_RANGE.end() + 1;
        refused(&config, TaskSettings::STEP_OVERRUNS_BEFORE_DEMOTION_NAME);
        let mut config = SchedulerConfig::default();
        config.timers.service_timer_slack_us =
            *crate::commands::TaskServiceSettings::TIMER_SLACK_US_RANGE.end() + 1;
        refused(&config, crate::TaskServiceSettings::TIMER_SLACK_US_NAME);
        let config = SchedulerConfig {
            service_start_wait: NanoDuration::from_millis(u64::from(
                *crate::commands::TaskServiceSettings::START_WAIT_MS_RANGE.end() + 1,
            )),
            ..SchedulerConfig::default()
        };
        refused(&config, crate::TaskServiceSettings::START_WAIT_MS_NAME);
        let mut config = SchedulerConfig::default();
        config.timers.max_timers = *T::MAX_TIMERS_RANGE.end() + 1;
        refused(&config, TaskSettings::MAX_TIMERS_NAME);
        let mut config = SchedulerConfig::default();
        config.timers.tolerance_fraction =
            *crate::commands::TaskTimerSettings::TOLERANCE_FRACTION_RANGE.end() * 2.0;
        refused(&config, crate::TaskTimerSettings::TOLERANCE_FRACTION_NAME);
        // The background gives way no cooler than the coolest level its declaration offers.
        let mut config = SchedulerConfig::default();
        config.jobs.pause_at_thermal = t3dd_topology::ThermalLevel::Cool;
        assert_eq!(
            check_config(&config),
            Err(TaskError::SettingNotAChoice {
                setting: crate::TaskBackgroundSettings::PAUSE_AT_THERMAL_NAME,
                value: "cool",
            })
        );
    }

    /// A class or a choice its declaration does not offer is refused, by the name of the
    /// setting and of the value (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 19 (f)).
    #[test]
    fn a_class_or_a_choice_out_of_the_declaration_is_refused() {
        use t3dd_topology::ThreadClass;

        use crate::participant::Choice;

        let not_a_choice =
            |config: &SchedulerConfig, setting: &'static str, value: &'static str| {
                assert_eq!(
                    check_config(config),
                    Err(TaskError::SettingNotAChoice { setting, value }),
                    "{setting}"
                );
            };
        let base = SchedulerConfig::default;
        not_a_choice(
            &SchedulerConfig {
                frame_class: ThreadClass::RealtimeAudio,
                ..base()
            },
            TaskSettings::FRAME_CLASS_NAME,
            "realtime_audio",
        );
        not_a_choice(
            &SchedulerConfig {
                conductor_class: ThreadClass::Idle,
                ..base()
            },
            TaskSettings::CONDUCTOR_CLASS_NAME,
            "idle",
        );
        not_a_choice(
            &SchedulerConfig {
                timekeeper_class: ThreadClass::RealtimeAudio,
                ..base()
            },
            TaskSettings::TIMEKEEPER_CLASS_NAME,
            "realtime_audio",
        );
        not_a_choice(
            &SchedulerConfig {
                service_class: Some(ThreadClass::Critical),
                ..base()
            },
            TaskSettings::SERVICE_CLASS_NAME,
            "critical",
        );
        not_a_choice(
            &SchedulerConfig {
                realtime_audio_fallback_class: ThreadClass::Economy,
                ..base()
            },
            TaskSettings::REALTIME_AUDIO_FALLBACK_CLASS_NAME,
            "economy",
        );
        not_a_choice(
            &SchedulerConfig {
                peripheral_clock_class: ThreadClass::RealtimeAudio,
                ..base()
            },
            crate::TaskDedicatedClassSettings::PERIPHERAL_CLOCK_NAME,
            "realtime_audio",
        );
        not_a_choice(
            &SchedulerConfig {
                tail_fast_only: Choice::On,
                ..base()
            },
            TaskSettings::TAIL_FAST_ONLY_NAME,
            "on",
        );
        // The class the editor gives the frame while a child game plays is admitted.
        let config = SchedulerConfig {
            frame_class: ThreadClass::Standard,
            ..base()
        };
        assert_eq!(check_config(&config), Ok(()));
    }
}
