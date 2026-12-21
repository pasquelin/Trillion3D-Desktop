//! The values of the settings `task.*` the scheduler runs with (§9), resolved by the facade
//! (the settings are declared by lot L5, through `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`): a plain value, read at
//! start and at each change (`Scheduler::apply`), never by name on a hot path. Each default
//! is written once, in the declaration of its setting (`TaskSettingSets`, amendment 26 point
//! 1): `SchedulerConfig::default()` is the configuration of the declared defaults. A value
//! the rule of the machine gives is `Auto` here and derived from the topology by the rules of
//! t3dd_topology.

use core::ops::RangeInclusive;

use t3dd_alloc::settings::ArenaRetention;
use t3dd_base::noise::NoiseRule;
use t3dd_base::{HostKind, NS_PER_MS, NanoDuration};
use t3dd_reflect::Reflect;
use t3dd_topology::{Placement, ThreadClass, WorkerRules};

use crate::commands::TaskThrottleSettings;

/// A count the author may set, or leave to the rule of the machine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Count {
    /// The rule of §3.3 decides.
    #[default]
    Auto,
    /// The author's value.
    Set(u32),
}

/// On, off, or left to a rule: whether a family helps another (§3.6, §3.23), whether a thief
/// steals in its domain first (`task.steal.domain_first`), whether the GPU uses a capability
/// (`gpu.tile.mode`). The type a setting of three such choices holds.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "task.auto_on_off_choice", alias("gpu.on_off_choice"))]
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
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "task.frame_helps_background_choice")]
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
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "task.wake_policy_choice")]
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

/// The rule of a reserve made at start (`task.job_slots.*`, `task.global_queue_slots.*`,
/// `task.fixed_task_slots.*`, amendment 26 point 4): places per participant possible, at
/// least `least`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ReserveRule {
    /// The places per participant possible.
    pub per_participant: u32,
    /// The fewest places, whatever the machine.
    pub least: u32,
}

impl ReserveRule {
    /// The places of the reserve for `participants` participants possible.
    pub fn places(&self, participants: u32) -> u32 {
        participants
            .saturating_mul(self.per_participant)
            .max(self.least)
    }

    /// The places of the reserve for `participants` participants possible, within `range`,
    /// the range of the setting the rule stands for: what the registry shows and what the
    /// scheduler reserves, by this one function (amendment 26 point 19 (c)).
    pub(crate) fn places_within(&self, participants: u32, range: RangeInclusive<u32>) -> u32 {
        self.places(participants)
            .clamp(*range.start(), *range.end())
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
    /// `task.throttle.calibration_runs`: the runs timed at each length tried.
    pub calibration_runs: u32,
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
    /// `task.noise.*`: the rule the slowest group and the fastest part beyond.
    pub noise: NoiseRule,
    /// `task.throttle.confirmations`.
    pub confirmations: u32,
    /// `task.throttle.max_probe_age_ms`; `None`: the rule, `max_probe_age_intervals`
    /// intervals.
    pub max_probe_age: Option<NanoDuration>,
    /// `task.throttle.max_probe_age_intervals`: what the rule of the age counts.
    pub max_probe_age_intervals: u32,
    /// `task.throttle.confined_probes`: 0 is off.
    pub confined_probes: u32,
}

/// The age past which the probe is too old, in milliseconds, for an interval of rereading of
/// `interval_ms` (`probe_age_rule`): `intervals` intervals, within the bounds of the setting
/// `task.throttle.max_probe_age_ms`. One rule for the setting and for the scheduler.
pub fn probe_age_rule_ms(interval_ms: u64, intervals: u32) -> u64 {
    let bounds = TaskThrottleSettings::MAX_PROBE_AGE_MS_RANGE;
    interval_ms
        .saturating_mul(u64::from(intervals))
        .clamp(u64::from(*bounds.start()), u64::from(*bounds.end()))
}

impl ThrottleConfig {
    /// The shortest interval of the probe its setting admits (`task.topology.reread_interval_ms`),
    /// besides 0, which runs nothing: the bound its check holds, read from there.
    pub const SHORTEST_INTERVAL: NanoDuration =
        NanoDuration(crate::commands::REREAD_INTERVAL_LEAST_MS * NS_PER_MS);

