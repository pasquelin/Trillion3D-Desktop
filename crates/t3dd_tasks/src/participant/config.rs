//! The values of the settings `task.*` the scheduler runs with (§9), resolved by the facade
//! (the settings are declared by lot L5, through `reglages.md`): a plain value, read at
//! start and at each change (`Scheduler::apply`), never by name on a hot path. Each default
//! below is the one §9 declares; a value the rule of the machine gives is `Auto` here and
//! derived from the topology by the rules of t3dd_topology.

use t3dd_base::NanoDuration;
use t3dd_topology::{Placement, ThreadClass};

/// A count the author may set, or leave to the rule of the machine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Count {
    /// The rule of §3.3 decides.
    #[default]
    Auto,
    /// The author's value.
    Set(u32),
}

/// Whether a family helps another, or a rule decides (§3.6, §3.23).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Choice {
    /// The derived rule decides.
    #[default]
    Auto,
    /// Always.
    On,
    /// Never.
    Off,
}

/// When the frame workers take background steps (`task.frame_helps_background`, §3.13).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FrameHelpsBackground {
    /// Never: the service family alone.
    Never,
    /// Only while no track simulates; until the frame says so, read as `BetweenRuns`.
    LoadingOnly,
    /// Whenever no run of a frame band is open.
    #[default]
    BetweenRuns,
}

/// How many sleepers a post wakes (`task.wake_policy`, §3.9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum WakePolicy {
    /// One, and the one that finds work wakes the next.
    #[default]
    Chain,
    /// As many as the tasks posted, up to `wake_burst_ratio` of the family.
    Burst,
}

/// A value of the speed probe the author may pose (`task.throttle.slowdown_factor`,
/// `release_factor`, `level_ratio`): left to its rule, posed, or posed empty — the probe then
/// blocked, without a rule to give it back a number.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ProbeValue {
    /// The rule gives it.
    #[default]
    Rule,
    /// The author's number.
    Set(f64),
    /// Posed empty: none, and no rule.
    Empty,
}

impl ProbeValue {
    /// The value: `rule` gives it when it is left to the rule; none when it was posed empty.
    pub fn or_rule(self, rule: impl FnOnce() -> Option<f64>) -> Option<f64> {
        match self {
            Self::Rule => rule(),
            Self::Set(value) => Some(value),
            Self::Empty => None,
        }
    }
}

/// The speed probe and the measure of the ratio of the levels (§3.25 point 3, `task.throttle.*`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ThrottleConfig {
    /// `task.throttle.probe`: `false` is `off`, which runs nothing.
    pub probe: bool,
    /// `task.topology.reread_interval_ms`: the rhythm of the probe; zero runs nothing.
    pub interval: NanoDuration,
    /// `task.throttle.probe_iterations`, its ceiling: past it, the probe is blocked.
    pub most_iterations: u32,
    /// The length tried first by the calibration of the loop (the low bound of
    /// `task.throttle.probe_iterations`).
    pub least_iterations: u32,
    /// `task.throttle.min_resolution_multiple`.
    pub min_resolution_multiple: u32,
    /// `task.throttle.slowdown_factor`: the rule, the author's number, or empty.
    pub slowdown_factor: ProbeValue,
    /// `task.throttle.release_factor`: the rule, the author's number, or empty.
    pub release_factor: ProbeValue,
    /// `task.throttle.factor_margin`.
    pub factor_margin: f64,
    /// `task.throttle.level_ratio`: the rule (the capacities, or the ratio measured at
    /// start), the project's number, or empty.
    pub level_ratio: ProbeValue,
    /// `task.throttle.level_calibration_ms`.
    pub level_calibration: NanoDuration,
    /// `task.throttle.level_interrupt_factor`.
    pub level_interrupt_factor: f64,
    /// `task.throttle.level_least_durations`.
    pub level_least_durations: u32,
    /// `task.throttle.confirmations`.
    pub confirmations: u32,
    /// `task.throttle.max_probe_age_ms`; `None`: the rule, ten intervals.
    pub max_probe_age: Option<NanoDuration>,
    /// `task.throttle.confined_probes`: 0 is off.
    pub confined_probes: u32,
}

