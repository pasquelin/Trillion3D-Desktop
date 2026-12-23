//! The speed probe against a bridled process (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md §3.25 point 3):
//! a loop of integers without memory, timed by the monotonic clock; its length derived from
//! the resolution of the clock; its reference, the best duration seen; the factor past which
//! a probe is slow, strictly above the ratio of the levels of cores. This crate gives the
//! loop and the rules; the scheduler runs the probe on a frame worker about to sleep, and
//! keeps the hysteresis (lot L2).

use core::hint::black_box;

use t3dd_base::noise::{MEDIAN_HALVES, real, whole_of};
use t3dd_base::{BuildSetting, MonotonicClock, NanoDuration, Nanos, build_setting};

use crate::topology::CpuTopology;

/// Fixed (math): the multiplier of the loop, one step of a linear congruential sequence (the
/// constants of Knuth's MMIX). The loop's definition: each step depends on the one before,
/// so that it times the speed of one core and no memory.
const LOOP_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
/// Fixed (math): the increment of the loop, the other constant of MMIX.
const LOOP_INCREMENT: u64 = 1_442_695_040_888_963_407;

/// Setting default (task.throttle.probe_pieces): the pieces a run of the loop is cut in when
/// the build gives none, the bench's, so that the durations of the engine and of the bench
/// compare.
pub const PROBE_PIECES_DEFAULT: u64 = 16;

/// Setting bound (task.throttle.probe_pieces): one piece at least, the clock read at its end.
pub const PROBE_PIECES_LEAST: u64 = 1;

/// Setting bound (task.throttle.probe_pieces): at most 256 pieces, so that a run of the
/// shortest length of the probe reads the clock once per step at most.
pub const PROBE_PIECES_MOST: u64 = 256;

/// The build setting `task.throttle.probe_pieces`, read once, at compile time.
const PROBE_PIECES_SETTING: BuildSetting = build_setting!(
    "task.throttle.probe_pieces",
    "T3DD_TASK_THROTTLE_PROBE_PIECES",
    PROBE_PIECES_DEFAULT,
    PROBE_PIECES_LEAST,
    PROBE_PIECES_MOST
);

/// The pieces a run of the loop is cut in, to read the clock between them and stop past the
/// cut (`task.throttle.probe_pieces`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 16 (e)): a constant compiled in the
/// loop, nothing read at run time. A run reads the clock at most this many times, plus once
/// at its start.
pub const PROBE_PIECES: u32 = PROBE_PIECES_SETTING.value_u32();

/// Fixed (structure): the length of the loop grows by doubling while it is calibrated:
/// searching the length by doubling is the algorithm, as a search by halves is.
const LENGTH_GROWTH: u32 = 2;

/// The clock a probe reads: the monotonic clock of the engine, or, in a test, a clock that
/// turns the iterations done into time (a speed, a slowdown injected, a resolution).
pub trait ProbeClock {
    /// The instant after `iterations_done` iterations of the run being timed.
    fn read(&self, iterations_done: u64) -> Nanos;
}

impl ProbeClock for MonotonicClock {
    #[inline]
    fn read(&self, _iterations_done: u64) -> Nanos {
        self.now()
    }
}

/// One run of the loop.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProbeRun {
    /// The iterations asked.
    pub iterations: u32,
    /// The iterations done: fewer when the run stopped past its cut.
    pub iterations_done: u32,
    /// How long it ran: at least the cut when it stopped there.
    pub duration: NanoDuration,
}

impl ProbeRun {
    /// Whether the run did every iteration asked.
    pub fn is_whole(&self) -> bool {
        self.iterations_done >= self.iterations
    }
}

/// `steps` dependent steps of the loop from `value`.
#[inline]
fn integer_loop(mut value: u64, steps: u64) -> u64 {
    for _ in 0..steps {
        value = value
            .wrapping_mul(LOOP_MULTIPLIER)
            .wrapping_add(LOOP_INCREMENT);
    }
    value
}

