//! The speed probe against a bridled process, and the measure of the ratio of the levels of
//! cores (§3.25 point 3). The loop, its length, its reference and the reading of the ratio
//! are t3dd_topology's; here, where they run and what is kept:
//!
//! - the probe runs on a frame worker about to sleep, outside any lot, only when nothing is
//!   in flight, at most once per `task.topology.reread_interval_ms`; never at the conductor,
//!   never in a frame; off, it runs nothing and reads no clock;
//! - its verdicts go through a hysteresis: `confirmations` probes in a row past the factor to
//!   turn the fact `cpu.throttled` on, as many under the lower threshold of return to turn it
//!   off; the third sign (`confined_probes`, off by default) turns it on when the last probes
//!   all stay above the threshold of return; the class of the main thread, reread at its
//!   service point at the rhythm of the probe, is the second sign;
//! - the fact is absent when the probe is off or blocked, or when the last probe is older
//!   than `task.throttle.max_probe_age_ms`;
//! - the ratio of the levels is measured at start, after the calibration of the spinning
//!   and never with it, by every worker and the starting thread; measured again after a
//!   reread that changed a fact, only when nothing is in flight, cut by a lot posted and
//!   tried again at the next interval.
//!
//! The value is held in atomics; the facade carries it to the register of settings.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;

use atomic_refcell::AtomicRefCell;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos};
use t3dd_topology::{
    CpuTopology, LevelRatioAbsence, LevelRatioOrigin, LevelRatioReading, LevelRatioRule,
    ProbeBlocked, ProbeLength, ProbeLengthRule, ProbeReference, ReadBack, calibrate_probe_length,
    current_thread_class, level_ratio_by_rule, level_ratio_room, level_ratio_rule,
    main_thread_says_throttled, read_level_ratio, release_factor_rule, run_probe_loop,
    throttle_factor_rule,
};

use super::post::post_to_inbox;
use super::scheduler::LevelMeasureReport;
use super::{ProbeValue, Shared, TaskContext, ThrottleConfig};
use crate::atomics::{AtomicWord, Atomics, Hardware};
use crate::commands::TaskThrottleSettings;
use crate::counters::Counter;
use crate::fixed::{PooledTask, TaskKind, TaskPayload};
use crate::queue::Band;
use crate::sleep::wake_all;

/// The hysteresis of the probe: pure, so that its rule is tested on verdicts of a test.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hysteresis {
    /// Probes in a row slower than the factor.
    slow_in_a_row: u32,
    /// Probes in a row faster than the threshold of return.
    fast_in_a_row: u32,
    /// Probes in a row above the threshold of return (the third sign).
    above_return_in_a_row: u32,
    /// What the speed says.
    by_speed: bool,
}

impl Hysteresis {
    /// Takes one verdict: `ratio` of the probe to its reference, `slower_than_factor` as the
    /// reference judged it, against `release_factor`; `confirmations` and `confined_probes`
    /// the settings. Whether the speed says the process is bridled.
    pub fn observe(
        &mut self,
        ratio: f64,
        slower_than_factor: bool,
        release_factor: f64,
        confirmations: u32,
        confined_probes: u32,
    ) -> bool {
        let above_return = ratio > release_factor;
        if slower_than_factor {
            self.slow_in_a_row = self.slow_in_a_row.saturating_add(1);
        } else {
            self.slow_in_a_row = 0;
        }
        if above_return {
            self.fast_in_a_row = 0;
            self.above_return_in_a_row = self.above_return_in_a_row.saturating_add(1);
        } else {
            self.fast_in_a_row = self.fast_in_a_row.saturating_add(1);
            self.above_return_in_a_row = 0;
        }
        if !self.by_speed && self.slow_in_a_row >= confirmations {
            self.by_speed = true;
        } else if self.by_speed && self.fast_in_a_row >= confirmations {
            self.by_speed = false;
        }
        let confined = confined_probes > 0 && self.above_return_in_a_row >= confined_probes;
        self.by_speed || confined
    }
}

/// What the probe says now (`cpu.throttled`, for the facade at each of its service points;
/// the rest for `task.topology.get`, lot L5).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ThrottleReading {
    /// The fact `cpu.throttled`: absent when the probe is off, blocked or too old.
    pub throttled: Option<bool>,
    /// The ratio of the last probe to its reference.
    pub last_ratio: Option<f64>,
    /// The age of the last probe.
    pub age: Option<NanoDuration>,
    /// Why the probe does not run.
    pub blocked: Option<ProbeBlocked>,
    /// The second sign: the class of the main thread, read at its service point.
    pub main_thread_says: Option<bool>,
    /// The factor the probe judges with.
    pub slowdown_factor: Option<f64>,
    /// The ratio of the levels in force: measured, posed by the project, or by the rule.
    pub level_ratio: Option<f64>,
    /// Whether the rule gave a ratio of the levels past the most of `task.throttle.level_ratio`,
    /// brought to it (amendment 26 point 8, REG-6).
    pub level_ratio_capped: bool,
    /// Whether the rule gave a factor past the most of `task.throttle.slowdown_factor`,
    /// brought to it.
    pub slowdown_factor_capped: bool,
    /// The rereads of the class of the main thread done.
    pub main_thread_rereads: u64,
}

/// The ratio of the levels `config` gives on `topology`, the ratio `measured` known: posed
/// by the project, or the rule, brought to the most of `task.throttle.level_ratio` when the
/// rule passes it (amendment 26 point 8); whether it was. The probe and the check of a
/// configuration (`check::check_resolved`) read it here.
pub(crate) fn level_ratio_of(
    config: &ThrottleConfig,
    topology: &CpuTopology,
    measured: Option<f64>,
) -> (Option<f64>, bool) {
    let most = *TaskThrottleSettings::LEVEL_RATIO_RANGE.end();
    let mut capped = false;
    let ratio = config.level_ratio.or_rule(|| {
        let (ratio, was) = held_to(level_ratio_rule(topology, measured), most);
        capped = was;
        ratio
    });
    (ratio, capped)
}

/// The factor of the probe and its threshold of return `config` gives on the ratio of the
/// levels `ratio`: the author's, or the rule's, the factor brought to the most of
/// `task.throttle.slowdown_factor` when the rule passes it, and whether it was.
pub(crate) fn factors_of(
    config: &ThrottleConfig,
    ratio: Option<f64>,
) -> (Option<f64>, bool, Option<f64>) {
    let most = *TaskThrottleSettings::SLOWDOWN_FACTOR_RANGE.end();
    let mut factor_capped = false;
    let factor = config.slowdown_factor.or_rule(|| {
        let (factor, was) = held_to(throttle_factor_rule(ratio, config.factor_margin), most);
        factor_capped = was;
        factor
    });
    let release = config
        .release_factor
        .or_rule(|| release_factor_rule(factor));
    (factor, factor_capped, release)
}

/// `value`, brought to `most` when it passes it, and whether it was.
fn held_to(value: Option<f64>, most: f64) -> (Option<f64>, bool) {
    match value {
        Some(value) if value > most => (Some(most), true),
        other => (other, false),
    }
}

/// What `task.topology.get` reads of the probe besides its reading (amendment 25 point 7):
/// off the frame, never at a service point.
pub(crate) struct ThrottleDiagnosis {
    /// Where the ratio of the levels in force comes from: `project`, or the branch of the
    /// rule that gave it.
    pub(crate) level_ratio_source: &'static str,
    /// The bytes reserved for the durations of a measure of the ratio of the levels: the
    /// participants times the place of each times a duration; `None` before the loop of the
    /// probe is calibrated.
    pub(crate) measure_room_bytes: Option<u64>,
}

/// What the probe keeps between two runs.
struct ProbeState {
    reference: Option<ProbeReference>,
    blocked: Option<ProbeBlocked>,
    factor: Option<f64>,
    release: Option<f64>,
    /// The factor of the rule was brought to the most of its setting.
    factor_capped: bool,
    hysteresis: Hysteresis,
    by_speed: bool,
    last_ratio: Option<f64>,
}

/// Fixed (structure): the sign of the main thread, in its byte: unknown.
const SIGN_UNKNOWN: u8 = 0;
/// Fixed (structure): the sign of the main thread says no.
const SIGN_NO: u8 = 1;
/// Fixed (structure): the sign of the main thread says yes.
const SIGN_YES: u8 = 2;

/// Fixed (structure): the loop of the probe, in its byte: no calibration waits for a worker.
const LENGTH_SETTLED: u8 = 0;
/// Fixed (structure): a start that did not wait left the calibration of the loop to a worker
/// of frame at rest.
const LENGTH_ASKED: u8 = 1;
/// Fixed (structure): a worker of frame calibrates the loop now.
const LENGTH_TAKEN: u8 = 2;

/// Fixed (structure): no measure runs, in the word of the epoch that runs.
pub(crate) const NO_MEASURE: u64 = 0;
/// The measure that ran is being read by the one that closed it.
const CLOSING: u64 = u64::MAX;

/// The epoch of the measure that runs in `running_epoch`, if one runs.
#[inline]
fn epoch_running<A: Atomics>(running_epoch: &A::U64) -> Option<u64> {
    let epoch = running_epoch.load(Ordering::Acquire);
    (epoch != NO_MEASURE && epoch != CLOSING).then_some(epoch)
}