    /// The age past which the fact `cpu.throttled` is absent: the author's, or
    /// `max_probe_age_intervals` intervals within the bounds of the setting, as `setting.get`
    /// shows it.
    pub fn probe_age_limit(&self) -> NanoDuration {
        self.max_probe_age.unwrap_or_else(|| {
            NanoDuration::from_millis(probe_age_rule_ms(
                self.interval.0 / NS_PER_MS,
                self.max_probe_age_intervals,
            ))
        })
    }
}

/// The values of the settings `task.*` the scheduler runs with, and the few values of other
/// domains it reads (the arena of each participant, the clock, the kind of the host, the
/// period of the image, the places of the jobs of the commands). `Default` is the
/// configuration of the declared defaults (`TaskSettingSets::default`), the values of other
/// domains at theirs, and no class of service: the scheduler takes the rule of its host.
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
    /// `task.rule.*`: the values of the rule of the numbers of workers, read at start.
    pub worker_rules: WorkerRules,
    /// `task.global_queue_slots`.
    pub global_queue_slots: Count,
    /// `task.global_queue_slots.*`: the rule of `Auto`, for the global queues and the boxed
    /// tasks.
    pub global_queue_rule: ReserveRule,
    /// `task.fixed_task_slots`.
    pub fixed_task_slots: Count,
    /// `task.fixed_task_slots.*`: the rule of `Auto`.
    pub fixed_task_rule: ReserveRule,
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
    /// `task.frame_class`, or in an editor `task.editor.class_while_playing`: the field admits
    /// the choices of both, each judged by its declaration (amendment 26 point 20 (c)).
    pub frame_class: ThreadClass,
    /// `task.conductor_class`: the conductor and the attached threads that participate.
    pub conductor_class: ThreadClass,
    /// `task.timekeeper_class`: the thread of the timekeeper, made with the first worker of
    /// service at the class in force then, and taking a change in play at its next wake.
    pub timekeeper_class: ThreadClass,
    /// The class of the service family: `task.service_class` lifted to its floor
    /// `task.service_class_floor` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). `None` (no registry resolved
    /// it: a test, a bench): the rules the settings derive, on `host_kind` —
    /// `service_class_of_host`, then lifted to `service_class_floor_of_system`. A value set here by
    /// hand is taken as it is, never lifted.
    pub service_class: Option<ThreadClass>,
    /// `task.waited_workers` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): the waited workers of the
    /// service family, counted apart from `service_workers`; 0: none, the steps of the commands
    /// declared `interactive` run on the workers of service.
    pub waited_workers: u32,
    /// `task.waited_class`: the class of the waited workers, posed again by each at its next
    /// wake.
    pub waited_class: ThreadClass,
    /// `task.waited_job_budget_ms`: the time a job spends on the waited workers before its next
    /// steps go back to the workers of service; read at each step.
    pub waited_job_budget_ms: u32,
    /// `task.dedicated_class.link`: the class of a dedicated thread of the role `Service`
    /// whose spec names none.
    pub dedicated_class: ThreadClass,
    /// `task.dedicated_class.peripheral`: the role `Peripheral`.
    pub peripheral_class: ThreadClass,
    /// `task.dedicated_class.peripheral_clock`: the role `Peripheral` of a clock.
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
    /// `task.spin_calibration.max_ms`: the longest the calibration of the spinning lasts.
    pub spin_calibration_max: NanoDuration,
    /// `task.service.start_wait_ms`: the longest the start waits for its workers of service to
    /// make what they keep (amendment 53).
    pub service_start_wait: NanoDuration,
    /// `task.spins_before_yield`: the turns a wait on another thread spins before it gives
    /// the hand back, taken at the next rest of each worker.
    pub spins_before_yield: u32,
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
    /// `task.stack_bytes.dedicated.link`: the stack of a dedicated thread of the link whose
    /// spec names none.
    pub stack_bytes_dedicated: usize,
    /// `task.stack_bytes.dedicated.peripheral`: the same, for a thread that waits for a
    /// device.
    pub stack_bytes_peripheral: usize,
    /// `task.stack_bytes.dedicated.peripheral_clock`: the same, for a thread of a device
    /// whose clock leads the loop.
    pub stack_bytes_peripheral_clock: usize,
    /// `task.max_dedicated_threads`.
    pub max_dedicated_threads: u32,
    /// `task.threads.per_place`: the threads the list keeps per place of participant.
    pub threads_per_place: u32,
    /// `task.perf_hint`: `false` is `off`.
    pub perf_hint: bool,
    /// `task.perf_hint.queue_slots`: the places of the queue of the reports to the owner of
    /// the session; applied at start.
    pub perf_hint_queue_slots: u32,
    /// `task.perf_hint.wake_fill_fraction`: the part of that queue filled that wakes its
    /// owner; applied at start.
    pub perf_hint_wake_fill_fraction: f64,
    /// `task.topology.same_level_ratio`: how the topology tells levels apart where it reads
    /// numbers (the dry run of `task.topology.reread` reads with it).
    pub same_level_ratio: f64,
    /// `memory.arena.initial_bytes` (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md §9): the arena of each participant; `None`:
    /// its rule, four pages read (amendment 6, point 2).
    pub arena_initial_bytes: Option<usize>,
    /// `memory.arena.retention` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 11): what each arena of a worker
    /// keeps after its stage, passed to it at its next rest (`WorkerArena::set_policy`).
    pub arena_retention: ArenaRetention,
    /// `memory.arena.high_water_window_s`, as a duration: passed with the retention.
    pub arena_high_water_window: NanoDuration,
    /// The fact `clock.resolution_ns`: the step of the monotonic clock.
    pub clock_resolution: NanoDuration,
    /// The fact `host.kind`: the kind of the host the scheduler runs in, read by the rule of
    /// `service_class`. `None`: unknown, read as a host that plays images.
    pub host_kind: Option<HostKind>,
    /// The period of the image until the conductor gives its own (`set_target_frame_period`):
    /// the facade fills it with the rate of the main track (`frame.sim.rate_hz`). `None`: the
    /// period is unknown, and the budgets that are fractions of it do not apply (amendment
    /// 26 point 9).
    pub initial_frame_period: Option<NanoDuration>,
    /// The speed probe.
    pub throttle: ThrottleConfig,
    /// The graphs (lot L3, amendment 12 point 1).
    pub graph: crate::graph::GraphConfig,
    /// The lanes (lot L4, amendment 21 point 1).
    pub lanes: crate::lane::LaneConfig,
    /// The timers (lot L4).
    pub timers: crate::timer::TimerConfig,
    /// `task.priming.max_entries`: the cases of the table of the priming tasks, made at start.
    pub priming_max_entries: u32,
    /// The background jobs (lot L4).
    pub jobs: crate::job::JobConfig,
    /// The window of preparation and its helpers (`task.preparation.*`, amendment 72).
    pub preparation: crate::preparation::PreparationConfig,
}

impl Default for SchedulerConfig {
    /// The declared defaults of every setting `task.*`, none written by an author: the rules
    /// of the machine are left to the scheduler (`Auto`).
    fn default() -> Self {
        crate::commands::TaskSettingSets::default().defaults_config()
    }
}