/// Runs the loop of `iterations` steps, timed by `clock`, cut in `PROBE_PIECES` pieces; when
/// `cut` is given, it stops as soon as it lasts past it (under a bridle, a probe costs no
/// more than its threshold). No memory, no allocation, no lock: it times the core it runs on.
pub fn run_probe_loop(
    iterations: u32,
    clock: &dyn ProbeClock,
    cut: Option<NanoDuration>,
) -> ProbeRun {
    run_in_pieces(iterations, PROBE_PIECES, clock, cut)
}

/// `run_probe_loop`, cut in `pieces` pieces: the loop shipped passes `PROBE_PIECES`, the value
/// of the build; a test passes others, to show what the setting changes (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point
/// 22 (e)).
#[inline]
fn run_in_pieces(
    iterations: u32,
    pieces: u32,
    clock: &dyn ProbeClock,
    cut: Option<NanoDuration>,
) -> ProbeRun {
    let total = u64::from(iterations);
    // Rounded up: at most `pieces` pieces, so the clock is read at most once more.
    let piece = total.div_ceil(u64::from(pieces)).max(1);
    let started = clock.read(0);
    let mut value = black_box(LOOP_INCREMENT);
    let mut done: u64 = 0;
    let mut duration = NanoDuration(0);
    while done < total {
        let steps = piece.min(total - done);
        value = black_box(integer_loop(black_box(value), steps));
        done += steps;
        duration = clock.read(done).saturating_since(started);
        if cut.is_some_and(|cut| duration > cut) {
            break;
        }
    }
    black_box(value);
    ProbeRun {
        iterations,
        iterations_done: u32::try_from(done).unwrap_or(iterations),
        duration,
    }
}

/// How long the loop is made: at least `min_resolution_multiple` steps of the clock
/// (`task.throttle.min_resolution_multiple`), from `least_iterations` doubled as needed, at
/// most `most_iterations` (the bounds of `task.throttle.probe_iterations`), each length tried
/// timed `calibration_runs` times (`task.throttle.calibration_runs`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProbeLengthRule {
    /// The steps of the clock a run must last at least.
    pub min_resolution_multiple: u32,
    /// The length tried first.
    pub least_iterations: u32,
    /// The declared ceiling: past it, the probe is blocked.
    pub most_iterations: u32,
    /// The runs timed at each length tried, the median of which must reach the duration
    /// asked: an odd count, so that the median is a duration measured.
    pub calibration_runs: u32,
}

/// The length the calibration chose, and the best duration it saw at that length: the
/// first reference of the probe.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProbeLength {
    /// The iterations of a run.
    pub iterations: u32,
    /// The best duration of a run seen at that length.
    pub reference: NanoDuration,
}

/// Why the probe does not run, said by `task.topology.get`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ProbeBlocked {
    /// The clock is too coarse: even the declared ceiling of iterations does not last
    /// `min_resolution_multiple` steps of it (the browser).
    ClockTooCoarse,
    /// No ratio of the levels of cores is known (neither measured nor posed by the
    /// project): no factor can tell a bridle from a slow core.
    LevelRatioUnmeasured,
    /// The factor of the probe or its threshold of return was posed empty: no rule gives
    /// it back a number.
    ValuePosedEmpty,
}

impl ProbeBlocked {
    /// The name of the reason.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ClockTooCoarse => "clock_too_coarse",
            Self::LevelRatioUnmeasured => "level_ratio_unmeasured",
            Self::ValuePosedEmpty => "value_posed_empty",
        }
    }
}