/// The epoch of the measure a worker may close, if one runs and the start does not read it:
/// the epoch first, then whether the start reads it — the start says it reads before it
/// publishes the measure, so whoever sees the measure sees that too, and a worker late on the
/// window never closes the measure the start reads (amendment 17 point 1). Over the atomics
/// `A`: the hardware's in the engine, the model checker's in its model.
#[inline]
pub(crate) fn epoch_to_close<A: Atomics>(
    running_epoch: &A::U64,
    start_reads: &A::Bool,
) -> Option<u64> {
    epoch_running::<A>(running_epoch).filter(|_| !start_reads.load(Ordering::Acquire))
}

/// The count of a measure, with its number in the high half (its low 32 bits).
#[inline]
fn tagged(epoch: u64, count: u32) -> u64 {
    t3dd_base::word_of_halves(count, t3dd_base::low_half(epoch))
}

/// Whether `word` holds a count of the measure `epoch`: its high half is the epoch's low 32 bits.
#[inline]
fn is_of(word: u64, epoch: u64) -> bool {
    t3dd_base::high_half(word) == t3dd_base::low_half(epoch)
}

/// The count of `word` for the measure `epoch`: 0 when the word belongs to another.
#[inline]
fn count_of(word: u64, epoch: u64) -> u32 {
    if is_of(word, epoch) {
        t3dd_base::low_half(word)
    } else {
        0
    }
}

/// Adds one to the count of `word` for the measure `epoch`, if the word is still that
/// measure's: the count before, or `None` for a measure gone.
fn add_to(word: &AtomicU64, epoch: u64) -> Option<u32> {
    word.try_update(Ordering::AcqRel, Ordering::Acquire, |now| {
        is_of(now, epoch).then_some(now + 1)
    })
    .ok()
    .map(|before| count_of(before, epoch))
}

/// The measure of the ratio of the levels.
pub(crate) struct LevelMeasure {
    /// The place of each participant of a measure, reserved off the frame.
    places: Box<[AtomicRefCell<Vec<NanoDuration>>]>,
    /// The number of the last measure launched: a participant joins a measure once.
    epoch: AtomicU64,
    /// The measure running: its number, published last, once its fields are written; `0`
    /// when none runs, `CLOSING` while the one that closed it reads it. It is closed by a
    /// compare-and-swap on the number read, so that nobody ever closes a newer one.
    running_epoch: AtomicU64,
    /// A launch is under way: one at a time.
    launching: AtomicBool,
    /// When it ends, in `Nanos`.
    deadline: AtomicU64,
    /// The participants it wants.
    wanted: AtomicU32,
    /// The participants that took a place, and those that finished: each word carries the
    /// number of its measure in its high half (`tagged`), so that a participant of a measure
    /// gone never counts in the next one.
    joined: AtomicU64,
    finished: AtomicU64,
    /// A lot was posted while it ran.
    cut: AtomicBool,
    /// The starting thread waits for the measure and reads it itself: no worker closes it
    /// then — a worker of a low class, kept off the cores by a loaded machine, would hold the
    /// start for as long while it reads (amendment 17 point 1).
    start_reads: AtomicBool,
    /// The measures cut, and when the last one cut ended (`Nanos`, 0 for none): written
    /// without a lock, a cut measure being closed while a frame is in flight.
    cuts: AtomicU32,
    cut_ended: AtomicU64,
    /// Whether the last measure closed was cut: the status says so (§3.25).
    last_cut: AtomicBool,
    /// A measure is asked (a reread changed a fact).
    pending: AtomicBool,
    /// Tests only: a launch is held once its number is taken, before it writes the fields
    /// of its measure, while this is set.
    #[cfg(test)]
    hold_launch: AtomicBool,
    /// Tests only: a launch is held at its point now.
    #[cfg(test)]
    held_launch: AtomicBool,
    /// Tests only: a closer is held once it found a measure due, before it closes it, while
    /// this is set.
    #[cfg(test)]
    hold_close: AtomicBool,
    /// Tests only: a closer is held at its point now.
    #[cfg(test)]
    held_close: AtomicBool,
    /// Tests only: the pinger of the calibration of the spinning is held once it calibrated,
    /// before it clears the roles, while this is set.
    #[cfg(test)]
    hold_calibration: AtomicBool,
    /// Tests only: the pinger is held at its point now.
    #[cfg(test)]
    held_calibration: AtomicBool,
    /// Not before this instant, in `Nanos`.
    next_try: AtomicU64,
    /// The ratio measured, as bits; with `measured_present`.
    measured: AtomicU64,
    measured_present: AtomicBool,
    /// What the measures read: off the frame, under an ordinary lock.
    pub(crate) report: Mutex<LevelMeasureReport>,
}

/// The scheduler's probe.
pub(crate) struct Throttle {
    /// Its settings: off the frame (the probe runs at rest), under an ordinary lock, so that
    /// a change is never lost to a reading at the same moment.
    settings: Mutex<ThrottleConfig>,
    on: AtomicBool,
    interval_ns: AtomicU64,
    max_age_ns: AtomicU64,
    next_at: AtomicU64,
    /// What the probe keeps: taken to copy out and to judge, never held through the loop.
    state: Mutex<ProbeState>,
    /// The time of the last probe plus one, in `Nanos`; 0 when none.
    last_probe: AtomicU64,
    /// What the speed says (with the third sign).
    by_speed: AtomicBool,
    main_sign: AtomicU8,
    main_rereads: AtomicU64,
    /// The probes judged slower than the factor, since the start: what an author reads to
    /// see the false alerts of a margin too low (§3.25 point 3, TM-3).
    probes_slow: AtomicU64,
    /// Whether the calibration of the loop waits for a worker of frame at rest
    /// (`LENGTH_SETTLED`, `LENGTH_ASKED`, `LENGTH_TAKEN`).
    length: AtomicU8,
    /// The calibrations of the loop made, for the tests that count them.
    #[cfg(test)]
    length_calibrations: AtomicU32,
    pub(crate) level: LevelMeasure,
}

impl Throttle {
    /// The probe of a scheduler of `participants` places.
    pub(crate) fn new(config: ThrottleConfig, participants: usize) -> Self {
        let throttle = Self {
            settings: Mutex::new(config),
            on: AtomicBool::new(false),
            interval_ns: AtomicU64::new(0),
            max_age_ns: AtomicU64::new(0),
            next_at: AtomicU64::new(0),
            state: Mutex::new(ProbeState {
                reference: None,
                blocked: None,
                factor: None,
                release: None,
                factor_capped: false,
                hysteresis: Hysteresis::default(),
                by_speed: false,
                last_ratio: None,
            }),
            last_probe: AtomicU64::new(0),
            by_speed: AtomicBool::new(false),
            main_sign: AtomicU8::new(SIGN_UNKNOWN),
            main_rereads: AtomicU64::new(0),
            probes_slow: AtomicU64::new(0),
            length: AtomicU8::new(LENGTH_SETTLED),
            #[cfg(test)]
            length_calibrations: AtomicU32::new(0),
            level: LevelMeasure {
                places: (0..participants.max(1))
                    .map(|_| AtomicRefCell::new(Vec::new()))
                    .collect(),
                epoch: AtomicU64::new(0),
                running_epoch: AtomicU64::new(NO_MEASURE),
                launching: AtomicBool::new(false),
                deadline: AtomicU64::new(0),
                wanted: AtomicU32::new(0),
                joined: AtomicU64::new(0),
                finished: AtomicU64::new(0),
                cut: AtomicBool::new(false),
                start_reads: AtomicBool::new(false),
                cuts: AtomicU32::new(0),
                cut_ended: AtomicU64::new(0),
                last_cut: AtomicBool::new(false),
                pending: AtomicBool::new(false),
                #[cfg(test)]
                hold_launch: AtomicBool::new(false),
                #[cfg(test)]
                held_launch: AtomicBool::new(false),
                #[cfg(test)]
                hold_close: AtomicBool::new(false),
                #[cfg(test)]
                held_close: AtomicBool::new(false),
                #[cfg(test)]
                hold_calibration: AtomicBool::new(false),
                #[cfg(test)]
                held_calibration: AtomicBool::new(false),
                next_try: AtomicU64::new(0),
                measured: AtomicU64::new(0),
                measured_present: AtomicBool::new(false),
                report: Mutex::new(LevelMeasureReport::default()),
            },
        };
        throttle.set_rhythm(&config);
        throttle
    }

    /// Takes the rhythm of `config`.
    fn set_rhythm(&self, config: &ThrottleConfig) {
        let on = config.probe && config.interval.0 > 0;
        self.on.store(on, Ordering::Relaxed);
        self.interval_ns.store(config.interval.0, Ordering::Relaxed);
        self.max_age_ns
            .store(config.probe_age_limit().0, Ordering::Relaxed);
    }

