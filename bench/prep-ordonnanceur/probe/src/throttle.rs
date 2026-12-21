//! The speed probe against a bridled process (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3), played as the
//! design describes it, so that the bench publishes how often it would flag a slowdown that is
//! not there (false alarms) and one that is (detections):
//!
//! - an integer loop without memory, its length calibrated at the start until its median
//!   duration is at least `resolution_multiple` times the resolution of the clock (the step of
//!   `Instant`, measured), from the declared length (256 by default, the design's least) doubled
//!   as long as needed, up to the declared most (1 048 576 by default, the design's most); past
//!   it, the probe is blocked and says so (the design: a clock too coarse);
//! - its reference, the best duration seen since its start, which never goes back up; or a
//!   reference given, taken unbridled in another run, for a bridle that comes after the start;
//! - the ratio of the levels of cores, never assumed: one taken with the reference from the same
//!   run (measured there with this loop), as a project would pose it; otherwise, on one level, 1;
//!   otherwise measured here by the saturated method with this very loop (one interactive thread
//!   per logical processor given to the process, every one playing the loop until a common
//!   deadline, `level_calibration` after they all start, the loops interrupted left out, the
//!   durations cut in two groups, the ratio of their medians), kept only
//!   when the two groups part beyond the noise (the common rule of `bench_runner`); not kept,
//!   the probe is blocked and says so (`level_ratio_unmeasured`), as with a clock too coarse;
//! - its threshold, strictly above that ratio, times one plus a margin, at most the design's
//!   bound; a probe stops as soon as it lasts past the threshold times the reference (it is above
//!   it: no need to go on);
//! - a slowdown flagged after `confirmations` probes in a row slower than the threshold times
//!   the reference.
//!
//! Each probe runs on one thread posed interactive, after a slice of work (a worker that has just
//! worked: a warm core), `interval` after the one before. The design probes once per reread of
//! the topology (2 000 ms by default) on a worker about to sleep: the rate of runs in a row
//! published here holds for the interval played, the rate per probe for any interval. The part
//! `throttle` plays it in one go, on the machine as it is, then beside a load on every logical
//! processor, the same reference throughout; part A plays it after its series when asked (A5
//! under each bridle and E2, with the reference and the ratio given; a launch already bridled,
//! its own).

use crate::fields;
use crate::participants;
use crate::platform::{self, Class};
use crate::probe_options as option;
use crate::stats::{clock_overhead, clock_step, summary, to_u64, two_groups};
use crate::wake;
use bench_runner::arguments::Args;
use bench_runner::{
    Gap, MEDIAN, MMIX_INCREMENT, MMIX_MULTIPLIER, ONE_STEP_FACTOR, noise_gap, noise_iqrs,
    noise_threshold, quantile,
};
use serde_json::{Value, json};
use std::hint::black_box;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Barrier, OnceLock};
use std::time::{Duration, Instant};

/// The pieces a probe is cut in, to read the clock between them and stop past the threshold: part
/// of the probe's definition, not a setting.
const PROBE_PIECES: u64 = 16;
/// The steps of the integer loop between two reads of the clock in the slice of work before a
/// probe: part of what the slice is, not a setting (README.md, « Ce qui n'est pas un réglage »).
const WARM_STEPS: u64 = 1024;
/// How many times faster than the calibrated length a core of the saturated measure may play the
/// loop and still have each of its durations kept: the room each participant reserves before it
/// starts, so that nothing is allocated while every core is busy. A participant that fills it
/// goes on playing the loop, its core kept busy, and counts what it no longer keeps
/// (`probes_not_kept`). Part of what the measure is, not a setting (README.md, « Ce qui n'est pas
/// un réglage »).
const LEVEL_ROOM_FACTOR: f64 = 4.0;

/// `iterations` dependent steps of the integer loop from `value`: a step of the linear congruential
/// sequence of the benches (`bench_runner::MMIX_*`), which defines the loop, not a setting
/// (README.md, « Ce qui n'est pas un réglage »).
fn integer_loop(mut value: u64, iterations: u64) -> u64 {
    for _ in 0..iterations {
        value = value
            .wrapping_mul(MMIX_MULTIPLIER)
            .wrapping_add(MMIX_INCREMENT);
    }
    value
}

/// One probe of `iterations` steps, cut in [`PROBE_PIECES`], stopped once it lasts past `cut_ns`:
/// its nanoseconds (at least the cut when stopped), and the pieces it played, counted after the
/// loop from the steps done (nothing added to the loop measured).
fn one_probe(iterations: u64, seed: &mut u64, cut_ns: f64) -> (f64, u64) {
    let piece = (iterations / PROBE_PIECES).max(1);
    let start = Instant::now();
    let mut done = 0;
    let mut took = 0.0;
    while done < iterations {
        let steps = piece.min(iterations - done);
        *seed = black_box(integer_loop(black_box(*seed), steps));
        done += steps;
        took = to_u64(start.elapsed().as_nanos()) as f64;
        if took > cut_ns {
            break;
        }
    }
    (took, done.div_ceil(piece))
}

/// The settings of the probe.
#[derive(Clone, Copy)]
pub struct Settings {
    /// The declared length of the loop, the start of the calibration, and its most.
    iterations: u64,
    most_iterations: u64,
    resolution_multiple: f64,
    calibration_runs: usize,
    count: usize,
    interval: Duration,
    /// The work before each probe: a warm core.
    warm: Duration,
    confirmations: usize,
    levels_margin: f64,
    /// How long every participant of the saturated measure of the ratio of the levels plays the
    /// loop.
    level_calibration: Duration,
    /// Past this many times the duration expected (the largest median of the participants that
    /// kept enough durations), a loop of the saturated measure was interrupted (the thread taken
    /// off its core) and is left out: the rule of part A, whose setting it is
    /// (`A_INTERRUPT_FACTOR`).
    interrupt_factor: f64,
    /// The fewest durations a participant of the saturated measure must keep for its median to
    /// enter the duration expected: a participant that lost its core and kept one or two long
    /// durations does not set it for all.
    level_least_durations: usize,
    /// The most bytes the rooms of every participant of the saturated measure may take together:
    /// past it, the measure is refused before any thread runs.
    level_most_room_bytes: u64,
}

/// A reference given to the probe: the loop's length and its best duration, taken elsewhere
/// (unbridled, the low power mode off), and where it comes from.
#[derive(Clone)]
pub struct Given {
    iterations: u64,
    best_ns: f64,
    source: String,
}

/// A ratio of the levels of cores given to the probe, and where it comes from: the one the run of
/// the reference read (measured with this loop unbridled, or 1 on one level), as a project would
/// pose it.
pub struct GivenRatio {
    ratio: f64,
    source: String,
}

impl Settings {
    /// The probe's settings, when `--probe-count` is given.
    pub fn read(args: &Args) -> Result<Option<Settings>, String> {
        let Some(count) = args.optional(option::COUNT) else {
            return Ok(None);
        };
        let settings = Settings {
            count: count
                .parse()
                .map_err(|_| format!("--{}: cannot read '{count}'", option::COUNT))?,
            iterations: args.value(option::ITERATIONS)?,
            most_iterations: args.value(option::MOST_ITERATIONS)?,
            resolution_multiple: args.value(option::RESOLUTION_MULTIPLE)?,
            calibration_runs: args.value(option::CALIBRATION_RUNS)?,
            interval: Duration::from_millis(args.value(option::INTERVAL_MS)?),
            warm: Duration::from_micros(args.value(option::WARM_US)?),
            confirmations: args.value(option::CONFIRMATIONS)?,
            levels_margin: args.value(option::LEVELS_MARGIN)?,
            level_calibration: Duration::from_millis(args.value(option::LEVEL_CALIBRATION_MS)?),
            interrupt_factor: args.value(option::INTERRUPT_FACTOR)?,
            level_least_durations: args.value(option::LEVEL_LEAST_DURATIONS)?,
            level_most_room_bytes: args.value(option::LEVEL_MOST_ROOM_BYTES)?,
        };
        if settings.count == 0
            || settings.iterations == 0
            || settings.most_iterations < settings.iterations
            || settings.calibration_runs == 0
            || settings.confirmations == 0
            || settings.levels_margin <= 0.0
            || settings.level_calibration.is_zero()
            || settings.interrupt_factor.is_nan()
            || settings.interrupt_factor <= 1.0
            || settings.level_least_durations == 0
            || settings.level_most_room_bytes == 0
        {
            return Err("the probe's count, iterations, calibration runs, confirmations, level calibration, least durations of a participant and most bytes of the rooms must be positive, its most iterations at least its iterations, its margin above 0 and its interruption factor above 1".into());
        }
        Ok(Some(settings))
    }

    fn described(&self) -> Value {
        json!({
            "declared_iterations": self.iterations,
            "most_iterations": self.most_iterations,
            "resolution_multiple": self.resolution_multiple,
            "calibration_runs": self.calibration_runs,
            "probes_per_phase": self.count,
            fields::INTERVAL_MS: to_u64(self.interval.as_millis()),
            "warm_us": to_u64(self.warm.as_micros()),
            "confirmations": self.confirmations,
            "levels_margin": self.levels_margin,
            "level_calibration_ms": to_u64(self.level_calibration.as_millis()),
            "interrupt_factor": self.interrupt_factor,
            "level_least_durations": self.level_least_durations,
            "level_most_room_bytes": self.level_most_room_bytes,
            "pieces_of_a_probe": PROBE_PIECES,
            "steps_between_clock_reads_of_the_warm_slice": WARM_STEPS,
            "level_room_factor": LEVEL_ROOM_FACTOR,
        })
    }
}

/// The ratio given by `--probe-level-ratio` and `--probe-level-ratio-source`, when given.
pub fn given_ratio(args: &Args) -> Result<Option<GivenRatio>, String> {
    let Some(ratio) = args.optional(option::LEVEL_RATIO) else {
        return Ok(None);
    };
    let ratio: f64 = ratio
        .parse()
        .map_err(|_| format!("--{}: cannot read '{ratio}'", option::LEVEL_RATIO))?;
    let source = args.text(option::LEVEL_RATIO_SOURCE)?.to_owned();
    // The slower level over the faster one: a finite number of at least 1.
    if !ratio.is_finite() || ratio < 1.0 {
        return Err(format!(
            "--{} must be a finite number of at least 1",
            option::LEVEL_RATIO
        ));
    }
    Ok(Some(GivenRatio { ratio, source }))
}

/// The reference given by `--probe-reference-iterations`, `--probe-reference-ns` and
/// `--probe-reference-source`, when given.
pub fn given(args: &Args) -> Result<Option<Given>, String> {
    let Some(iterations) = args.optional(option::REFERENCE_ITERATIONS) else {
        return Ok(None);
    };
    let iterations: u64 = iterations.parse().map_err(|_| {
        format!(
            "--{}: cannot read '{iterations}'",
            option::REFERENCE_ITERATIONS
        )
    })?;
    let best_ns: f64 = args.value(option::REFERENCE_NS)?;
    let source = args.text(option::REFERENCE_SOURCE)?.to_owned();
    if iterations == 0 || best_ns.is_nan() || best_ns <= 0.0 {
        return Err("the reference given needs positive iterations and duration".into());
    }
    Ok(Some(Given {
        iterations,
        best_ns,
        source,
    }))
}

/// The ratio of each duration to the best seen before it and with it, from `best`.
fn ratios_to_the_best(durations: &[f64], mut best: f64) -> Vec<f64> {
    durations
        .iter()
        .map(|&d| {
            best = best.min(d);
            d / best
        })
        .collect()
}