/// The derived length of the loop (`probe_length_rule`, reads `clock.resolution_ns`): the
/// length is doubled from `least_iterations` until the median of `calibration_runs` runs
/// lasts at least `min_resolution_multiple` times `resolution` and the best of them is no longer
/// read as nothing by the clock, whatever step it was said to have: a reference of nothing would
/// make every later run slower than any factor, and the room of a measure without bound. The
/// ceiling reached without it, the probe is blocked. Off the frame, at start: it allocates the
/// durations of one length once.
///
/// # Errors
///
/// `ProbeBlocked::ClockTooCoarse` when even `most_iterations` does not last long enough, or
/// when no run is asked.
pub fn calibrate_probe_length(
    clock: &dyn ProbeClock,
    resolution: NanoDuration,
    rule: &ProbeLengthRule,
) -> Result<ProbeLength, ProbeBlocked> {
    let wanted = resolution
        .0
        .saturating_mul(u64::from(rule.min_resolution_multiple));
    let most = rule.most_iterations.max(1);
    let mut iterations = rule.least_iterations.clamp(1, most);
    let runs = usize::try_from(rule.calibration_runs).unwrap_or(usize::MAX);
    // The median of an odd count of sorted runs sits at half its count, rounded down.
    let middle = usize::try_from(MEDIAN_HALVES).map_or(0, |halves| runs / halves);
    let mut durations: Vec<NanoDuration> = Vec::with_capacity(runs);
    loop {
        durations.clear();
        durations.extend((0..runs).map(|_| run_probe_loop(iterations, clock, None).duration));
        durations.sort_unstable();
        if let (Some(median), Some(best)) = (durations.get(middle), durations.first())
            && median.0 >= wanted
            && best.0 > 0
        {
            return Ok(ProbeLength {
                iterations,
                reference: *best,
            });
        }
        if iterations >= most {
            return Err(ProbeBlocked::ClockTooCoarse);
        }
        iterations = iterations.saturating_mul(LENGTH_GROWTH).min(most);
    }
}

/// What one probe says, against the reference.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ProbeVerdict {
    /// Its duration over the best seen.
    pub ratio: f64,
    /// Whether it ran slower than the factor (a run stopped at its cut always does).
    pub slower_than_factor: bool,
}

/// The reference of the probe: the best duration of a whole run seen since the start,
/// which never goes back up. Its own calibration, unrelated to that of the spinning.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProbeReference {
    iterations: u32,
    best: NanoDuration,
}

impl ProbeReference {
    /// The reference the calibration gave.
    pub fn new(length: ProbeLength) -> Self {
        Self {
            iterations: length.iterations,
            best: length.reference.max(NanoDuration(1)),
        }
    }

    /// The iterations of a run.
    pub fn iterations(&self) -> u32 {
        self.iterations
    }

    /// The best duration seen.
    pub fn best(&self) -> NanoDuration {
        self.best
    }

    /// The cut of a run under `factor`: `factor` times the best duration, plus a
    /// nanosecond, so that a run is cut only once it is past the factor. The product is
    /// rounded down, on purpose, a nanosecond at most from the nearest (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 19
    /// (e)).
    pub fn cut(&self, factor: f64) -> NanoDuration {
        NanoDuration(whole_of(real(self.best.0) * factor).saturating_add(1))
    }

    /// Judges `run` against the best seen, then keeps it when it is a whole run faster
    /// than the best, and not one the clock read as nothing: a reference of nothing would
    /// make every later run slower than any factor.
    pub fn judge(&mut self, run: &ProbeRun, factor: f64) -> ProbeVerdict {
        let ratio = real(run.duration.0) / real(self.best.0);
        let verdict = ProbeVerdict {
            ratio,
            slower_than_factor: !run.is_whole() || ratio > factor,
        };
        if run.is_whole()
            && run.iterations == self.iterations
            && run.duration < self.best
            && run.duration.0 > 0
        {
            self.best = run.duration;
        }
        verdict
    }
}

/// The ratio of the fastest level of cores to the slowest the process may use
/// (`level_ratio_rule`, reads `cpu.levels` and `cpu.level_ratio`): only the levels with a
/// permitted core count (a process kept to the fast cores never runs on the slow ones);
/// 1 when one level is in use; the ratio of their capacities where the system gives them;
/// elsewhere the ratio measured at start (`measured`, the fact `cpu.level_ratio`), absent
/// when it is.
pub fn level_ratio_rule(topology: &CpuTopology, measured: Option<f64>) -> Option<f64> {
    level_ratio_by_rule(topology, measured).0
}

/// Which branch of `level_ratio_rule` gave the ratio.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LevelRatioOrigin {
    /// One level in use: 1.
    OneLevel,
    /// The capacities the system gives.
    Capacity,
    /// The ratio measured.
    Measured,
    /// None: no capacity and no measure.
    Unmeasured,
}