    /// Takes new settings (`Scheduler::apply`), and the factor they give. A probe turned on
    /// after the start is calibrated now, off the frame, on this thread — once the
    /// calibration of the spinning ended, and when no worker is asked the loop: one
    /// calibration, never with the spinning —, and the ratio of the levels, never measured
    /// while it was off, is asked a measure.
    pub(crate) fn configure(&self, shared: &Shared, config: ThrottleConfig) {
        *self.settings.locked() = config;
        let was_on = self.on.load(Ordering::Relaxed);
        self.set_rhythm(&config);
        if !was_on && self.measured().is_none() {
            // Asked only when the machine needs one (`measure_needed`), the probe on.
            self.ask_measure(shared);
        }
        // Asked or taken, the loop is left to the worker that will take it or takes it. The word
        // is read first: a worker that settles it stored its reference before, so a settled word
        // read here shows that reference too, and the loop is never calibrated twice.
        let settled = self.length.load(Ordering::Acquire) == LENGTH_SETTLED;
        let uncalibrated = settled && {
            let state = self.state.locked();
            state.reference.is_none() && state.blocked != Some(ProbeBlocked::ClockTooCoarse)
        };
        if uncalibrated {
            if shared.calibration_roles.load(Ordering::Acquire) == 0 {
                self.calibrate_length(shared);
                self.reserve_places();
            } else {
                // The spinning is calibrated now: the loop after it, by a worker at rest.
                self.ask_length();
            }
        }
        self.refresh_factor(shared);
    }

    /// The settings in force.
    fn settings(&self) -> ThrottleConfig {
        *self.settings.locked()
    }

    /// The ratio measured at start, when it was.
    pub(crate) fn measured(&self) -> Option<f64> {
        self.level
            .measured_present
            .load(Ordering::Acquire)
            .then(|| f64::from_bits(self.level.measured.load(Ordering::Acquire)))
    }

    /// The ratio of the levels in force: posed by the project, or the rule (the capacities,
    /// or the ratio measured), brought to the most of `task.throttle.level_ratio` when the
    /// rule passes it (amendment 26 point 8); whether it was.
    fn level_ratio(&self, shared: &Shared, config: &ThrottleConfig) -> (Option<f64>, bool) {
        level_ratio_of(config, &shared.topology.locked(), self.measured())
    }

    /// Recomputes the factor from the ratio of the levels; the factor and the threshold of
    /// return set by the author win. A factor the rule gives past the most of
    /// `task.throttle.slowdown_factor` is brought to it, and the reading says so (amendment
    /// 26 point 8). Without a factor or without a threshold of return, the probe is blocked,
    /// and why: a value posed empty, or no ratio of the levels (amendment 25 point 15).
    pub(crate) fn refresh_factor(&self, shared: &Shared) {
        let config = self.settings();
        // Whether the ratio was brought to its most is read again by `reading`.
        let (ratio, _) = self.level_ratio(shared, &config);
        let (factor, factor_capped, release) = factors_of(&config, ratio);
        let blocked = match (factor, release) {
            (Some(_), Some(_)) => None,
            (None, _)
                if config.slowdown_factor == ProbeValue::Empty
                    || (config.slowdown_factor == ProbeValue::Rule
                        && config.level_ratio == ProbeValue::Empty) =>
            {
                Some(ProbeBlocked::ValuePosedEmpty)
            }
            (None, _) => Some(ProbeBlocked::LevelRatioUnmeasured),
            // A factor without a threshold of return: only a threshold posed empty.
            (Some(_), None) => Some(ProbeBlocked::ValuePosedEmpty),
        };
        let mut state = self.state.locked();
        state.factor = factor;
        state.release = release;
        state.factor_capped = factor_capped;
        // A clock too coarse, found by the calibration, stays: no value of the author lifts
        // it, and no other reason takes its place. Any other reason is the one judged now.
        if state.blocked != Some(ProbeBlocked::ClockTooCoarse) {
            state.blocked = blocked;
        }
    }