/// Milliseconds in nanoseconds.
const MS: u64 = 1_000_000;

/// `task.topology.reread_interval_ms`, default, in milliseconds: 2 000 (§3.25 point 8); the
/// setting declares it from here.
pub const DEFAULT_REREAD_INTERVAL_MS: u32 = 2_000;
/// The same, as a duration.
pub const DEFAULT_REREAD_INTERVAL: NanoDuration =
    NanoDuration(DEFAULT_REREAD_INTERVAL_MS as u64 * MS);
/// `task.throttle.factor_margin`, default: 0.25 (TM-3); the setting declares it from here.
pub const DEFAULT_FACTOR_MARGIN: f64 = 0.25;
/// The bounds of `task.throttle.max_probe_age_ms`, in milliseconds: what the rule of ten
/// intervals gives is kept within them, as the setting declares them.
pub const PROBE_AGE_LEAST_MS: u64 = 1_000;
/// See `PROBE_AGE_LEAST_MS`.
pub const PROBE_AGE_MOST_MS: u64 = 3_600_000;

/// The age past which the probe is too old, in milliseconds, for an interval of rereading of
/// `interval_ms` (`probe_age_rule`): ten intervals, within the bounds of the setting. One rule
/// for the setting and for the scheduler.
pub fn probe_age_rule_ms(interval_ms: u64) -> u64 {
    interval_ms
        .saturating_mul(PROBE_AGE_INTERVALS)
        .clamp(PROBE_AGE_LEAST_MS, PROBE_AGE_MOST_MS)
}
/// `task.throttle.level_calibration_ms`, default: 20 ms (TM-2).
pub const DEFAULT_LEVEL_CALIBRATION: NanoDuration = NanoDuration(20 * MS);
/// The intervals of rereading past which the probe is too old (`probe_age_rule`): ten.
pub const PROBE_AGE_INTERVALS: u64 = 10;

impl Default for ThrottleConfig {
    fn default() -> Self {
        Self {
            probe: true,
            interval: DEFAULT_REREAD_INTERVAL,
            most_iterations: 1_048_576,
            least_iterations: 256,
            min_resolution_multiple: 100,
            slowdown_factor: ProbeValue::Rule,
            release_factor: ProbeValue::Rule,
            factor_margin: DEFAULT_FACTOR_MARGIN,
            level_ratio: ProbeValue::Rule,
            level_calibration: DEFAULT_LEVEL_CALIBRATION,
            level_interrupt_factor: 2.0,
            level_least_durations: 64,
            confirmations: 3,
            max_probe_age: None,
            confined_probes: 0,
        }
    }
}

impl ThrottleConfig {
    /// The age past which the fact `cpu.throttled` is absent: the author's, or ten intervals
    /// within the bounds of the setting, as `setting.get` shows it.
    pub fn probe_age_limit(&self) -> NanoDuration {
        self.max_probe_age.unwrap_or_else(|| {
            NanoDuration(probe_age_rule_ms(self.interval.0 / MS).saturating_mul(MS))
        })
    }
}

/// The period of the image aimed at before the conductor gives its own
/// (`set_target_frame_period`): the default rhythm of `frame.md`, 120 steps per second
/// (DEC-116). Budgets are fractions of it, never fixed durations.
pub const DEFAULT_FRAME_PERIOD: NanoDuration = NanoDuration(8_333_333);