/// For each probe from the `confirmations`-th on, whether it ends a run of `confirmations`
/// ratios in a row above `factor`: the probe flags a slowdown there.
fn flags(ratios: &[f64], factor: f64, confirmations: usize) -> Vec<bool> {
    let mut row = 0;
    ratios
        .iter()
        .enumerate()
        .filter_map(|(index, ratio)| {
            row = if *ratio > factor { row + 1 } else { 0 };
            (index + 1 >= confirmations).then_some(row >= confirmations)
        })
        .collect()
}

/// The most a derived threshold reaches, the upper bound of `task.throttle.slowdown_factor` in the
/// design: a factor derived above it (a very high ratio, a high margin) is brought back to it, and
/// the result says so (REG-6). Part of what the threshold is, not a setting.
const MOST_SLOWDOWN_FACTOR: f64 = 100.0;

/// The reason the design gives when the ratio of the levels of cores is neither measured nor
/// posed: the probe is blocked, and says so.
const LEVEL_RATIO_UNMEASURED: &str = "level_ratio_unmeasured";

/// The levels of cores as `gdt-cpus` reads them, for the ratio when none is given.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Levels {
    /// One level: the machine is not hybrid (`gdt-cpus`), whatever its cores are called.
    One,
    /// Several levels, their capacity not read: the bench builds under macOS only, where the
    /// system gives none, and reads none elsewhere.
    WithoutCapacity,
    /// The levels could not be read.
    Unread,
}

impl Levels {
    fn read() -> Levels {
        match gdt_cpus::CpuInfo::detect() {
            Ok(info) if !info.is_hybrid() => Levels::One,
            Ok(_) => Levels::WithoutCapacity,
            Err(_) => Levels::Unread,
        }
    }
}

/// What was read of the ratio of the levels: the ratio (none: not measured), what was read of it,
/// and the poses of the saturated measure's participants that failed. Of a saturated measure, the
/// ratio when the two groups part beyond the noise and the participants cover every logical
/// processor given to the process, and its figures.
struct LevelMeasure {
    ratio: Option<f64>,
    described: Value,
    pose_failures: usize,
}

/// The ratio of the levels read from the durations of the loop every participant played,
/// `durations` (sorted here): cut in two groups by the cut that leaves the least spread within
/// each, on the logarithm ([`two_groups`]), the ratio of the median of the slower group to that
/// of the faster one; kept only when the two medians part beyond the noise, by the common rule of
/// `bench_runner` on the medians and their interquartile ranges, `tick` the step of the clock
/// that timed them (its case: both ranges zero and under `ONE_STEP_FACTOR` steps apart, nothing is
/// told).
fn read_level_ratio(durations: &mut [f64], tick: Option<f64>) -> (Option<f64>, Value) {
    durations.sort_by(f64::total_cmp);
    let count = durations.len();
    let cut = two_groups(durations);
    let (faster, slower) = durations.split_at_mut(cut);
    if faster.is_empty() || slower.is_empty() {
        return (
            None,
            json!({
                "probes": count,
                fields::WHY: "fewer than two durations: no two groups to part",
            }),
        );
    }
    let ((fast_q1, fast_median, fast_q3), (slow_q1, slow_median, slow_q3)) = (
        bench_runner::quartiles(faster),
        bench_runner::quartiles(slower),
    );
    let gap = noise_gap(
        (fast_median, fast_q3 - fast_q1),
        (slow_median, slow_q3 - slow_q1),
        tick,
    );
    let ratio = slow_median / fast_median;
    // The spread of the ratio: from the slower group's first quartile over the faster group's
    // third, to its third over the faster group's first.
    let between_the_quartiles = [slow_q1 / fast_q3, slow_q3 / fast_q1];
    let slower_share = slower.len() as f64 / count as f64;
    let mut described = json!({
        "probes": count,
        "faster_group_ns": summary(faster),
        "slower_group_ns": summary(slower),
        "slower_group_share": slower_share,
        "ratio_of_the_medians": ratio,
        "ratio_between_the_quartiles": between_the_quartiles,
        fields::CLOCK_STEP_NS: tick,
        fields::GAP: gap.words("parted beyond the noise", "parted beyond the noise, the wrong way"),
        fields::RULE: "the durations cut in two groups by the cut that leaves the least spread within each, on the logarithm; the ratio of the slower group's median to the faster group's; kept only when the faster group's median is lower beyond the noise, by the common rule of bench_runner (DEC-103) on the two medians and their interquartile ranges, the clock's case included",
    });
    let parted = gap == Gap::FirstLower;
    if !parted {
        described[fields::WHY] =
            json!("the two groups do not part beyond the noise: the ratio is not measured");
    }
    (parted.then_some(ratio), described)
}

/// The rule that tells an interrupted loop of the saturated measure: past `factor` times the
/// duration expected, the largest median of the participants that kept at least
/// `least_durations` durations.
#[derive(Clone, Copy)]
struct InterruptRule {
    factor: f64,
    least_durations: usize,
}

/// The durations of every participant of the saturated measure, `by_participant`, those of a loop
/// interrupted left out, and how many were; none when no participant kept the least durations of
/// `rule`, so that no duration is expected. A duration is interrupted past `rule.factor` times the
/// duration expected (the rule of part A, a slice past the interruption factor times the duration
/// expected). The duration expected is the largest median of the participants that kept at least
/// `rule.least_durations` durations, that of the slowest level some participant mostly ran on: a
/// participant the system moves from a fast core to a slow one keeps its slow durations, however
/// slower the slow level, while an interruption, milliseconds against a loop of a few
/// microseconds, stays far past it; a participant that lost its core and kept only a few long
/// durations does not set it for all. Each participant's durations are sorted in place: those
/// kept are then its shortest, nothing is copied to find its median.
fn without_interrupted(
    by_participant: &mut [Vec<f64>],
    rule: InterruptRule,
) -> Option<(Vec<f64>, usize)> {
    for durations in by_participant.iter_mut() {
        durations.sort_by(f64::total_cmp);
    }
    let expected = by_participant
        .iter()
        .filter(|durations| durations.len() >= rule.least_durations)
        .map(|durations| quantile(durations, MEDIAN))
        .reduce(f64::max)?;
    let longest = rule.factor * expected;
    let mut kept = Vec::with_capacity(by_participant.iter().map(Vec::len).sum());
    let mut interrupted = 0;
    for durations in by_participant.iter() {
        let shorter = durations.partition_point(|&duration| duration <= longest);
        kept.extend_from_slice(&durations[..shorter]);
        interrupted += durations.len() - shorter;
    }
    Some((kept, interrupted))
}

/// What the saturated measure read of the durations of its participants, `by_participant` (one
/// list each; `lost`, the participants that never came back): the loops interrupted left out by
/// `rule` ([`without_interrupted`]), the rest read by [`read_level_ratio`]; the ratio only when
/// every participant came back with a duration (otherwise they do not cover every logical
/// processor), and every reason it is not measured, none overwritten by another.
fn read_participants(
    by_participant: &mut [Vec<f64>],
    lost: usize,
    rule: InterruptRule,
    tick: Option<f64>,
) -> (Option<f64>, Value) {
    let without_a_probe = by_participant.iter().filter(|d| d.is_empty()).count();
    let mut counts: Vec<f64> = by_participant.iter().map(|d| d.len() as f64).collect();
    let (ratio, mut described, interrupted) = match without_interrupted(by_participant, rule) {
        Some((mut durations, interrupted)) => {
            let (ratio, described) = read_level_ratio(&mut durations, tick);
            (ratio, described, json!(interrupted))
        }
        None => (
            None,
            json!({
                "probes": by_participant.iter().map(Vec::len).sum::<usize>(),
                fields::WHY: format!(
                    "no participant kept {} durations, the least for its median to set the duration expected: no loop can be told interrupted, the ratio is not measured",
                    rule.least_durations
                ),
            }),
            Value::Null,
        ),
    };
    described["interrupt_factor"] = json!(rule.factor);
    described["level_least_durations"] = json!(rule.least_durations);
    described["probes_interrupted"] = interrupted;
    described["participants_lost"] = json!(lost);
    described["participants_without_a_probe"] = json!(without_a_probe);
    described["probes_by_participant"] = summary(&mut counts);
    let covered = lost == 0 && without_a_probe == 0;
    let mut why: Vec<Value> = described
        .get_mut(fields::WHY)
        .map(Value::take)
        .into_iter()
        .collect();
    if !covered {
        why.push(json!(
            "the participants do not cover every logical processor given to the process (one lost, or one that kept no duration): the ratio is not measured"
        ));
    }
    if !why.is_empty() {
        described[fields::WHY] = json!(why);
    }
    (ratio.filter(|_| covered), described)
}

/// What the saturated measure of the ratio of the levels is asked: the loop's length, how long
/// it lasts, the shortest duration of the loop expected (the room each participant reserves),
/// the one loop in so many each participant keeps (1 for a measure of the engine's length; more
/// for the long measure of the comparison, so that its room stays that of a short one; never 0,
/// by its type), the most bytes all the rooms together may take, the rule that tells an
/// interrupted loop, and the step of the clock.
#[derive(Clone, Copy)]
struct LevelAsk {
    iterations: u64,
    duration: Duration,
    shortest_ns: f64,
    keep_one_in: NonZeroU64,
    most_room_bytes: u64,
    interrupt: InterruptRule,
    tick: Option<f64>,
}

/// The bytes one kept duration takes in a participant's room: an `f64` (a test checks it).
const DURATION_BYTES: u64 = 8;