    /// Calibrates the length of the loop, off the frame and never with the calibration of the
    /// spinning: at start on the starting thread — on a worker of frame at rest, for a start
    /// that did not wait (`settle_length`) —, or when the probe is turned on, on the thread
    /// that applies the settings — on a worker of frame at rest, the spinning calibrated then.
    pub(crate) fn calibrate_length(&self, shared: &Shared) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        #[cfg(test)]
        self.length_calibrations.fetch_add(1, Ordering::Relaxed);
        let config = self.settings();
        let rule = ProbeLengthRule {
            min_resolution_multiple: config.min_resolution_multiple,
            least_iterations: config.least_iterations,
            most_iterations: config.most_iterations,
            calibration_runs: config.calibration_runs,
        };
        let length = calibrate_probe_length(&shared.clock, shared.clock_resolution, &rule);
        let mut state = self.state.locked();
        match length {
            Ok(length) => state.reference = Some(ProbeReference::new(length)),
            Err(blocked) => state.blocked = Some(blocked),
        }
    }

    /// Leaves the calibration of the loop to a worker of frame at rest (`settle_length`), never
    /// with the calibration of the spinning: a start that did not wait, or settings applied
    /// while the spinning is calibrated. The probe off, nothing is asked — the read of `on`
    /// that `calibrate_length` makes —, and the loop stays settled; a loop already asked or
    /// taken is asked no second time.
    pub(crate) fn ask_length(&self) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        let _already_asked_or_taken = self.length.compare_exchange(
            LENGTH_SETTLED,
            LENGTH_ASKED,
            Ordering::AcqRel,
            Ordering::Relaxed,
        );
    }

    /// A worker of frame at rest calibrates the loop left to it, once the calibration of the
    /// spinning ended: one worker, once, the places of the measure reserved after it. Called
    /// by `maybe_probe` only, once the time of the probe came and no image is in flight: off
    /// the frame, a rest during an image leaves it to a later one.
    fn settle_length(&self, shared: &Shared) {
        if shared.calibration_roles.load(Ordering::Acquire) != 0
            || self
                .length
                .compare_exchange(
                    LENGTH_ASKED,
                    LENGTH_TAKEN,
                    Ordering::AcqRel,
                    Ordering::Relaxed,
                )
                .is_err()
        {
            return;
        }
        self.calibrate_length(shared);
        self.reserve_places();
        self.refresh_factor(shared);
        self.length.store(LENGTH_SETTLED, Ordering::Release);
    }

    /// The best duration of the loop seen: the reference.
    fn reference(&self) -> Option<ProbeLength> {
        let reference = self.state.locked().reference?;
        Some(ProbeLength {
            iterations: reference.iterations(),
            reference: reference.best(),
        })
    }

    /// Runs the probe on the frame worker of place `place`, about to sleep: when it is on,
    /// its time came, and nothing is in flight. Off, it reads no clock. What it needs is
    /// copied out first: the state is not held through the loop, so that a new factor set
    /// meanwhile is never lost.
    pub(crate) fn maybe_probe(&self, shared: &Shared, place: usize) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        let now = shared.clock.now();
        let next = self.next_at.load(Ordering::Relaxed);
        if now.0 < next || shared.frame_in_flight() {
            return;
        }
        // The loop left to a worker is calibrated first; until then, no probe: it has no
        // reference. Read once the time of the probe came only — once per interval in the
        // steady state, never at each rest —, and before the interval is taken: a rest that
        // settles the loop, or cannot yet, leaves `next_at` as it was, so that the next rest
        // tries again.
        if self.length.load(Ordering::Acquire) != LENGTH_SETTLED {
            self.settle_length(shared);
            return;
        }
        let interval = self.interval_ns.load(Ordering::Relaxed);
        if self
            .next_at
            .compare_exchange(
                next,
                now.saturating_add(NanoDuration(interval)).0,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_err()
        {
            return;
        }
        let config = self.settings();
        let (reference, factor) = {
            let state = self.state.locked();
            if state.blocked.is_some() {
                return;
            }
            let (Some(reference), Some(factor)) = (state.reference, state.factor) else {
                return;
            };
            (reference, factor)
        };
        let run = run_probe_loop(
            reference.iterations(),
            &shared.clock,
            Some(reference.cut(factor)),
        );
        {
            let mut state = self.state.locked();
            // The factor and the threshold of return in force now: a change during the loop
            // is taken, not lost.
            let (Some(mut reference), Some(factor), Some(release)) =
                (state.reference, state.factor, state.release)
            else {
                return;
            };
            let verdict = reference.judge(&run, factor);
            if verdict.slower_than_factor {
                self.probes_slow.fetch_add(1, Ordering::Relaxed);
            }
            state.reference = Some(reference);
            state.last_ratio = Some(verdict.ratio);
            state.by_speed = state.hysteresis.observe(
                verdict.ratio,
                verdict.slower_than_factor,
                release,
                config.confirmations,
                config.confined_probes,
            );
            self.by_speed.store(state.by_speed, Ordering::Release);
        }
        self.last_probe
            .store(now.0.saturating_add(1), Ordering::Release);
        if shared.counting()
            && let Some(slot) = shared.slots.get(place)
        {
            slot.counters.add(Counter::ProbesRun, 1);
        }
        self.post_main_reread(shared);
    }

    /// Posts the reread of the class of the main thread into its inbox: it does it at its
    /// service point, never during a run. Without an attached main thread, nothing.
    fn post_main_reread(&self, shared: &Shared) {
        let main = shared.main_participant.load(Ordering::Acquire);
        let Some(place) = main
            .checked_sub(1)
            .and_then(|place| usize::try_from(place).ok())
        else {
            return;
        };
        let task = PooledTask::Fixed {
            kind: &MAIN_CLASS_REREAD,
            payload: TaskPayload::default(),
        };
        // A full inbox drops this reread: the next probe posts another.
        let _ = post_to_inbox(shared, place, None, task, Band::Service);
    }

    /// Takes what the class of the main thread says (at its attach, then at each reread).
    pub(crate) fn take_main_sign(&self, read_back: ReadBack) {
        let sign = match main_thread_says_throttled(read_back) {
            Some(true) => SIGN_YES,
            Some(false) => SIGN_NO,
            None => SIGN_UNKNOWN,
        };
        self.main_sign.store(sign, Ordering::Release);
    }

    /// What the probe says now.
    pub(crate) fn reading(&self, shared: &Shared) -> ThrottleReading {
        let main_thread_says = match self.main_sign.load(Ordering::Acquire) {
            SIGN_YES => Some(true),
            SIGN_NO => Some(false),
            _ => None,
        };
        let (blocked, last_ratio, factor, factor_capped) = {
            let state = self.state.locked();
            (
                state.blocked,
                state.last_ratio,
                state.factor,
                state.factor_capped,
            )
        };
        let config = self.settings();
        let (level_ratio, level_ratio_capped) = self.level_ratio(shared, &config);
        let last = self.last_probe.load(Ordering::Acquire);
        let age = last
            .checked_sub(1)
            .map(|at| shared.clock.now().saturating_since(Nanos(at)));
        let on = self.on.load(Ordering::Relaxed);
        let fresh = age.is_some_and(|age| age.0 <= self.max_age_ns.load(Ordering::Relaxed));
        let throttled = (on && blocked.is_none() && fresh)
            .then(|| self.by_speed.load(Ordering::Acquire) || main_thread_says == Some(true));
        ThrottleReading {
            throttled,
            last_ratio,
            age,
            blocked: if on { blocked } else { None },
            main_thread_says,
            slowdown_factor: factor,
            level_ratio,
            level_ratio_capped,
            slowdown_factor_capped: factor_capped,
            main_thread_rereads: self.main_rereads.load(Ordering::Relaxed),
        }
    }

    /// What `task.topology.get` reads besides the reading, on `topology`, the one it reports.
    pub(crate) fn diagnosis(&self, topology: &CpuTopology) -> ThrottleDiagnosis {
        let config = self.settings();
        let level_ratio_source = if config.level_ratio == ProbeValue::Empty {
            "empty"
        } else if config.level_ratio != ProbeValue::Rule {
            "project"
        } else {
            let origin: LevelRatioOrigin = level_ratio_by_rule(topology, self.measured()).1;
            origin.name()
        };
        let measure_room_bytes = self.reference().map(|length| {
            let room = level_ratio_room(
                config.level_least_durations,
                config.level_calibration,
                length.reference,
            );
            let participants = u64::try_from(self.level.places.len()).unwrap_or(u64::MAX);
            let duration_bytes = u64::try_from(size_of::<NanoDuration>()).unwrap_or(u64::MAX);
            room.saturating_mul(participants)
                .saturating_mul(duration_bytes)
        });
        ThrottleDiagnosis {
            level_ratio_source,
            measure_room_bytes,
        }
    }

    /// The probes judged slower than the factor since the start.
    pub(crate) fn probes_slow(&self) -> u64 {
        self.probes_slow.load(Ordering::Relaxed)
    }

    /// Whether a measure of the ratio of the levels is asked and not yet done: the fact in
    /// force is to be measured again (§3.25 point 3).
    pub(crate) fn remeasure_pending(&self) -> bool {
        self.level.pending.load(Ordering::Acquire)
    }

    /// Whether the topology asks for a measure of the ratio: levels in use without their
    /// capacity, and the probe on.
    pub(crate) fn measure_needed(&self, shared: &Shared) -> bool {
        self.on.load(Ordering::Relaxed) && {
            let topology = shared.topology.locked();
            !topology.capacities_given() && topology.levels_in_use() > 1
        }
    }

    /// Tests only: the point of the pinger between its calibration of the spinning and the
    /// clearing of the roles (`calibrate`).
    #[cfg(test)]
    pub(crate) fn hold_calibration_point(&self) {
        crate::participant::worker::tests::hold_at_point(
            &self.level.hold_calibration,
            &self.level.held_calibration,
        );
    }

    /// Asks a measure again (a reread changed a fact): it runs when nothing is in flight.
    pub(crate) fn ask_measure(&self, shared: &Shared) {
        if self.measure_needed(shared) {
            self.level.pending.store(true, Ordering::Release);
            self.level.next_try.store(0, Ordering::Release);
        }
    }

    /// Reserves the place of each participant of a measure, off the frame: room for every
    /// loop the window lets the fastest play (`level_ratio_room`).
    pub(crate) fn reserve_places(&self) {
        let Some(length) = self.reference() else {
            return;
        };
        let config = self.settings();
        let room = level_ratio_room(
            config.level_least_durations,
            config.level_calibration,
            length.reference,
        );
        let room = usize::try_from(room).unwrap_or(usize::MAX);
        for place in &self.level.places {
            if let Ok(mut place) = place.try_borrow_mut() {
                place.clear();
                place.reserve(room);
            }
        }
    }

    /// Launches a measure of `wanted` participants, now: the workers asleep are woken to
    /// join it. Whether it was launched. A measure nobody can join (`wanted` = 0, or a window
    /// of zero) is closed at once, with an empty reading (amendment 6, point 7).
    pub(crate) fn launch_measure(&self, shared: &Shared, wanted: u32) -> bool {
        let config = self.settings();
        let level = &self.level;
        if level.launching.swap(true, Ordering::AcqRel) {
            return false;
        }
        // One runs, or is still being read: not now.
        if level.running_epoch.load(Ordering::Acquire) != NO_MEASURE {
            level.launching.store(false, Ordering::Release);
            return false;
        }
        let now = shared.clock.now();
        for place in &level.places {
            if let Ok(mut place) = place.try_borrow_mut() {
                place.clear();
            }
        }
        let wanted = wanted.min(t3dd_base::saturated_u32(level.places.len()));
        let epoch = level.epoch.fetch_add(1, Ordering::AcqRel) + 1;
        #[cfg(test)]
        crate::participant::worker::tests::hold_at_point(&level.hold_launch, &level.held_launch);
        level.wanted.store(wanted, Ordering::Release);
        level.joined.store(tagged(epoch, 0), Ordering::Release);
        level.finished.store(tagged(epoch, 0), Ordering::Release);
        level.cut.store(false, Ordering::Release);
        level.deadline.store(
            now.saturating_add(config.level_calibration).0,
            Ordering::Release,
        );
        {
            let mut report = level.report.locked();
            report.started = Some(now);
            report.ended = None;
            report.launched += 1;
        }
        if wanted == 0 || config.level_calibration.0 == 0 {
            // Nobody can join it: read at once, never published as running.
            self.read_measure(shared);
            level.launching.store(false, Ordering::Release);
            return true;
        }
        // Published last: whoever sees it running sees its new deadline and its counts, and
        // never closes it as the old one.
        level.running_epoch.store(epoch, Ordering::Release);
        level.launching.store(false, Ordering::Release);
        wake_all(shared);
        true
    }

    /// The epoch of the measure running, if one runs.
    #[inline]
    pub(crate) fn measure_epoch(&self) -> Option<u64> {
        epoch_running::<Hardware>(&self.level.running_epoch)
    }

    /// The measure running, when a participant that last joined `joined_epoch` has a place
    /// to take in it: only then does it keep from sleeping (amendment 6, point 7).
    #[inline]
    pub(crate) fn place_for(&self, shared: &Shared, joined_epoch: u64) -> Option<u64> {
        let level = &self.level;
        self.measure_epoch().filter(|&epoch| {
            epoch != joined_epoch
                && count_of(level.joined.load(Ordering::Acquire), epoch)
                    < level.wanted.load(Ordering::Acquire)
                && shared.clock.now().0 < level.deadline.load(Ordering::Acquire)
        })
    }

    /// Closes the measure running when its deadline is past and every participant that took
    /// a place finished: whoever sees it closes it, so that a measure is always closed.
    pub(crate) fn close_if_due(&self, shared: &Shared) {
        let level = &self.level;
        if let Some(epoch) = epoch_to_close::<Hardware>(&level.running_epoch, &level.start_reads)
            && shared.clock.now().0 >= level.deadline.load(Ordering::Acquire)
            && self.all_finished(epoch)
        {
            #[cfg(test)]
            crate::participant::worker::tests::hold_at_point(&level.hold_close, &level.held_close);
            self.close(shared, epoch);
        }
    }

    /// Closes the measure `epoch`, if it still runs: once, by whoever wins the swap; a newer
    /// measure is never closed for an older one. The winner reads it, then frees the place.
    fn close(&self, shared: &Shared, epoch: u64) {
        let level = &self.level;
        if level
            .running_epoch
            .compare_exchange(epoch, CLOSING, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            self.read_measure(shared);
            level.running_epoch.store(NO_MEASURE, Ordering::Release);
            super::scheduler::wake_waiter(shared);
        }
    }

    /// Whether every participant that took a place in the measure `epoch` finished.
    fn all_finished(&self, epoch: u64) -> bool {
        let level = &self.level;
        let joined = count_of(level.joined.load(Ordering::Acquire), epoch)
            .min(level.wanted.load(Ordering::Acquire));
        count_of(level.finished.load(Ordering::Acquire), epoch) >= joined
    }

    /// The starting thread will read the measure it launches: from now until it read it, no
    /// worker closes a measure.
    pub(crate) fn start_reads(&self, reads: bool) {
        self.level.start_reads.store(reads, Ordering::Release);
    }

    /// The starting thread waits for the measure to close, and closes and reads it itself
    /// (amendment 17 point 1): at its deadline once every participant that took a place
    /// finished, and one window later at the latest — a participant kept off the cores by a
    /// loaded machine is not waited for longer; what it measured, still held, is left out.
    pub(crate) fn wait_measure(&self, shared: &Shared) {
        let level = &self.level;
        let window = self.settings().level_calibration;
        loop {
            let running = level.running_epoch.load(Ordering::Acquire);
            if running == NO_MEASURE {
                return;
            }
            let deadline = Nanos(level.deadline.load(Ordering::Acquire));
            let latest = deadline.saturating_add(window);
            let now = shared.clock.now();
            let until = if running == CLOSING {
                // Being read by a closer of before the start: it wakes this thread once read.
                None
            } else if now < deadline {
                Some(deadline)
            } else if self.all_finished(running) || now >= latest {
                self.close(shared, running);
                continue;
            } else {
                // A participant still plays: it wakes this thread when it finishes.
                Some(latest)
            };
            match until {
                Some(until) => std::thread::park_timeout(core::time::Duration::from_nanos(
                    until.saturating_since(now).0,
                )),
                None => std::thread::park(),
            }
        }
    }

    /// A worker about to sleep: launches the measure asked, when nothing is in flight and
    /// its time came.
    pub(crate) fn maybe_launch(&self, shared: &Shared) {
        let level = &self.level;
        if !level.pending.load(Ordering::Acquire) {
            return;
        }
        // The calibration of the spinning first, then the loop the measure plays, then the
        // measure, never together.
        if shared.calibration_roles.load(Ordering::Acquire) != 0
            || self.length.load(Ordering::Acquire) != LENGTH_SETTLED
        {
            return;
        }
        let now = shared.clock.now();
        if now.0 < level.next_try.load(Ordering::Acquire) || shared.frame_in_flight() {
            return;
        }
        if level
            .pending
            .compare_exchange(true, false, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let wanted = t3dd_topology::level_ratio_participants(&shared.topology.locked()).count;
        let workers =
            shared.family_size(super::Family::Frame) + shared.family_size(super::Family::Service);
        if !self.launch_measure(shared, wanted.min(workers)) {
            // Another launch or a reading under way: the measure stays asked.
            level.pending.store(true, Ordering::Release);
        }
    }

    /// Joins the measure of `epoch`, as one participant: plays the loop until the deadline,
    /// or until a lot of a frame is posted (the measure is cut, the fact unchanged). The last
    /// one to finish reads the ratio; one that finds no place closes it if it is due.
    pub(crate) fn join_measure(&self, shared: &Shared, epoch: u64) {
        let level = &self.level;
        if level.running_epoch.load(Ordering::Acquire) != epoch {
            return;
        }
        let deadline = Nanos(level.deadline.load(Ordering::Acquire));
        if shared.clock.now() >= deadline {
            self.close_if_due(shared);
            return;
        }
        // A place in this measure only: a measure gone, it withdraws without counting.
        let Some(place) = add_to(&level.joined, epoch) else {
            return;
        };
        if place >= level.wanted.load(Ordering::Acquire) {
            // No place left: it is not waited for (the count is bounded by `wanted`).
            self.close_if_due(shared);
            return;
        }
        let iterations = self.reference().map_or(0, |length| length.iterations);
        if let Some(cell) = usize::try_from(place)
            .ok()
            .and_then(|place| level.places.get(place))
            && let Ok(mut durations) = cell.try_borrow_mut()
        {
            while shared.clock.now() < deadline {
                if shared.runs_open.load(Ordering::Acquire) > 0 || shared.frame_waiting() {
                    level.cut.store(true, Ordering::Release);
                    break;
                }
                if level.cut.load(Ordering::Acquire) {
                    break;
                }
                let run = run_probe_loop(iterations, &shared.clock, None);
                // The room was reserved for every loop of the window: never past it.
                if durations.len() < durations.capacity() {
                    durations.push(run.duration);
                }
            }
        }
        let _counted = add_to(&level.finished, epoch);
        if level.start_reads.load(Ordering::Acquire) {
            // The starting thread reads it: told that one more finished.
            super::scheduler::wake_waiter(shared);
        } else if level.cut.load(Ordering::Acquire) && self.all_finished(epoch) {
            self.close(shared, epoch);
        } else {
            self.close_if_due(shared);
        }
    }

    /// Reads the measure that ended, by the one that closed it (or launched it, when nobody
    /// could join it). Off the frame (nothing in flight): it allocates the lists it reads.
    fn read_measure(&self, shared: &Shared) {
        let level = &self.level;
        let now = shared.clock.now();
        if level.cut.load(Ordering::Acquire) {
            // Cut by a lot of a frame, posted or in flight: nothing is read, nothing is
            // allocated, no lock is taken — the fact stays as it was, and the measure is
            // asked again at the next interval, when nothing is in flight (DEC-080).
            level.pending.store(true, Ordering::Release);
            level.next_try.store(
                now.0
                    .saturating_add(self.interval_ns.load(Ordering::Relaxed)),
                Ordering::Release,
            );
            level.cuts.fetch_add(1, Ordering::AcqRel);
            level.cut_ended.store(now.0.max(1), Ordering::Release);
            level.last_cut.store(true, Ordering::Release);
            return;
        }
        let config = self.settings();
        let wanted = usize::try_from(level.wanted.load(Ordering::Acquire)).unwrap_or(0);
        let mut lists: Vec<Vec<NanoDuration>> = level
            .places
            .iter()
            .take(wanted)
            .map(|place| {
                place
                    .try_borrow()
                    .map(|durations| durations.clone())
                    .unwrap_or_default()
            })
            .collect();
        let levels = shared.topology.locked().levels_in_use();
        let reading = read_level_ratio(
            &mut lists,
            levels,
            shared.clock_resolution,
            &LevelRatioRule {
                interrupt_factor: config.level_interrupt_factor,
                least_durations: config.level_least_durations,
                noise: config.noise,
            },
        );
        if let Some(ratio) = reading.ratio {
            level.measured.store(ratio.to_bits(), Ordering::Release);
            level.measured_present.store(true, Ordering::Release);
        }
        {
            let mut report = level.report.locked();
            report.ended = Some(now);
            report.last = Some(reading);
        }
        level.last_cut.store(false, Ordering::Release);
        self.refresh_factor(shared);
    }

    /// What the measures read, for the status: off the frame. The cut ones are counted; when
    /// the last one closed was cut — after the last start — it ended then and says it was
    /// cut (`MeasureCut`, §3.25), with no ratio.
    pub(crate) fn level_report(&self) -> LevelMeasureReport {
        let level = &self.level;
        let mut report = level.report.locked().clone();
        report.cut = level.cuts.load(Ordering::Acquire);
        let cut_ended = Nanos(level.cut_ended.load(Ordering::Acquire));
        let after_start = report.started.is_none_or(|started| started <= cut_ended);
        if level.last_cut.load(Ordering::Acquire) && cut_ended.0 != 0 && after_start {
            report.ended = Some(cut_ended);
            report.last = Some(LevelRatioReading {
                ratio: None,
                absent: vec![LevelRatioAbsence::MeasureCut],
                groups: 0,
                durations_kept: 0,
                loops_interrupted: 0,
                fastest_median_ns: None,
                slowest_median_ns: None,
            });
        }
        report
    }
}

