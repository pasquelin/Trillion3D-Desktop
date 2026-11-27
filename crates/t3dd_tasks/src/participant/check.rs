//! The check of a configuration written by hand (`docs/design/ordonnanceur.md` amendment 26
//! points 3 and 15): `Scheduler::start` and `Scheduler::apply` refuse a value outside the
//! range its declaration admits, and a combination the declaration refuses, by
//! `task.setting_out_of_range`; they never bring a value back. The ranges are the associated
//! constants of the declarations, the combinations the rules the checks of the sets call:
//! each written once. Off the frame: at start and at each `apply`, never per task.

use core::ops::RangeInclusive;

use t3dd_base::{NS_PER_MS, NanoDuration};
use t3dd_settings::{CombinationError, SettingRef};

use super::{Count, ProbeValue, ReserveRule, SchedulerConfig, SettingNumber, TaskError};
use crate::commands::{
    GraphTableSettings, TaskDedicatedStackSettings, TaskFixedTaskSlotsSettings,
    TaskGlobalQueueSlotsSettings, TaskJobSlotsSettings, TaskNoiseSettings, TaskPerfHintSettings,
    TaskPortsSettings, TaskRuleSettings, TaskServiceSettings, TaskSettings,
    TaskSpinCalibrationSettings, TaskSpinRatioSettings, TaskStackSettings, TaskThreadsSettings,
    TaskThrottleSettings, TaskTimerSettings, TaskTopologySettings, calibration_runs_valid,
    factors_valid, frame_workers_valid, interrupt_valid, local_queue_valid, reread_interval_valid,
    wake_fill_valid,
};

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
    if range.contains(&value) {
        return Ok(());
    }
    Err(TaskError::SettingOutOfRange {
        setting: name_of(setting),
        value: value.number(),
        lowest: range.start().number(),
        highest: range.end().number(),
    })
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
    let ns = |ms: u32| u64::from(ms).saturating_mul(NS_PER_MS);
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
    combined(reread_interval_valid(Some(
        throttle.interval.0.div_ceil(NS_PER_MS),
    )))?;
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

/// The tables of the lanes, the timers and the jobs. `job.max_running`, which `t3dd_command`
/// declares and checks, is taken as it is.
fn check_tables(config: &SchedulerConfig) -> Result<(), TaskError> {
    type T = TaskSettings;
    type J = TaskJobSlotsSettings;
    within(T::MAX_LANES, config.lanes.max_lanes, T::MAX_LANES_RANGE)?;
    within(T::MAX_TIMERS, config.timers.max_timers, T::MAX_TIMERS_RANGE)?;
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
    if jobs.pause_at_thermal < crate::job::PAUSE_AT_THERMAL_LEAST {
        return Err(TaskError::SettingsRefused {
            settings: &["task.background.pause_at_thermal"],
            reason: "the background gives way at `warm`, `hot` or `overheat`, never cooler",
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use t3dd_base::{NS_PER_MS, NanoDuration};

    use super::check_config;
    use crate::commands::{TaskSettings, TaskTopologySettings};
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
                setting: "task.max_lanes",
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
                setting: "task.rule.blocking_share",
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
                if settings.contains(&"task.max_participants")
        ));
        let mut config = SchedulerConfig::default();
        let below = TaskTopologySettings::REREAD_INTERVAL_MS_DEFAULT / 10;
        config.throttle.interval = NanoDuration(u64::from(below) * NS_PER_MS);
        assert!(matches!(
            check_config(&config),
            Err(TaskError::SettingsRefused { settings, .. })
                if settings.contains(&"task.topology.reread_interval_ms")
        ));
        // `job.max_running` is `t3dd_command`'s, taken as it is.
        let mut config = SchedulerConfig::default();
        config.jobs.command_places = u32::MAX;
        assert_eq!(check_config(&config), Ok(()));
    }
}