/// The values of the settings `task.*` the scheduler runs with.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SchedulerConfig {
    /// `task.frame_workers` (0: the caller alone, §3.24 point 6).
    pub frame_workers: Count,
    /// `task.service_workers`.
    pub service_workers: Count,
    /// `task.service.max_blocking`.
    pub max_blocking: Count,
    /// `task.max_participants`: the workers that may ever exist.
    pub max_participants: Count,
    /// `task.attached_participants_max`.
    pub attached_participants_max: u32,
    /// `task.global_queue_slots`.
    pub global_queue_slots: Count,
    /// `task.fixed_task_slots`.
    pub fixed_task_slots: Count,
    /// `task.boxed_task_slots` (amendment 5, point 3): the boxed tasks in flight; `Auto`
    /// follows the rule of `task.global_queue_slots`.
    pub boxed_task_slots: Count,
    /// `task.pin_workers` (§3.4, amendment 5, point 10); `None`: the rule (`pin_rule`, off
    /// under macOS, Android and on one level).
    pub pin_workers: Option<Placement>,
    /// `task.local_queue_slots`.
    pub local_queue_slots: u32,
    /// `task.attached_inbox_slots`.
    pub attached_inbox_slots: u32,
    /// `task.frame_class`.
    pub frame_class: ThreadClass,
    /// `task.conductor_class`: the conductor and the attached threads that participate.
    pub conductor_class: ThreadClass,
    /// `task.service_class`; `None`: the rule (`service_class_rule`).
    pub service_class: Option<ThreadClass>,
    /// `task.dedicated_class.<role>` of a thread of service, when its spec names none.
    pub dedicated_class: ThreadClass,
    /// `task.dedicated_class.peripheral`.
    pub peripheral_class: ThreadClass,
    /// `task.dedicated_class.peripheral_clock`.
    pub peripheral_clock_class: ThreadClass,
    /// `task.realtime_audio_fallback_class` (amendment 25 point 4): the class a thread asked
    /// in `RealtimeAudio` takes when the system refuses it; taken when the thread is made.
    pub realtime_audio_fallback_class: ThreadClass,
    /// `task.service_helps_frame`.
    pub service_helps_frame: Choice,
    /// `task.tail_fast_only`.
    pub tail_fast_only: Choice,
    /// `task.steal.domain_first`.
    pub steal_domain_first: Choice,
    /// `task.spin_before_sleep_ratio.frame`.
    pub spin_ratio_frame: f64,
    /// `task.spin_before_sleep_ratio.service`; `None`: the rule (0 with slower levels).
    pub spin_ratio_service: Option<f64>,
    /// `task.spin_before_sleep_max_fraction`.
    pub spin_max_fraction: f64,
    /// `task.spin_calibration.round_trips`.
    pub spin_round_trips: u32,
    /// `task.spin_calibration.max_dispersion`.
    pub spin_max_dispersion: f64,
    /// `task.spin_calibration.fallback_percentile`.
    pub spin_fallback_percentile: u32,
    /// `task.wake_policy`.
    pub wake_policy: WakePolicy,
    /// `task.wake_burst_ratio`.
    pub wake_burst_ratio: f64,
    /// `task.max_searching_ratio`.
    pub max_searching_ratio: f64,
    /// `task.steal_retries`.
    pub steal_retries: u32,
    /// `task.batch_budget_fraction`.
    pub batch_budget_fraction: f64,
    /// `task.background_step_budget_fraction`.
    pub background_step_budget_fraction: f64,
    /// `task.frame_helps_background`.
    pub frame_helps_background: FrameHelpsBackground,
    /// `task.counters`.
    pub counters: bool,
    /// `task.overflow_report_interval_ms` (amendment 25 point 6): at most one event of an
    /// overflow or an overrun per topic in this interval.
    pub overflow_report_interval: NanoDuration,
    /// `task.stack_bytes.frame`.
    pub stack_bytes_frame: usize,
    /// `task.stack_bytes.service`.
    pub stack_bytes_service: usize,
    /// `task.stack_bytes.dedicated.<role>`, when a spec names none.
    pub stack_bytes_dedicated: usize,
    /// `task.max_dedicated_threads`.
    pub max_dedicated_threads: u32,
    /// `task.perf_hint`: `false` is `off`.
    pub perf_hint: bool,
    /// `task.perf_hint.queue_slots`: the places of the queue of the reports to the owner of
    /// the session, from `PERF_HINT_QUEUE_SLOTS_MIN` to `PERF_HINT_QUEUE_SLOTS_MAX`; applied
    /// at start.
    pub perf_hint_queue_slots: u32,
    /// `memory.arena.initial_bytes` (core.md §9): the arena of each participant; `None`:
    /// its rule, four pages read (amendment 6, point 2).
    pub arena_initial_bytes: Option<usize>,
    /// The fact `clock.resolution_ns`: the step of the monotonic clock.
    pub clock_resolution: NanoDuration,
    /// The period of the image until the conductor gives its own.
    pub initial_frame_period: NanoDuration,
    /// The speed probe.
    pub throttle: ThrottleConfig,
    /// The graphs (lot L3, amendment 12 point 1).
    pub graph: crate::graph::GraphConfig,
    /// The lanes (lot L4, amendment 21 point 1).
    pub lanes: crate::lane::LaneConfig,
    /// The timers (lot L4).
    pub timers: crate::timer::TimerConfig,
    /// The background jobs (lot L4).
    pub jobs: crate::job::JobConfig,
}