impl LevelRatioOrigin {
    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::OneLevel => "one_level",
            Self::Capacity => "capacity",
            Self::Measured => "measured",
            Self::Unmeasured => "unmeasured",
        }
    }
}

/// `level_ratio_rule`, with the branch that gave its ratio: the one place the rule is
/// written.
pub fn level_ratio_by_rule(
    topology: &CpuTopology,
    measured: Option<f64>,
) -> (Option<f64>, LevelRatioOrigin) {
    if topology.levels_in_use() <= 1 {
        return (Some(1.0), LevelRatioOrigin::OneLevel);
    }
    if topology.capacities_given() {
        // The levels are ordered from the fastest (a topology refuses any other order).
        let mut capacities = topology.used_levels().filter_map(|level| level.capacity);
        let ratio = capacities.next().map(|fastest| {
            let slowest = capacities.last().unwrap_or(fastest);
            f64::from(fastest) / f64::from(slowest)
        });
        return (ratio, LevelRatioOrigin::Capacity);
    }
    match measured.filter(|ratio| ratio.is_finite() && *ratio >= 1.0) {
        Some(ratio) => (Some(ratio), LevelRatioOrigin::Measured),
        None => (None, LevelRatioOrigin::Unmeasured),
    }
}

/// The factor past which a probe is slow (`throttle_factor_rule`): the ratio of the levels
/// times one plus `margin`, strictly above the ratio, so that a sound thread on the slowest
/// core is never taken for a bridled one; absent with the ratio.
pub fn throttle_factor_rule(level_ratio: Option<f64>, margin: f64) -> Option<f64> {
    level_ratio.map(|ratio| ratio * (1.0 + margin))
}

/// The distinct, lower threshold of return (`throttle_release_rule`): half the way from 1
/// to the factor; absent with the factor.
pub fn release_factor_rule(slowdown_factor: Option<f64>) -> Option<f64> {
    slowdown_factor.map(|factor| f64::midpoint(1.0, factor))
}