/// The reread of the class of the main thread, run by it at its service point.
fn reread_main_class(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let throttle = &ctx.shared.throttle;
    throttle.take_main_sign(current_thread_class());
    throttle.main_rereads.fetch_add(1, Ordering::Relaxed);
}

/// The kind of the reread of the class of the main thread.
static MAIN_CLASS_REREAD: TaskKind = TaskKind {
    name: "task.main_class_reread",
    run: reread_main_class,
};

#[cfg(test)]
mod tests {
    use super::Hysteresis;

    /// The factor and the threshold of return of a test.
    const FACTOR: f64 = 2.0;
    const RELEASE: f64 = 1.5;

    fn observe(hysteresis: &mut Hysteresis, ratio: f64, confined: u32) -> bool {
        hysteresis.observe(ratio, ratio > FACTOR, RELEASE, 3, confined)
    }

    #[test]
    fn throttle_hysteresis_needs_consecutive_probes() {
        let mut hysteresis = Hysteresis::default();
        // Two slow probes, then a fast one: not enough in a row.
        assert!(!observe(&mut hysteresis, 3.0, 0));
        assert!(!observe(&mut hysteresis, 3.0, 0));
        assert!(!observe(&mut hysteresis, 1.0, 0));
        assert!(!observe(&mut hysteresis, 3.0, 0));
        assert!(!observe(&mut hysteresis, 3.0, 0));
        assert!(observe(&mut hysteresis, 3.0, 0));
        // Between the two thresholds, it stays; three under the threshold of return free it.
        assert!(observe(&mut hysteresis, 1.8, 0));
        assert!(observe(&mut hysteresis, 1.0, 0));
        assert!(observe(&mut hysteresis, 1.0, 0));
        assert!(!observe(&mut hysteresis, 1.0, 0));
    }