/// Bytes in a mebibyte.
const MIB: usize = 1 << 20;
/// Bytes in a kibibyte.
const KIB: usize = 1 << 10;

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            frame_workers: Count::Auto,
            service_workers: Count::Auto,
            max_blocking: Count::Auto,
            max_participants: Count::Auto,
            attached_participants_max: 4,
            global_queue_slots: Count::Auto,
            fixed_task_slots: Count::Auto,
            boxed_task_slots: Count::Auto,
            pin_workers: None,
            local_queue_slots: 256,
            attached_inbox_slots: 256,
            frame_class: ThreadClass::Critical,
            conductor_class: ThreadClass::Critical,
            service_class: None,
            dedicated_class: ThreadClass::Economy,
            peripheral_class: ThreadClass::Prompt,
            peripheral_clock_class: ThreadClass::Critical,
            realtime_audio_fallback_class: ThreadClass::Critical,
            service_helps_frame: Choice::Auto,
            tail_fast_only: Choice::Auto,
            steal_domain_first: Choice::Auto,
            spin_ratio_frame: 1.0,
            spin_ratio_service: None,
            spin_max_fraction: 1.0 / 256.0,
            spin_round_trips: 200,
            spin_max_dispersion: 4.0,
            spin_fallback_percentile: 10,
            wake_policy: WakePolicy::Chain,
            wake_burst_ratio: 0.5,
            max_searching_ratio: 0.5,
            steal_retries: 1,
            batch_budget_fraction: 1.0 / 16.0,
            background_step_budget_fraction: 1.0 / 16.0,
            frame_helps_background: FrameHelpsBackground::BetweenRuns,
            counters: true,
            overflow_report_interval: NanoDuration(1_000 * MS),
            stack_bytes_frame: 2 * MIB,
            stack_bytes_service: MIB,
            stack_bytes_dedicated: 256 * KIB,
            max_dedicated_threads: 16,
            perf_hint: true,
            perf_hint_queue_slots: 64,
            arena_initial_bytes: None,
            clock_resolution: NanoDuration(1),
            initial_frame_period: DEFAULT_FRAME_PERIOD,
            throttle: ThrottleConfig::default(),
            graph: crate::graph::GraphConfig::default(),
            lanes: crate::lane::LaneConfig::default(),
            timers: crate::timer::TimerConfig::default(),
            jobs: crate::job::JobConfig::default(),
        }
    }
}

/// The least places of the queue of the performance hint (`task.perf_hint.queue_slots`).
pub const PERF_HINT_QUEUE_SLOTS_MIN: u32 = 8;
/// The most places of the queue of the performance hint.
pub const PERF_HINT_QUEUE_SLOTS_MAX: u32 = 4_096;

/// `GLOBAL_SLOTS_PER_PARTICIPANT` (§9, constants): a global queue holds 16 slots per
/// possible participant...
pub const GLOBAL_SLOTS_PER_PARTICIPANT: u32 = 16;
/// ...and at least `GLOBAL_SLOTS_MIN`, the posts of a start (the modules of a rank).
pub const GLOBAL_SLOTS_MIN: u32 = 1_024;
/// `FIXED_TASKS_PER_PARTICIPANT`: the reserve holds 64 tasks per possible participant...
pub const FIXED_TASKS_PER_PARTICIPANT: u32 = 64;
/// ...and at least `FIXED_TASKS_MIN`.
pub const FIXED_TASKS_MIN: u32 = 4_096;