/// A whole count, `count`, as a real: exact up to 2^53, far past any count of this file.
fn real(count: u64) -> f64 {
    // Through u32 halves, each exact in a real: no conversion that rounds in silence.
    let high = u32::try_from(count >> 32).unwrap_or(u32::MAX);
    let low = u32::try_from(count & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    f64::from(high) * f64::from(1_u32 << 16) * f64::from(1_u32 << 16) + f64::from(low)
}

/// A count computed in reals, `value`, as a whole number, rounded up, when it fits: finite, not
/// negative, at most `most`; none otherwise. The one conversion of a real count of this file,
/// never truncated in silence.
fn whole_count(value: f64, most: u64) -> Option<u64> {
    let up = value.ceil();
    if !(up.is_finite() && up >= 0.0 && up <= real(most)) {
        return None;
    }
    // Whole and in [0, most]: found by halving, without a conversion from a real.
    let (mut low, mut high) = (0_u64, most);
    while low < high {
        let middle = low + (high - low) / 2;
        if real(middle) < up {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    Some(low)
}

/// The room of each participant, in kept durations: [`LEVEL_ROOM_FACTOR`] times as many as the
/// loop, at `shortest_ns`, lets one play over `duration`, one in `keep_one_in` kept, plus one;
/// and the bytes the rooms of `processors` participants take. When they would take more than
/// `most_bytes`, the bytes they would take.
fn level_room(
    duration: Duration,
    shortest_ns: f64,
    keep_one_in: NonZeroU64,
    processors: usize,
    most_bytes: u64,
) -> Result<(usize, u64), f64> {
    let participants = u64::try_from(processors).unwrap_or(u64::MAX).max(1);
    let most_room = most_bytes / DURATION_BYTES / participants;
    let wanted = real(to_u64(duration.as_nanos())) / shortest_ns / real(keep_one_in.get())
        * LEVEL_ROOM_FACTOR
        + 1.0;
    let room = whole_count(wanted, most_room)
        .ok_or_else(|| wanted.ceil() * real(DURATION_BYTES) * real(participants))?;
    let bytes = room * DURATION_BYTES * participants;
    Ok((usize::try_from(room).unwrap_or(usize::MAX), bytes))
}

/// What one participant of the saturated measure brings back: its pose, the durations it kept,
/// how many it played past its room, and how many loops it played in all.
type ParticipantPlay = (Value, Vec<f64>, u64, u64);

/// The saturated measure of the ratio of the levels, with the probe's loop itself
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3): one interactive thread per logical processor given to the
/// process, started together, each playing the loop of `iterations` steps, uncut, over and over
/// until a common deadline, `duration` after the last of them is ready, so that every core stays
/// busy to the end, and keeping one loop in `keep_one_in`; their durations read by
/// [`read_participants`]. Each keeps its durations in a room reserved before the start
/// ([`level_room`]), so that nothing is allocated while every core is busy; the rooms together
/// are bounded in bytes. Not measured when the logical processors cannot be read, when the rooms
/// would pass their bound or the least durations asked are more than a room (refused before any
/// thread runs: the same ask is refused again), or when [`read_participants`] finds no ratio
/// (groups not parted, no participant at the least durations, participants not covering every
/// processor).
fn measure_level_ratio(
    LevelAsk {
        iterations,
        duration,
        shortest_ns,
        keep_one_in,
        most_room_bytes,
        interrupt,
        tick,
    }: LevelAsk,
) -> LevelMeasure {
    // What a refusal before any thread runs says, besides its reason.
    let refused = |mut described: Value, why: String| {
        described[fields::DURATION_MS] = json!(to_u64(duration.as_millis()));
        described["keep_one_in"] = json!(keep_one_in);
        described["most_room_bytes"] = json!(most_room_bytes);
        described[fields::WHY] = json!([why]);
        described[REFUSED_BEFORE_ANY_THREAD] = json!(true);
        LevelMeasure {
            ratio: None,
            described,
            pose_failures: 0,
        }
    };
    let Some(processors) = participants::logical_processors() else {
        return refused(
            json!({}),
            "the logical processors given to the process could not be read: no participants can be said to cover them".to_owned(),
        );
    };
    let (room, room_bytes) = match level_room(
        duration,
        shortest_ns,
        keep_one_in,
        processors,
        most_room_bytes,
    ) {
        Ok(room) => room,
        Err(wanted_bytes) => {
            return refused(
                json!({ "logical_processors": processors, "room_bytes_wanted": wanted_bytes }),
                format!(
                    "the rooms of the {processors} participants would take about {wanted_bytes:.0} bytes, more than {most_room} ({most_room_bytes}); the measure is not played and the ratio is not measured; raise the bound, or shorten the measure",
                    most_room = option::LEVEL_MOST_ROOM_BYTES_SETTING,
                ),
            );
        }
    };
    // Refused before any thread runs: no participant could keep the least durations asked.
    if interrupt.least_durations > room {
        return refused(
            json!({
                "level_least_durations": interrupt.least_durations,
                "logical_processors": processors,
                "room_by_participant": room,
                "room_bytes": room_bytes,
            }),
            format!(
                "{least} ({}) is more than a participant can keep ({room}: {LEVEL_ROOM_FACTOR} times the durations the loop lets one play over the measure): no participant could reach it, the measure is not played and the ratio is not measured; lower it, or lengthen {calibration}",
                interrupt.least_durations,
                least = option::LEVEL_LEAST_DURATIONS_SETTING,
                calibration = option::LEVEL_CALIBRATION_SETTING,
            ),
        );
    }
    let barrier = Barrier::new(processors);
    // The common deadline, set by the first participant past the barrier.
    let deadline = OnceLock::new();
    let played: Vec<Option<ParticipantPlay>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..processors)
            .map(|index| {
                let (barrier, deadline) = (&barrier, &deadline);
                scope.spawn(move || {
                    let posed = platform::pose(Class::Interactive);
                    let mut kept = Vec::with_capacity(room);
                    let mut not_kept = 0_u64;
                    let mut seed = black_box(MMIX_INCREMENT ^ u64::try_from(index).unwrap_or(0));
                    let mut played = 0_u64;
                    // Every participant starts together and stops at the same time: every core
                    // busy at once, to the end.
                    barrier.wait();
                    let end = *deadline.get_or_init(|| Instant::now() + duration);
                    while Instant::now() < end {
                        let took = one_probe(iterations, &mut seed, f64::INFINITY).0;
                        if played.is_multiple_of(keep_one_in.get()) {
                            if kept.len() < room {
                                kept.push(took);
                            } else {
                                not_kept += 1;
                            }
                        }
                        played += 1;
                    }
                    (posed, kept, not_kept, played)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().ok()).collect()
    });
    let lost = played.iter().filter(|p| p.is_none()).count();
    let back: Vec<ParticipantPlay> = played.into_iter().flatten().collect();
    let pose_failures = platform::pose_failures(back.iter().map(|(posed, ..)| posed));
    let not_kept: u64 = back.iter().map(|(_, _, n, _)| n).sum();
    let mut loops: Vec<f64> = back.iter().map(|(.., played)| real(*played)).collect();
    let mut kept: Vec<Vec<f64>> = back.into_iter().map(|(_, kept, ..)| kept).collect();
    let (ratio, mut described) = read_participants(&mut kept, lost, interrupt, tick);
    described[fields::METHOD] = json!(
        "saturated, with the probe's loop: one interactive thread per logical processor given to the process, started together, each playing the loop uncut over and over until a common deadline, duration_ms after the last is ready, keeping one loop in keep_one_in; a loop longer than interrupt_factor times the largest median of the participants that kept at least level_least_durations durations interrupted and left out before the cut"
    );
    described[fields::ITERATIONS] = json!(iterations);
    described[fields::DURATION_MS] = json!(to_u64(duration.as_millis()));
    described["keep_one_in"] = json!(keep_one_in);
    described["logical_processors"] = json!(processors);
    described["room_by_participant"] = json!(room);
    described["room_bytes"] = json!(room_bytes);
    described["most_room_bytes"] = json!(most_room_bytes);
    described["loops_played_by_participant"] = summary(&mut loops);
    described["probes_not_kept"] = json!(not_kept);
    described[fields::POSE_FAILURES] = json!(pose_failures);
    LevelMeasure {
        ratio,
        described,
        pose_failures,
    }
}

/// The comparison the design asks of the bench (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3): `starts`
/// measures at the engine's length, `pause` between two, then a long one.
#[derive(Clone, Copy)]
pub struct LevelStarts {
    starts: usize,
    long: Duration,
    pause: Duration,
}

/// The comparison, when `--probe-level-starts` is given (part Aprobe of the calm run only), with
/// `--probe-level-long-calibration-ms` and `--probe-level-start-pause-ms`.
pub fn level_starts(args: &Args) -> Result<Option<LevelStarts>, String> {
    let Some(starts) = args.optional(option::LEVEL_STARTS) else {
        return Ok(None);
    };
    let starts: usize = starts
        .parse()
        .map_err(|_| format!("--{}: cannot read '{starts}'", option::LEVEL_STARTS))?;
    let long = Duration::from_millis(args.value(option::LEVEL_LONG_CALIBRATION_MS)?);
    let pause = Duration::from_millis(args.value(option::LEVEL_START_PAUSE_MS)?);
    if starts < 2 || long.is_zero() {
        return Err(
            "the comparison needs at least two starts and a long measure of more than 0 ms".into(),
        );
    }
    Ok(Some(LevelStarts {
        starts,
        long,
        pause,
    }))
}

/// What a measure that measured a ratio read: its two medians, in nanoseconds, and its ratio
/// (faster, slower, ratio).
type MeasureRead = (f64, f64, f64);

/// The two medians of a measure that measured a ratio, in nanoseconds, and its ratio: (faster,
/// slower, ratio).
fn medians(measure: &LevelMeasure) -> Option<MeasureRead> {
    let ratio = measure.ratio?;
    let figures = &measure.described;
    Some((
        figures["faster_group_ns"][fields::P50].as_f64()?,
        figures["slower_group_ns"][fields::P50].as_f64()?,
        ratio,
    ))
}

/// Whether a measure was refused before any thread ran (a refusal the same ask meets again), as
/// [`measure_level_ratio`] writes it.
fn refused_before_any_thread(measure: &LevelMeasure) -> bool {
    measure.described[REFUSED_BEFORE_ANY_THREAD] == json!(true)
}

/// The key a refusal before any thread ran sets to `true` in what a measure says.
const REFUSED_BEFORE_ANY_THREAD: &str = "refused_before_any_thread";

/// Every distinct reason `measures` give, in their order: a list, or a lone text.
fn distinct_reasons(measures: &[LevelMeasure]) -> Vec<Value> {
    let mut reasons: Vec<Value> = Vec::new();
    for measure in measures {
        let said = match &measure.described[fields::WHY] {
            Value::Array(list) => list.clone(),
            Value::Null => Vec::new(),
            alone => vec![alone.clone()],
        };
        for reason in said {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
    }
    reasons
}

/// The starts measured needed for the ratio of the threshold: more than half the starts asked,
/// the definition of a ratio « measured » by the starts. Part of what the comparison is, not a
/// setting (README.md, « Ce qui n'est pas un réglage »).
fn majority(measured: usize, asked: usize) -> bool {
    measured * 2 > asked
}

/// The fewest starts measured for the long measure to be played and compared: two, the fewest
/// that have an interquartile range. Part of what the comparison is, not a setting.
const LEAST_STARTS_COMPARED: usize = 2;

/// The starts of the comparison: up to `starts.starts` measures of `ask` by `measure`,
/// `starts.pause` between two (the machine back to rest), stopped at the first refused before
/// any thread ran (the same ask would be refused again). The ratio is the median of the starts
/// that measured one, when they are a majority of the starts asked ([`majority`]); none
/// otherwise, with every distinct reason the starts gave, then why. What it is said to be
/// (`measured_as`) counts the starts that measured. Also the medians and the ratio of each start
/// that measured.
fn measure_starts(
    ask: LevelAsk,
    starts: LevelStarts,
    measure: &impl Fn(LevelAsk) -> LevelMeasure,
) -> (LevelMeasure, Vec<MeasureRead>) {
    let mut runs: Vec<LevelMeasure> = Vec::with_capacity(starts.starts);
    for index in 0..starts.starts {
        if index > 0 {
            std::thread::sleep(starts.pause);
        }
        let run = measure(ask);
        let refused = refused_before_any_thread(&run);
        runs.push(run);
        if refused {
            break;
        }
    }
    let stopped = runs.last().is_some_and(refused_before_any_thread);
    let measured_starts: Vec<MeasureRead> = runs.iter().filter_map(medians).collect();
    let mut ratios: Vec<f64> = measured_starts.iter().map(|m| m.2).collect();
    let measured = ratios.len();
    let spread = summary(&mut ratios);
    let ratio = majority(measured, starts.starts).then(|| quantile(&ratios, MEDIAN));
    let pose_failures = runs.iter().map(|m| m.pose_failures).sum();
    let mut described = json!({
        fields::STARTS: starts.starts,
        "starts_played": runs.len(),
        "starts_measured": measured,
        "start_pause_ms": to_u64(starts.pause.as_millis()),
        "start_ratios": runs.iter().map(|m| m.ratio).collect::<Vec<_>>(),
        "start_ratios_spread": spread,
        "measured_as": if ratio.is_some() {
            format!(
                "the median of the {measured} of the {} starts that measured a ratio at {}, in this play, by the saturated method with the probe's loop",
                starts.starts,
                option::LEVEL_CALIBRATION_SETTING
            )
        } else {
            format!(
                "not measured: only {measured} of {} starts measured a ratio at {}",
                starts.starts,
                option::LEVEL_CALIBRATION_SETTING
            )
        },
        "threshold_ratio_from": format!("the median of the starts that measured a ratio, each a measure at {} as the engine takes it, when they are a majority of the starts asked; the long measure only compares", option::LEVEL_CALIBRATION_SETTING),
        fields::POSE_FAILURES: pose_failures,
    });
    if ratio.is_none() {
        let mut why = distinct_reasons(&runs);
        why.push(json!(if stopped {
            "the starts stopped at the first: refused before any thread ran".to_owned()
        } else {
            format!(
                "only {measured} of the {} starts measured a ratio, not a majority: the ratio is not measured",
                starts.starts
            )
        }));
        described[fields::WHY] = json!(why);
    }
    described["start_measures"] = json!(runs.into_iter().map(|m| m.described).collect::<Vec<_>>());
    (
        LevelMeasure {
            ratio,
            described,
            pose_failures,
        },
        measured_starts,
    )
}

/// The median and the interquartile range of `values` (sorted here).
fn median_and_range(values: &mut [f64]) -> (f64, f64) {
    values.sort_by(f64::total_cmp);
    bench_runner::median_iqr(values)
}

/// The long measure, `long` (its two medians and its ratio), against the starts that measured,
/// `measured_starts` (at least [`LEAST_STARTS_COMPARED`]), by a variant of the common rule of
/// `bench_runner`, on the ratios alone, with the clock's margin, without a call to `noise_gap`:
/// the gap between the long ratio and the median of the starts' ratios is « apart » only past the
/// larger of two bounds, the rule's (`noise_threshold`: `noise_iqrs()` times the starts'
/// interquartile range, the long measure's being 0) and the clock's (what `ONE_STEP_FACTOR`
/// steps of `tick` on each median move the long ratio by: ratio × `ONE_STEP_FACTOR` × tick ×
/// (1 ÷ faster + 1 ÷ slower)), applied even when the starts' range is not zero.
/// Only « apart » decides, and against the default; under the bounds nothing is decided, the
/// default staying by the fallback rule (DEC-103): « below the clock's resolution » when the
/// clock's bound is the larger and a step of the clock was read, « in the noise » otherwise. Each
/// median's gap is published beside, in steps of the clock, without a verdict.
fn compare_long(
    measured_starts: &[MeasureRead],
    long: Option<MeasureRead>,
    tick: Option<f64>,
) -> Value {
    let Some((long_fast, long_slow, long_ratio)) = long else {
        return json!({ fields::VERDICT: "not compared: the long measure gave no ratio" });
    };
    let mut fast: Vec<f64> = measured_starts.iter().map(|m| m.0).collect();
    let mut slow: Vec<f64> = measured_starts.iter().map(|m| m.1).collect();
    let mut ratios: Vec<f64> = measured_starts.iter().map(|m| m.2).collect();
    let (fast, slow, ratios) = (
        median_and_range(&mut fast),
        median_and_range(&mut slow),
        median_and_range(&mut ratios),
    );
    let gap = (long_ratio - ratios.0).abs();
    // The long measure is one value, its range 0: the common threshold of the two ranges.
    let rule_bound = noise_threshold(ratios.1, 0.0);
    let clock_bound = tick.map_or(0.0, |t| {
        long_ratio * ONE_STEP_FACTOR * t * (1.0 / long_fast + 1.0 / long_slow)
    });
    // Only « apart » decides, and against the default; under the bounds nothing is decided.
    let verdict = if gap > rule_bound.max(clock_bound) {
        format!(
            "apart beyond the noise and the clock: the measures at the engine's length do not read the long measure's ratio; against the default of {}",
            option::LEVEL_CALIBRATION_SETTING
        )
    } else if tick.is_some() && clock_bound >= rule_bound {
        "below the clock's resolution: nothing is said; the default stays by the fallback rule; to measure again".to_owned()
    } else {
        "in the noise: fallback rule (DEC-103): the default stays".to_owned()
    };
    let median = |starts: (f64, f64), long: f64| {
        json!({
            "starts_median_ns": starts.0, "starts_range_ns": starts.1, "long_ns": long,
            "steps_apart": tick.map(|t| (long - starts.0) / t),
        })
    };
    json!({
        fields::VERDICT: verdict,
        "start_ratios_median": ratios.0,
        "start_ratios_range": ratios.1,
        "long_ratio": long_ratio,
        fields::GAP: gap,
        "rule_bound": rule_bound,
        "clock_bound": clock_bound,
        // The smallest gap the clock lets one read, relative to the ratio.
        "smallest_readable_gap": clock_bound / long_ratio,
        "faster_medians": median(fast, long_fast),
        "slower_medians": median(slow, long_slow),
        fields::RULE: format!("a variant of the common rule of bench_runner (DEC-103), on the ratios alone, with the clock's margin: apart only past the larger of {iqrs} times the starts' interquartile range of their ratios (rule_bound, the common noise_threshold) and what {ONE_STEP_FACTOR} steps of the clock on each median of the long measure move its ratio by (clock_bound, applied even when the starts' range is not zero; smallest_readable_gap, the same relative to the ratio); apart decides, against the default; under the bounds nothing is decided: below the clock's resolution when the clock gives the larger bound, in the noise otherwise, the default staying by the fallback rule; steps_apart, each median's gap in steps of the clock, is published without a verdict; the long measure is one value, its spread not measured (range 0)", iqrs = noise_iqrs()),
    })
}

/// The long measure of the comparison, after the probe's phases and a pause of `starts.pause`
/// (the machine back to rest after the loaded phase): none when fewer than
/// [`LEAST_STARTS_COMPARED`] starts measured (`measured_starts`), said so; otherwise one measure
/// of `starts.long` by `measure`, keeping one loop in as many as it is longer than
/// `ask.duration`, so that its room stays that of a short one, read by [`compare_long`]. Also the
/// failed poses of the long measure.
fn play_long(
    ask: LevelAsk,
    starts: LevelStarts,
    measured_starts: &[MeasureRead],
    measure: &impl Fn(LevelAsk) -> LevelMeasure,
) -> (Value, usize) {
    if measured_starts.len() < LEAST_STARTS_COMPARED {
        let verdict = format!(
            "not compared: {} start(s) measured; the long measure is not played",
            measured_starts.len()
        );
        return (json!({ fields::VERDICT: verdict }), 0);
    }
    std::thread::sleep(starts.pause);
    let short = to_u64(ask.duration.as_nanos()).max(1);
    let keep_one_in =
        NonZeroU64::new(to_u64(starts.long.as_nanos()).div_ceil(short)).unwrap_or(NonZeroU64::MIN);
    let long = measure(LevelAsk {
        duration: starts.long,
        keep_one_in,
        ..ask
    });
    let mut compared = compare_long(measured_starts, medians(&long), ask.tick);
    compared["long_measure"] = long.described;
    (compared, long.pose_failures)
}

/// The ratio of the levels of cores of the threshold, never assumed: the one given (read by the
/// play of the reference, as a project would pose it; its source says how); otherwise on one
/// level, 1 (`levels` is read only then); otherwise the one `measure` finds, said to be what it
/// says it is (`measured_as`, written after the measure) or [`MEASURED_ONCE`]. None when it is
/// not measured: the probe is then blocked ([`LEVEL_RATIO_UNMEASURED`]). Also what was read of
/// it, and the failed poses of the measure.
fn level_ratio(
    given: Option<&GivenRatio>,
    levels: impl FnOnce() -> Levels,
    measure: impl FnOnce() -> LevelMeasure,
) -> LevelMeasure {
    if let Some(g) = given {
        return LevelMeasure {
            ratio: Some(g.ratio),
            described: json!({
                "branch": "given with the reference, as a project would pose it: the ratio the play of the reference read, unbridled (levels_ratio_source says how)",
                "levels_ratio_source": g.source,
            }),
            pose_failures: 0,
        };
    }
    let levels_read = match levels() {
        Levels::One => {
            return LevelMeasure {
                ratio: Some(1.0),
                described: json!({
                    "branch": "one level of cores (gdt-cpus: not hybrid): ratio 1",
                    "levels_ratio_source": "the levels read",
                }),
                pose_failures: 0,
            };
        }
        Levels::WithoutCapacity => {
            "several levels of cores, their capacity not read (the bench builds under macOS only, where the system gives none, and reads none elsewhere)"
        }
        Levels::Unread => "levels of cores not read",
    };
    let measured = measure();
    let measured_as = measured.described["measured_as"]
        .as_str()
        .unwrap_or(MEASURED_ONCE)
        .to_owned();
    let mut described = json!({
        "branch": format!("{levels_read}: {measured_as}"),
        "levels_ratio_source": measured_as,
        fields::LEVEL_RATIO_MEASURE: measured.described,
    });
    if measured.ratio.is_none() {
        described["unmeasured"] = json!(LEVEL_RATIO_UNMEASURED);
    }
    LevelMeasure {
        ratio: measured.ratio,
        described,
        pose_failures: measured.pose_failures,
    }
}

/// The threshold of the probe: strictly above the ratio of the levels of cores, `ratio`, times one
/// plus the margin, at most [`MOST_SLOWDOWN_FACTOR`]; added to what was read of the ratio,
/// `described`.
fn threshold(settings: &Settings, ratio: f64, mut described: Value) -> (f64, Value) {
    let derived = ratio * (1.0 + settings.levels_margin);
    let factor = derived.min(MOST_SLOWDOWN_FACTOR);
    described["from"] = json!("the ratio of the levels of cores, times one plus the margin");
    described[fields::LEVELS_RATIO] = json!(ratio);
    described["factor"] = json!(factor);
    if derived > MOST_SLOWDOWN_FACTOR {
        described["brought_back_to_the_most"] =
            json!({ "derived": derived, "most": MOST_SLOWDOWN_FACTOR });
    }
    (factor, described)
}

/// A phase of the probe: on the machine as it is, or beside a load of so many threads.
#[derive(Clone, Copy)]
pub enum Phase {
    AsIs,
    Loaded(usize),
}

/// The calibration of the loop: the declared length doubled until its median lasts at least the
/// multiple of the resolution asked, up to the most; the length, the tries, and whether it holds.
fn calibrate(settings: &Settings, resolution: f64, seed: &mut u64) -> (u64, Vec<Value>, bool) {
    let mut iterations = settings.iterations;
    let mut tries = Vec::new();
    loop {
        let mut runs: Vec<f64> = (0..settings.calibration_runs)
            .map(|_| one_probe(iterations, seed, f64::INFINITY).0)
            .collect();
        runs.sort_by(f64::total_cmp);
        let median = quantile(&runs, MEDIAN);
        tries.push(json!({ fields::ITERATIONS: iterations, "median_ns": median }));
        if median >= settings.resolution_multiple * resolution {
            return (iterations, tries, true);
        }
        if iterations >= settings.most_iterations {
            return (iterations, tries, false);
        }
        // Doubled, the last try at the most itself when doubling would pass it.
        iterations = iterations.saturating_mul(2).min(settings.most_iterations);
    }
}

/// What the probe's thread played: its pose and the class it read, a read of the clock, the
/// loop's length and its calibration, whether the clock let it hold, its threshold (none: the
/// ratio of the levels not measured) and what was read of it, the failed poses of the saturated
/// measure, and the durations of each phase.
struct Played {
    posed: Value,
    class: &'static str,
    clock_read: Value,
    iterations: u64,
    tries: Vec<Value>,
    holds: bool,
    factor: Option<f64>,
    threshold: Value,
    level_pose_failures: usize,
    durations: Vec<Vec<f64>>,
}

/// The probe played in one go on one fresh interactive thread: its calibration (or the length of
/// the reference `given`), the ratio of the levels of its threshold (`given_ratio`, or measured
/// here), then each phase, the reference carried from one to the next.
pub fn play(
    settings: &Settings,
    given_ratio: Option<&GivenRatio>,
    given: Option<&Given>,
    phases: &[Phase],
) -> Value {
    play_with(
        settings,
        given_ratio,
        given,
        phases,
        None,
        Levels::read,
        measure_level_ratio,
    )
}

/// What a ratio measured in this play is said to be, without the comparison.
const MEASURED_ONCE: &str = "measured in this play, by the saturated method with the probe's loop";

/// [`play`], with the comparison of `starts` when given (the starts before the phases, the long
/// measure after them, so that it does not weigh on them), the levels read by `levels` and each
/// saturated measure made by `measure` ([`LevelAsk`]).
fn play_with(
    settings: &Settings,
    given_ratio: Option<&GivenRatio>,
    given: Option<&Given>,
    phases: &[Phase],
    starts: Option<LevelStarts>,
    levels: impl FnOnce() -> Levels + Send,
    measure: impl Fn(LevelAsk) -> LevelMeasure + Send,
) -> Value {
    let step = clock_step();
    let resolution = step[fields::STEP_NS].as_f64().unwrap_or(0.0);
    let tick = (resolution > 0.0).then_some(resolution);
    // The reference before the first probe: the one given, or none yet.
    let first_best = given.map_or(f64::INFINITY, |g| g.best_ns);
    let played = std::thread::scope(|scope| {
        scope
            .spawn(move || {
                let posed = platform::pose(Class::Interactive);
                // What a read of the clock costs here, beside the pieces of a probe that read it.
                let clock_read = clock_overhead();
                let mut seed = black_box(MMIX_INCREMENT);
                let (iterations, tries, holds) = match given {
                    Some(g) => (g.iterations, Vec::new(), true),
                    None => calibrate(settings, resolution, &mut seed),
                };
                let mut durations: Vec<Vec<f64>> = Vec::with_capacity(phases.len());
                // The ask of the starts and what each start that measured read, kept for the long
                // measure.
                let mut kept_starts: Option<(LevelAsk, Vec<MeasureRead>)> = None;
                let (factor, threshold_read, level_pose_failures) = if holds {
                    let read = level_ratio(given_ratio, levels, || {
                        // The shortest duration expected of the loop: the reference given, or
                        // the calibrated median; at least what the calibration asks of the clock.
                        let expected = given.map_or_else(
                            || {
                                tries
                                    .last()
                                    .and_then(|t| t["median_ns"].as_f64())
                                    .unwrap_or(0.0)
                            },
                            |g| g.best_ns,
                        );
                        let ask = LevelAsk {
                            iterations,
                            duration: settings.level_calibration,
                            shortest_ns: expected
                                .max(settings.resolution_multiple * resolution)
                                .max(1.0),
                            keep_one_in: NonZeroU64::MIN,
                            most_room_bytes: settings.level_most_room_bytes,
                            interrupt: InterruptRule {
                                factor: settings.interrupt_factor,
                                least_durations: settings.level_least_durations,
                            },
                            tick,
                        };
                        match starts {
                            Some(s) => {
                                let (read, medians) = measure_starts(ask, s, &measure);
                                kept_starts = Some((ask, medians));
                                read
                            }
                            None => measure(ask),
                        }
                    });
                    match read.ratio {
                        Some(ratio) => {
                            let (f, described) = threshold(settings, ratio, read.described);
                            (Some(f), described, read.pose_failures)
                        }
                        None => (None, read.described, read.pose_failures),
                    }
                } else {
                    (None, Value::Null, 0)
                };
                if let Some(factor) = factor {
                    let mut best = first_best;
                    for phase in phases {
                        let stop = AtomicBool::new(false);
                        let mut probes = Vec::with_capacity(settings.count);
                        let started = AtomicUsize::new(0);
                        std::thread::scope(|inner| {
                            if let Phase::Loaded(threads) = *phase {
                                let (stop, started) = (&stop, &started);
                                let loading = inner.spawn(move || {
                                    wake::load(threads, started, &|| !stop.load(Ordering::Relaxed));
                                });
                                // The first probe waits for every thread of the load to run.
                                // A load that ended first is joined by the scope, which gives its
                                // panic on.
                                if !wake::until_started(threads, started, &loading) {
                                    return;
                                }
                            }
                            for _ in 0..settings.count {
                                // A slice of work first: the probe runs on a warm core.
                                let warm = Instant::now();
                                while warm.elapsed() < settings.warm {
                                    seed = black_box(integer_loop(seed, WARM_STEPS));
                                }
                                let (took, _pieces) =
                                    one_probe(iterations, &mut seed, factor * best);
                                best = best.min(took);
                                probes.push(took);
                                std::thread::sleep(settings.interval);
                            }
                            stop.store(true, Ordering::Relaxed);
                        });
                        durations.push(probes);
                    }
                }
                // The long measure of the comparison, after the phases; or why it is not played.
                let (comparison, long_pose_failures) = match (starts, &kept_starts) {
                    (Some(s), Some((ask, medians))) => {
                        let (compared, failures) = play_long(*ask, s, medians, &measure);
                        (Some(compared), failures)
                    }
                    (Some(_), None) if !holds => (None, 0),
                    (Some(_), None) => {
                        let why = if given_ratio.is_some() {
                            "comparison not played: a ratio given"
                        } else {
                            "comparison not played: one level of cores, ratio 1"
                        };
                        (Some(json!({ fields::VERDICT: why })), 0)
                    }
                    (None, _) => (None, 0),
                };
                let mut threshold_read = threshold_read;
                if let Some(comparison) = comparison {
                    threshold_read["comparison"] = comparison;
                }
                let level_pose_failures = level_pose_failures + long_pose_failures;
                Played {
                    posed,
                    class: bench_runner::thread_class(),
                    clock_read,
                    iterations,
                    tries,
                    holds,
                    factor,
                    threshold: threshold_read,
                    level_pose_failures,
                    durations,
                }
            })
            .join()
            .ok()
    });
    let Some(played) = played else {
        return json!({ "error": "the probe's thread was lost", fields::POSE_FAILURES: 1 });
    };
    let reference = match given {
        Some(g) => {
            json!({ "from": g.source, fields::ITERATIONS: g.iterations, fields::BEST_NS: g.best_ns })
        }
        None => json!({ "from": "the best duration seen in this play, from its first probe" }),
    };
    let mut described = json!({
        fields::SETTINGS: settings.described(),
        "clock_resolution_ns": resolution,
        "clock_read_ns": played.clock_read,
        "calibration": played.tries,
        fields::ITERATIONS: played.iterations,
        fields::POSED: played.posed,
        fields::POSE_FAILURES: usize::from(platform::pose_failed(&played.posed)) + played.level_pose_failures,
        "class_read": played.class,
        fields::THRESHOLD: played.threshold,
        fields::REFERENCE: reference,
        fields::READING: format!("a probe is slower than the threshold when it lasts more than the threshold times the reference (the best duration seen, or the one given); rate_per_probe is the share of the probes of a phase that are, for any interval; flag_rate the share of the probes that can end a run of `confirmations` in a row that do, for the interval played: a false alarm rate where nothing bridles the process, a detection rate where something does; a probe stops once it lasts past the threshold times the reference, cut in {PROBE_PIECES} pieces: its duration and its ratio stop about there; pose_failures counts the probe's thread and the participants of the saturated measure of the ratio of the levels"),
    });
    if !played.holds {
        described[fields::BLOCKED] = json!(format!(
            "the loop does not last {} times the clock's resolution even at {} iterations, the declared most: the probe is blocked, as the design says of a clock too coarse",
            settings.resolution_multiple, settings.most_iterations
        ));
        return described;
    }
    let Some(factor) = played.factor else {
        described[fields::BLOCKED] = json!(
            "the ratio of the levels of cores is neither given nor measured (threshold.level_ratio_measure says why): the probe is blocked, as the design says, with no verdict of a bridle"
        );
        described[fields::BLOCKED_REASON] = json!(LEVEL_RATIO_UNMEASURED);
        return described;
    };
    let durations = played.durations;
    // The flags over the whole play: a run in a row may span two phases.
    let all: Vec<f64> = durations.iter().flatten().copied().collect();
    let ratios = ratios_to_the_best(&all, first_best);
    let flagged = flags(&ratios, factor, settings.confirmations);
    // `flagged[i]` is the flag of the probe `i + first_flag` of the play.
    let first_flag = settings.confirmations.saturating_sub(1);
    let mut start = 0;
    let mut best = first_best;
    let phase_results: Vec<Value> = phases
        .iter()
        .zip(&durations)
        .map(|(phase, probes)| {
            let range = start..start + probes.len();
            start = range.end;
            let ratios_here = &ratios[range.clone()];
            let above = ratios_here.iter().filter(|r| **r > factor).count();
            // The flags of the probes of this phase that can end a run.
            let flags_here = &flagged
                [range.start.saturating_sub(first_flag)..range.end.saturating_sub(first_flag)];
            let flagging = flags_here.iter().filter(|f| **f).count();
            best = probes.iter().copied().fold(best, f64::min);
            let mut sorted = probes.clone();
            let mut ratio_figures = ratios_here.to_vec();
            json!({
                fields::PHASE: match phase { Phase::AsIs => json!("as is"), Phase::Loaded(t) => json!({ "loaded_threads": t }) },
                "probes": probes.len(),
                "duration_ns": summary(&mut sorted),
                "median_over_the_resolution": quantile(&sorted, MEDIAN) / resolution,
                fields::RATIO_TO_THE_REFERENCE: summary(&mut ratio_figures),
                "probes_above_the_threshold": above,
                fields::RATE_PER_PROBE: (!probes.is_empty()).then(|| above as f64 / probes.len() as f64),
                fields::PROBES_THAT_CAN_FLAG: flags_here.len(),
                fields::PROBES_THAT_FLAG: flagging,
                fields::FLAG_RATE: (!flags_here.is_empty()).then(|| flagging as f64 / flags_here.len() as f64),
                // `flags_here[j]` is the flag of the probe `j` of the phase, plus those of its
                // first probes that cannot end a run yet (only in the first phase).
                fields::FIRST_FLAG_AT_PROBE: flags_here
                    .iter()
                    .position(|f| *f)
                    .map(|j| j + first_flag.saturating_sub(range.start)),
                "best_ns_at_the_end": best,
            })
        })
        .collect();
    described[fields::PHASES] = json!(phase_results);
    described
}

/// The part `throttle`: the probe in one go, on the machine as it is, then beside a load of
/// `load-threads` threads (none at 0), the same reference throughout: its own, or the one given.
/// Its own, taken unbridled (`unbridled`: the command says so, for Aprobe only; never for a
/// launch already bridled), what the first phase ends with (the loop's length and the best
/// duration) and the ratio of the levels of its threshold, with how it was read, are the
/// unbridled reference the bench's command gives to the bridled cases.
pub fn run(args: &Args) -> Result<Value, String> {
    let Some(settings) = Settings::read(args)? else {
        return Err(format!("--{} is missing", option::COUNT));
    };
    let given = given(args)?;
    let given_ratio = given_ratio(args)?;
    let load_threads: usize = args.value(fields::LOAD_THREADS)?;
    let unbridled = args.flag(fields::UNBRIDLED)?;
    let starts = level_starts(args)?;
    let phases: &[Phase] = if load_threads == 0 {
        &[Phase::AsIs]
    } else {
        &[Phase::AsIs, Phase::Loaded(load_threads)]
    };
    // With the comparison (part Aprobe of the calm run), the ratio is the median of its starts.
    let mut played = play_with(
        &settings,
        given_ratio.as_ref(),
        given.as_ref(),
        phases,
        starts,
        Levels::read,
        measure_level_ratio,
    );
    played["load_threads"] = json!(load_threads);
    played[fields::UNBRIDLED] = json!(unbridled);
    if let Some(reference) = unbridled_reference(&played, given.is_some(), unbridled) {
        played[fields::UNBRIDLED_REFERENCE] = reference;
    }
    Ok(played)
}

/// The unbridled reference a play gives the bridled cases: none when its reference was given
/// (it is not its own), when it was not taken unbridled, or when it is blocked (no phase).
fn unbridled_reference(played: &Value, given: bool, unbridled: bool) -> Option<Value> {
    if given || !unbridled {
        return None;
    }
    let first = played[fields::PHASES].get(0)?;
    let threshold = &played[fields::THRESHOLD];
    Some(json!({
        fields::ITERATIONS: played[fields::ITERATIONS],
        fields::BEST_NS: first["best_ns_at_the_end"],
        fields::LEVELS_RATIO: threshold[fields::LEVELS_RATIO],
        fields::LEVELS_RATIO_READ_AS: threshold["branch"],
        fields::READING: "the loop's length, the best duration of the phase on the machine as it is, and the ratio of the levels of cores of this play's threshold, with how it was read (levels_ratio_read_as: measured with the loop, or 1 on one level): the reference and the ratio given to the probe of the bridled cases and of the low power mode",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            iterations: 64,
            most_iterations: 1 << 20,
            resolution_multiple: 100.0,
            calibration_runs: 3,
            count: 10,
            interval: Duration::ZERO,
            warm: Duration::from_micros(10),
            confirmations: 3,
            levels_margin: 0.25,
            level_calibration: Duration::from_millis(2),
            interrupt_factor: 2.0,
            level_least_durations: 64,
            level_most_room_bytes: 1 << 26,
        }
    }

    /// The rule of the tests: part A's factor, and the least durations by default.
    const RULE: InterruptRule = InterruptRule {
        factor: 2.0,
        least_durations: 64,
    };

    fn given_ratio(ratio: f64) -> GivenRatio {
        GivenRatio {
            ratio,
            source: "a test".into(),
        }
    }

    /// Levels never read: a ratio given or measured does not read them.
    fn no_levels() -> Levels {
        unreachable!("the levels are read without a ratio given only")
    }

    /// A measure never made: a ratio given, or one level, needs none.
    fn no_measure() -> LevelMeasure {
        unreachable!("the ratio is measured without a ratio given, on several levels, only")
    }

    #[test]
    fn the_reference_is_the_best_seen_and_flags_need_runs_in_a_row() {
        let ratios = ratios_to_the_best(&[10.0, 8.0, 40.0, 40.0, 40.0, 8.0, 40.0], f64::INFINITY);
        assert_eq!(ratios, [1.0, 1.0, 5.0, 5.0, 5.0, 1.0, 5.0]);
        // Three in a row above 4: the fifth probe flags; one alone never does.
        assert_eq!(flags(&ratios, 4.0, 3), [false, false, true, false, false]);
        assert_eq!(flags(&ratios, 4.0, 1).iter().filter(|f| **f).count(), 4);
        // A reference given: every probe slower than 4 times it is above.
        assert_eq!(ratios_to_the_best(&[40.0, 50.0], 8.0), [5.0, 6.25]);
    }

    #[test]
    fn the_calibration_tries_the_most_itself() {
        // A most that doubling would pass, a clock no length satisfies: 300, 600, then the most,
        // 1 000, tried before the probe is blocked at it.
        let s = Settings {
            iterations: 300,
            most_iterations: 1_000,
            ..settings()
        };
        let mut seed = 1;
        let (iterations, tries, holds) = calibrate(&s, f64::INFINITY, &mut seed);
        let tried: Vec<u64> = tries
            .iter()
            .filter_map(|t| t["iterations"].as_u64())
            .collect();
        assert_eq!(tried, [300, 600, 1_000]);
        assert_eq!((iterations, holds), (1_000, false));
    }

    #[test]
    fn a_probe_stops_past_its_cut() {
        // The pieces played, not the time: a cut under any duration stops it after its first
        // piece, whatever the machine's load; no cut, it plays all its pieces.
        let mut seed = 1;
        let iterations = 1 << 12;
        assert_eq!(
            one_probe(iterations, &mut seed, f64::INFINITY).1,
            PROBE_PIECES
        );
        assert_eq!(one_probe(iterations, &mut seed, -1.0).1, 1);
        // A length that is not a multiple of the pieces: the last one shorter, counted too.
        assert_eq!(
            one_probe(1_000, &mut seed, f64::INFINITY).1,
            1_000_u64.div_ceil(1_000 / PROBE_PIECES)
        );
    }

    #[test]
    fn level_ratio_measured_with_probe_loop() {
        // Two groups apart beyond the noise: the ratio of their medians, 140 over 100, and the
        // spread of each published.
        let mut durations = vec![
            140.0, 100.0, 141.0, 99.0, 139.0, 101.0, 142.0, 100.0, 138.0, 102.0, 140.0, 98.0,
        ];
        let (ratio, described) = read_level_ratio(&mut durations, Some(41.67));
        assert!(ratio.is_some_and(|r| (r - 1.4).abs() < 1e-9), "{described}");
        assert_eq!(described["slower_group_share"], 0.5);
        assert_eq!(described["faster_group_ns"]["count"], 6);
        assert!(described.get("why").is_none());
        // On several levels without a ratio given, the measure is what the threshold reads,
        // published with its source.
        let measured = || LevelMeasure {
            ratio: Some(1.4),
            described: json!({ "a": "test" }),
            pose_failures: 0,
        };
        let LevelMeasure {
            ratio,
            described: read,
            pose_failures: failures,
            ..
        } = level_ratio(None, || Levels::WithoutCapacity, measured);
        assert_eq!((ratio, failures), (Some(1.4), 0));
        assert!(
            read["levels_ratio_source"]
                .as_str()
                .is_some_and(|s| s.starts_with("measured in this play"))
        );
        assert!(read.get("unmeasured").is_none());
        // The measure on this machine, with the probe's loop: one participant per logical
        // processor given, each kept a duration; its ratio read or, unparted, said why.
        let processors = participants::logical_processors();
        let measure = measure_level_ratio(LevelAsk {
            iterations: 1 << 10,
            duration: Duration::from_millis(2),
            shortest_ns: 1_000.0,
            keep_one_in: NonZeroU64::MIN,
            most_room_bytes: 1 << 26,
            interrupt: RULE,
            tick: None,
        });
        let figures = &measure.described;
        assert_eq!(
            figures["logical_processors"],
            json!(processors),
            "{figures}"
        );
        assert_eq!(figures["participants_lost"], 0);
        assert_eq!(figures["iterations"], 1 << 10);
        // Counted, or none when no participant kept the least durations (a loaded machine): then
        // the most a participant kept is under them.
        let least = figures["level_least_durations"].as_f64();
        let most_kept = figures["probes_by_participant"]["max"].as_f64();
        assert!(
            figures["probes_interrupted"].is_u64()
                || (figures["probes_interrupted"].is_null()
                    && measure.ratio.is_none()
                    && most_kept
                        .zip(least)
                        .is_some_and(|(most, least)| most < least)),
            "{figures}"
        );
        assert!(figures["probes"].as_u64().is_some_and(|n| n > 0));
        match measure.ratio {
            Some(r) => assert!(r >= 1.0, "{figures}"),
            None => assert!(figures["why"].is_array(), "{figures}"),
        }
    }

    /// The durations of a participant on a level of `ns` nanoseconds: 200 loops near it, then a
    /// tail of 10 loops interrupted for milliseconds.
    fn level_with_tail(ns: f64) -> Vec<f64> {
        let mut durations: Vec<f64> = (0..200).map(|i| ns + f64::from(i % 3)).collect();
        durations.extend([3.0e6; 10]);
        durations
    }

    #[test]
    fn interrupted_loops_are_left_out_before_the_cut() {
        // Two levels, 100 and 140 ns, played by four participants (two on each), and a tail of
        // loops interrupted for milliseconds on every participant.
        let mut by_participant = [
            level_with_tail(100.0),
            level_with_tail(140.0),
            level_with_tail(100.0),
            level_with_tail(140.0),
        ];
        // Kept in, the tail takes the cut: the slower group is the tail alone, the ratio absurd.
        let mut all: Vec<f64> = by_participant.iter().flatten().copied().collect();
        let (with_the_tail, described) = read_level_ratio(&mut all, Some(41.67));
        assert!(
            with_the_tail.is_none_or(|r| r > 100.0),
            "{with_the_tail:?} {described}"
        );
        // Left out by the rule of part A (past twice the largest median of the participants that
        // kept the least durations), the two levels part, and the count is published.
        let (mut kept, interrupted) =
            without_interrupted(&mut by_participant, RULE).unwrap_or_default();
        assert_eq!(interrupted, 40);
        let (ratio, described) = read_level_ratio(&mut kept, Some(41.67));
        assert!(
            ratio.is_some_and(|r| (r - 1.4).abs() < 0.01),
            "{ratio:?} {described}"
        );
        // A level three times slower than another keeps its durations.
        let mut by_participant = [level_with_tail(100.0), level_with_tail(300.0)];
        let (kept, interrupted) =
            without_interrupted(&mut by_participant, RULE).unwrap_or_default();
        assert_eq!((kept.len(), interrupted), (400, 20));
    }

    #[test]
    fn a_participant_moved_between_levels_keeps_its_slow_durations() {
        // A participant mostly on a fast core (150 loops at 100 ns), moved to a core three times
        // slower (50 loops at 300 ns), beside one on each level; a tail of interrupted loops on
        // the moved one. Against its own median (100), its slow loops would go; against the
        // largest median (300), only the tail does.
        let mut moved: Vec<f64> = vec![100.0; 150];
        moved.extend([300.0; 50]);
        moved.extend([3.0e6; 5]);
        let mut by_participant = [vec![100.0; 200], moved, vec![300.0; 200]];
        let (kept, interrupted) =
            without_interrupted(&mut by_participant, RULE).unwrap_or_default();
        assert_eq!(interrupted, 5);
        assert_eq!(kept.iter().filter(|d| **d == 300.0).count(), 250);
    }

    #[test]
    fn a_participant_that_lost_its_core_does_not_set_the_duration_expected() {
        // Two levels with their tail of interrupted loops, and a participant that lost its core
        // right after the barrier and came back with one duration of 3 ms: its median does not
        // enter the duration expected, and the tail is still left out.
        let mut by_participant = [level_with_tail(100.0), level_with_tail(140.0), vec![3.0e6]];
        let kept = without_interrupted(&mut by_participant, RULE);
        assert!(
            kept.as_ref()
                .is_some_and(|(kept, interrupted)| *interrupted == 21
                    && kept.len() == 400
                    && kept.iter().all(|d| *d < 200.0)),
            "{kept:?}"
        );
        let (ratio, described) = read_participants(&mut by_participant, 0, RULE, Some(41.67));
        assert!(
            ratio.is_some_and(|r| (r - 1.4).abs() < 0.01),
            "{ratio:?} {described}"
        );
        assert_eq!(described["probes_interrupted"], 21);
        // No participant kept the least durations: no duration expected, no ratio, and why.
        let mut by_participant = [vec![100.0; 10], vec![140.0; 10]];
        assert!(without_interrupted(&mut by_participant, RULE).is_none());
        let (ratio, described) = read_participants(&mut by_participant, 0, RULE, Some(41.67));
        assert_eq!(ratio, None);
        assert_eq!(described["probes"], 20);
        assert_eq!(described["level_least_durations"], 64);
        assert!(
            described["why"][0]
                .as_str()
                .is_some_and(|w| w.starts_with("no participant kept 64 durations")),
            "{described}"
        );
    }

    #[test]
    fn least_durations_past_the_room_are_refused_before_the_measure() {
        // 2 ms of a loop of 1 ms: a room of 4 × 2 + 1 = 9 durations, under the 64 asked.
        let measure = measure_level_ratio(LevelAsk {
            iterations: 1 << 10,
            duration: Duration::from_millis(2),
            shortest_ns: 1.0e6,
            keep_one_in: NonZeroU64::MIN,
            most_room_bytes: 1 << 26,
            interrupt: RULE,
            tick: None,
        });
        let figures = &measure.described;
        assert_eq!(measure.ratio, None);
        assert_eq!(figures["room_by_participant"], 9, "{figures}");
        assert!(figures.get("probes").is_none(), "no thread ran: {figures}");
        assert!(
            figures["why"][0]
                .as_str()
                .is_some_and(|w| w.starts_with("PROBE_LEVEL_LEAST_DURATIONS (64)")),
            "{figures}"
        );
    }

    #[test]
    fn counts_convert_without_truncating_and_rooms_are_bounded() {
        assert_eq!(DURATION_BYTES, std::mem::size_of::<f64>() as u64);
        assert_eq!(real(0), 0.0);
        assert_eq!(real((1 << 40) + 3), 1_099_511_627_779.0);
        // Rounded up, within the bound, or none.
        assert_eq!(whole_count(4.2, 10), Some(5));
        assert_eq!(whole_count(10.0, 10), Some(10));
        assert_eq!(whole_count(10.5, 10), None);
        assert_eq!(whole_count(-1.0, 10), None);
        assert_eq!(whole_count(f64::NAN, 10), None);
        assert_eq!(whole_count(f64::INFINITY, u64::MAX), None);
        // 20 ms of a loop of 8 µs: 2 500 loops, 4 times that plus one kept by each of 12
        // participants, 8 bytes each.
        let one = NonZeroU64::MIN;
        let room = level_room(Duration::from_millis(20), 8_000.0, one, 12, 1 << 26);
        assert_eq!(room, Ok((10_001, 10_001 * 8 * 12)));
        // One loop in 500 kept over 10 s: the room of 20 ms.
        let five_hundred = NonZeroU64::new(500).unwrap_or(one);
        let room = level_room(Duration::from_secs(10), 8_000.0, five_hundred, 12, 1 << 26);
        assert_eq!(room, Ok((10_001, 10_001 * 8 * 12)));
        // Past the bound in bytes: refused, the bytes wanted given, 4 000 001 durations of 8
        // bytes for each of 128 participants.
        let room = level_room(Duration::from_secs(1), 1_000.0, one, 128, 1 << 26);
        assert_eq!(room, Err(4_000_001.0 * 8.0 * 128.0));
        // A loop of 4 µs on 12 participants fits 64 MiB to about 700 ms, not past it.
        assert!(level_room(Duration::from_millis(699), 4_000.0, one, 12, 1 << 26).is_ok());
        assert!(level_room(Duration::from_millis(700), 4_000.0, one, 12, 1 << 26).is_err());
    }

    /// A measure built from its two medians (none: not measured, with `why`), as [`medians`]
    /// reads it; `refused`, refused before any thread ran.
    fn built(medians: Option<(f64, f64)>, refused: bool, why: &str) -> LevelMeasure {
        let mut described = match medians {
            Some((fast, slow)) => json!({
                "faster_group_ns": { "p50": fast },
                "slower_group_ns": { "p50": slow },
            }),
            None => json!({ "why": [why] }),
        };
        if refused {
            described[REFUSED_BEFORE_ANY_THREAD] = json!(true);
        }
        LevelMeasure {
            ratio: medians.map(|(fast, slow)| slow / fast),
            described,
            pose_failures: 0,
        }
    }

    /// A fake measure that gives back `answers` in turn, one an ask.
    fn replay(answers: &[LevelMeasure]) -> impl Fn(LevelAsk) -> LevelMeasure + '_ {
        let next = std::cell::Cell::new(0);
        move |_| {
            let index = next.get();
            next.set(index + 1);
            let answer = &answers[index];
            LevelMeasure {
                ratio: answer.ratio,
                described: answer.described.clone(),
                pose_failures: answer.pose_failures,
            }
        }
    }

    fn ask() -> LevelAsk {
        LevelAsk {
            iterations: 8192,
            duration: Duration::from_millis(20),
            shortest_ns: 8_000.0,
            keep_one_in: NonZeroU64::MIN,
            most_room_bytes: 1 << 26,
            interrupt: RULE,
            tick: Some(41.67),
        }
    }

    fn starts(count: usize) -> LevelStarts {
        LevelStarts {
            starts: count,
            long: Duration::from_secs(10),
            pause: Duration::ZERO,
        }
    }

    /// What a start or a long measure of these medians reads: (faster, slower, ratio).
    fn read(fast: f64, slow: f64) -> MeasureRead {
        (fast, slow, slow / fast)
    }

    /// The verdict of [`compare_long`] on these starts and this long measure.
    fn verdict(starts: &[MeasureRead], long: MeasureRead) -> String {
        compare_long(starts, Some(long), Some(41.67))["verdict"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    #[test]
    fn a_step_of_the_clock_is_never_apart() {
        // a) the slower medians of the starts one step apart from each other, the long measure a
        // step away on each median.
        let a = [
            read(8_041.0, 10_500.0),
            read(8_041.0, 10_500.0),
            read(8_041.0, 10_500.0),
            read(8_041.0, 10_541.0),
            read(8_041.0, 10_542.0),
        ];
        let compared = compare_long(&a, Some(read(8_000.0, 10_541.0)), Some(41.67));
        assert!(
            compared["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("below the clock's resolution")),
            "{compared}"
        );
        assert!(compared["clock_bound"].as_f64() > compared["rule_bound"].as_f64());
        // Under the bounds, nothing is decided: the default stays.
        assert!(
            compared["verdict"]
                .as_str()
                .is_some_and(|v| v.contains("nothing is said; the default stays"))
        );
        // The smallest gap readable, relative to the ratio: 1.5 steps on each median, about 1.4 %
        // at 8 000 and 10 541 ns (2.7 % at 4 000 and 5 458 ns).
        let smallest = compared["smallest_readable_gap"].as_f64();
        assert!(
            smallest.is_some_and(|g| (g - 0.01374).abs() < 0.0001),
            "{compared}"
        );
        // b) four starts, the long measure a step faster on its faster median.
        let b = [
            read(8_041.0, 10_500.0),
            read(8_041.0, 10_500.0),
            read(8_041.0, 10_500.0),
            read(8_041.0, 10_541.0),
        ];
        assert!(!verdict(&b, read(8_000.0, 10_500.0)).starts_with("apart"));
        // c) identical starts, the long measure two steps slower on both medians.
        let c = [read(8_041.0, 10_500.0); 5];
        assert!(!verdict(&c, read(8_125.0, 10_583.0)).starts_with("apart"));
        // A real gap, past both bounds: apart.
        assert!(verdict(&c, read(8_041.0, 11_500.0)).starts_with("apart"));
        // Starts that move more than the clock: the rule's bound, in the noise.
        let moving = [
            read(7_800.0, 10_200.0),
            read(8_041.0, 10_500.0),
            read(8_300.0, 11_000.0),
            read(8_041.0, 10_700.0),
        ];
        assert!(verdict(&moving, read(8_041.0, 10_600.0)).starts_with("in the noise"));
        // Without a step of the clock, an equality is never below its resolution: in the noise.
        let without_a_tick = compare_long(&c, Some(read(8_041.0, 10_500.0)), None);
        assert!(
            without_a_tick["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("in the noise: fallback rule (DEC-103)")),
            "{without_a_tick}"
        );
        assert_eq!(without_a_tick["clock_bound"], 0.0);
        // The long measure unmeasured: not compared.
        assert_eq!(
            compare_long(&c, None, Some(41.67))["verdict"],
            "not compared: the long measure gave no ratio"
        );
    }

    #[test]
    fn the_starts_need_a_majority_and_say_every_reason() {
        // Five starts, two measured: no ratio, each distinct reason once, then why.
        let answers = [
            built(Some((8_000.0, 10_500.0)), false, ""),
            built(None, false, "not parted"),
            built(Some((8_041.0, 10_500.0)), false, ""),
            built(None, false, "not parted"),
            built(None, false, "not covered"),
        ];
        let (read, measured) = measure_starts(ask(), starts(5), &replay(&answers));
        assert_eq!(read.ratio, None);
        assert_eq!(measured.len(), 2);
        assert_eq!(
            read.described["why"],
            json!([
                "not parted",
                "not covered",
                "only 2 of the 5 starts measured a ratio, not a majority: the ratio is not measured"
            ])
        );
        assert_eq!(
            read.described["measured_as"],
            "not measured: only 2 of 5 starts measured a ratio at PROBE_LEVEL_CALIBRATION_MS"
        );
        // Three of five: a majority, the median of the three, said to be of three of five.
        let answers = [
            built(Some((8_000.0, 10_400.0)), false, ""),
            built(Some((8_000.0, 10_480.0)), false, ""),
            built(None, false, "not parted"),
            built(Some((8_000.0, 10_440.0)), false, ""),
            built(None, false, "not parted"),
        ];
        let (read, _) = measure_starts(ask(), starts(5), &replay(&answers));
        assert!(read.ratio.is_some_and(|r| (r - 1.305).abs() < 1e-12));
        assert!(read.described.get("why").is_none());
        assert!(
            read.described["measured_as"]
                .as_str()
                .is_some_and(|m| m.starts_with("the median of the 3 of the 5 starts that measured"))
        );
        // A refusal before any thread ran stops the starts at the first, and says so.
        let answers = [built(None, true, "past the room")];
        let (read, measured) = measure_starts(ask(), starts(5), &replay(&answers));
        assert!(measured.is_empty());
        assert_eq!(read.described["starts_played"], 1);
        assert_eq!(
            read.described["why"],
            json!([
                "past the room",
                "the starts stopped at the first: refused before any thread ran"
            ])
        );
    }

    #[test]
    fn the_long_measure_comes_after_two_starts_measured_and_keeps_a_short_room() {
        use std::cell::RefCell;
        let asks = RefCell::new(Vec::new());
        let fake = |ask: LevelAsk| {
            asks.borrow_mut()
                .push((ask.duration, ask.keep_one_in.get()));
            built(Some((8_041.0, 10_500.0)), false, "")
        };
        // One start measured: the long measure is not played, and that is said.
        let (compared, _) = play_long(ask(), starts(5), &[read(8_041.0, 10_500.0)], &fake);
        assert!(asks.borrow().is_empty());
        assert_eq!(
            compared["verdict"],
            "not compared: 1 start(s) measured; the long measure is not played"
        );
        // Two: one long measure of 10 s keeping one loop in 500.
        let measured = [read(8_041.0, 10_500.0); 2];
        let (compared, _) = play_long(ask(), starts(5), &measured, &fake);
        assert_eq!(asks.borrow().as_slice(), [(Duration::from_secs(10), 500)]);
        assert!(compared["long_measure"].is_object());
    }

    #[test]
    fn the_comparison_runs_around_the_phases_and_says_its_source() {
        use std::sync::Mutex;
        // Phases of ten probes 5 ms apart: they last at least 50 ms.
        let s = Settings {
            interval: Duration::from_millis(5),
            ..settings()
        };
        let asked = Mutex::new(Vec::new());
        let fake = |ask: LevelAsk| {
            if let Ok(mut asked) = asked.lock() {
                asked.push((ask.duration, Instant::now()));
            }
            built(Some((8_000.0, 10_400.0)), false, "")
        };
        let played = play_with(
            &s,
            None,
            None,
            &[Phase::AsIs],
            Some(starts(3)),
            || Levels::WithoutCapacity,
            fake,
        );
        let asked = asked.lock().map(|a| a.clone()).unwrap_or_default();
        let durations: Vec<Duration> = asked.iter().map(|(d, _)| *d).collect();
        assert_eq!(
            durations,
            [
                Duration::from_millis(2),
                Duration::from_millis(2),
                Duration::from_millis(2),
                Duration::from_secs(10),
            ]
        );
        // The long measure after the phases: at least their ten intervals after the last start.
        let between = asked[3].1.duration_since(asked[2].1);
        assert!(between >= Duration::from_millis(50), "{between:?}");
        assert_eq!(played["phases"][0]["probes"], 10);
        assert_eq!(played["threshold"]["levels_ratio"], 1.3);
        let source = "the median of the 3 of the 3 starts that measured a ratio at PROBE_LEVEL_CALIBRATION_MS, in this play, by the saturated method with the probe's loop";
        assert_eq!(played["threshold"]["levels_ratio_source"], source);
        assert!(
            played["threshold"]["branch"]
                .as_str()
                .is_some_and(|b| b.ends_with(source))
        );
        assert!(played["threshold"]["comparison"]["verdict"].is_string());
        // One level of cores: the comparison is not played, and that is said.
        let played = play_with(
            &s,
            None,
            None,
            &[Phase::AsIs],
            Some(starts(3)),
            || Levels::One,
            |_| no_measure(),
        );
        assert_eq!(
            played["threshold"]["comparison"]["verdict"],
            "comparison not played: one level of cores, ratio 1"
        );
    }

    #[test]
    fn a_participant_without_a_duration_is_not_covered() {
        // Two levels well apart, read by two participants, and a third that kept no duration:
        // the groups part, but the participants do not cover every processor, so no ratio,
        // and the reason is said.
        let level = |ns: f64| -> Vec<f64> { (0..100).map(|i| ns + f64::from(i % 3)).collect() };
        let mut by_participant = [level(100.0), level(140.0), Vec::new()];
        let (ratio, described) = read_participants(&mut by_participant, 0, RULE, Some(41.67));
        assert_eq!(ratio, None, "{described}");
        assert_eq!(described["participants_without_a_probe"], 1);
        assert_eq!(described["gap"], "parted beyond the noise");
        let why = &described["why"];
        assert_eq!(why.as_array().map(Vec::len), Some(1), "{described}");
        assert!(why[0].as_str().is_some_and(|w| w.contains("do not cover")));
        // Every participant back with durations: the ratio, and no reason.
        let mut by_participant = [level(100.0), level(140.0)];
        let (ratio, described) = read_participants(&mut by_participant, 0, RULE, Some(41.67));
        assert!(ratio.is_some(), "{described}");
        assert!(described.get("why").is_none());
        // A participant lost, and two groups that do not part: both reasons kept.
        let mut by_participant = [level(100.0), level(100.0)];
        let (ratio, described) = read_participants(&mut by_participant, 1, RULE, Some(41.67));
        assert_eq!(ratio, None);
        assert_eq!(
            described["why"].as_array().map(Vec::len),
            Some(2),
            "{described}"
        );
    }

    #[test]
    fn the_unbridled_reference_is_given_by_an_unbridled_play_only() {
        let played = json!({
            "iterations": 4096,
            "phases": [{ "best_ns_at_the_end": 4167.0 }],
            "threshold": { "levels_ratio": 1.0, "branch": "one level of cores (gdt-cpus: not hybrid): ratio 1" },
        });
        let reference = unbridled_reference(&played, false, true);
        assert!(reference.as_ref().is_some_and(|r| {
            r["levels_ratio"] == 1.0
                && r["levels_ratio_read_as"]
                    .as_str()
                    .is_some_and(|b| b.starts_with("one level"))
        }));
        // Taken bridled (a launch already bridled), or against a reference given: none.
        assert!(unbridled_reference(&played, false, false).is_none());
        assert!(unbridled_reference(&played, true, true).is_none());
        // Blocked, no phase: none.
        assert!(unbridled_reference(&json!({ "blocked": "a test" }), false, true).is_none());
    }

    #[test]
    fn probe_blocked_when_level_ratio_unmeasured() {
        // One group only, its spread wider than its cut: not parted, no ratio, and why.
        let mut durations = vec![100.0, 101.0, 99.0, 100.0, 102.0, 98.0, 100.0, 101.0];
        let (ratio, described) = read_level_ratio(&mut durations, Some(41.67));
        assert_eq!(ratio, None, "{described}");
        assert!(described.get("why").is_some());
        // Under one step of the clock apart, neither range moving: the clock's case, no ratio.
        let mut durations = vec![41.0, 41.0, 83.0, 83.0];
        assert_eq!(read_level_ratio(&mut durations, Some(41.67)).0, None);
        // No two groups at all.
        assert_eq!(read_level_ratio(&mut [], None).0, None);
        assert_eq!(read_level_ratio(&mut [100.0], None).0, None);
        // Played without a ratio given, on several levels, the measure finding none: blocked,
        // saying the design's reason, no phase, the measure's figures published.
        let unmeasured = |_: LevelAsk| LevelMeasure {
            ratio: None,
            described: json!({ "why": "a test" }),
            pose_failures: 0,
        };
        let s = settings();
        let played = play_with(
            &s,
            None,
            None,
            &[Phase::AsIs],
            None,
            || Levels::WithoutCapacity,
            unmeasured,
        );
        assert_eq!(played["blocked_reason"], LEVEL_RATIO_UNMEASURED, "{played}");
        assert!(played.get("phases").is_none());
        assert_eq!(played["threshold"]["unmeasured"], LEVEL_RATIO_UNMEASURED);
        assert_eq!(played["threshold"]["level_ratio_measure"]["why"], "a test");
        // A ratio given unblocks it: neither the levels read nor a measure made.
        let ratio = given_ratio(1.4);
        let played = play_with(
            &s,
            Some(&ratio),
            None,
            &[Phase::AsIs],
            None,
            no_levels,
            |_| no_measure(),
        );
        assert!(played.get("blocked").is_none(), "{played}");
        assert_eq!(played["threshold"]["levels_ratio"], 1.4);
        assert_eq!(played["threshold"]["levels_ratio_source"], "a test");
        assert_eq!(played["phases"][0]["probes"], 10);
    }

    #[test]
    fn the_threshold_is_strictly_above_the_ratio_and_bounded() {
        let s = settings();
        // The ratio times one plus the margin: 1.4 × 1.25, 4 × 1.25.
        assert_eq!(threshold(&s, 1.4, json!({})).0, 1.75);
        assert_eq!(threshold(&s, 4.0, json!({})).0, 5.0);
        // One level: ratio 1, neither given nor measured, the branch published.
        let LevelMeasure {
            ratio,
            described: read,
            ..
        } = level_ratio(None, || Levels::One, no_measure);
        assert_eq!(ratio, Some(1.0));
        assert!(
            read["branch"]
                .as_str()
                .is_some_and(|b| b.starts_with("one level"))
        );
        let (factor, described) = threshold(&s, 1.0, read);
        assert_eq!(factor, 1.25);
        assert_eq!(described["levels_ratio"], 1.0);
        assert!(described["branch"].is_string());
        // A ratio given wins over the levels and the measure, its source published.
        let ratio = given_ratio(2.0);
        let LevelMeasure {
            ratio: given,
            described: read,
            ..
        } = level_ratio(Some(&ratio), no_levels, no_measure);
        assert_eq!(given, Some(2.0));
        assert_eq!(read["levels_ratio_source"], "a test");
        // A derived factor above the most is brought back to it, and the result says so.
        let (factor, described) = threshold(&s, 500.0, json!({}));
        assert_eq!(factor, MOST_SLOWDOWN_FACTOR);
        assert_eq!(described["brought_back_to_the_most"]["derived"], 625.0);
        assert_ne!(Levels::read(), Levels::Unread);
    }

    #[test]
    fn the_probe_is_played_in_one_go_and_blocked_past_its_most() {
        let s = settings();
        let ratio = given_ratio(4.0);
        let played = play(&s, Some(&ratio), None, &[Phase::AsIs, Phase::Loaded(1)]);
        let resolution = played["clock_resolution_ns"].as_f64().unwrap_or(f64::NAN);
        let last = played["calibration"]
            .as_array()
            .and_then(|c| c.last())
            .and_then(|c| c["median_ns"].as_f64());
        assert!(last.is_some_and(|m| m >= 100.0 * resolution), "{played}");
        assert_eq!(played["threshold"]["factor"], 5.0);
        // Ten probes a phase, the first run in a row ending at the third of the play.
        assert_eq!(played["phases"][0]["probes_that_can_flag"], 8);
        assert_eq!(played["phases"][1]["probes_that_can_flag"], 10);
        assert_eq!(played["pose_failures"], 0);
        // A most under what the clock needs: blocked, no probe, no ratio read.
        let blocked = Settings {
            iterations: 1,
            most_iterations: 1,
            ..s
        };
        let played = play_with(
            &blocked,
            None,
            None,
            &[Phase::AsIs],
            None,
            no_levels,
            |_| no_measure(),
        );
        assert!(played.get("blocked").is_some() && played.get("phases").is_none());
        assert!(played.get("blocked_reason").is_none());
        // A reference given: no calibration, its length kept.
        let given = Given {
            iterations: 4096,
            best_ns: 1.0,
            source: "a test".into(),
        };
        let played = play(&s, Some(&ratio), Some(&given), &[Phase::AsIs]);
        assert_eq!(played["iterations"], 4096);
        // Every probe lasts more than five times a nanosecond: all above, all flagging after
        // three.
        assert_eq!(played["phases"][0]["rate_per_probe"], 1.0);
        assert_eq!(played["phases"][0]["flag_rate"], 1.0);
        // The first flag ends the first run of three: the probe 2 of the phase; in a second
        // phase, its first probe already ends one.
        assert_eq!(played["phases"][0]["first_flag_at_probe"], 2);
        let played = play(&s, Some(&ratio), Some(&given), &[Phase::AsIs, Phase::AsIs]);
        assert_eq!(played["phases"][1]["first_flag_at_probe"], 0);
    }
}