    #[test]
    fn confined_probes_off_by_default() {
        let mut hysteresis = Hysteresis::default();
        // A process confined to the slow cores: every probe between the two thresholds.
        for _ in 0..100 {
            assert!(!observe(&mut hysteresis, 1.8, 0));
        }
    }

    #[test]
    fn confined_probes_flag_when_no_probe_comes_back_fast() {
        let mut hysteresis = Hysteresis::default();
        for _ in 0..4 {
            assert!(!observe(&mut hysteresis, 1.8, 5));
        }
        assert!(observe(&mut hysteresis, 1.8, 5));
        assert!(observe(&mut hysteresis, 1.9, 5));
        // One probe back to the speed of the fast level: false again.
        assert!(!observe(&mut hysteresis, 1.0, 5));
    }
}

#[cfg(test)]
mod measure_tests {
    use core::sync::atomic::{AtomicBool, Ordering};
    use core::time::Duration;
    use std::sync::{Arc, Mutex};
    use t3dd_topology::CpuTopology;

    use t3dd_base::NanoDuration;
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_until};

    use super::{LENGTH_ASKED, LENGTH_SETTLED};
    use crate::fixed::TaskTraits;
    use crate::participant::test_waits::until;
    use crate::participant::{Count, Scheduler, SchedulerConfig, TaskError, ThrottleConfig};
    use crate::queue::Band;
    use crate::threads::{NativeThreads, ThreadProvider};

    /// Fixed (test): the length of a measure of the tests that has one.
    const MEASURE_LENGTH: NanoDuration = NanoDuration(5_000_000);

    /// Fixed (test): a sleep past the end of a measure of [`MEASURE_LENGTH`]: twice its length.
    const PAST_THE_MEASURE: Duration = Duration::from_nanos(MEASURE_LENGTH.0 * 2);

    /// Fixed (test): the window in which a worker that turns without work would move the count of
    /// the empty searches: a fifth of a second.
    const QUIET_WINDOW: Duration = Duration::from_millis(200);

    /// A scheduler without threads on two levels, whose measures last `window`. The window is
    /// given to the measure itself, after the start: a window of no length, or longer than
    /// its setting admits, is no configuration the scheduler takes, and these tests judge
    /// the measure alone.
    fn two_levels(window: NanoDuration) -> Scheduler {
        let scheduler = crate::test_support::threadless_on(
            &SchedulerConfig::default(),
            &t3dd_topology::test_support::levels_machine(&[("Performance", 2), ("Efficiency", 2)]),
        );
        scheduler
            .shared
            .throttle
            .settings
            .locked()
            .level_calibration = window;
        scheduler
    }

    /// A probe off at the start, turned on by an application, asks the measure of the ratio of
    /// the levels it never had: never left unmeasured until the machine changes.
    #[test]
    fn a_probe_turned_on_after_the_start_asks_its_measure() -> Result<(), TaskError> {
        let topology =
            t3dd_topology::test_support::levels_machine(&[("Performance", 2), ("Efficiency", 2)]);
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.throttle.probe = false;
        let scheduler = crate::test_support::threadless_on(&config, &topology);
        let throttle = &scheduler.shared.throttle;
        assert!(!throttle.level.pending.load(Ordering::Acquire));
        config.throttle.probe = true;
        scheduler.apply(&config, &topology)?;
        assert!(
            throttle.level.pending.load(Ordering::Acquire),
            "no measure asked for a probe turned on"
        );
        Ok(())
    }

    /// The scheduler of [`two_levels`], whose measure of `window` is launched for its two
    /// places — the start said to read it first when `read_by_the_start`.
    fn measuring(window: NanoDuration, read_by_the_start: bool) -> Scheduler {
        let scheduler = two_levels(window);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        if read_by_the_start {
            throttle.start_reads(true);
        }
        assert!(throttle.launch_measure(shared, 2));
        scheduler
    }

    /// A measure of no length, asked of real workers, ends at once and leaves none of them
    /// turning without work: once they settle, none searches in vain for a whole window. No
    /// setting admits a window of no length; it is given to the measure itself.
    #[test]
    fn a_measure_of_no_length_leaves_no_worker_idle() -> Result<(), TaskError> {
        let topology = CpuTopology::given_levels(&[("Performance", 2), ("Efficiency", 2)])?;
        let scheduler = Scheduler::start(&SchedulerConfig::default(), &topology)?;
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        throttle.settings.locked().level_calibration = NanoDuration(0);
        let before = throttle.level.report.locked().launched;
        throttle.ask_measure(shared);
        assert!(throttle.launch_measure(shared, 2));
        let report = throttle.level.report.locked().clone();
        assert_eq!(report.launched, before + 1);
        assert!(report.ended.is_some(), "{report:?}");
        // A worker that turned without work would never let the count rest; looks of
        // `QUIET_WINDOW` each, at most the bound of a wait of the tests.
        let empty = || scheduler.status().counter(crate::Counter::EmptySearches);
        let settled = until(|| {
            let seen = empty();
            std::thread::sleep(QUIET_WINDOW);
            empty() == seen
        });
        assert!(settled, "a worker turns without work");
        Ok(())
    }

    /// A measure with no place to take, or of no length, is closed as it is launched.
    #[test]
    fn a_measure_with_nobody_or_no_time_closes_at_once() {
        for (window, wanted) in [(MEASURE_LENGTH, 0), (NanoDuration(0), 2)] {
            let scheduler = two_levels(window);
            let shared = &scheduler.shared;
            let throttle = &shared.throttle;
            assert!(throttle.launch_measure(shared, wanted));
            assert_eq!(throttle.measure_epoch(), None);
            assert_eq!(throttle.place_for(shared, 0), None);
            let report = throttle.level.report.locked().clone();
            assert_eq!(report.launched, 1);
            assert!(report.ended.is_some());
        }
    }

    /// A measure nobody joins (its workers busy past its window) is closed by whoever sees
    /// its deadline past, with an empty reading; past it, nobody keeps from sleeping for it.
    #[test]
    fn a_measure_nobody_joins_is_closed_past_its_deadline() {
        let scheduler = measuring(MEASURE_LENGTH, false);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        assert!(throttle.measure_epoch().is_some());
        assert!(throttle.place_for(shared, 0).is_some());
        std::thread::sleep(PAST_THE_MEASURE);
        assert_eq!(throttle.place_for(shared, 0), None);
        throttle.close_if_due(shared);
        assert_eq!(throttle.measure_epoch(), None);
        let report = throttle.level.report.locked().clone();
        assert!(report.ended.is_some());
        assert!(report.last.is_some_and(|reading| reading.ratio.is_none()));
        // The starting thread that waits for one returns the same way.
        assert!(throttle.launch_measure(shared, 2));
        throttle.wait_measure(shared);
        assert_eq!(throttle.measure_epoch(), None);
    }

    /// A closer that looks at the measures, on another thread, never closes a measure
    /// launched after the one it found due — each of the two moments of the race held by a
    /// point of the tests, so that the race is played, not hoped for. (a) A launch held after
    /// it took its number, before it wrote its fields: the closer finds nothing to close, the
    /// measure being published last. (b) A closer held after it found the old measure due,
    /// while the old one is closed and the new one launched: let go, it closes nothing, the
    /// close taking only the number it found.
    #[test]
    fn a_new_measure_is_never_closed_as_the_old_one() {
        let scheduler = two_levels(NanoDuration(60_000_000_000));
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        let level = &throttle.level;
        // (a) Every wait is bounded and nothing fails inside the scope: it always ends.
        let hold_launch_raised = Lift::holding(&level.hold_launch);
        let (launched, held, read_half) = std::thread::scope(|scope| {
            let launcher = scope.spawn(|| throttle.launch_measure(shared, 2));
            let held = until(|| level.held_launch.load(Ordering::Acquire));
            throttle.close_if_due(shared);
            // No measure was read yet: a reading now is the half-launched one, closed.
            let read_half = level.report.locked().last.is_some();
            drop(hold_launch_raised);
            (launcher.join().unwrap_or(false), held, read_half)
        });
        assert!(held, "the launch never came to its point");
        assert!(launched, "never launched");
        assert!(
            !read_half,
            "a measure half launched was closed as an old one"
        );
        let Some(old) = throttle.measure_epoch() else {
            panic!("the measure launched does not run");
        };
        // (b) The old measure is due; a closer finds it so, and is held before it closes.
        level.deadline.store(0, Ordering::Release);
        let hold_close_raised = Lift::holding(&level.hold_close);
        let (relaunched, held, closer_ended) = std::thread::scope(|scope| {
            let closer = scope.spawn(|| throttle.close_if_due(shared));
            let held = until(|| level.held_close.load(Ordering::Acquire));
            throttle.close(shared, old);
            let relaunched = throttle.launch_measure(shared, 2);
            drop(hold_close_raised);
            let closer_ended = closer.join().is_ok();
            (relaunched, held, closer_ended)
        });
        assert!(held, "the closer never came to its point");
        assert!(closer_ended, "the closer panicked");
        assert!(relaunched, "the new measure was not launched");
        let new = throttle.measure_epoch();
        assert!(
            new.is_some() && new != Some(old),
            "the new measure was closed as the old one"
        );
    }

    /// A measure cut by a lot of a frame is closed on the frame's path: it allocates
    /// nothing and waits for nobody — not even for the lock of the thread that waits at
    /// the start or the stop, which nobody waits on now.
    #[test]
    fn a_cut_measure_closes_without_allocating_or_waiting() -> Result<(), TaskError> {
        let scheduler = measuring(NanoDuration(60_000_000_000), false);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        let epoch = throttle.measure_epoch().ok_or(TaskError::Stopping)?;
        throttle.level.cut.store(true, Ordering::Release);
        // Another thread holds the lock of the waiter: a close that took it would wait.
        let held = shared.waiter.locked();
        let (sender, receiver) = std::sync::mpsc::channel();
        let closed = std::thread::scope(|scope| {
            scope.spawn(|| {
                let _ = sender.send(t3dd_base::test_support::allocations_of!(
                    || throttle.close(shared, epoch)
                ));
            });
            let closed = receiver.recv_timeout(TEST_WAIT_LIMIT).ok();
            drop(held);
            closed
        });
        assert_eq!(closed, Some(0), "the close waited, or allocated");
        assert_eq!(throttle.measure_epoch(), None);
        // It says it was cut, with no ratio, and when it ended.
        let report = throttle.level_report();
        assert_eq!(report.cut, 1);
        assert!(report.ended.is_some());
        assert!(report.last.is_some_and(|reading| {
            reading.ratio.is_none()
                && reading
                    .absent
                    .contains(&t3dd_topology::LevelRatioAbsence::MeasureCut)
        }));
        Ok(())
    }

    /// The start reads the measure itself: a worker that would close it — and could then be
    /// kept off the cores, mid-reading, by a loaded machine — leaves it alone (amendment 17
    /// point 1).
    #[test]
    fn while_the_start_reads_no_worker_closes_the_measure() {
        let scheduler = measuring(MEASURE_LENGTH, true);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        std::thread::sleep(PAST_THE_MEASURE);
        throttle.close_if_due(shared);
        assert!(
            throttle.measure_epoch().is_some(),
            "a worker closed the measure the start reads"
        );
        throttle.wait_measure(shared);
        throttle.start_reads(false);
        assert_eq!(throttle.measure_epoch(), None);
    }

    /// A participant that took a place and never finishes — kept off the cores — holds the
    /// start one window past the deadline at most: the start closes the measure without it.
    #[test]
    fn a_participant_kept_off_the_cores_does_not_hold_the_start() {
        let scheduler = measuring(MEASURE_LENGTH, true);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        let Some(epoch) = throttle.measure_epoch() else {
            panic!("no measure");
        };
        // It took its place, and never comes back.
        assert_eq!(super::add_to(&throttle.level.joined, epoch), Some(0));
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let waiter = scope.spawn(|| {
                throttle.wait_measure(shared);
                let _ = sender.send(());
            });
            let ended = receiver.recv_timeout(TEST_WAIT_LIMIT).is_ok();
            if !ended {
                // Let the waiter go, so that the test ends and says what it saw.
                throttle.close(shared, epoch);
                waiter.thread().unpark();
            }
            assert!(
                ended,
                "the start waited for a participant kept off the cores"
            );
        });
        throttle.start_reads(false);
        assert_eq!(throttle.measure_epoch(), None);
    }

    /// A probe judged slower than the factor is counted, and `task.topology.get` gives the
    /// count (TM-3): a reference of one nanosecond makes the next run slower than any factor.
    #[test]
    fn a_probe_slower_than_the_factor_is_counted() {
        let mut config = SchedulerConfig::default();
        config.throttle.probe = true;
        let scheduler = crate::test_support::threadless_on_one_core(&config);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        // The first probe is due at once: its next time starts at 0, whatever the interval.
        assert_eq!(
            crate::diagnostics::topology_of(&scheduler)
                .probe
                .probes_slow,
            0
        );
        {
            let mut state = throttle.state.locked();
            assert!(state.reference.is_some(), "the probe is calibrated");
            // The longest loop: the default says a clock step of 1 ns, and the loop calibrated
            // on it may measure 0 on a coarser clock (100 ns under Windows).
            state.reference = Some(super::ProbeReference::new(super::ProbeLength {
                iterations: config.throttle.most_iterations,
                reference: NanoDuration(1),
            }));
        }
        std::thread::sleep(Duration::from_millis(1));
        throttle.maybe_probe(shared, 0);
        assert_eq!(
            throttle.probes_slow(),
            1,
            "one probe, slower than the factor"
        );
        assert_eq!(
            crate::diagnostics::topology_of(&scheduler)
                .probe
                .probes_slow,
            1
        );
    }

    /// A measure of the ratio of the levels asked, a reread having changed a fact, is said
    /// to be pending by `task.topology.get` until it runs; the times of the last measure are
    /// given.
    #[test]
    fn a_measure_asked_again_is_said_pending() {
        let scheduler = two_levels(NanoDuration(0));
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        assert!(
            !crate::diagnostics::topology_of(&scheduler)
                .level_measure
                .remeasure_pending
        );
        throttle.ask_measure(shared);
        let report = crate::diagnostics::topology_of(&scheduler).level_measure;
        assert!(report.remeasure_pending, "{report:?}");
        // It runs, closed at once for a window of no length: no longer pending, its times
        // said.
        throttle.maybe_launch(shared);
        let report = crate::diagnostics::topology_of(&scheduler).level_measure;
        assert!(!report.remeasure_pending, "{report:?}");
        assert!(
            report.started_ns.is_some() && report.ended_ns.is_some(),
            "{report:?}"
        );
    }

    /// The threads of the system, each body held until `go`; whether the caller may block is
    /// given.
    struct HeldThreads {
        go: Arc<AtomicBool>,
        caller_may_block: bool,
    }

    impl ThreadProvider for HeldThreads {
        fn spawn(
            &self,
            name: &str,
            stack_bytes: usize,
            body: Box<dyn FnOnce() + Send>,
        ) -> Result<(), TaskError> {
            let go = Arc::clone(&self.go);
            NativeThreads.spawn(
                name,
                stack_bytes,
                Box::new(move || {
                    // Let go by a guard of the test; past the bound of a whole test, the body
                    // runs anyway: a worker held for good would hold the stop that ends the test.
                    held_until(&go);
                    body();
                }),
            )
        }

        fn max_threads(&self) -> u32 {
            NativeThreads.max_threads()
        }

        fn caller_may_block(&self) -> bool {
            self.caller_may_block
        }
    }

    /// A scheduler of `config` on `topology` that did not wait for its workers, their threads
    /// held until the flag returned is set; the caller lets them go by a guard
    /// (`Lift::releasing`) declared after the scheduler.
    fn start_held(
        config: &SchedulerConfig,
        topology: &CpuTopology,
    ) -> Result<(Scheduler, Arc<AtomicBool>), TaskError> {
        let go = Arc::new(AtomicBool::new(false));
        let provider = HeldThreads {
            go: Arc::clone(&go),
            caller_may_block: false,
        };
        let scheduler = Scheduler::start_with(config, topology, Box::new(provider))?;
        Ok((scheduler, go))
    }

    /// Two workers of frame, none of service, the probe on (it is by default).
    fn two_of_frame() -> SchedulerConfig {
        SchedulerConfig {
            frame_workers: Count::Set(2),
            service_workers: Count::Set(0),
            ..SchedulerConfig::default()
        }
    }

    /// A task of a first scheduler starts a second, on two levels without their capacities, the
    /// probe on, whose workers are held until the start returned: the start waits for none of
    /// them and returns; the measure of the ratio is asked, then played by the workers at rest
    /// and read, its end said.
    #[test]
    fn a_scheduler_started_inside_a_task_returns_and_measures_later() -> Result<(), TaskError> {
        let topology = CpuTopology::given_levels(&[("Performance", 2), ("Efficiency", 2)])?;
        let first = Scheduler::start(&two_of_frame(), &topology)?;
        let started = Arc::new(Mutex::new(None));
        let go = Arc::new(AtomicBool::new(false));
        // The held threads let go as the guard falls, whatever way the test ends: posed before
        // the start, after the first scheduler and the place of the second, so that it falls
        // before them, and a start that waited for its workers is let go too. Let go on purpose
        // once the measure was read, before the second scheduler is dropped.
        let go_released = Lift::releasing(&go);
        let (held, noted) = (Arc::clone(&go), Arc::clone(&started));
        let inner = topology.clone();
        first.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                let provider = HeldThreads {
                    go: held,
                    caller_may_block: true,
                };
                let second = Scheduler::start_with(&two_of_frame(), &inner, Box::new(provider));
                if let Ok(mut started) = noted.lock() {
                    *started = Some(second);
                }
            }),
        )?;
        assert!(
            until(|| started.locked().is_some()),
            "the start inside a task never returned"
        );
        let Some(second) = started.locked().take() else {
            panic!("the start was taken");
        };
        let second = second?;
        let report = crate::diagnostics::topology_of(&second).level_measure;
        drop(go_released);
        assert!(report.remeasure_pending, "{report:?}");
        assert!(
            until(|| crate::diagnostics::topology_of(&second)
                .level_measure
                .ended_ns
                .is_some()),
            "the measure was never read"
        );
        Ok(())
    }

    /// A start that did not wait asks the measure while the calibration of the spinning runs
    /// between its two workers of frame: held between the calibration and the clearing of its
    /// roles, the pinger keeps the measure from launching — a worker at rest that finds it
    /// asked does not launch it —; let go, the measure launches.
    #[test]
    fn a_measure_asked_at_a_start_that_did_not_wait_never_runs_with_the_calibration()
    -> Result<(), TaskError> {
        let topology = CpuTopology::given_levels(&[("Performance", 2), ("Efficiency", 2)])?;
        let (scheduler, go) = start_held(&two_of_frame(), &topology)?;
        // The held threads let go as the guard falls, whatever way the test ends.
        let go_released = Lift::releasing(&go);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        let level = &throttle.level;
        assert!(throttle.remeasure_pending(), "the start asked no measure");
        let hold_calibration_raised = Lift::holding(&level.hold_calibration);
        drop(go_released);
        let held = until(|| level.held_calibration.load(Ordering::Acquire));
        throttle.maybe_launch(shared);
        let launched_held = level.report.locked().launched;
        drop(hold_calibration_raised);
        assert!(held, "the pinger never came to its point");
        assert_eq!(launched_held, 0, "the measure ran with the calibration");
        assert!(
            until(|| level.report.locked().launched > 0),
            "the measure never launched"
        );
        Ok(())
    }

    /// A start that did not wait leaves the loop of the probe to a worker of frame at rest,
    /// once the calibration of the spinning between its two workers of frame ended: it returns
    /// with the loop not calibrated; held between the calibration and the clearing of its
    /// roles, the pinger keeps it so — a worker at rest that finds it asked does not calibrate
    /// it —; let go, the loop is calibrated.
    #[test]
    fn the_loop_of_a_start_that_did_not_wait_is_never_calibrated_with_the_spinning()
    -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let (scheduler, go) = start_held(&two_of_frame(), &topology)?;
        // The held threads let go as the guard falls, whatever way the test ends.
        let go_released = Lift::releasing(&go);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        let level = &throttle.level;
        let calibrated_at_start = throttle.reference().is_some();
        let hold_calibration_raised = Lift::holding(&level.hold_calibration);
        drop(go_released);
        let held = until(|| level.held_calibration.load(Ordering::Acquire));
        throttle.maybe_probe(shared, 0);
        let calibrated_held = throttle.reference().is_some();
        drop(hold_calibration_raised);
        assert!(
            !calibrated_at_start,
            "the start calibrated the loop with the spinning"
        );
        assert!(held, "the pinger never came to its point");
        assert!(
            !calibrated_held,
            "the loop was calibrated with the spinning"
        );
        assert!(
            until(|| throttle.reference().is_some()),
            "the loop was never calibrated"
        );
        Ok(())
    }

    /// A start that did not wait leaves the loop of the probe to a worker of frame at rest:
    /// while an image is in flight — a run of a frame band open —, no rest calibrates it, the
    /// calibration of the spinning ended or not; the image over, the next rest does.
    #[test]
    fn the_loop_of_a_start_that_did_not_wait_is_never_calibrated_during_an_image()
    -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let (scheduler, go) = start_held(&two_of_frame(), &topology)?;
        // The held threads let go as the guard falls, whatever way the test ends.
        let go_released = Lift::releasing(&go);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        shared.runs_open.fetch_add(1, Ordering::AcqRel);
        drop(go_released);
        let spun = until(|| shared.calibration_roles.load(Ordering::Acquire) == 0);
        throttle.maybe_probe(shared, 0);
        let calibrated_in_flight = throttle.reference().is_some();
        shared.runs_open.fetch_sub(1, Ordering::AcqRel);
        assert!(spun, "the calibration of the spinning never ended");
        assert!(
            !calibrated_in_flight,
            "the loop was calibrated during an image"
        );
        // A worker at rest may have taken it first: its calibration is waited for.
        throttle.maybe_probe(shared, 0);
        assert!(
            until(|| throttle.reference().is_some()),
            "the loop was not calibrated at a rest after the image"
        );
        Ok(())
    }

    /// `config`, the probe off.
    fn probe_off(mut config: SchedulerConfig) -> SchedulerConfig {
        config.throttle.probe = false;
        config
    }

    /// The settings in force of `throttle`, the probe on.
    fn probe_on(throttle: &super::Throttle) -> ThrottleConfig {
        ThrottleConfig {
            probe: true,
            ..throttle.settings()
        }
    }

    /// Whether the loop of `throttle` is in the state `word` of its byte.
    fn loop_is(throttle: &super::Throttle, word: u8) -> bool {
        throttle.length.load(Ordering::Acquire) == word
    }

    /// A start that did not wait, the probe off, asks no loop of its workers: once they are
    /// let go and the calibration of the spinning ended, settings that turn the probe on
    /// calibrate the loop on the thread that applies them, before they return.
    #[test]
    fn a_probe_turned_on_after_a_start_that_did_not_wait_calibrates_its_loop_at_once()
    -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let provider = HeldThreads {
            go: Arc::new(AtomicBool::new(true)),
            caller_may_block: false,
        };
        let scheduler =
            Scheduler::start_with(&probe_off(two_of_frame()), &topology, Box::new(provider))?;
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        assert!(
            until(|| shared.calibration_roles.load(Ordering::Acquire) == 0),
            "the calibration of the spinning never ended"
        );
        throttle.configure(shared, probe_on(throttle));
        assert!(
            throttle.reference().is_some(),
            "the probe turned on had no loop calibrated as its settings returned"
        );
        Ok(())
    }

    /// The same start, its workers held, so that the calibration of the spinning is still to
    /// do: settings that turn the probe on leave the loop to a worker of frame — no reference
    /// as they return, the loop asked —; the workers let go, the loop is calibrated after the
    /// spinning — held between the calibration and the clearing of its roles, the pinger keeps
    /// it so —, and once.
    #[test]
    fn a_probe_turned_on_during_the_spinning_leaves_its_loop_to_a_worker() -> Result<(), TaskError>
    {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let (scheduler, go) = start_held(&probe_off(two_of_frame()), &topology)?;
        // The held threads let go as the guard falls, whatever way the test ends.
        let go_released = Lift::releasing(&go);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        let level = &throttle.level;
        throttle.configure(shared, probe_on(throttle));
        let calibrated_at_return = throttle.reference().is_some();
        let asked = loop_is(throttle, LENGTH_ASKED);
        let hold_calibration_raised = Lift::holding(&level.hold_calibration);
        drop(go_released);
        let held = until(|| level.held_calibration.load(Ordering::Acquire));
        throttle.maybe_probe(shared, 0);
        let calibrated_held = throttle.reference().is_some();
        drop(hold_calibration_raised);
        assert!(
            !calibrated_at_return,
            "the settings calibrated the loop with the spinning still to do"
        );
        assert!(asked, "the settings left the loop to no worker");
        assert!(held, "the pinger never came to its point");
        assert!(
            !calibrated_held,
            "the loop was calibrated with the spinning"
        );
        assert!(
            until(|| loop_is(throttle, LENGTH_SETTLED) && throttle.reference().is_some()),
            "the loop was never calibrated"
        );
        assert_eq!(
            throttle.length_calibrations.load(Ordering::Relaxed),
            1,
            "the loop was not calibrated once"
        );
        Ok(())
    }

    /// A start that did not wait, the probe on, leaves the loop to its one worker of frame —
    /// no spinning to calibrate between two —, held: settings applied meanwhile leave the
    /// loop asked and calibrate nothing; the worker let go calibrates it, once.
    #[test]
    fn a_setting_applied_while_the_loop_is_asked_leaves_it_to_a_worker() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let config = SchedulerConfig {
            frame_workers: Count::Set(1),
            ..two_of_frame()
        };
        let (scheduler, go) = start_held(&config, &topology)?;
        // The held threads let go as the guard falls, whatever way the test ends.
        let go_released = Lift::releasing(&go);
        let shared = &scheduler.shared;
        let throttle = &shared.throttle;
        let asked_at_start = loop_is(throttle, LENGTH_ASKED);
        throttle.configure(shared, throttle.settings());
        let calibrated_at_return = throttle.reference().is_some();
        let asked_at_return = loop_is(throttle, LENGTH_ASKED);
        drop(go_released);
        assert!(asked_at_start, "the start left the loop to no worker");
        assert!(
            !calibrated_at_return,
            "the settings calibrated the loop left to a worker"
        );
        assert!(
            asked_at_return,
            "the settings took the loop from the worker"
        );
        assert!(
            until(|| loop_is(throttle, LENGTH_SETTLED) && throttle.reference().is_some()),
            "the worker never calibrated the loop"
        );
        assert_eq!(
            throttle.length_calibrations.load(Ordering::Relaxed),
            1,
            "the loop was not calibrated once"
        );
        Ok(())
    }
}