/// The factor the probe judges with: blocked, and said, when there is none.
///
/// # Errors
///
/// `ProbeBlocked::LevelRatioUnmeasured` when no ratio of the levels is known.
pub fn probe_threshold(slowdown_factor: Option<f64>) -> Result<f64, ProbeBlocked> {
    slowdown_factor.ok_or(ProbeBlocked::LevelRatioUnmeasured)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loop_runs_whole_without_a_cut() {
        let clock = MonotonicClock::start();
        let run = run_probe_loop(1_000, &clock, None);
        assert!(run.is_whole());
        assert_eq!(run.iterations_done, 1_000);
        let tiny = run_probe_loop(3, &clock, None);
        assert_eq!(tiny.iterations_done, 3);
    }

    /// A clock that keeps its reads: the iterations done at each, one nanosecond each.
    #[derive(Default)]
    struct KeepingClock(core::cell::RefCell<Vec<u64>>);

    impl KeepingClock {
        /// The iterations done at each read, in order.
        fn reads(self) -> Vec<u64> {
            self.0.into_inner()
        }
    }

    impl ProbeClock for KeepingClock {
        fn read(&self, iterations_done: u64) -> Nanos {
            self.0.borrow_mut().push(iterations_done);
            Nanos(iterations_done)
        }
    }

    /// `task.throttle.probe_pieces` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 22 (e)): a run reads the clock at its
    /// start and once per piece, so the pieces of the build change how often it may be cut.
    #[test]
    fn the_pieces_set_the_reads_of_the_clock() {
        let iterations = t3dd_base::saturated_u32_of(PROBE_PIECES_MOST);
        for pieces in [PROBE_PIECES_LEAST, PROBE_PIECES_DEFAULT] {
            let clock = KeepingClock::default();
            let pieces = t3dd_base::saturated_u32_of(pieces);
            let run = run_in_pieces(iterations, pieces, &clock, None);
            assert!(run.is_whole());
            assert_eq!(
                clock.reads().len(),
                usize::try_from(pieces).unwrap_or(0) + 1,
                "{pieces}"
            );
        }
        // The loop shipped is cut in the pieces of the build, judged on what it read: read at
        // its start and at the end of the run; every piece of one size but the last, no
        // longer; and the size rounded up, the least that covers the run in that many pieces,
        // so at most that many pieces. The run is one iteration longer than the most pieces
        // admitted, a count no admitted number of pieces above one divides: a size rounded
        // down would leave a remainder, in every build.
        let longer = PROBE_PIECES_MOST + 1;
        assert!((2..=PROBE_PIECES_MOST).all(|each| !longer.is_multiple_of(each)));
        let iterations = t3dd_base::saturated_u32_of(longer);
        let clock = KeepingClock::default();
        let _ = run_probe_loop(iterations, &clock, None);
        let reads = clock.reads();
        let pieces = u64::from(PROBE_PIECES);
        let total = u64::from(iterations);
        assert_eq!(reads.first(), Some(&0));
        assert_eq!(reads.last(), Some(&total), "{reads:?}");
        let steps: Vec<u64> = reads
            .iter()
            .zip(reads.iter().skip(1))
            .map(|(before, after)| after.saturating_sub(*before))
            .collect();
        let Some((&last, rest)) = steps.split_last() else {
            panic!("no piece read: {reads:?}");
        };
        let step = rest.first().copied().unwrap_or(last);
        assert!(rest.iter().all(|&each| each == step), "{steps:?}");
        assert!(last > 0 && last <= step, "{steps:?}");
        assert!(
            step * pieces >= total && total > step.saturating_sub(1) * pieces,
            "{step} by {pieces}"
        );
    }

    /// Cut in the pieces of the default, whatever the build gives the loop shipped, a run
    /// stops at the first reading past its cut, within one piece of it, before its end: the
    /// stop is tried in every build, where the tests of the loop shipped may not try it (one
    /// piece, or too few for a reading to fall between the cut and the end).
    #[test]
    fn a_run_in_pieces_stops_at_the_first_reading_past_its_cut() {
        let iterations = t3dd_base::saturated_u32_of(PROBE_PIECES_MOST);
        let pieces = t3dd_base::saturated_u32_of(PROBE_PIECES_DEFAULT);
        let piece = u64::from(iterations).div_ceil(u64::from(pieces));
        // The clock reads one nanosecond an iteration: the cut lies halfway through the run.
        let cut = NanoDuration(u64::from(iterations) / 2);
        let clock = KeepingClock::default();
        let run = run_in_pieces(iterations, pieces, &clock, Some(cut));
        let first_past = (cut.0 / piece + 1) * piece;
        assert!(first_past < u64::from(iterations));
        assert!(!run.is_whole());
        assert_eq!(u64::from(run.iterations_done), first_past);
        assert_eq!(run.duration, NanoDuration(first_past));
        // Read at its start and after each piece done, none after the stop.
        assert_eq!(
            clock.reads().len(),
            usize::try_from(first_past / piece + 1).unwrap_or(0)
        );
    }

    #[test]
    fn the_rules_derive_the_factor_from_the_ratio() {
        // Values of the test, none of them a default: a ratio of 4 and a margin of 0.75.
        assert_eq!(throttle_factor_rule(Some(4.0), 0.75), Some(7.0));
        assert_eq!(throttle_factor_rule(None, 0.75), None);
        assert_eq!(release_factor_rule(Some(2.5)), Some(1.75));
        assert_eq!(
            probe_threshold(None),
            Err(ProbeBlocked::LevelRatioUnmeasured)
        );
        assert_eq!(probe_threshold(Some(1.25)), Ok(1.25));
        assert_eq!(ProbeBlocked::ClockTooCoarse.name(), "clock_too_coarse");
    }

    #[test]
    fn the_cut_rounds_up() {
        let reference = ProbeReference::new(ProbeLength {
            iterations: 10,
            reference: NanoDuration(1_000),
        });
        let cut = reference.cut(1.5);
        assert!(
            cut > NanoDuration(1_500) && cut <= NanoDuration(1_502),
            "{cut:?}"
        );
        assert_eq!(reference.iterations(), 10);
    }
}
