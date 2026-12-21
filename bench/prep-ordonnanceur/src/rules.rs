//! The demand's rules (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`), as DEC-130 rewrote
//! them (2026-11-18), applied to what was measured: one verdict per question of the design (Q-S1
//! to Q-S10), with the figures it reads. Between two measured options, no relative threshold: the
//! one that wins beyond the noise of DEC-103 is taken, whatever the gain, the fallback in the
//! noise. The absolute budgets, and the series the rules read, are the demand's, not settings of
//! the bench: changing one changes the question, not the measure. A rule whose figures are missing says
//! "not measured". A centile that the number of its samples does not let one read is
//! "indicative": no rule reads it.

use crate::fields::{self, AFTER_A_SHORT_SLEEP, BACK_TO_BACK, INTERACTIVE, SEQUENTIAL, UTILITY};
use crate::mixes::{FRAME_ALONE, MIX_BACKGROUND, MIX_UTILITY};
use crate::params::{
    CHASE_LEV, FIXED_CAPACITY, FRAME_RATE_SETTING, LOADS, PAIRS, Params, SERVICE_SERIES,
};
use bench_runner::{
    BELOW_THE_CLOCK, Gap, IN_THE_NOISE, MEDIAN, ONE_STEP_FACTOR, P90, P99, P999, Stop, noise_gap,
    noise_gap_of_means, noise_iqrs, noise_rule_text_with_the_clock, noise_threshold, quantile,
    written_p50_iqr,
};
use serde_json::{Map, Value, json};

/// The speed probe of A5start read against its own reference, launched bridled.
pub(crate) const SPEED_PROBE_LAUNCHED_BRIDLED: &str = "speed_probe_launched_bridled";

/// The speed probe of A5start read against the unbridled reference, as the result writes it.
pub(crate) const SPEED_PROBE_AGAINST_UNBRIDLED: &str =
    "speed_probe_against_the_unbridled_reference";

/// The mean allocations of a frame.
const ALLOCATIONS_PER_FRAME_MEAN: &str = "allocations_per_frame_mean";

/// The worst 99.9th percentile of a push and a pop, in ns.
const WORST_P999: &str = "worst_p999_ns_of_push_and_pop";

/// The share of the wakes within the gap of B1 and under the duration.
const SHARE_WITHIN_THE_GAP: &str = "share_within_the_gap_of_b1_and_under_the_duration";

/// The case of the rule of DEC-130 that reads the step of the clock.
const DEC_130_WITH_THE_CLOCK: &str = "dec_130_with_the_clock_case";

/// Whether a candidate allocates in its steady state.
const ALLOCATES_IN_STEADY_STATE: &str = "allocates_in_steady_state";

/// The starts whose pose of a class failed, as a result writes them.
const FAILED_POSES: &str = "starts_with_a_failed_pose";

/// The noise rule as the result writes it: that of `bench_runner`, one definition under two
/// names, in its words.
pub fn noise_rule() -> String {
    format!(
        "{} (a speed over a slice reads one step as speed × step ÷ slice); where a part publishes no step, the clock's case is left out; the same rule under its second name, noise_gap_of_means, between means: no clock case; Q-S2 publishes two readings, its verdict to the letter of DEC-103, leaving the clock's case aside, the one with it beside (…_with_the_clock_case); the design then applies the question's fallback",
        noise_rule_text_with_the_clock()
    )
}

/// The demand's absolute budgets, which DEC-130 leaves unchanged.
const BACKGROUND_PROGRESS_PER_SECOND: f64 = 1.0;
const UTILITY_EFFICIENCY_SHARE: f64 = 0.90;
const WAKE_CALL_P99_NS: f64 = 5_000.0;
const SERVICE_WAKE_P50_NS: f64 = 1_000_000.0;
const CALIBRATION_GAP: f64 = 0.30;
const CALIBRATION_SHARE: f64 = 0.90;
const CALIBRATION_MS: f64 = 20.0;
const QUEUE_P999_NS: f64 = 20_000.0;
const REREAD_P99_US: f64 = 50.0;
const WEIGHT_COLD_SECONDS: f64 = 3.0;
/// What decides, as the demand writes it since DEC-130: the reading by DEC-130 (`verdict`, the
/// same as `dec_130`), the absolute budgets unchanged.
const DECIDED_BY: &str = "the demand as DEC-130 rewrote it (docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md, 2026-11-18): its reading by DEC-130 decides (verdict, dec_130), whatever the gain beyond the noise; the absolute budgets are unchanged";
/// What decides Q-S10: no rule of the demand; the probe's rates are published for the architect.
const DECIDED_BY_PROBE: &str = "no rule of the demand decides Q-S10 (docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md, 2026-11-18): the probe's rates are published, the architect of ordonnanceur.md reads them; dec_130 is not read here";
/// What decides Q-S5 in the second pass: the comparison waits for `bench/ordonnanceur`; the
/// reading by DEC-130 of C4 is published for information.
const DECIDED_BY_STEALING: &str = "the comparison of the local queues waits for bench/ordonnanceur (ordonnanceur.md §12), which decides it; here c4_compared.dec_130, the reading by DEC-130 of C4, is published for information and decides nothing";
/// What decides Q-S5, its queues: the rule of the allocations; the reading by DEC-130 there gives
/// the figures `bench/ordonnanceur` compares the engine's fixed queue to.
const DECIDED_BY_QUEUES: &str = "the rule of the allocations of the demand (docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md, 2026-11-18) decides the verdict: C1 allocating where it must grow and C2 for every producer count, the design keeps its own queues; the reading by DEC-130 (dec_130_rule) decides nothing here, it gives the figures (thresholds_for_bench_ordonnanceur) bench/ordonnanceur compares the engine's fixed queue to; the bounded queue (c3) has its own verdict, decided by an absolute budget, which its decided_by says";
/// What decides Q-S2, in part A and in Aservice: the reading by DEC-130 to the letter of DEC-103
/// (`verdict`, `dec_130`); the one with the clock's case (`…_with_the_clock_case`), published
/// beside, depends on question 7 of the design.
const DECIDED_BY_SERVICE: &str = "the demand as DEC-130 rewrote it (docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md, 2026-11-18): its reading by DEC-130, to the letter of DEC-103, decides (verdict, dec_130); the reading with the clock's case of the common noise rule (dec_130_with_the_clock_case) is published beside and depends on ordonnanceur.md question 7";
/// The clock's case of the common noise rule (`bench_runner`), in words, its factor read there.
fn clock_case() -> String {
    format!("a gap under {ONE_STEP_FACTOR} steps, both ranges zero, is {BELOW_THE_CLOCK}")
}
fn dec_130_frame_rule() -> String {
    format!(
        "DEC-130: no threshold between two measured options; the round robin meets the condition if its performance share is at least the interactive one and its p10 speed per thread is better beyond the noise, by the common noise rule (DEC-103, bench_runner), the clock's case included ({}), whatever the gain; otherwise, and in the noise, the interactive class stays; even then the system's class stays the default (DEC-108)",
        clock_case()
    )
}
fn dec_130_service_rule() -> String {
    format!(
        "DEC-130: no threshold between two measured options; utility if, in the mix, the frame threads do not slow beyond the noise (DEC-103) beside the utility service threads, whatever the gap (in the noise, or faster: utility); slower beyond the noise, background, if background threads progress (at least {BACKGROUND_PROGRESS_PER_SECOND} slice a second, an absolute budget); otherwise the fallback, utility; two readings of the same medians: dec_130, DEC-103 to the letter, the verdict, and dec_130_with_the_clock_case, by the common noise rule with the clock's case of bench_runner ({}: the fallback, utility, the economy of the design), published beside, which ordonnanceur.md question 7 decides",
        clock_case()
    )
}
/// The rule of Q-S4, the DEC-130 reading.
fn dec_130_wake_rule() -> String {
    format!(
        "DEC-130: no threshold between two measured options; chain if the time for {CHAIN_SLEEPERS} workers to run is not longer than with a burst beyond the noise (DEC-103), whatever the gap; otherwise the burst, up to the number of tasks pushed; in the noise, the fallback, the chain"
    )
}
/// The rule of Q-S5 for the engine's fixed queue, the DEC-130 reading.
fn dec_130_queue_rule() -> String {
    format!(
        "DEC-130: no threshold between two measured options; the engine's fixed queue is kept if it is not slower than C1 beyond the noise (DEC-103: its median above C1's by no more than {iqrs} times the larger interquartile range of the two series), per item and per steal, each read per full packet of frames less the clock, without a margin; published here: C1's medians less the clock (not a bar with the noise in it: the engine's queue's own spread comes from the announced bench), that of the push plus the pop being the median of the sums per packet, and C1's interquartile ranges, that of the push plus the pop from the same sums",
        iqrs = noise_iqrs()
    )
}

/// The fraction of the frame period the rotation cap moves to when under a wake (1/128).
const FALLBACK_SPIN_DENOMINATOR: u64 = 128;
/// The intervals of the reread of the topology.
const REREAD_INTERVAL_MS: u64 = 2_000;
const SLOW_REREAD_INTERVAL_MS: u64 = 10_000;
/// A centile is read by a rule only when at least this many samples lie beyond it: the demand
/// calls indicative the p99 of 100 wakes and the p99.9 of fewer than 10 000.
const SAMPLES_BEYOND_A_CENTILE: f64 = 10.0;

/// The series the rules read (the settings of a measure must hold them: `params.rs`).
/// Part A, and the efficiency of part D, at 8 threads; the orientation of the service at 4.
pub const AT_THREADS: u64 = 8;
pub const ORIENTATION_THREADS: u64 = 4;
const ROUND_ROBIN: &str = fields::ROUND_ROBIN_47;
/// The modes of part A the rules read.
pub const MODES_READ: [&str; 3] = [INTERACTIVE, ROUND_ROBIN, UTILITY];
/// The mix "engine" the rules of the service class and of A5 read: 8 frame threads, 4 service
/// threads.
pub const MIX_FRAME_THREADS: u64 = 8;
pub const MIX_SERVICE_THREADS: u64 = 4;
/// B1, the primitive the rules of part B read.
pub const B1: &str = fields::STD_PARK;
/// The sleeps whose p99 on the waker's side the primitive rule reads, for each pair (a case
/// at another sleep, 200 ms, is published apart, indicative).
pub const PRIMITIVE_SLEEPS_US: [u64; 3] = [50, 1_000, 16_000];
/// The sleep the rotation cap (Q-S3) is read at: 1 ms, which the demand does not move with B4.
pub const ROTATION_CAP_SLEEP_US: u64 = 1_000;
/// The sleep of B1 frame to frame whose median B4 is compared with, and the one published
/// beside.
pub const CALIBRATION_SLEEP_US: u64 = 50;
pub const CALIBRATION_SIDE_SLEEP_US: u64 = 1_000;
/// The round trips of B4: the design's, then its fallback.
pub const CALIBRATION_ROUND_TRIPS: [u64; 2] = [200, 400];
/// The sleepers of a burst the wake policy reads.
pub const CHAIN_SLEEPERS: u64 = 7;
/// The sizes of C1 the rule reads, where the queue must grow; the others are published without
/// a verdict.
pub const C1_RULE_SIZES: [u64; 2] = [200, 1_000];
/// The producers of C3 the rule reads.
pub const C3_PRODUCERS: u64 = 12;

/// The rule of the two methods of B4, the DEC-130 reading.
fn dec_130_calibration_rule() -> String {
    format!(
        "DEC-130 (ordonnanceur.md §3.25 point 5): no threshold between the two methods; the one nearer B1's median (frame to frame, asleep {CALIBRATION_SLEEP_US} µs) wins if the two are apart beyond the noise (DEC-103: {iqrs} times the larger interquartile range of their calm values), whatever the lead; in the noise, the back-to-back method stays (the fallback); the {CALIBRATION_MS} ms of a calibration stays an absolute budget: a method that does not last under it in {} of the calm starts is out",
        percent(CALIBRATION_SHARE),
        iqrs = noise_iqrs()
    )
}
/// The reading of the service series of Aservice by DEC-130.
fn dec_130_service_series_rule() -> String {
    format!(
        "DEC-130 (ordonnanceur.md §3.25 point 1): no threshold between the three series; on each criterion, the frame speed (the median of the frame threads' medians while an image computes) and the progress of the service (the median of the service threads' iterations per second over the whole measure), a series wins if it beats each of the two others beyond the noise (DEC-103), whatever the gap; the series that wins on both is taken, and the series that wins on one if, on the other, there is no winner and no series beats it beyond the noise (otherwise published, not decided); in the noise on both, economy (the fallback), unless another series beats it beyond the noise on one criterion (then published, not decided); each winning on a different criterion: published, not decided; the frame speeds, medians over slices, read to the letter (dec_130, winner_on_the_frame_speed) and by the common noise rule with the clock's case of bench_runner (dec_130_with_the_clock_case, winner_on_the_frame_speed_with_the_clock_case: {}); the progress of the service, a mean speed over the measure, read as a mean, without the clock's case; while ordonnanceur.md question 7 is open, the verdict follows the reading to the letter, the other published beside",
        clock_case()
    )
}
const DEC_130_PROBE_RULE: &str = "the speed probe of ordonnanceur.md §3.25 point 3, played as written: an integer loop calibrated to at least resolution_multiple times the clock's resolution (blocked past a declared most), its reference the best duration seen, a threshold strictly above the ratio of the levels of cores (measured by the saturated method with the probe's own loop, or taken with the reference from the play that measured it, or 1 on one level; never assumed: unmeasured, the probe is blocked, level_ratio_unmeasured), confirmations probes in a row, each on a warm core; its rates are false alarm rates where nothing bridles the process (unloaded, loaded, the low power mode on) and detection rates where a bridle comes after its reference (-c utility, -b, the reference taken unbridled); launched already bridled, it is a limit of the design, never a rate; a budget is not the bench's to set: the rates are published, the architect reads them";

/// The second pass of the demand (« Seconde passe (2026-11-18) »).
/// The blocks per participant of C4 the rules read (the demand's B).
pub const C4_RULE_BLOCKS: [u64; 2] = [64, 1_024];
/// The candidates of D2nd the rules read: the witness and the four libraries.
pub const SECOND_PASS_BAR_CANDIDATES: [&str; 5] = [
    SEQUENTIAL,
    fields::RAYON_CORE,
    fields::CHILI,
    fields::FORTE,
    fields::BEVY_TASKS,
];
/// The thread count D2nd reads its efficiency and its ramp at: the cores of the fastest level,
/// as the machine says it (DEC-148), where the first pass read 8.
pub const SECOND_PASS_EFFICIENCY_THREADS: &str = fields::FAST;
/// The libraries of each pass, their scope forms with them.
const FIRST_PASS_LIBRARIES: [&str; 3] =
    [fields::RAYON_CORE, fields::RAYON_CORE_SCOPE, fields::CHILI];
const SECOND_PASS_LIBRARIES: [&str; 3] = [fields::FORTE, fields::FORTE_SCOPE, fields::BEVY_TASKS];
/// What was searched for a block-based work-stealing queue published in Rust, and found.
const BLOCK_QUEUE_SEARCH: &str = "2026-11-18: crates.io searched (its search and its interface of programs) for « bwos », « bwosqueue », « bwos queue », « block-based », « block steal », « blocked work-stealing », « work stealing queue », « work-stealing »: no block-based work-stealing queue published; bbq-rs 0.1.1 is a block-based bounded queue (BBQ, for exchanging data), not a work-stealing deque; the stealing queues found (st3, its forks, work-steal-queue, parkring, takeaway) are not block-based";
/// The rule of the bar of the second pass, the DEC-130 reading.
fn dec_130_bar_rule() -> String {
    format!(
        "DEC-130: no threshold between two measured options; for each load and thread count, the best frame p50 of the libraries of the second pass (forte, bevy_tasks) raises the bar if it is under the best of the first pass (rayon-core, chili) beyond the noise (DEC-103: {iqrs} times the larger interquartile range of the two series), whatever the gap; in the noise, the bar stays; the p99 has no spread, it is published beside, read by no rule",
        iqrs = noise_iqrs()
    )
}
const DEC_130_STEALING_RULE: &str = "DEC-130: no threshold between two measured options; on C4, the form whose frame p50 is under the other's beyond the noise (DEC-103) is faster, whatever the gap; in the noise, neither";

/// What two series compared publish, which says how the noise rule of `bench_runner` (DEC-103,
/// one definition under two names) reads them.
#[derive(Clone, Copy)]
enum Figures {
    /// Medians of durations, read in whole steps of the clock that timed them: `noise_gap`, the
    /// case « below the clock's resolution » left out, no part that times them publishing its
    /// step.
    Durations,
    /// Medians of speeds over slices of `slice_ns` timed by a clock of step `step_ns`: a step of
    /// a slice's duration moves a speed by speed × step ÷ slice, the tick `noise_gap` reads (the
    /// slices last at least the asked duration: the tick read is at most one step). `None`: the
    /// step or the slice not published, the case left out (DEC-103 to the letter).
    Speeds(Option<(f64, f64)>),
    /// Means, read between the steps of the clock: `noise_gap_of_means`, no clock case.
    Means,
}

impl Figures {
    /// The tick of the clock the rule reads between `a` and `b`, in their unit, when it has one.
    fn tick(self, a: f64, b: f64) -> Option<f64> {
        match self {
            Figures::Speeds(clock) => clock.map(|(step, slice)| (a + b) / 2.0 * step / slice),
            Figures::Durations | Figures::Means => None,
        }
    }

    /// The rule between `a` and `b`, each its value and its interquartile range.
    fn gap(self, a: (f64, f64), b: (f64, f64)) -> Gap {
        self.gap_at(a, b, self.tick(a.0, b.0))
    }

    /// [`Figures::gap`], the tick already read ([`Figures::tick`]).
    fn gap_at(self, a: (f64, f64), b: (f64, f64), tick: Option<f64>) -> Gap {
        match self {
            Figures::Means => noise_gap_of_means(a, b),
            _ => noise_gap(a, b, tick),
        }
    }
}

/// The step of the clock and the asked duration of a slice of a part A or Aservice result (`clock_step`,
/// `slice_us`), when it publishes both: what turns its speeds into steps of the clock.
fn speeds_clock(result: &Value) -> Option<(f64, f64)> {
    Some((
        result[fields::CLOCK_STEP][fields::STEP_NS].as_f64()?,
        result[fields::SLICE_US].as_f64()? * 1e3,
    ))
}

/// Whether the rule tells the two apart: one of them lower beyond the noise.
fn told(gap: Gap) -> bool {
    matches!(gap, Gap::FirstLower | Gap::SecondLower)
}

/// The noise rule (DEC-103, `bench_runner`) read on two series, `a` and `b`, each given by its
/// value and its interquartile range, named by `names`, read as `figures` says: what it reads,
/// and the block a rule publishes (`iqrs`: the two ranges by name; the bar; the gap; the tick of
/// the clock it read, if any; the reading in words).
fn noise_read(
    a: (f64, f64),
    b: (f64, f64),
    names: [&str; 2],
    iqrs: &str,
    figures: Figures,
) -> (Gap, Value) {
    let tick = figures.tick(a.0, b.0);
    let gap = figures.gap_at(a, b, tick);
    let apart = (a.0 - b.0).abs();
    let block = json!({
        iqrs: { names[0]: a.1, names[1]: b.1 },
        "noise_threshold": noise_threshold(a.1, b.1),
        fields::GAP: apart,
        "clock_tick": tick,
        "gap_in_clock_ticks": tick.map(|t| apart / t),
        "read": gap.words("the first lower beyond the noise", "the second lower beyond the noise"),
        fields::ORDER: names,
    });
    (gap, block)
}

/// Whether the `q` quantile of `summary` can be read at its count: at least
/// [`SAMPLES_BEYOND_A_CENTILE`] samples beyond it.
fn readable(summary: &Value, q: f64) -> bool {
    summary[fields::COUNT]
        .as_f64()
        .is_some_and(|n| n >= SAMPLES_BEYOND_A_CENTILE / (1.0 - q))
}

/// `share` as a percentage, for the texts.
fn percent(share: f64) -> String {
    format!("{:.0} %", share * 100.0)
}

fn not_measured(why: &str) -> Value {
    json!({ fields::VERDICT: bench_runner::NOT_MEASURED, fields::WHY: why })
}

/// Whether every thread of `series` posed the class it asked: its count of failed poses
/// (`pose_failures`, an error of `gdt-cpus` or a grant short of the class asked) is zero. A series
/// without the count counts as one where a pose failed.
fn posed(series: &Value) -> bool {
    series[fields::POSE_FAILURES].as_u64() == Some(0)
}

/// Why a rule that reads `which`, where a class was not posed as asked, says "not measured".
fn not_posed_because(which: &str) -> String {
    format!(
        "a class was not posed as asked in {which} (pose_failures): the series is not the one it says"
    )
}

/// The verdict of a rule that reads `which`, where a class was not posed as asked.
fn not_posed(which: &str) -> Value {
    not_measured(&not_posed_because(which))
}

/// The same, as the text of a verdict that is a sentence: "not measured: " and why.
fn not_posed_said(which: &str) -> String {
    format!("not measured: {}", not_posed_because(which))
}

/// Whether the reference threads of part A's operative calibration posed their classes: the
/// slices of A and of A5 are classed by its references.
fn calibration_posed(a: &Value) -> bool {
    a[fields::CALIBRATIONS]
        .as_array()
        .and_then(|c| c.iter().find(|x| x[fields::OPERATIVE] == json!(true)))
        .is_some_and(|c| posed(&c[fields::FIGURES]))
}

/// The verdicts of every question whose part ran; a setting read as another kind than it was
/// checked as stops the run, as everywhere else.
pub fn decide(parts: &Value, p: &Params) -> Result<Value, Stop> {
    let a = &parts["A"][fields::RESULT];
    let b = &parts["B"][fields::RESULT];
    Ok(json!({
        "Q-S1_frame_class": frame_class(a),
        "Q-S2_service_class": service_class(a),
        "Q-S2_service_series": service_series(&parts["Aservice"][fields::RESULT]),
        "Q-S10_bridled_process": bridled(&parts["A5"][fields::RESULT], a),
        "Q-S10_speed_probe": speed_probe(parts),
        "Q-S3_spin_before_sleep": spin(b, p)?,
        "Q-S4_wake_policy": wake_policy(b),
        "Q-S9_calibration": calibration(&parts["B4"][fields::RESULT], b),
        "Q-S5_queues": queues(&parts["C"][fields::RESULT]),
        "Q-S5_second_pass_stealing": stealing(&parts[fields::C4][fields::RESULT], &parts[fields::C5][fields::RESULT]),
        "Q-S6_speed_bar": speed_bar(&parts["D"][fields::RESULT], Some(AT_THREADS)),
        "Q-S6_speed_bar_second_pass": speed_bar_second_pass(&parts["D2nd"][fields::RESULT]),
        "Q-S7_reread_interval": reread(&parts["E"][fields::RESULT]),
        "E2_low_power_mode": low_power(&parts["E2"][fields::RESULT]),
        "Q-S8_weight": weight(&parts["F"][fields::RESULT]),
    }))
}

/// The run of `mode` at `threads` threads in a part A result.
fn run_of<'a>(a: &'a Value, mode: &str, threads: u64) -> Option<&'a Value> {
    a[fields::RUNS]
        .as_array()?
        .iter()
        .find(|r| r[fields::MODE] == mode && r[fields::THREADS].as_u64() == Some(threads))
}

fn a_operative(a: &Value) -> Result<(), Value> {
    if a.is_null() {
        return Err(not_measured("part A did not run"));
    }
    if a[fields::METHOD_OPERATIVE] != json!(true) {
        return Err(json!({
            fields::VERDICT: "method inoperative: fallback, interactive (0) for the frame, utility for the service",
            fields::WHY: a[fields::WHY],
        }));
    }
    if !calibration_posed(a) {
        return Err(not_posed(
            "the operative calibration of part A (its reference threads)",
        ));
    }
    Ok(())
}

fn frame_class(a: &Value) -> Value {
    if let Err(v) = a_operative(a) {
        return v;
    }
    let (Some(interactive), Some(round_robin)) = (
        run_of(a, INTERACTIVE, AT_THREADS),
        run_of(a, ROUND_ROBIN, AT_THREADS),
    ) else {
        return not_measured(&format!(
            "part A has no run of {INTERACTIVE} and {ROUND_ROBIN} at {AT_THREADS} threads"
        ));
    };
    for (run, name) in [(interactive, INTERACTIVE), (round_robin, ROUND_ROBIN)] {
        if !posed(run) {
            return not_posed(&format!("the {name} run at {AT_THREADS} threads"));
        }
    }
    // The series compared: the p10 speed of each thread, one per thread (the speed under which
    // a tenth of its slices fall); the gap is between the medians of those p10s, the noise twice
    // the larger of their interquartile ranges (DEC-103), as Q-S2 reads its medians. Not the
    // slices pooled: their interquartile range is the spread of one slice of A_SLICE_US, wide
    // enough to cover a gap the medians read beyond the noise.
    // The role of the threads of each run, read once.
    let (role_i, role_r) = (
        &interactive[fields::ROLES][fields::THREAD],
        &round_robin[fields::ROLES][fields::THREAD],
    );
    fn p10s(role: &Value) -> &Value {
        &role[fields::THREAD_P10_ITERATIONS_PER_SECOND]
    }
    let figures = |role: &Value| {
        (
            role[fields::CLASSIFICATION][0][fields::PERFORMANCE_SHARE].as_f64(),
            p10s(role)[fields::P50].as_f64(),
            p10s(role)[fields::IQR].as_f64(),
        )
    };
    // The slices pooled, published beside, read by no rule.
    let pooled = |role: &Value| {
        let slices = &role[fields::POOLED_ITERATIONS_PER_SECOND];
        json!({ fields::P10: slices[fields::P10], fields::IQR: slices[fields::IQR] })
    };
    let (Some(share_i), Some(p10_i), Some(iqr_i)) = figures(role_i) else {
        return not_measured("the interactive run lacks its figures");
    };
    let (Some(share_r), Some(p10_r), Some(iqr_r)) = figures(role_r) else {
        return not_measured("the round-robin run lacks its figures");
    };
    let gain = (p10_r - p10_i) / p10_i;
    // The common noise rule, the clock's case included (the rule of the project for medians),
    // one reading: question 7 of the design bears on the reading of Q-S2 only (§13, point 7).
    let (gap, noise) = noise_read(
        (p10_i, iqr_i),
        (p10_r, iqr_r),
        [fields::INTERACTIVE, "round_robin_47"],
        "thread_p10s_iqr",
        Figures::Speeds(speeds_clock(a)),
    );
    let beyond = told(gap);
    // DEC-130: the round robin faster beyond the noise, whatever the gain.
    let faster = beyond && p10_r > p10_i;
    let meets = share_r >= share_i && faster;
    let condition = "a performance share at least the interactive one, a p10 speed per thread better beyond the noise";
    let verdict = if meets {
        format!(
            "the round robin meets the condition ({condition}); interactive (0) stays the default of tasks.frame_class (DEC-108), the round robin a setting of it, its figures published"
        )
    } else {
        format!(
            "interactive (0): the round robin does not meet the condition ({condition}); its figures are published"
        )
    };
    json!({
        fields::VERDICT: verdict,
        "dec_130": {
            "round_robin_meets_the_condition": meets,
            "round_robin_faster_beyond_the_noise": faster,
        },
        "dec_130_rule": dec_130_frame_rule(),
        "decided_by": DECIDED_BY,
        // What the noise block reads, in words: « below the clock's resolution » told apart from
        // « in the noise ».
        "read": gap.words(
            "the interactive p10s lower beyond the noise",
            "the round-robin p10s lower beyond the noise"
        ),
        fields::CLOCK_STEP: a[fields::CLOCK_STEP],
        fields::SLICE_US: a[fields::SLICE_US],
        fields::SLICE_IN_CLOCK_STEPS: a[fields::SLICE_IN_CLOCK_STEPS],
        fields::PERFORMANCE_SHARE: { fields::INTERACTIVE: share_i, "round_robin_47": share_r },
        "p10_iterations_per_second": { fields::INTERACTIVE: p10_i, "round_robin_47": p10_r },
        "p10_gain_of_round_robin": gain,
        "noise": noise,
        "thread_p10s": {
            fields::INTERACTIVE: p10s(role_i),
            "round_robin_47": p10s(role_r),
        },
        "pooled_slices_not_read": {
            fields::INTERACTIVE: pooled(role_i),
            "round_robin_47": pooled(role_r),
        },
        fields::READING: format!(
            "the p10 speed of each thread is the 10th centile of its slices; the series compared are those p10s, one per thread, in the interactive and the round-robin runs at the same thread count; the gap is between their medians, read beyond the noise by the common noise rule (DEC-103, bench_runner: {iqrs} times the larger of their interquartile ranges), the clock's case included ({}, a step of a slice turned into a speed); the slices pooled are published beside, read by no rule",
            clock_case(),
            iqrs = noise_iqrs()
        ),
        fields::RULE: format!(
            "round robin only if its performance share at {AT_THREADS} threads is at least the interactive one AND its p10 speed per thread is better beyond the noise, whatever the gain (DEC-130); even then the system's class stays the default (DEC-108)"
        ),
    })
}

fn service_class(a: &Value) -> Value {
    if let Err(v) = a_operative(a) {
        return v;
    }
    let Some(runs) = a[fields::RUNS].as_array() else {
        return not_measured("part A has no runs");
    };
    // Each mix is read against the run of its frame threads alone, beside it.
    let pair = |mix: &str| {
        let with = runs.iter().find(|r| r[fields::MODE] == mix)?;
        let alone = runs
            .iter()
            .find(|r| r[fields::MODE] == FRAME_ALONE && r[fields::BESIDE] == mix)?;
        Some((alone, with))
    };
    let Some((alone, with_utility)) = pair(MIX_UTILITY) else {
        return not_measured(&format!(
            "part A has no {MIX_UTILITY} run with its {FRAME_ALONE} run beside it"
        ));
    };
    if !posed(alone) || !posed(with_utility) {
        return not_posed(&format!(
            "the {MIX_UTILITY} run or its {FRAME_ALONE} run beside it"
        ));
    }
    // The series compared: the medians of the frame threads, one per thread (the speed of each
    // over its slices); the gap is between the medians of those medians, the noise twice the
    // larger of their interquartile ranges (DEC-103). Not the slices pooled: their median is
    // that of hundreds of thousands of slices, their interquartile range the spread of one slice
    // of A_SLICE_US, which would cover a real slowdown.
    let medians = |run: &Value| -> Value {
        run[fields::ROLES][fields::FRAME][fields::THREAD_P50_ITERATIONS_PER_SECOND].clone()
    };
    let frame = |run: &Value| written_p50_iqr(&medians(run));
    let Some((m_alone, i_alone)) = frame(alone) else {
        return not_measured(&format!("the {FRAME_ALONE} run lacks its figures"));
    };
    let Some((m_with, i_with)) = frame(with_utility) else {
        return not_measured(&format!("the {MIX_UTILITY} run lacks its figures"));
    };
    let slowdown = 1.0 - m_with / m_alone;
    // Two readings of the same medians: by the common noise rule with the clock's case of
    // `bench_runner` (under `ONE_STEP_FACTOR` steps), the step of the clock turned into a speed,
    // and DEC-103 to the letter.
    let read_as = |clock| {
        noise_read(
            (m_alone, i_alone),
            (m_with, i_with),
            ["alone", "with_utility_service"],
            "frame_thread_medians_iqr",
            Figures::Speeds(clock),
        )
    };
    // To the letter, without suffix (what the verdict reads); with the clock's case, suffixed.
    let (gap, mut noise) = read_as(None);
    let (gap_clock, noise_clock) = read_as(speeds_clock(a));
    // For information, in the block to the letter too: the step in speed and the gap in steps
    // (the rule to the letter does not read them).
    for field in ["clock_tick", "gap_in_clock_ticks"] {
        noise[field] = noise_clock[field].clone();
    }
    noise["clock_tick_read_by_the_rule"] = json!(false);
    let beyond = told(gap);
    // The slices pooled, published beside, read by no rule.
    let pooled = |run: &Value| {
        let slices = &run[fields::ROLES][fields::FRAME][fields::POOLED_ITERATIONS_PER_SECOND];
        json!({ fields::P50: slices[fields::P50], fields::IQR: slices[fields::IQR] })
    };
    let background = pair(MIX_BACKGROUND).map(|(alone_b, with_b)| {
        let progress = with_b[fields::ROLES][fields::SERVICE][fields::LEAST_SLICES_PER_SECOND].as_f64();
        // The medians alone: an interquartile range missing does not keep the slowdown unread.
        let (m_a, m_b) = (medians(alone_b)[fields::P50].as_f64(), medians(with_b)[fields::P50].as_f64());
        json!({
            fields::POSED: posed(alone_b) && posed(with_b),
            "least_slices_per_second_of_a_service_thread": progress,
            "frame_slowdown": match (m_a, m_b) { (Some(x), Some(y)) => json!(1.0 - y / x), _ => Value::Null },
            "service_threads_progress": progress.is_some_and(|v| v >= BACKGROUND_PROGRESS_PER_SECOND),
        })
    });
    // Past the utility class, what the background class gives: not read when its runs were not
    // posed, background when its threads progress, the fallback otherwise.
    let past_utility = || {
        if background
            .as_ref()
            .is_some_and(|b| b[fields::POSED] != json!(true))
        {
            not_posed_said(&format!(
                "the {MIX_BACKGROUND} run or its {FRAME_ALONE} run beside it"
            ))
        } else if background
            .as_ref()
            .is_some_and(|b| b["service_threads_progress"] == json!(true))
        {
            fields::BACKGROUND.to_owned()
        } else {
            format!(
                "neither condition holds (the {MIX_FRAME_THREADS} frame threads slow beyond the noise with {MIX_SERVICE_THREADS} utility service threads, and {MIX_SERVICE_THREADS} background service threads do not progress): the rule gives no answer; fallback, utility"
            )
        }
    };
    // DEC-130: no threshold; slower beyond the noise is enough to pass the utility class
    // (economy, the design's name for it). Read to the letter (`dec_130`); by the common rule with
    // the clock's case, published beside.
    let dec_130_of = |gap: Gap| {
        if gap == Gap::BelowTheClock {
            format!(
                "below the clock's resolution: utility (economy), the fallback, by the common noise rule with the clock's case of bench_runner (under {ONE_STEP_FACTOR} steps)"
            )
        } else if !told(gap) {
            "in the noise: utility, the fallback too".to_owned()
        } else if m_with >= m_alone {
            "utility: the frame threads are not slower beside the service threads".to_owned()
        } else {
            past_utility()
        }
    };
    let dec_130 = dec_130_of(gap);
    let dec_130_with_the_clock_case = dec_130_of(gap_clock);
    let orientation = run_of(a, UTILITY, ORIENTATION_THREADS).map(|run| {
        let share = run[fields::ROLES][fields::THREAD][fields::CLASSIFICATION][0][fields::PERFORMANCE_SHARE].as_f64();
        let efficiency = share.map(|s| 1.0 - s);
        json!({
            fields::THREADS: ORIENTATION_THREADS,
            "efficiency_share": efficiency,
            fields::VERDICT: match efficiency {
                _ if !posed(run) => not_posed_said(&format!("the {UTILITY} run at {ORIENTATION_THREADS} threads")),
                Some(e) if e >= UTILITY_EFFICIENCY_SHARE => "the utility class steers the service to the efficiency cores on this machine".to_owned(),
                Some(_) => format!("under {}: the design writes it as a risk", percent(UTILITY_EFFICIENCY_SHARE)),
                None => bench_runner::NOT_MEASURED.to_owned(),
            },
        })
    });
    json!({
        // The verdict is the reading by DEC-130 to the letter.
        fields::VERDICT: dec_130,
        "dec_130": dec_130,
        DEC_130_WITH_THE_CLOCK: dec_130_with_the_clock_case,
        "dec_130_rule": dec_130_service_rule(),
        "decided_by": DECIDED_BY_SERVICE,
        "frame_p50_iterations_per_second": { "alone": m_alone, "with_utility_service": m_with },
        "frame_slowdown_with_utility_service": slowdown,
        "in_the_noise": !beyond,
        fields::CLOCK_STEP: a[fields::CLOCK_STEP],
        fields::SLICE_US: a[fields::SLICE_US],
        fields::SLICE_IN_CLOCK_STEPS: a[fields::SLICE_IN_CLOCK_STEPS],
        "noise": noise,
        "noise_with_the_clock_case": noise_clock,
        "frame_thread_medians": {
            "alone": medians(alone),
            "with_utility_service": medians(with_utility),
        },
        "pooled_slices_not_read": {
            "alone": pooled(alone),
            "with_utility_service": pooled(with_utility),
        },
        fields::BACKGROUND: background,
        "orientation": orientation,
        fields::READING: format!(
            "the speed of each frame thread is the median of its slices; the series compared are those medians, one per frame thread, in the mix and in its frame-alone run; the gap is between their medians, the noise {iqrs} times the larger of their interquartile ranges (DEC-103); the verdict, dec_130, in_the_noise and noise read it so, to the letter; dec_130_with_the_clock_case and noise_with_the_clock_case add the clock's case of the common noise rule ({}, a step of a slice turned into a speed); the slices pooled are published beside, read by no rule",
            clock_case(),
            iqrs = noise_iqrs()
        ),
        fields::RULE: format!(
            "utility if, in the mix of {MIX_FRAME_THREADS} frame threads and {MIX_SERVICE_THREADS} service threads, the frame threads do not slow beyond the noise beside the service threads (against their run alone beside the mix), whatever the gap (DEC-130); otherwise background, if background threads progress (at least {BACKGROUND_PROGRESS_PER_SECOND} slice a second); the number of service workers is not decided here"
        ),
    })
}

/// The winner of one criterion among `series` (name, value, interquartile range), higher being
/// better, read as `figures` says: the one above each other beyond the noise (DEC-103), if any.
fn winner<'a>(series: &[(&'a str, f64, f64)], figures: Figures) -> Option<&'a str> {
    series
        .iter()
        .find(|a| {
            series
                .iter()
                .filter(|b| b.0 != a.0)
                .all(|b| beats(**a, *b, figures))
        })
        .map(|(name, _, _)| *name)
}

/// Whether the series `a` (name, value, interquartile range), higher being better, is above `b`
/// beyond the noise (DEC-103), read as `figures` says: `b` lower.
fn beats(a: (&str, f64, f64), b: (&str, f64, f64), figures: Figures) -> bool {
    figures.gap((a.1, a.2), (b.1, b.2)) == Gap::SecondLower
}

/// Whether a series of `series` (name, value, interquartile range), higher being better, is above
/// `name`'s beyond the noise (DEC-103), read as `figures` says.
fn beaten(series: &[(&str, f64, f64)], name: &str, figures: Figures) -> bool {
    let Some(&this) = series.iter().find(|(n, _, _)| *n == name) else {
        return false;
    };
    series
        .iter()
        .any(|&other| other.0 != name && beats(other, this, figures))
}

/// The fallback of the service series, the first of [`SERVICE_SERIES`].
const ECONOMY: &str = SERVICE_SERIES[0];

/// What a reading of the service series ends on.
#[derive(Clone, Copy)]
enum Outcome<'a> {
    /// No winner and no series beating economy: the fallback, economy.
    Fallback,
    /// A series taken, beyond the noise.
    Taken(&'a str),
    /// Published, not decided.
    Undecided,
}

impl<'a> Outcome<'a> {
    /// The series the reading retains: economy for the fallback; none when it does not decide.
    fn retained(self) -> Option<&'a str> {
        match self {
            Outcome::Fallback => Some(ECONOMY),
            Outcome::Taken(series) => Some(series),
            Outcome::Undecided => None,
        }
    }
}

/// Q-S2 of the calm remeasure: the three service series of Aservice (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25
/// point 1), read by DEC-130 on the frame speed and on the progress of the service.
fn service_series(s: &Value) -> Value {
    if s.is_null() {
        return not_measured("Aservice did not run");
    }
    if let Some(why) = s.get("method_inoperative") {
        return json!({ fields::VERDICT: "method inoperative: fallback, economy", fields::WHY: why });
    }
    let Some(runs) = s[fields::RUNS].as_array() else {
        return not_measured("Aservice has no runs");
    };
    let mut frame = Vec::new();
    let mut service = Vec::new();
    let mut read = Vec::new();
    let mut unposed = Vec::new();
    let of = written_p50_iqr;
    for kind in SERVICE_SERIES {
        let Some(run) = runs.iter().find(|r| r[fields::SERVICE_SERIES] == kind) else {
            return not_measured(&format!("Aservice has no series {kind}"));
        };
        if !posed(run) {
            unposed.push(kind);
        }
        let roles = &run[fields::ROLES];
        let Some((fm, fi)) = of(&roles[fields::FRAME][fields::THREAD_P50_ITERATIONS_PER_SECOND])
        else {
            return not_measured(&format!("the series {kind} lacks its frame figures"));
        };
        let Some((sm, si)) = of(&roles[fields::SERVICE][fields::THREAD_ITERATIONS_PER_SECOND])
        else {
            return not_measured(&format!("the series {kind} lacks its service figures"));
        };
        frame.push((kind, fm, fi));
        service.push((kind, sm, si));
        read.push(json!({
            fields::SERIES: kind,
            "frame_thread_medians_iterations_per_second": { fields::P50: fm, fields::IQR: fi },
            "service_thread_iterations_per_second_of_the_measure": { fields::P50: sm, fields::IQR: si },
            "service_slices_classed": roles[fields::SERVICE][fields::CLASSIFICATION],
            fields::CLASS_SWITCHES_PER_SECOND: roles[fields::SERVICE][fields::CLASS_SWITCHES_PER_SECOND],
            fields::CLASS_SWITCH_COST_NS: roles[fields::SERVICE][fields::CLASS_SWITCH_COST_NS],
        }));
    }
    if !unposed.is_empty() {
        return not_posed(&format!("the service series {}", unposed.join(", ")));
    }
    // The frame speeds are medians of speeds over slices: read by the common noise rule with the
    // clock's case of `bench_runner` (under `ONE_STEP_FACTOR` steps) and to the letter; the
    // progress of the service, over the whole measure, a mean speed: no clock case.
    let service_figures = Figures::Means;
    let on_service = winner(&service, service_figures);
    // The reading in words, the winner on the frame speed, and the series it retains.
    let read_with = |clock: Option<(f64, f64)>| {
        let frame_figures = Figures::Speeds(clock);
        // The clock's case is said only where the step was read.
        let quiet = if clock.is_some() {
            format!("{IN_THE_NOISE} (or {BELOW_THE_CLOCK})")
        } else {
            IN_THE_NOISE.to_owned()
        };
        let on_frame = winner(&frame, frame_figures);
        // The issue first, then its words.
        let outcome = match (on_frame, on_service) {
            // The fallback holds only if no series beats economy beyond the noise on either.
            (None, None)
                if beaten(&frame, ECONOMY, frame_figures)
                    || beaten(&service, ECONOMY, service_figures) =>
            {
                Outcome::Undecided
            }
            (None, None) => Outcome::Fallback,
            (Some(w), None) if beaten(&service, w, service_figures) => Outcome::Undecided,
            (None, Some(w)) if beaten(&frame, w, frame_figures) => Outcome::Undecided,
            (Some(w), None) | (None, Some(w)) => Outcome::Taken(w),
            (Some(a), Some(b)) if a == b => Outcome::Taken(a),
            (Some(_), Some(_)) => Outcome::Undecided,
        };
        let reading = match (on_frame, on_service, outcome) {
            (_, _, Outcome::Fallback) => format!("{quiet} on both criteria: fallback, {ECONOMY}"),
            (None, None, _) => format!(
                "no series wins a criterion, but another beats {ECONOMY} beyond the noise on one: published, not decided"
            ),
            (Some(w), None, Outcome::Undecided) => format!(
                "{w} wins on the frame speed, but another series progresses faster beyond the noise: published, not decided"
            ),
            (None, Some(w), Outcome::Undecided) => format!(
                "{w} wins on the progress of the service, but another series computes the frames faster beyond the noise: published, not decided"
            ),
            (Some(a), Some(b), Outcome::Undecided) => format!(
                "each wins on a different criterion: {a} on the frame speed, {b} on the progress of the service; published, not decided"
            ),
            (Some(_), Some(_), Outcome::Taken(w)) => {
                format!("{w}: it wins on both criteria beyond the noise")
            }
            (_, _, Outcome::Taken(w)) => format!(
                "{w}: it wins on one criterion beyond the noise, the other has no winner and no series beats it there beyond the noise"
            ),
        };
        (reading, on_frame, outcome.retained())
    };
    // To the letter, without suffix (what the verdict reads); with the clock's case, suffixed.
    let (dec_130, on_frame, retained) = read_with(None);
    let (dec_130_with_the_clock_case, on_frame_clock, retained_clock) = read_with(speeds_clock(s));
    // The two agree when they retain the same series (economy, taken or fallen back to, is one),
    // or neither decides, however they say it.
    let agree = retained == retained_clock;
    // While question 7 is open, the verdict follows the letter, as the written rule of A does.
    let verdict = if agree {
        format!(
            "{dec_130} (to the letter; the two readings agree, with the clock's case of bench_runner or without it)"
        )
    } else {
        format!(
            "{dec_130} (to the letter; the reading by the common noise rule with the clock's case of bench_runner, under {ONE_STEP_FACTOR} steps, is published beside, dec_130_with_the_clock_case, and which holds depends on ordonnanceur.md question 7)"
        )
    };
    json!({
        fields::VERDICT: verdict,
        "dec_130": dec_130,
        DEC_130_WITH_THE_CLOCK: dec_130_with_the_clock_case,
        "winner_on_the_frame_speed": on_frame,
        "winner_on_the_frame_speed_with_the_clock_case": on_frame_clock,
        "winner_on_the_service_progress": on_service,
        fields::SERIES: read,
        "pace": s[fields::SERVICE_SERIES],
        fields::CLOCK_STEP: s[fields::CLOCK_STEP],
        fields::SLICE_US: s[fields::SLICE_US],
        fields::SLICE_IN_CLOCK_STEPS: s[fields::SLICE_IN_CLOCK_STEPS],
        "dec_130_rule": dec_130_service_series_rule(),
        "decided_by": DECIDED_BY_SERVICE,
        fields::RULE: "ordonnanceur.md §3.25 point 1: the calm remeasure compares economy, idle and the combination; the derived rule takes the winner beyond the noise, economy in the noise; with the cost of a switch of class and the switches per second at the images' rate, for the combination",
    })
}

/// How a case of the speed probe reads: a false alarm rate where nothing bridles the process, a
/// detection rate where something does after the probe took its reference, and a limit of the
/// design where the probe's own reference was taken already bridled.
#[derive(Clone, Copy)]
enum ProbeReading {
    FalseAlarm,
    Detection,
    DesignLimit,
}

/// One case of the speed probe: where it was played, how it reads, and what it flagged in its
/// phase `phase` of the play `play`; a play that was not made, or blocked, says why.
fn probe_case(
    case: &str,
    reading: ProbeReading,
    play: &Value,
    phase: usize,
    main_thread_class: &Value,
) -> Value {
    let mut read = json!({
        "case": case,
        "class_read_by_the_main_thread": main_thread_class,
        "rate_reads_as": match reading {
            ProbeReading::FalseAlarm => "false alarm rate: nothing bridles the process",
            ProbeReading::Detection => "detection rate: the process is bridled, the reference taken unbridled (a bridle posed after the probe's start)",
            ProbeReading::DesignLimit => "a limit of the design, not a rate: launched already bridled, the probe takes its reference bridled and has no faster duration to compare with",
        },
    });
    if let Some(why) = play.as_str() {
        read["not_played"] = json!(why);
        return read;
    }
    if let Some(why) = play.get(fields::BLOCKED) {
        read[fields::BLOCKED] = why.clone();
        // The design's reason when the ratio of the levels is not measured, and what its
        // measure read; none when the clock is too coarse.
        if let Some(reason) = play.get(fields::BLOCKED_REASON) {
            read[fields::BLOCKED_REASON] = reason.clone();
            read[fields::THRESHOLD] = play[fields::THRESHOLD].clone();
        }
        read[fields::POSE_FAILURES] = play[fields::POSE_FAILURES].clone();
        return read;
    }
    let figures = &play[fields::PHASES][phase];
    let rate_fields = [
        fields::RATE_PER_PROBE,
        fields::FLAG_RATE,
        fields::PROBES_THAT_FLAG,
        fields::PROBES_THAT_CAN_FLAG,
        fields::FIRST_FLAG_AT_PROBE,
    ];
    for field in rate_fields {
        let key = match reading {
            ProbeReading::DesignLimit => format!("{field}_not_a_rate"),
            _ => field.to_owned(),
        };
        read[key] = figures[field].clone();
    }
    read[fields::PHASE] = figures[fields::PHASE].clone();
    read[fields::RATIO_TO_THE_REFERENCE] = figures[fields::RATIO_TO_THE_REFERENCE].clone();
    read[fields::INTERVAL_MS] = play[fields::SETTINGS][fields::INTERVAL_MS].clone();
    read[fields::THRESHOLD] = play[fields::THRESHOLD].clone();
    read[fields::REFERENCE] = play[fields::REFERENCE].clone();
    read[fields::ITERATIONS] = play[fields::ITERATIONS].clone();
    read[fields::POSE_FAILURES] = play[fields::POSE_FAILURES].clone();
    read
}

/// Q-S10 of the remeasures: the speed probe in each case this result holds (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
/// §3.25 point 3): on the machine as it is and beside a load (Aprobe, one play, one reference),
/// under each bridle of A5 and the low power mode on (E2), against Aprobe's reference; a launch
/// already bridled (A5start), against that reference and against its own, a limit of the design.
fn speed_probe(parts: &Value) -> Value {
    let mut cases = Vec::new();
    let aprobe = &parts["Aprobe"][fields::RESULT];
    if !aprobe.is_null() {
        cases.push(probe_case(
            "unloaded",
            ProbeReading::FalseAlarm,
            aprobe,
            0,
            &Value::Null,
        ));
        cases.push(probe_case(
            "loaded",
            ProbeReading::FalseAlarm,
            aprobe,
            1,
            &Value::Null,
        ));
    }
    let a5 = &parts["A5"][fields::RESULT];
    if let Some(why) = a5.get("speed_probe_not_played").filter(|w| !w.is_null()) {
        cases.push(probe_case(
            "A5",
            ProbeReading::Detection,
            why,
            0,
            &Value::Null,
        ));
    }
    for run in a5[fields::RUNS].as_array().into_iter().flatten() {
        let probe = &run[fields::RESULT][fields::SPEED_PROBE];
        if !probe.is_null() {
            let prefix = run["command_prefix"].as_str().unwrap_or("?");
            let bridle = run["bridle"].as_str().unwrap_or("?");
            let main_thread = &run[fields::RESULT][fields::PROCESS_CLASS_OF_MAIN_THREAD];
            let mut case = probe_case(
                &format!("A5, {prefix}"),
                ProbeReading::Detection,
                probe,
                0,
                main_thread,
            );
            case["bridle_verified"] = json!(bridle_verified(bridle, main_thread));
            cases.push(case);
        }
    }
    let e2 = &parts["E2"][fields::RESULT];
    let e2_play = match e2.get("speed_probe_not_played").filter(|w| !w.is_null()) {
        Some(why) => why,
        None => &e2[fields::PLACEMENT][fields::SPEED_PROBE],
    };
    if !e2_play.is_null() {
        cases.push(probe_case(
            "E2, low power mode on",
            ProbeReading::FalseAlarm,
            e2_play,
            0,
            &e2[fields::PLACEMENT][fields::PROCESS_CLASS_OF_MAIN_THREAD],
        ));
    }
    let start = &parts["A5start"][fields::RESULT];
    if !start.is_null() {
        let bridle = start["bridle_asked"].as_str().unwrap_or("?");
        let main_thread = &start[fields::PLACEMENT][fields::PROCESS_CLASS_OF_MAIN_THREAD];
        for (key, reading, how) in [
            (
                SPEED_PROBE_AGAINST_UNBRIDLED,
                ProbeReading::Detection,
                "against the unbridled reference",
            ),
            (
                SPEED_PROBE_LAUNCHED_BRIDLED,
                ProbeReading::DesignLimit,
                "against its own reference",
            ),
        ] {
            let mut case = probe_case(
                &format!("A5start, launched bridled ({bridle}), {how}"),
                reading,
                &start[key],
                0,
                main_thread,
            );
            case["bridle_verified"] = start["bridle_verified"].clone();
            cases.push(case);
        }
    }
    // A case not played, or blocked, is published and counted apart.
    let played = cases
        .iter()
        .filter(|c| c.get("not_played").is_none() && c.get(fields::BLOCKED).is_none())
        .count();
    let apart = cases.len() - played;
    if played == 0 {
        let mut read = not_measured("no part of this result played the speed probe to its end");
        read[fields::CASES] = json!(cases);
        return read;
    }
    let unposed = cases.iter().any(|c| {
        c.get(fields::POSE_FAILURES)
            .is_some_and(|f| f.as_u64() != Some(0))
    });
    json!({
        fields::VERDICT: if unposed {
            not_posed_said("a thread of the speed probe")
        } else {
            format!("published: the probe played in {played} cases ({apart} more not played or blocked, each saying why), its rate per probe (for any interval) and its rate of runs in a row (for the interval played, interval_ms; the design probes every {REREAD_INTERVAL_MS} ms), false alarms where nothing bridles, detections where a bridle comes after its reference, the launch already bridled a limit of the design; the architect reads them")
        },
        "cases_played": played,
        "cases_not_played_or_blocked": apart,
        fields::CASES: cases,
        fields::RULE: DEC_130_PROBE_RULE,
        "decided_by": DECIDED_BY_PROBE,
    })
}

/// A launch under `taskpolicy -b`: its main thread reads interactive, nothing read tells.
pub const BRIDLE_NOT_VERIFIED: &str = "bridle typed, not verified: under taskpolicy -b the main thread reads interactive, nothing read tells";

/// Whether the bridle of A5 `bridle` (its name in `A5_BRIDLES`) is verified by the class its main
/// thread read: `utility` (`-c utility`) reads utility; `background` (`-b`) reads interactive, and
/// nothing read tells.
fn bridle_verified(bridle: &str, main_thread: &Value) -> String {
    if bridle == fields::BACKGROUND {
        return BRIDLE_NOT_VERIFIED.to_owned();
    }
    if *main_thread == json!(UTILITY) {
        "verified: the main thread reads the utility class".to_owned()
    } else {
        format!("not verified: the main thread reads {main_thread}, not the utility class")
    }
}

/// Whether every class of `list` reads interactive (an empty list does not).
fn all_interactive(list: &Value) -> bool {
    list.as_array()
        .is_some_and(|c| !c.is_empty() && c.iter().all(|x| x == INTERACTIVE))
}

fn bridled(a5: &Value, a: &Value) -> Value {
    if a5.is_null() {
        return not_measured("A5 did not run");
    }
    if let Some(why) = a5.get("method_inoperative") {
        return json!({
            fields::VERDICT: "method inoperative: fallback, reading the class back alone",
            fields::WHY: why,
        });
    }
    if !calibration_posed(a) {
        return not_posed(
            "the operative calibration of part A, whose references class A5's slices",
        );
    }
    let Some(runs) = a5[fields::RUNS].as_array() else {
        return not_measured("A5 has no runs");
    };
    let mut unposed = Vec::new();
    let mut seen = Vec::new();
    let mut needs_detection = false;
    for run in runs {
        let Some(mix) = run[fields::RESULT][fields::RUNS]
            .as_array()
            .and_then(|r| r.iter().find(|x| x[fields::MODE] == MIX_UTILITY))
        else {
            continue;
        };
        if !posed(mix) {
            unposed.push(run["bridle"].as_str().unwrap_or("?").to_owned());
        }
        let frame = &mix[fields::ROLES][fields::FRAME];
        // "Still read interactive": at the start and at the end of every frame thread.
        let still_interactive = all_interactive(&frame[fields::CLASSES_READ_AT_START])
            && all_interactive(&frame[fields::CLASSES_READ_AT_END]);
        let at_efficiency_speed =
            frame[fields::CLASSIFICATION][0][fields::POOLED_MEDIAN_IS_PERFORMANCE] == json!(false);
        needs_detection |= still_interactive && at_efficiency_speed;
        seen.push(json!({
            "bridle": run["bridle"],
            "frame_classes_read_at_start": frame[fields::CLASSES_READ_AT_START],
            "frame_classes_read_at_end": frame[fields::CLASSES_READ_AT_END],
            "frame_performance_share": frame[fields::CLASSIFICATION][0][fields::PERFORMANCE_SHARE],
            "frame_pooled_p10_iterations_per_second": frame[fields::POOLED_ITERATIONS_PER_SECOND][fields::P10],
            "frame_speed_is_that_of_efficiency_cores": at_efficiency_speed,
        }));
    }
    if seen.is_empty() {
        return not_measured(&format!("A5 has no {MIX_UTILITY} run"));
    }
    if !unposed.is_empty() {
        return not_posed(&format!(
            "the {MIX_UTILITY} run under the bridle {}",
            unposed.join(", ")
        ));
    }
    let verdict = if needs_detection {
        format!(
            "the threads still read interactive, at the start and at the end, while running at the speed of the efficiency cores (the {MIX_FRAME_THREADS} frame threads of the mix with {MIX_SERVICE_THREADS} utility threads, under a bridle): the design adds the detection of a bridled process to the facts it reads"
        )
    } else {
        format!(
            "the class read back shows the bridle (or the speed does not fall) for the {MIX_FRAME_THREADS} frame threads of the mix with {MIX_SERVICE_THREADS} utility threads, under each bridle: reading the class back is enough"
        )
    };
    json!({
        fields::VERDICT: verdict,
        fields::RUNS: seen,
    })
}

/// The cases of part B of `primitive` and `pair`.
fn cases<'a>(b: &'a Value, primitive: &'a str, pair: &'a str) -> impl Iterator<Item = &'a Value> {
    b[fields::CASES]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |c| c[fields::PRIMITIVE] == primitive && c[fields::PAIR] == pair)
}

/// The case of part B of B1 frame to frame, asleep `asleep_us`.
fn park_frame_case(b: &Value, asleep_us: u64) -> Option<&Value> {
    cases(b, B1, fields::FRAME_FRAME).find(|c| c[fields::ASLEEP_US].as_u64() == Some(asleep_us))
}

/// The primitive rule: the worst p99 on the waker's side of B1 over the three pairs at the
/// sleeps of [`PRIMITIVE_SLEEPS_US`], each readable; what it does not read, published apart.
fn primitive(park: &[&Value]) -> Value {
    let sleeps = bench_runner::joined(&PRIMITIVE_SLEEPS_US, ", ");
    let mut worst = f64::NAN;
    let mut read = Vec::new();
    let mut indicative = Vec::new();
    let mut unposed = Vec::new();
    for case in park {
        let call = &case[fields::RESULT][fields::CALL_NS];
        let mut entry = json!({
            fields::PAIR: case[fields::PAIR],
            fields::ASLEEP_US: case[fields::ASLEEP_US],
            fields::WAKES: call[fields::COUNT],
            "call_p99_ns": call[fields::P99],
        });
        let in_rule = case[fields::ASLEEP_US]
            .as_u64()
            .is_some_and(|a| PRIMITIVE_SLEEPS_US.contains(&a));
        let case_posed = posed(&case[fields::RESULT]);
        match call[fields::P99].as_f64() {
            Some(p99) if in_rule && case_posed && readable(call, P99) => {
                worst = worst.max(p99);
                read.push(entry);
            }
            _ => {
                entry[fields::WHY] = json!(if !in_rule {
                    "indicative: a sleep the rule does not read, published apart".to_owned()
                } else if !case_posed {
                    // The case named by its pair of classes (waker to sleeper) and its sleep.
                    let named = format!(
                        "{} asleep {} µs",
                        case[fields::PAIR].as_str().unwrap_or("?"),
                        case[fields::ASLEEP_US]
                    );
                    let why = not_posed_said(&format!("the case of {B1} {named}"));
                    unposed.push(named);
                    why
                } else {
                    "indicative: the p99 of this number of wakes cannot be read".to_owned()
                });
                indicative.push(entry);
            }
        }
    }
    let missing: Vec<String> = PAIRS
        .into_iter()
        .flat_map(|pair| PRIMITIVE_SLEEPS_US.map(|sleep| (pair, sleep)))
        .filter(|&(pair, sleep)| {
            !read
                .iter()
                .any(|e| e[fields::PAIR] == pair && e[fields::ASLEEP_US].as_u64() == Some(sleep))
        })
        .map(|(pair, sleep)| format!("{pair} asleep {sleep} µs"))
        .collect();
    let allocating = park.iter().any(|c| {
        c[fields::RESULT][fields::ALLOCATIONS_PER_WAKE]
            .as_f64()
            .is_none_or(|a| a > 0.0)
    });
    let limit_us = WAKE_CALL_P99_NS / 1e3;
    let verdict = if !unposed.is_empty() {
        not_posed_said(&format!("the cases of {B1} {}", unposed.join(", ")))
    } else if !missing.is_empty() {
        format!(
            "not read: the rule takes the worst p99 of the three pairs asleep {sleeps} µs, each readable at its number of wakes; missing or indicative: {}",
            missing.join(", ")
        )
    } else if worst <= WAKE_CALL_P99_NS && !allocating {
        format!("B1 ({B1}): it holds {limit_us} µs at p99 on the waker's side, without allocation")
    } else {
        format!(
            "B1 exceeds {limit_us} µs at p99 or allocates: the design says so and the question becomes a boundary-crate case (DEC-083); nothing is decided here"
        )
    };
    json!({
        fields::VERDICT: verdict,
        "worst_call_p99_ns": missing.is_empty().then_some(worst),
        "allocates": allocating,
        "read": read,
        "indicative": indicative,
        fields::RULE: format!(
            "B1 if it holds {limit_us} µs at p99 on the waker's side, without allocation; the p99 is the worst of the three pairs asleep {sleeps} µs; a p99 that its number of wakes does not let one read is indicative, and so is the one of another sleep (200 ms); \"without allocation\" reads every case of B1, every pair at every sleep measured, 200 ms included, and a case without its count of allocations counts as allocating"
        ),
    })
}

fn spin(b: &Value, p: &Params) -> Result<Value, Stop> {
    if b.is_null() {
        return Ok(not_measured("part B did not run"));
    }
    let park: Vec<&Value> = PAIRS
        .into_iter()
        .flat_map(|pair| cases(b, B1, pair))
        .collect();
    if park.is_empty() {
        return Ok(not_measured(&format!("part B has no case of {B1}")));
    }
    let (rate, denominator) = (
        p.real(FRAME_RATE_SETTING)?,
        p.real(crate::params::SPIN_FRACTION_SETTING)?,
    );
    let cap_ns = 1e9 / rate / denominator;
    let cap_case = park_frame_case(b, ROTATION_CAP_SLEEP_US);
    let latency = cap_case.map(|c| &c[fields::RESULT][fields::LATENCY_NS]);
    let cap = match latency.map(|l| (l, l[fields::P99].as_f64())) {
        _ if cap_case.is_some_and(|c| !posed(&c[fields::RESULT])) => not_posed(&format!(
            "the case of {B1} frame-frame asleep {ROTATION_CAP_SLEEP_US} µs"
        )),
        Some((l, Some(p99))) if readable(l, P99) => {
            let verdict = if cap_ns > p99 {
                format!(
                    "the cap (1/{denominator} of the frame period at {rate} frames a second) is above the p99 of a wake asleep {ROTATION_CAP_SLEEP_US} µs: 1/{denominator} stays"
                )
            } else {
                format!(
                    "the cap (1/{denominator} of the frame period at {rate} frames a second) is under the p99 of a wake asleep {ROTATION_CAP_SLEEP_US} µs: the default of tasks.spin_before_sleep_max_fraction becomes 1/{FALLBACK_SPIN_DENOMINATOR}"
                )
            };
            json!({ fields::VERDICT: verdict, fields::CAP_NS: cap_ns, "wake_latency_p99_ns": p99 })
        }
        Some((l, Some(p99))) => json!({
            fields::VERDICT: "indicative: the p99 of this number of wakes cannot be read; no verdict",
            fields::CAP_NS: cap_ns,
            "wake_latency_p99_ns": p99,
            fields::WAKES: l[fields::COUNT],
        }),
        _ => not_measured(&format!(
            "no {B1} frame-frame case asleep {ROTATION_CAP_SLEEP_US} µs"
        )),
    };
    // The worst p50 frame to service over the sleeps whose p50 can be read; the others,
    // indicative.
    let mut service_p50 = f64::NAN;
    let mut service_indicative = Vec::new();
    let mut service_unposed = Vec::new();
    for c in cases(b, B1, fields::FRAME_SERVICE) {
        if !posed(&c[fields::RESULT]) {
            service_unposed.push(format!("asleep {} µs", c[fields::ASLEEP_US]));
        }
        let latency = &c[fields::RESULT][fields::LATENCY_NS];
        match latency[fields::P50].as_f64() {
            Some(p50) if readable(latency, MEDIAN) => service_p50 = service_p50.max(p50),
            p50 => service_indicative.push(json!({
                fields::ASLEEP_US: c[fields::ASLEEP_US],
                fields::WAKES: latency[fields::COUNT],
                "latency_p50_ns": p50,
                fields::WHY: "indicative: the p50 of this number of wakes cannot be read",
            })),
        }
    }
    let service = if !service_unposed.is_empty() {
        json!({
            fields::VERDICT: not_posed_said(&format!(
                "the cases of {B1} frame-service {}",
                service_unposed.join(", ")
            )),
            "indicative": service_indicative,
        })
    } else if service_p50.is_nan() {
        json!({
            fields::VERDICT: format!("not measured: no {B1} frame-service case whose p50 can be read"),
            "indicative": service_indicative,
        })
    } else {
        let limit_ms = SERVICE_WAKE_P50_NS / 1e6;
        json!({
            fields::VERDICT: if service_p50 > SERVICE_WAKE_P50_NS {
                format!("the wake of a service worker exceeds {limit_ms} ms at p50: service workers spin (ratio 1)")
            } else {
                "0: service workers do not spin".to_owned()
            },
            "worst_p50_latency_ns_over_the_sleeps": service_p50,
            "indicative": service_indicative,
        })
    };
    Ok(json!({
        fields::PRIMITIVE: primitive(&park),
        "rotation_cap": cap,
        "service_spin": service,
        fields::READING: format!(
            "the cap is read against the frame-to-frame wake latency p99 asleep {ROTATION_CAP_SLEEP_US} µs (the demand does not move it with B4); the service rotation, against the worst frame-to-service p50 over the sleeps whose p50 can be read (the others indicative); the other figures are in the result"
        ),
    }))
}

fn wake_policy(b: &Value) -> Value {
    let find = |policy: &str| {
        b[fields::BURSTS].as_array()?.iter().find(|x| {
            x[fields::POLICY] == policy && x[fields::SLEEPERS].as_u64() == Some(CHAIN_SLEEPERS)
        })
    };
    let (Some(burst), Some(chain)) = (find(fields::BURST), find(fields::CHAIN)) else {
        return not_measured(&format!("part B has no burst of {CHAIN_SLEEPERS} sleepers"));
    };
    if !posed(&burst[fields::RESULT]) || !posed(&chain[fields::RESULT]) {
        return not_posed(&format!("the bursts of {CHAIN_SLEEPERS} sleepers"));
    }
    let figure = |x: &Value, key: &str| x[fields::RESULT][fields::ALL_RUNNING_NS][key].as_f64();
    let (Some(mb), Some(ib), Some(mc), Some(ic)) = (
        figure(burst, fields::P50),
        figure(burst, fields::IQR),
        figure(chain, fields::P50),
        figure(chain, fields::IQR),
    ) else {
        return not_measured("the bursts lack their figures");
    };
    // Medians of durations; part B publishes no step of the clock.
    let beyond = told(Figures::Durations.gap((mb, ib), (mc, ic)));
    // DEC-130: the faster beyond the noise, whatever the gap; in the noise, the chain.
    let dec_130 = if beyond && mb < mc {
        "burst, up to the number of tasks pushed"
    } else if beyond {
        fields::CHAIN
    } else {
        "in the noise: fallback, chain"
    };
    let rule = dec_130_wake_rule();
    json!({
        fields::VERDICT: dec_130,
        "dec_130": dec_130,
        "dec_130_rule": rule,
        "decided_by": DECIDED_BY,
        "all_running_p50_ns": { fields::BURST: mb, fields::CHAIN: mc },
        "chain_over_burst": mc / mb,
        "in_the_noise": !beyond,
        fields::RULE: rule,
    })
}

/// The key of a figure of B1 asleep `asleep_us`.
fn asleep(asleep_us: u64) -> String {
    format!("asleep_{asleep_us}_us")
}

/// The medians of B1 at their sleeps, each through `value`, keyed by [`asleep`].
fn by_sleep(medians: &[(u64, Option<f64>)], value: impl Fn(f64) -> f64) -> Map<String, Value> {
    medians
        .iter()
        .map(|&(sleep, median)| (asleep(sleep), json!(median.map(&value))))
        .collect()
}

fn calibration(b4: &Value, b: &Value) -> Value {
    let Some(calm) = b4["calm"].as_array() else {
        return not_measured("B4 did not run");
    };
    let latency =
        |asleep_us| park_frame_case(b, asleep_us).map(|c| &c[fields::RESULT][fields::LATENCY_NS]);
    let b1_posed =
        park_frame_case(b, CALIBRATION_SLEEP_US).is_none_or(|c| posed(&c[fields::RESULT]));
    // The starts where a class was not posed as asked (a start without its count, one of them).
    let unposed_starts = |starts: &[Value]| starts.iter().filter(|s| !posed(s)).count();
    let b1 = latency(CALIBRATION_SLEEP_US);
    let b1_median = b1.and_then(|l| l[fields::P50].as_f64());
    let b1_iqr = b1.and_then(|l| l[fields::IQR].as_f64());
    let side_median = latency(CALIBRATION_SIDE_SLEEP_US).and_then(|l| l[fields::P50].as_f64());
    let b1_medians = [
        (CALIBRATION_SLEEP_US, b1_median),
        (CALIBRATION_SIDE_SLEEP_US, side_median),
    ];
    // The calibrations of `trips` round trips of each start, found by their count.
    let per_round_trips = |starts: &[Value], trips: u64, method: &str| {
        let values: Vec<&Value> = starts
            .iter()
            .filter_map(|s| {
                s[fields::CALIBRATIONS].as_array()?.iter().find(|c| {
                    c[fields::ROUND_TRIPS].as_u64() == Some(trips) && c[fields::METHOD] == method
                })
            })
            .collect();
        let total = values.len();
        // The calibrations whose launch failed a pose: each calibration carries its launch's
        // failures (a count missing counts as a failure).
        let failed_poses = values
            .iter()
            .filter(|c| c["launch_pose_failures"].as_u64() != Some(0))
            .count();
        let fallback = values
            .iter()
            .filter(|v| v[fields::USED_FALLBACK] == json!(true))
            .count();
        let within = b1_median.map(|m| {
            values
                .iter()
                .filter(|v| {
                    v[fields::VALUE_NS]
                        .as_f64()
                        .is_some_and(|x| (x - m).abs() <= CALIBRATION_GAP * m)
                        && v[fields::DURATION_MS]
                            .as_f64()
                            .is_some_and(|d| d < CALIBRATION_MS)
                })
                .count()
        });
        let mut durations: Vec<f64> = values
            .iter()
            .filter_map(|v| v[fields::DURATION_MS].as_f64())
            .collect();
        durations.sort_by(f64::total_cmp);
        let under_the_duration = durations.iter().filter(|d| **d < CALIBRATION_MS).count();
        let mut found: Vec<f64> = values
            .iter()
            .filter_map(|v| v[fields::VALUE_NS].as_f64())
            .collect();
        found.sort_by(f64::total_cmp);
        let (median, iqr) = bench_runner::median_iqr(&found);
        let p10_gap = b1_median.map(|m| {
            values
                .iter()
                .filter_map(|v| v[fields::FALLBACK_PERCENTILE_NS].as_f64())
                .map(|x| x - m)
                .collect::<Vec<_>>()
        });
        json!({
            fields::ROUND_TRIPS: trips,
            fields::METHOD: method,
            fields::STARTS: total,
            FAILED_POSES: failed_poses,
            SHARE_WITHIN_THE_GAP: within.map(|w| w as f64 / total.max(1) as f64),
            "share_under_the_duration": under_the_duration as f64 / total.max(1) as f64,
            "share_using_the_fallback_percentile": fallback as f64 / total.max(1) as f64,
            fields::VALUE_NS: {
                fields::P50: median,
                fields::IQR: iqr,
                fields::MIN: found.first(),
                fields::MAX: found.last(),
            },
            "median_value_minus_b1_median_ns": by_sleep(&b1_medians, |m| median - m),
            fields::DURATION_MS: { fields::P50: quantile(&durations, MEDIAN), fields::P90: quantile(&durations, P90), fields::MAX: durations.last() },
            "fallback_percentile_minus_b1_ns": p10_gap,
        })
    };
    let [first, second] = CALIBRATION_ROUND_TRIPS;
    let calm_first = per_round_trips(calm, first, BACK_TO_BACK);
    let calm_second = per_round_trips(calm, second, BACK_TO_BACK);
    let loaded = b4["loaded"].as_array().map(|l| {
        json!([
            per_round_trips(l, first, BACK_TO_BACK),
            per_round_trips(l, second, BACK_TO_BACK)
        ])
    });
    // The short sleep at the other count and under load: measured, read by no rule, published.
    let short_beside = json!({
        "calm_at_the_other_count": per_round_trips(calm, second, AFTER_A_SHORT_SLEEP),
        "loaded": b4["loaded"].as_array().map(|l| json!([
            per_round_trips(l, first, AFTER_A_SHORT_SLEEP),
            per_round_trips(l, second, AFTER_A_SHORT_SLEEP)
        ])),
        fields::READING: "published beside, read by no rule: the rule of the methods reads the calm starts at the design's count",
    });
    let share_at_least =
        |x: &Value, key: &str| x[key].as_f64().is_some_and(|s| s >= CALIBRATION_SHARE);
    let holds = |x: &Value| share_at_least(x, SHARE_WITHIN_THE_GAP);
    // The two methods (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 5), on the calm starts, at the design's count.
    let calm_short = per_round_trips(calm, first, AFTER_A_SHORT_SLEEP);
    let under_the_duration = |x: &Value| share_at_least(x, "share_under_the_duration");
    let mut methods = methods_read(
        &calm_first,
        &calm_short,
        b1_median,
        b1_iqr,
        [
            under_the_duration(&calm_first),
            under_the_duration(&calm_short),
        ],
    );
    // The noise rule first: the median of the calm calibrations against B1's median.
    let calm_median = calm_first[fields::VALUE_NS][fields::P50].as_f64();
    let calm_iqr = calm_first[fields::VALUE_NS][fields::IQR].as_f64();
    let in_the_noise = match (calm_median, calm_iqr, b1_median, b1_iqr) {
        (Some(v), Some(vi), Some(m), Some(mi)) => {
            Some(!told(Figures::Durations.gap((v, vi), (m, mi))))
        }
        _ => None,
    };
    // The reading of the gap (within ±30 % of B1 in 90 % of the starts, under the duration),
    // without the noise rule.
    let by_the_gap = if holds(&calm_first) {
        format!("the calibration is kept ({first} round trips)")
    } else if holds(&calm_second) {
        format!("the design moves to {second} round trips")
    } else {
        format!(
            "neither {first} nor {second} round trips hold: the design says so by amendment, with the gaps asleep {CALIBRATION_SLEEP_US} µs and {CALIBRATION_SIDE_SLEEP_US} µs"
        )
    };
    let readable_starts = b1_median.is_some() && calm_first[fields::STARTS] != json!(0);
    // The noise rule does not cover the duration: in the noise, the calibration is kept only if
    // it lasts under the duration in 90 % of the calm starts; otherwise the other cases.
    let reading = if in_the_noise == Some(true) && under_the_duration(&calm_first) {
        format!(
            "in the noise: fallback, the calibration is kept ({first} round trips; it lasts under {CALIBRATION_MS} ms in at least {} of the calm starts)",
            percent(CALIBRATION_SHARE)
        )
    } else {
        by_the_gap.clone()
    };
    // The rule reads starts on a calm machine: around starts that were not at rest, it gives
    // no verdict, and what that machine gives is published beside.
    let calm_machine = &b4["calm_machine"];
    let at_rest = calm_machine["at_rest"] == json!(true);
    let failed = |x: &Value| x[FAILED_POSES].as_u64().unwrap_or(0);
    // The guards of a reading of the calm starts, the main one and that of the methods alike:
    // B1 read and posed, the calibrations read posed, the machine at rest; why not, if not.
    // `beside`: where the reading of a machine not at rest is published.
    let guard = |unposed: u64, beside: &str| -> Option<String> {
        if b1_median.is_none() {
            Some(format!(
                "not measured: part B gave no {B1} frame-frame median asleep {CALIBRATION_SLEEP_US} µs to compare with"
            ))
        } else if !b1_posed {
            Some(not_posed_said(&format!(
                "the case of {B1} frame-frame asleep {CALIBRATION_SLEEP_US} µs"
            )))
        } else if unposed > 0 {
            Some(not_posed_said(&format!(
                "{unposed} of the calm calibrations read"
            )))
        } else if !at_rest {
            let because = calm_machine["not_at_rest_because"].as_array().map_or(
                "its state was not read".to_owned(),
                |list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("; ")
                },
            );
            Some(format!(
                "not measured: the machine was not at rest around the calm starts ({because}); what it gives is published beside, no verdict ({beside}); read again on a calm machine"
            ))
        } else {
            None
        }
    };
    let verdict = if !readable_starts && b1_median.is_some() {
        format!("not measured: no calibration of {first} round trips")
    } else {
        guard(
            failed(&calm_first) + failed(&calm_second),
            "calm_machine.reading_on_this_machine",
        )
        .unwrap_or_else(|| reading.clone())
    };
    // The methods, under the same guards: a reading that does not pass them is published under
    // reading_on_this_machine, its verdict not measured.
    if let Some(why) = guard(
        failed(&calm_first) + failed(&calm_short),
        "methods.reading_on_this_machine",
    ) {
        methods["reading_on_this_machine"] = methods["dec_130"].clone();
        methods["dec_130"] = json!(why);
    }
    methods["short_sleep_beside"] = short_beside;
    json!({
        fields::VERDICT: verdict,
        "calm_machine": {
            "at_rest": at_rest,
            "not_at_rest_because": calm_machine["not_at_rest_because"],
            "reading_on_this_machine": (!at_rest && readable_starts).then_some(reading),
        },
        "b1_frame_frame_median_latency_ns": by_sleep(&b1_medians, |m| m),
        "noise": {
            "calm_median_value_ns": calm_median,
            "calm_value_iqr_ns": calm_iqr,
            "b1_iqr_ns": b1_iqr,
            "in_the_noise": in_the_noise,
        },
        "without_the_noise_rule": {
            fields::READING: readable_starts.then_some(by_the_gap),
            "note": format!(
                "published beside, no verdict: what the reading of ±{} in {} of the calm starts, under {CALIBRATION_MS} ms, gives without the noise rule",
                percent(CALIBRATION_GAP),
                percent(CALIBRATION_SHARE)
            ),
        },
        "calm": [calm_first, calm_second],
        "methods": methods,
        "loaded": loaded,
        FAILED_POSES: {
            "calm": unposed_starts(calm),
            "loaded": b4["loaded"].as_array().map(|l| unposed_starts(l)),
        },
        fields::READING: format!(
            "the value compared is the one before the cap (the cap would hide the gap); compared with B1 frame to frame asleep {CALIBRATION_SLEEP_US} µs, the gap asleep {CALIBRATION_SIDE_SLEEP_US} µs published beside; each start's calibrations found by their count of round trips"
        ),
        fields::RULE: format!(
            "the calm starts count only on a machine at rest around them (the machine side's limits of a run), otherwise not measured; in the noise (the median of the calm calibrations against B1's): kept, if it lasts under {CALIBRATION_MS} ms in {share} of the calm starts (the noise rule does not cover the duration; otherwise the cases that follow); otherwise kept if, on a calm machine, it falls within ±{} of B1's median in {share} of the starts and lasts under {CALIBRATION_MS} ms; otherwise {second} round trips; otherwise an amendment",
            percent(CALIBRATION_GAP),
            share = percent(CALIBRATION_SHARE)
        ),
    })
}

/// The two methods of B4 read by DEC-130 (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 5): the method nearer
/// B1's median (frame to frame, asleep 50 µs) beyond the noise wins, whatever its lead; in the
/// noise, the back-to-back method stays; a method that does not last under 20 ms in 90 % of the
/// calm starts is out (a budget, absolute). `back` and `short`: the calm figures of each, at the
/// design's count; `[back_ok, short_ok]`, whether each holds that budget.
fn methods_read(
    back: &Value,
    short: &Value,
    b1_median: Option<f64>,
    b1_iqr: Option<f64>,
    [back_ok, short_ok]: [bool; 2],
) -> Value {
    let figures = |x: &Value| written_p50_iqr(&x[fields::VALUE_NS]);
    let (Some((b, bi)), Some((s, si)), Some(m)) = (figures(back), figures(short), b1_median) else {
        return json!({
            "dec_130": "not read: a method, or B1's median, is missing",
            "dec_130_rule": dec_130_calibration_rule(),
        });
    };
    let (gap, noise) = noise_read(
        (b, bi),
        (s, si),
        [BACK_TO_BACK, AFTER_A_SHORT_SLEEP],
        "value_iqr_ns",
        Figures::Durations,
    );
    let beyond = told(gap);
    let short_nearer = (s - m).abs() < (b - m).abs();
    let dec_130 = match (back_ok, short_ok) {
        (false, false) => "neither method lasts under the duration in enough of the calm starts: the design says so by amendment".to_owned(),
        (true, false) => format!("{BACK_TO_BACK}: the other does not last under the duration in enough of the calm starts"),
        (false, true) => format!("{AFTER_A_SHORT_SLEEP}: the other does not last under the duration in enough of the calm starts"),
        (true, true) if !beyond => format!("in the noise: fallback, {BACK_TO_BACK} stays"),
        (true, true) if short_nearer => format!("{AFTER_A_SHORT_SLEEP}: nearer B1 beyond the noise"),
        (true, true) => format!("{BACK_TO_BACK}: nearer B1 beyond the noise"),
    };
    json!({
        "b1_frame_frame_median_ns": m,
        "b1_iqr_ns": b1_iqr,
        "median_value_ns": { BACK_TO_BACK: b, AFTER_A_SHORT_SLEEP: s },
        "gap_to_b1_ns": { BACK_TO_BACK: b - m, AFTER_A_SHORT_SLEEP: s - m },
        "noise_between_the_methods": noise,
        "under_the_duration_in_enough_calm_starts": { BACK_TO_BACK: back_ok, AFTER_A_SHORT_SLEEP: short_ok },
        "after_a_short_sleep": short,
        "dec_130": dec_130,
        "dec_130_rule": dec_130_calibration_rule(),
        "decided_by": DECIDED_BY,
    })
}

/// The C3 series: the worst p99.9 of a push and of a pop. The verdict comes from the series whose
/// producers and consumers fit the processors (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 6), the rule applied
/// only if the series at [`C3_PRODUCERS`] producers misses the budget too; without that series
/// (part C always runs it: without it, not measured). Every outcome says what decides it, not
/// measured and not posed alike.
fn bounded_queue(c: &Value) -> Value {
    let mut read = bounded_queue_read(c);
    read["decided_by"] = json!(bounded_queue_decided_by());
    read
}

/// What decides the verdict of C3: the absolute budget, written from its constants.
fn bounded_queue_decided_by() -> String {
    format!(
        "the absolute budget of the demand (docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md, 2026-11-18), unchanged by DEC-130: the worst p99.9 of a push and of a pop at most {} µs, read on the series that fits the processors, the rule applied only if the series at {C3_PRODUCERS} producers misses it too; no reading by DEC-130 here",
        QUEUE_P999_NS / 1e3
    )
}

/// [`bounded_queue`] without what decides it.
fn bounded_queue_read(c: &Value) -> Value {
    let Some(x) = c[fields::C3_ARRAY_QUEUE][fields::RUNS]
        .as_array()
        .and_then(|runs| {
            runs.iter()
                .find(|x| x[fields::PRODUCERS].as_u64() == Some(C3_PRODUCERS))
        })
    else {
        return not_measured(&format!("no C3 series at {C3_PRODUCERS} producers"));
    };
    if !posed(x) {
        return not_posed(&format!("the C3 series at {C3_PRODUCERS} producers"));
    }
    let worst_of = |run: &Value| {
        run[fields::PUSH_NS][fields::P999]
            .as_f64()
            .zip(run[fields::POP_ITEM_NS][fields::P999].as_f64())
            .map(|(a, b)| a.max(b))
    };
    let readable_run = |run: &Value| {
        readable(&run[fields::PUSH_NS], P999) && readable(&run[fields::POP_ITEM_NS], P999)
    };
    let Some(worst) = worst_of(x) else {
        return not_measured("the C3 series lacks its figures");
    };
    let limit_us = QUEUE_P999_NS / 1e3;
    let many_verdict = if !readable_run(x) {
        "indicative: the p99.9 of this number of items cannot be read; no verdict".to_owned()
    } else if worst > QUEUE_P999_NS {
        format!(
            "above {limit_us} µs at {C3_PRODUCERS} producers: the design adds a global queue per family of workers and cuts the producers sharing one"
        )
    } else {
        "the bounded queue is kept".to_owned()
    };
    let fitting = &c[fields::C3_FITTING];
    let run = &fitting[fields::RUN];
    let worst_fitting = worst_of(run);
    let verdict = if fitting.is_null() {
        "not measured: C has no series that fits the processors".to_owned()
    } else if fitting[fields::FITS] != json!(true) {
        format!(
            "not readable: on {} processors, one producer and one consumer do not fit; the series at {C3_PRODUCERS} producers says: {many_verdict}",
            fitting[fields::PROCESSORS]
        )
    } else if !posed(run) {
        not_posed_said("the fitting series of C3")
    } else if !readable_run(run) {
        "indicative: the p99.9 of the fitting series cannot be read; no verdict".to_owned()
    } else {
        match worst_fitting {
            Some(w) if w > QUEUE_P999_NS && worst > QUEUE_P999_NS => format!(
                "the fitting series misses {limit_us} µs, and the series at {C3_PRODUCERS} producers too: the rule applies, the design adds a global queue per family of workers and cuts the producers sharing one"
            ),
            Some(w) if w > QUEUE_P999_NS => format!(
                "the fitting series misses {limit_us} µs, the series at {C3_PRODUCERS} producers does not: published, the rule not applied, the bounded queue is kept"
            ),
            Some(_) if worst > QUEUE_P999_NS => format!(
                "the fitting series holds {limit_us} µs: the miss came with more threads than processors; the rule stays a candidate, not applied, the bounded queue is kept"
            ),
            Some(_) => "both series hold the budget: the bounded queue is kept".to_owned(),
            None => "not measured: the fitting series lacks its figures".to_owned(),
        }
    };
    json!({
        fields::PRODUCERS: C3_PRODUCERS,
        WORST_P999: worst,
        fields::VERDICT: verdict,
        "verdict_at_the_producers": many_verdict,
        "fitting_series": (!fitting.is_null()).then(|| json!({
            fields::PROCESSORS: fitting[fields::PROCESSORS],
            fields::FITS: fitting[fields::FITS],
            fields::PRODUCERS: run[fields::PRODUCERS],
            fields::CONSUMERS: run[fields::CONSUMERS],
            WORST_P999: worst_fitting,
        })),
        fields::READING: "a push is timed alone; the refusals of a full queue and the wait for room are published apart, read by no rule",
    })
}

fn queues(c: &Value) -> Value {
    let Some(c1) = c[fields::C1_WORKER_AND_STEALERS].as_array() else {
        return not_measured("part C did not run");
    };
    let sizes = bench_runner::joined(&C1_RULE_SIZES, ", ");
    let in_rule = |x: &Value| {
        x[fields::ITEMS_PER_FRAME]
            .as_u64()
            .is_some_and(|n| C1_RULE_SIZES.contains(&n))
    };
    let read: Vec<&Value> = c1.iter().filter(|x| in_rule(x)).collect();
    // The series the rule reads where a class was not posed as asked.
    let mut unposed: Vec<String> = read
        .iter()
        .filter(|x| !posed(x))
        .map(|x| format!("C1 n={}", x[fields::ITEMS_PER_FRAME]))
        .collect();
    let c1_allocates = read.iter().any(|x| {
        x[fields::ALLOCATIONS_STEADY][fields::FRAMES_WITH_ALLOCATIONS]
            .as_u64()
            .is_some_and(|f| f > 0)
    });
    let c2 = c[fields::C2_INJECTOR].as_array();
    unposed.extend(
        c2.into_iter()
            .flatten()
            .filter(|x| !posed(x))
            .map(|x| format!("C2 p={}", x[fields::PRODUCERS])),
    );
    let c2_allocates = c2.is_some_and(|runs| {
        !runs.is_empty()
            && runs.iter().all(|x| {
                x[fields::ALLOCATIONS_PER_1000_ITEMS]
                    .as_f64()
                    .is_some_and(|a| a > 0.0)
            })
    });
    let by_items: Vec<Value> = c1
        .iter()
        .map(|x| {
            json!({
                fields::ITEMS_PER_FRAME: x[fields::ITEMS_PER_FRAME],
                "read_by_the_rule": in_rule(x),
                fields::FRAMES_WITH_ALLOCATIONS: x[fields::ALLOCATIONS_STEADY][fields::FRAMES_WITH_ALLOCATIONS],
                ALLOCATIONS_PER_FRAME_MEAN: x[fields::ALLOCATIONS_STEADY][fields::PER_FRAME][fields::MEAN],
            })
        })
        .collect();
    let c2_by_producers: Vec<Value> = c2
        .into_iter()
        .flatten()
        .map(|x| json!({ fields::PRODUCERS: x[fields::PRODUCERS], fields::ALLOCATIONS_PER_1000_ITEMS: x[fields::ALLOCATIONS_PER_1000_ITEMS] }))
        .collect();
    // Each figure of C1 carries the cost of its reads of the clock, whose mean the probe measured
    // in the thread that timed it, at its class and by one function for all, before the start,
    // the gaps of an interruption left out (`kept_mean`); it is taken off the figures the
    // engine's queue is read against. A steal carries one pair; a frame's pushes share one
    // (start to pushed), so a push carries its mean ÷ n; a frame's pops share one (pushed to
    // done), so a pop carries its mean ÷ the items popped per frame that popped.
    let less = |value: Option<f64>, clock: Option<f64>| value.zip(clock).map(|(v, k)| v - k);
    let thresholds: Vec<Value> = c1
        .iter()
        .map(|x| {
            let owner_clock = x[fields::OWNER_CLOCK_OVERHEAD_NS][fields::KEPT_MEAN].as_f64();
            let steal_clock = x[fields::STEAL_CLOCK_OVERHEAD_NS][fields::KEPT_MEAN].as_f64();
            let popped_per_frame = x[fields::POPPED_KEPT]
                .as_f64()
                .zip(x[fields::POP_FRAMES_KEPT].as_f64().filter(|f| *f > 0.0))
                .map(|(items, frames)| items / frames);
            let push_clock = owner_clock
                .zip(x[fields::ITEMS_PER_FRAME].as_f64())
                .map(|(k, n)| k / n);
            let pop_clock = owner_clock.zip(popped_per_frame).map(|(k, p)| k / p);
            let push = x[fields::PUSH_NS_PER_ITEM][fields::P50].as_f64();
            let pop = x[fields::POP_NS_PER_ITEM][fields::P50].as_f64();
            let steal = x[fields::STEAL_SUCCESS_NS][fields::P50].as_f64();
            let push_less_clock = less(push, push_clock);
            let pop_less_clock = less(pop, pop_clock);
            let both = push.zip(pop).map(|(a, b)| a + b);
            let both_less_clock = push_less_clock.zip(pop_less_clock).map(|(a, b)| a + b);
            let steal_less_clock = less(steal, steal_clock);
            // The median of the push plus the pop of each packet, less the two clock costs: the
            // centre of the series whose spread is the noise of the sum, for DEC-130's reading.
            let per_packet_less_clock = less(
                x[fields::PUSH_PLUS_POP_NS_PER_ITEM][fields::P50].as_f64(),
                push_clock.zip(pop_clock).map(|(a, b)| a + b),
            );
            json!({
                fields::ITEMS_PER_FRAME: x[fields::ITEMS_PER_FRAME],
                fields::POSED: posed(x),
                "owner_clock_overhead_kept_mean_ns": owner_clock,
                "owner_clock_gaps_left_out": x[fields::OWNER_CLOCK_OVERHEAD_NS][fields::LEFT_OUT],
                "steal_clock_overhead_kept_mean_ns": steal_clock,
                "steal_clock_gaps_left_out": x[fields::STEAL_CLOCK_OVERHEAD_NS][fields::LEFT_OUT],
                "push_p50_ns": push,
                "push_p50_less_the_clock_ns": push_less_clock,
                "pop_p50_ns": pop,
                "pop_p50_less_the_clock_ns": pop_less_clock,
                "push_plus_pop_p50_ns": both,
                "push_plus_pop_p50_less_the_clock_ns": both_less_clock,
                "steal_success_p50_ns": steal,
                "steal_success_p50_less_the_clock_ns": steal_less_clock,
                // DEC-130: no margin; C1's medians, less the clock, and the spreads the noise is
                // read on (the engine's queue's own spread is the announced bench's). The push
                // plus the pop is the median of the sums per packet, from the same series as its
                // spread.
                "dec_130": {
                    "c1_push_plus_pop_per_packet_p50_less_the_clock_ns": per_packet_less_clock,
                    "c1_steal_success_p50_less_the_clock_ns": steal_less_clock,
                    "c1_iqr_ns": {
                        fields::PUSH: x[fields::PUSH_NS_PER_ITEM][fields::IQR],
                        fields::POP: x[fields::POP_NS_PER_ITEM][fields::IQR],
                        "push_plus_pop": x[fields::PUSH_PLUS_POP_NS_PER_ITEM][fields::IQR],
                        fields::STEAL_SUCCESS: x[fields::STEAL_SUCCESS_NS][fields::IQR],
                    },
                },
            })
        })
        .collect();
    // C2 and C3, per operation: the medians of the packets' means, with and without the clock;
    // published beside the step of the clock, read by no rule.
    let shared = |queue: &str, runs: Option<&Vec<Value>>| -> Vec<Value> {
        runs.into_iter()
            .flatten()
            .map(|x| {
                let per = &x[fields::PER_OPERATION];
                let of = |outcome: &str| {
                    json!({
                        "p50_ns": per[outcome][fields::PER_PACKET_NS][fields::P50],
                        fields::P50_LESS_THE_CLOCK_NS: per[outcome][fields::P50_LESS_THE_CLOCK_NS],
                        "single_operation_p50_ns": x[format!("{outcome}_ns")][fields::P50],
                    })
                };
                json!({
                    fields::QUEUE: queue,
                    fields::PRODUCERS: x[fields::PRODUCERS],
                    fields::PUSH: of(fields::PUSH),
                    fields::POP_ITEM: of(fields::POP_ITEM),
                })
            })
            .collect()
    };
    let mut per_operation = shared("C2", c2);
    per_operation.extend(shared(
        "C3",
        c[fields::C3_ARRAY_QUEUE][fields::RUNS].as_array(),
    ));
    let verdict = if read.is_empty() {
        format!("not measured: C1 has no series at {sizes} items")
    } else if !unposed.is_empty() {
        not_posed_said(&format!("the series {}", unposed.join(", ")))
    } else if c1_allocates && c2_allocates {
        "the work-stealing queue and the injector allocate in steady state: the design keeps its own fixed queue and its bounded global queue".to_owned()
    } else {
        "no steady allocation where the demand expected one: crossbeam-deque is a candidate again for the local queue, to be decided by the announced bench".to_owned()
    };
    json!({
        fields::VERDICT: verdict,
        "c1_sizes_read": C1_RULE_SIZES,
        "c1_allocates_in_steady_state_where_it_must_grow": c1_allocates,
        "c2_allocates_for_every_producer_count": c2_allocates,
        "c1_steady_allocations": by_items,
        "c2_allocations": c2_by_producers,
        "thresholds_for_bench_ordonnanceur": thresholds,
        "dec_130_rule": dec_130_queue_rule(),
        "decided_by": DECIDED_BY_QUEUES,
        fields::CLOCK_STEP_NS: c[fields::CLOCK_STEP][fields::STEP_NS],
        "c2_c3_per_operation": per_operation,
        "c2_c3_reading": "the time per operation of C2 and C3 is the median of the means of full packets of operations of one outcome on one thread (published with and without the mean cost of a pair of reads of the clock); a single operation reads a multiple of the clock's step (clock_step_ns), its median published beside; the p99.9 of C3 is read on single operations",
        "c3": bounded_queue(c),
        fields::RULE: format!(
            "C1 allocates if at least one allocation falls on the frames kept at {sizes} items (the other sizes published without a verdict); the design keeps its own queues if C1 allocates and C2 does for every producer count; the engine's fixed queue must not be slower than C1 beyond the noise (DEC-130), per item and per steal, each read per full packet of frames, less the mean cost of the reads of the clock each carries, measured in the threads that timed, its gaps above the probe's cut (cut_ns) left out as interruptions (C1's figures with that cost published beside)"
        ),
    })
}

/// The figures of `load` in a part D run.
fn load_of<'a>(run: &'a Value, load: &str) -> Option<&'a Value> {
    run[fields::LOADS]
        .as_array()?
        .iter()
        .find(|l| l[fields::LOAD] == load)
}

/// The runs of a part D result the library made, and those it could not make (`not_run`: forte
/// past the members its pool holds).
fn made_runs(d: &Value) -> Option<(Vec<&Value>, Vec<&Value>)> {
    let runs = d[fields::RUNS].as_array()?;
    Some(runs.iter().partition(|r| r.get(fields::NOT_RUN).is_none()))
}

/// Whether a run of a task library is comparable: each of its pool's threads that a readback saw
/// reads back the driver's class, the engine's for its frame workers, and each thread a posing
/// pass, a broadcast or a hook was to reach posed it (a run without the count is not).
fn is_comparable(run: &Value) -> bool {
    run[fields::POOL_THREADS_IN_ANOTHER_CLASS].as_u64() == Some(0)
}

/// The thread counts of `runs`, sorted, each once.
fn thread_counts(runs: &[&Value]) -> Vec<u64> {
    let mut counts: Vec<u64> = runs
        .iter()
        .filter_map(|r| r[fields::THREADS].as_u64())
        .collect();
    counts.sort_unstable();
    counts.dedup();
    counts
}

/// The bars of part D, its efficiency read at `efficiency_threads` threads.
fn speed_bar(d: &Value, efficiency_threads: Option<u64>) -> Value {
    speed_bar_of(d, efficiency_threads, false).0
}

/// What makes a run of a task library comparable, as the readings write it.
const COMPARABLE: &str = "a candidate is comparable when every thread of its pool that a readback saw reads back the class of the engine's frame workers, interactive (0), before the timed frames and after; for chili, forte and bevy_tasks, every thread its posing pass, its broadcast or its hook was to reach posed too; the bars and the efficiency read the comparable ones only";

/// The bars of part D, or of D2nd (`second`), the efficiency read at `efficiency_threads`
/// threads; the comparable runs of the task libraries, which the bars read; and whether the bars
/// are published (every run posed its class, a comparable run left).
fn speed_bar_of(
    d: &Value,
    efficiency_threads: Option<u64>,
    second: bool,
) -> (Value, Vec<&Value>, bool) {
    let part = if second { "D2nd" } else { "part D" };
    let Some((runs, not_run)) = made_runs(d) else {
        return (
            not_measured(&format!("{part} gave no runs")),
            Vec::new(),
            false,
        );
    };
    let (sequential, all_parallel): (Vec<&Value>, Vec<&Value>) = runs
        .iter()
        .copied()
        .partition(|r| r[fields::CANDIDATE] == SEQUENTIAL);
    let sequential = sequential.first().copied();
    // The comparable candidates; the others are set apart, their figures published beside.
    let (parallel, set_apart): (Vec<&Value>, Vec<&Value>) =
        all_parallel.into_iter().partition(|r| is_comparable(r));
    let not_comparable: Vec<Value> = set_apart.iter().map(|r| not_comparable(r)).collect();
    // The runs where the driver did not pose its class as asked.
    let unposed: Vec<String> = runs
        .iter()
        .filter(|r| !posed(r))
        .map(|r| run_name(r))
        .collect();
    let counts = thread_counts(&parallel);
    let mut bars = Vec::new();
    for load in LOADS {
        for &t in &counts {
            let entries: Vec<(String, f64, f64, f64)> = parallel
                .iter()
                .filter(|r| r[fields::THREADS].as_u64() == Some(t))
                .filter_map(|r| {
                    let l = load_of(r, load)?;
                    Some((
                        r[fields::CANDIDATE].as_str()?.to_owned(),
                        l[fields::FRAME_NS][fields::P50].as_f64()?,
                        l[fields::FRAME_NS][fields::P99].as_f64()?,
                        l[fields::ALLOCATIONS_PER_FRAME][fields::MEAN]
                            .as_f64()
                            .unwrap_or(f64::NAN),
                    ))
                })
                .collect();
            if entries.is_empty() {
                continue;
            }
            let best_p50 = entries.iter().min_by(|a, b| a.1.total_cmp(&b.1));
            let best_p99 = entries.iter().min_by(|a, b| a.2.total_cmp(&b.2));
            bars.push(json!({
                fields::LOAD: load,
                fields::THREADS: t,
                "best_p50": best_p50.map(|e| json!({ fields::CANDIDATE: e.0, fields::FRAME_NS: e.1 })),
                "best_p99": best_p99.map(|e| json!({ fields::CANDIDATE: e.0, fields::FRAME_NS: e.2 })),
                ALLOCATIONS_PER_FRAME_MEAN: entries.iter().map(|e| json!({ fields::CANDIDATE: e.0, fields::MEAN: e.3 })).collect::<Vec<_>>(),
            }));
        }
    }
    let efficiency: Vec<Value> = efficiency_threads
        .into_iter()
        .flat_map(|t| {
            parallel
                .iter()
                .filter(move |r| r[fields::THREADS].as_u64() == Some(t))
                .flat_map(move |&r| {
                    LOADS.into_iter().filter_map(move |load| {
                        let own = load_of(r, load)?[fields::FRAME_NS][fields::P50].as_f64()?;
                        let alone =
                            load_of(sequential?, load)?[fields::FRAME_NS][fields::P50].as_f64()?;
                        Some(json!({
                            fields::CANDIDATE: r[fields::CANDIDATE],
                            fields::LOAD: load,
                            fields::THREADS: t,
                            "efficiency": alone / own / t as f64,
                        }))
                    })
                })
        })
        .collect();
    let published = unposed.is_empty() && !parallel.is_empty();
    let verdict = if !unposed.is_empty() {
        format!(
            "{}; the bars are published beside, no bar is set",
            not_posed_said(&format!("the runs {}", unposed.join(", ")))
        )
    } else if parallel.is_empty() {
        format!(
            "not measured: no comparable candidate run of a task library remains in {part} ({}; {COMPARABLE}), the sequential witness being no bar alone; the figures of those set apart are published beside (not_comparable), no bar is set",
            fields::POOL_THREADS_IN_ANOTHER_CLASS
        )
    } else {
        let apart = if set_apart.is_empty() {
            String::new()
        } else {
            format!(
                "; set apart, not comparable, their figures published beside: {}",
                set_apart
                    .iter()
                    .map(|r| run_name(r))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        format!(
            "published: the engine's scheduler must do at least as well as the best comparable candidate on D1 to D4 (p50 and p99), with zero allocation per frame, in the announced bench{apart}"
        )
    };
    let mut read = json!({
        fields::VERDICT: verdict,
        "bars": bars,
        "efficiency": efficiency,
        "efficiency_threads": efficiency_threads,
        "not_comparable": not_comparable,
        fields::NOT_RUN: not_run.iter().map(|r| json!({ fields::CANDIDATE: r[fields::CANDIDATE], fields::THREADS: r[fields::THREADS], fields::WHY: r[fields::NOT_RUN] })).collect::<Vec<_>>(),
        "comparable": COMPARABLE,
        "decided_by": if second { DECIDED_BY } else { "the agent conducting P1, to be confirmed by the architect of ordonnanceur.md" },
    });
    // chili's heartbeat thread, beside its workers (comparable on its workers only), when a run of
    // chili is there: only chili's runs carry its class.
    if let Some(class) = runs
        .iter()
        .find_map(|r| r[fields::POSING_PASSES][fields::HEARTBEAT_THREAD_CLASS].as_str())
    {
        read[fields::HEARTBEAT_THREAD_CLASS] = json!(class);
        read["heartbeat_thread"] = json!(
            "chili's heartbeat thread runs no leaf and chili 0.2.1 gives no hook on it: it is neither posed nor read back, and stays in the default class; chili is comparable on its workers"
        );
    }
    (read, parallel, published)
}

/// The best frame p50 of a group of libraries, among the comparable runs at `threads` threads,
/// on `load`: its candidate, its p50, its interquartile range, its p99.
fn best_of(
    runs: &[&Value],
    group: &[&str],
    load: &str,
    threads: u64,
) -> Option<(String, f64, f64, f64)> {
    runs.iter()
        .filter(|r| {
            r[fields::THREADS].as_u64() == Some(threads)
                && r[fields::CANDIDATE]
                    .as_str()
                    .is_some_and(|c| group.contains(&c))
        })
        .filter_map(|r| {
            let frame = &load_of(r, load)?[fields::FRAME_NS];
            Some((
                r[fields::CANDIDATE].as_str()?.to_owned(),
                frame[fields::P50].as_f64()?,
                frame[fields::IQR].as_f64()?,
                frame[fields::P99].as_f64()?,
            ))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Q-S6 of the second pass: the bars of D2nd, over the four libraries, and whether those of the
/// second pass raise them (DEC-130); the efficiency read at the cores of the fastest level.
fn speed_bar_second_pass(d: &Value) -> Value {
    if d.is_null() {
        return not_measured("D2nd did not run");
    }
    let fast = d[fields::THREADS_RESOLVED][fields::FASTEST_LEVEL_CORES].as_u64();
    // The bars are published only when every run posed its class: otherwise no reading.
    let (mut read, comparable, published) = speed_bar_of(d, fast, true);
    let counts = thread_counts(&comparable);
    let mut compared = Vec::new();
    let mut raised = Vec::new();
    for load in LOADS {
        for &t in &counts {
            let (Some(first), Some(second)) = (
                best_of(&comparable, &FIRST_PASS_LIBRARIES, load, t),
                best_of(&comparable, &SECOND_PASS_LIBRARIES, load, t),
            ) else {
                continue;
            };
            let (gap, noise) = noise_read(
                (first.1, first.2),
                (second.1, second.2),
                ["first_pass", "second_pass"],
                "frame_ns_iqr",
                Figures::Durations,
            );
            let beyond = told(gap);
            let raises = beyond && second.1 < first.1;
            if raises {
                raised.push(format!("{load} at {t} threads ({})", second.0));
            }
            compared.push(json!({
                fields::LOAD: load,
                fields::THREADS: t,
                "best_of_the_first_pass": { fields::CANDIDATE: first.0, "frame_ns_p50": first.1, "frame_ns_p99": first.3 },
                "best_of_the_second_pass": { fields::CANDIDATE: second.0, "frame_ns_p50": second.1, "frame_ns_p99": second.3 },
                "noise": noise,
                "second_pass_raises_the_bar_beyond_the_noise": raises,
            }));
        }
    }
    let dec_130 = if !published {
        "not read: the bars of D2nd are not published (verdict)".to_owned()
    } else if compared.is_empty() {
        "not read: no load and thread count with a comparable run of each pass".to_owned()
    } else if raised.is_empty() {
        "the libraries of the second pass raise the bar beyond the noise nowhere: the p50 bar stays that of rayon-core and chili".to_owned()
    } else {
        format!(
            "the libraries of the second pass raise the p50 bar beyond the noise at: {}",
            raised.join(", ")
        )
    };
    read["second_pass"] = json!({
        "first_pass_libraries": FIRST_PASS_LIBRARIES,
        "second_pass_libraries": SECOND_PASS_LIBRARIES,
        "compared": compared,
        "dec_130": dec_130,
    });
    read["dec_130_rule"] = json!(dec_130_bar_rule());
    read[fields::RULE] = json!(
        "the demand's rule of part D on the four libraries: the bar is, for each load, each thread count and each centile, the best time of the comparable candidates (bars); the engine's scheduler must do at least as well, with zero allocation per frame, in the announced bench; in the noise, no change of choice (DEC-102, capable); the efficiency is read at the cores of the fastest level (DEC-148)"
    );
    read
}

/// The figures of one series of C4 or C5, as the rule reads them.
fn stealing_row(part: &str, s: &Value) -> Value {
    let op = |kind: &str| {
        s[fields::OPERATIONS][kind][fields::PER_FRAME_MEAN_LESS_THE_CLOCK][fields::P50].clone()
    };
    let allocating = s[fields::ALLOCATIONS_STEADY][fields::FRAMES_WITH_ALLOCATIONS].as_u64();
    json!({
        fields::PART: part,
        fields::QUEUE: s[fields::QUEUE],
        fields::WAY: s[fields::WAY],
        fields::BLOCKS_PER_PARTICIPANT: s[fields::BLOCKS_PER_PARTICIPANT],
        fields::TASKS_PER_FRAME: s[fields::TASKS_PER_FRAME],
        fields::PARTICIPANTS: s[fields::PARTICIPANTS],
        fields::FRAME_NS: { fields::P50: s[fields::FRAME_NS][fields::P50], fields::P99: s[fields::FRAME_NS][fields::P99], fields::IQR: s[fields::FRAME_NS][fields::IQR] },
        fields::FRAMES_WITH_ALLOCATIONS: allocating,
        ALLOCATES_IN_STEADY_STATE: allocating.is_none_or(|n| n > 0),
        "less_the_clock_p50_ns": {
            fields::PUSH: op(fields::PUSH), fields::POP: op(fields::POP),
            fields::STEAL_SUCCESS: op(fields::STEAL_SUCCESS), fields::STEAL_EMPTY: op(fields::STEAL_EMPTY),
        },
        fields::EMPTY_STEAL_SHARE: s[fields::EMPTY_STEAL_SHARE],
    })
}

/// Q-S5 of the second pass (T-NON-11): C4 and C5, admissibility, the reading of C4, the times
/// that join the bar of C.
fn stealing(c4: &Value, c5: &Value) -> Value {
    if c4.is_null() && c5.is_null() {
        return not_measured("C4 and C5 did not run");
    }
    fn series(part: &Value) -> &[Value] {
        part[fields::SERIES]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
    }
    let (c4_series, c5_series) = (series(c4), series(c5));
    // A series where a class was not posed, or an item was not taken once, is not the series it
    // says: published, marked, read by no rule.
    let is_broken = |s: &Value| !posed(s) || s[fields::EVERY_ITEM_TAKEN_ONCE] != json!(true);
    let rows: Vec<Value> = c4_series
        .iter()
        .map(|s| (fields::C4, s))
        .chain(c5_series.iter().map(|s| (fields::C5, s)))
        .map(|(part, s)| {
            let mut row = stealing_row(part, s);
            row["set_apart"] = json!(is_broken(s));
            row
        })
        .collect();
    let broken: Vec<String> = c4_series
        .iter()
        .chain(c5_series)
        .filter(|s| is_broken(s))
        .map(|s| {
            format!(
                "{} {}{} p={}",
                s[fields::LOAD].as_str().unwrap_or("?"),
                s[fields::QUEUE].as_str().unwrap_or("?"),
                s[fields::WAY]
                    .as_str()
                    .map_or(String::new(), |w| format!(" {w}")),
                s[fields::PARTICIPANTS]
            )
        })
        .collect();
    // Admissibility, by part (and way) and queue, on the series not set apart: one allocation on
    // the frames kept is enough.
    let mut admissibility: Vec<(Value, bool)> = Vec::new();
    for row in rows.iter().filter(|r| r["set_apart"] != json!(true)) {
        let key = json!({ fields::PART: row[fields::PART], fields::WAY: row[fields::WAY], fields::QUEUE: row[fields::QUEUE] });
        let allocates = row[ALLOCATES_IN_STEADY_STATE] == json!(true);
        match admissibility.iter_mut().find(|(k, _)| *k == key) {
            Some((_, any)) => *any |= allocates,
            None => admissibility.push((key, allocates)),
        }
    }
    let admissibility: Vec<Value> = admissibility
        .into_iter()
        .map(|(mut key, allocates)| {
            key[ALLOCATES_IN_STEADY_STATE] = json!(allocates);
            key["admissible_as_the_engines_local_queue"] = json!(!allocates);
            key
        })
        .collect();
    // DEC-130 on C4, for information: one form against the other, at each B and each count, the
    // series set apart left out. A size the rule reads without a series of Chase and Lev is
    // missing.
    let mut compared = Vec::new();
    let mut missing = Vec::new();
    let figures = |s: &Value| {
        if is_broken(s) {
            return None;
        }
        written_p50_iqr(&s[fields::FRAME_NS])
    };
    for b in C4_RULE_BLOCKS {
        let of_size = |s: &&Value, queue: &str| {
            s[fields::QUEUE] == queue && s[fields::BLOCKS_PER_PARTICIPANT].as_u64() == Some(b)
        };
        let chase_lev_series: Vec<&Value> =
            c4_series.iter().filter(|s| of_size(s, CHASE_LEV)).collect();
        if chase_lev_series.is_empty() {
            missing.push(b);
        }
        for series in chase_lev_series {
            let p = &series[fields::PARTICIPANTS];
            let fixed = c4_series
                .iter()
                .find(|s| of_size(s, FIXED_CAPACITY) && s[fields::PARTICIPANTS] == *p)
                .and_then(figures);
            let (Some(chase_lev), Some(fixed)) = (figures(series), fixed) else {
                continue;
            };
            let (gap, noise) = noise_read(
                chase_lev,
                fixed,
                [CHASE_LEV, FIXED_CAPACITY],
                "frame_ns_iqr",
                Figures::Durations,
            );
            let beyond = told(gap);
            // Durations, no step of the clock: never below it, so not beyond is in the noise.
            let reading = if !beyond {
                IN_THE_NOISE.to_owned()
            } else if fixed.0 < chase_lev.0 {
                format!("{FIXED_CAPACITY} faster beyond the noise")
            } else {
                format!("{CHASE_LEV} faster beyond the noise")
            };
            compared.push(json!({
                fields::BLOCKS_PER_PARTICIPANT: b,
                fields::PARTICIPANTS: p,
                "frame_ns_p50": { CHASE_LEV: chase_lev.0, FIXED_CAPACITY: fixed.0 },
                "noise": noise,
                "dec_130": reading,
            }));
        }
    }
    let verdict = if c4.is_null() {
        "not measured: C4 did not run".to_owned()
    } else if !missing.is_empty() {
        format!(
            "not read: C4 has no series of {CHASE_LEV} at {} blocks",
            bench_runner::joined(&missing, ", ")
        )
    } else if !broken.is_empty() {
        format!(
            "not measured: a class was not posed as asked, or an item was not taken once, in {}",
            broken.join(", ")
        )
    } else {
        format!(
            "no block-based work-stealing queue is published in Rust (search_for_a_block_queue): C4 and C5 publish the other forms, {CHASE_LEV} (Chase and Lev) and {FIXED_CAPACITY} (fixed capacity); rule 2 has no block queue to read, the comparison waits for bench/ordonnanceur (ordonnanceur.md §12) and T-NON-11 is neither confirmed nor reopened here; admissibility by part and queue in admissibility; the times of C4 and C5 join the bar of C (series)"
        )
    };
    json!({
        fields::VERDICT: verdict,
        "search_for_a_block_queue": BLOCK_QUEUE_SEARCH,
        "admissibility": admissibility,
        "c4_compared": compared,
        "dec_130_rule": DEC_130_STEALING_RULE,
        "decided_by": DECIDED_BY_STEALING,
        fields::SERIES: rows,
        "series_set_apart": broken,
        fields::RULE: "1. a form that allocates in steady state (one allocation on the frames kept) cannot be the engine's local queue: its speed is published, it does not enter the rule; 2. on C4, in the noise, Chase and Lev stays (T-NON-11); a block queue admissible and faster beyond the noise reopens T-NON-11; 3. C5 is published: a gain on C5 alone does not change the engine's queue; 4. the times of C4 and C5 join the bar of C: the engine's fixed queue, in bench/ordonnanceur, must match them",
    })
}

/// A run of part D by its candidate and its thread count, for the texts.
fn run_name(run: &Value) -> String {
    format!(
        "{} at {} threads",
        run[fields::CANDIDATE].as_str().unwrap_or("?"),
        run[fields::THREADS]
    )
}

/// A run set apart from the bars of Q-S6, a thread of its pool in another class than the
/// driver's: its figures, the classes read, and why.
fn not_comparable(run: &Value) -> Value {
    let classes = |key: &str| {
        run[key][fields::CLASSES]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|c| *c != INTERACTIVE)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let mut others = classes(fields::POOL_CLASSES_READ);
    others.extend(classes(fields::POOL_CLASSES_READ_AT_END));
    // A thread no posing pass reached stays in the class it was made in: the default one.
    if run[fields::POOL_THREADS_NOT_POSED]
        .as_u64()
        .is_some_and(|n| n > 0)
    {
        others.push(fields::DEFAULT.to_owned());
    }
    others.sort_unstable();
    others.dedup();
    let label = if others.is_empty() {
        "classes not read, not comparable".to_owned()
    } else {
        format!("{} class, not comparable", others.join(", "))
    };
    let frames: Vec<Value> = LOADS
        .into_iter()
        .filter_map(|load| {
            let l = load_of(run, load)?;
            Some(json!({ fields::LOAD: load, "frame_ns_p50": l[fields::FRAME_NS][fields::P50], "frame_ns_p99": l[fields::FRAME_NS][fields::P99] }))
        })
        .collect();
    json!({
        fields::CANDIDATE: run[fields::CANDIDATE],
        fields::THREADS: run[fields::THREADS],
        "label": label,
        fields::WHY: format!("a thread of its pool reads back another class than the driver's, the engine's for its frame workers ({}): its frames do not run in the class the engine's will", fields::POOL_THREADS_IN_ANOTHER_CLASS),
        fields::POOL_THREADS_IN_ANOTHER_CLASS: run[fields::POOL_THREADS_IN_ANOTHER_CLASS],
        fields::POOL_THREADS_NOT_POSED: run[fields::POOL_THREADS_NOT_POSED],
        fields::POOL_CLASSES_READ: run[fields::POOL_CLASSES_READ],
        fields::POOL_CLASSES_READ_AT_END: run[fields::POOL_CLASSES_READ_AT_END],
        fields::FRAMES: frames,
    })
}

fn reread(e: &Value) -> Value {
    let costs = &e[fields::COSTS];
    if costs.is_null() {
        return not_measured("part E did not run");
    }
    let full = costs[fields::FULL_REREAD][fields::MICROSECONDS][fields::P99].as_f64();
    let key =
        costs[fields::SYSCTL_PERFLEVEL0_LOGICALCPU][fields::MICROSECONDS][fields::P99].as_f64();
    let verdict = match (full, key) {
        (Some(f), _) if f <= REREAD_P99_US => format!("{REREAD_INTERVAL_MS} ms, the full reading"),
        (_, Some(k)) if k <= REREAD_P99_US => format!(
            "{REREAD_INTERVAL_MS} ms for hw.perflevel0.logicalcpu alone; the rest on command"
        ),
        (Some(_), Some(_)) => format!("{SLOW_REREAD_INTERVAL_MS} ms"),
        _ => bench_runner::NOT_MEASURED.to_owned(),
    };
    json!({
        fields::VERDICT: verdict,
        "full_reread_p99_us": full,
        "perflevel0_logicalcpu_p99_us": key,
        fields::RULE: format!(
            "{REREAD_INTERVAL_MS} ms if the full reading costs at most {REREAD_P99_US} µs at p99; otherwise hw.perflevel0.logicalcpu alone at that cadence; if even it costs more than {REREAD_P99_US} µs, {SLOW_REREAD_INTERVAL_MS} ms"
        ),
    })
}

fn low_power(e2: &Value) -> Value {
    if e2.is_null() {
        return not_measured("E2 runs by a command of its own, the low power mode on (README.md)");
    }
    let now = &e2[fields::TOPOLOGY][fields::VALUES];
    let before = &e2["main_values"];
    let keys = [
        bench_runner::PERFORMANCE_LOGICAL_CORES_KEY,
        "hw.perflevel0.logicalcpu_max",
        "hw.perflevel1.logicalcpu",
    ];
    let compared: Vec<Value> = keys
        .iter()
        .map(|k| json!({ "key": k, "main": before[k], "low_power": now[k] }))
        .collect();
    let active = (
        &before[fields::ENERGY][fields::ACTIVE_PROCESSORS],
        &now[fields::ENERGY][fields::ACTIVE_PROCESSORS],
    );
    let changed =
        !before.is_null() && (keys.iter().any(|k| before[k] != now[k]) || active.0 != active.1);
    json!({
        fields::VERDICT: if before.is_null() {
            "the main result was not found: the values are published without comparison"
        } else if changed {
            "the low power mode changes the cores available: the reread follows it"
        } else {
            "the low power mode does not change the number of cores available: the design says so, and the reread keeps the thermal state for the log"
        },
        "low_power_mode_read": now[fields::ENERGY][fields::LOW_POWER_MODE],
        "compared": compared,
        fields::ACTIVE_PROCESSORS: { "main": active.0, "low_power": active.1 },
    })
}

fn weight(f: &Value) -> Value {
    let Some(variants) = f["variants"].as_array() else {
        return not_measured("part F did not run");
    };
    let cold = |name: &str| {
        variants
            .iter()
            .find(|v| v["variant"].as_str().is_some_and(|n| n.starts_with(name)))
            .and_then(|v| v["cold_build_seconds"][fields::P50].as_f64())
    };
    let added = cold("c-").zip(cold("a-")).map(|(c, a)| c - a);
    json!({
        fields::VERDICT: match added {
            Some(s) if s > WEIGHT_COLD_SECONDS => format!("the dependencies add more than {WEIGHT_COLD_SECONDS} s to a cold build: the design signals it in the report of P1"),
            Some(_) => "published".to_owned(),
            None => bench_runner::NOT_MEASURED.to_owned(),
        },
        "cold_seconds_added_by_c_over_a_p50": added,
        "cold_seconds_added_by_b_over_a_p50": cold("b-").zip(cold("a-")).map(|(b, a)| b - a),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_noise_rule_is_the_shared_one_read_as_each_series_publishes() {
        let durations = Figures::Durations;
        assert!(!told(durations.gap((10.0, 1.0), (12.0, 0.5))));
        assert!(told(durations.gap((10.0, 1.0), (12.5, 0.5))));
        // The answer and the block published, from one reading.
        let (gap, block) = noise_read((10.0, 1.0), (12.5, 0.5), ["a", "b"], "iqrs", durations);
        assert_eq!(gap, Gap::FirstLower);
        assert_eq!(block["iqrs"], json!({ "a": 1.0, "b": 0.5 }));
        assert_eq!(block["noise_threshold"], 2.0);
        assert_eq!(block["gap"], 2.5);
        assert_eq!(block["read"], "the first lower beyond the noise");
        // Means a step of the clock apart, neither moving: read, no clock case.
        assert_eq!(
            Figures::Means.gap((41.0, 0.0), (83.0, 0.0)),
            Gap::FirstLower
        );
        // Speeds over slices of 200 µs timed by a clock of 41.67 ns: one step of a slice moves
        // 500 M iterations a second by about 104 k; a step apart, neither moving, is below the
        // clock; four steps apart (the published Q-S2) is read; without the clock, to the letter.
        let speeds = Figures::Speeds(Some((125.0 / 3.0, 200_000.0)));
        assert!(
            speeds
                .tick(5e8, 5e8)
                .is_some_and(|t| (t - 104_166.7).abs() < 1.0)
        );
        assert_eq!(
            speeds.gap((5e8, 0.0), (5e8 - 104_000.0, 0.0)),
            Gap::BelowTheClock
        );
        assert_eq!(
            speeds.gap((5e8, 0.0), (5e8 - 417_000.0, 0.0)),
            Gap::SecondLower
        );
        assert_eq!(
            Figures::Speeds(None).gap((5e8, 0.0), (5e8 - 104_000.0, 0.0)),
            Gap::SecondLower
        );
        // The rule as the result writes it: the common words, then this bench's readings.
        assert!(noise_rule().starts_with(&noise_rule_text_with_the_clock()));
    }

    /// A part A result of `runs`, its operative calibration posed.
    fn part_a(runs: Value) -> Value {
        json!({ "method_operative": true, "runs": runs,
            "calibrations": [{ "operative": true, "figures": { "pose_failures": 0 } }] })
    }

    #[test]
    fn q_s1_reads_the_noise_on_the_p10s_of_the_threads() {
        // A gain of 12 %: the slices pooled spread by 8 (twice that covers the gap of 12), the
        // p10s of the 8 threads by 1: beyond the noise, the condition of the demand is met.
        let spread = |mut run: Value, iqr: f64| {
            run["roles"]["thread"]["pooled_iterations_per_second"]["iqr"] = json!(iqr);
            run
        };
        let a = part_a(json!([
            spread(mode("interactive", 8, 0.9, 100.0, 1.0), 8.0),
            spread(mode("round-robin-47", 8, 0.95, 112.0, 1.0), 8.0),
        ]));
        let v = frame_class(&a);
        assert_eq!(v["read"], "the interactive p10s lower beyond the noise");
        assert_eq!(v["dec_130"]["round_robin_meets_the_condition"], true);
        assert_eq!(v["noise"]["noise_threshold"], 2.0);
        assert_eq!(v["noise"]["gap"], 12.0);
        assert_eq!(v["thread_p10s"]["round_robin_47"]["count"], 8);
        assert_eq!(v["pooled_slices_not_read"]["interactive"]["iqr"], 8.0);
        // The p10s of the threads spread by 7: twice that covers the gap, in the noise.
        let a = part_a(json!([
            mode("interactive", 8, 0.9, 100.0, 7.0),
            mode("round-robin-47", 8, 0.95, 112.0, 1.0),
        ]));
        let v = frame_class(&a);
        assert_eq!(v["read"], "in the noise");
        assert_eq!(v["dec_130"]["round_robin_meets_the_condition"], false);
        // Without the p10s of its threads, a run has no figures.
        let mut bare = mode("round-robin-47", 8, 0.95, 112.0, 1.0);
        bare["roles"]["thread"]["thread_p10_iterations_per_second"] = json!({ "count": 0 });
        let a = part_a(json!([mode("interactive", 8, 0.9, 100.0, 1.0), bare]));
        assert_eq!(frame_class(&a)["verdict"], bench_runner::NOT_MEASURED);
    }

    fn mode(mode: &str, threads: u64, share: f64, p10: f64, iqr: f64) -> Value {
        json!({ "mode": mode, "threads": threads, "pose_failures": 0, "roles": { "thread": {
            "thread_p10_iterations_per_second": { "count": threads, "p50": p10, "iqr": iqr },
            "classification": [{ "performance_share": share }],
            "pooled_iterations_per_second": { "p10": p10, "iqr": iqr },
        }}})
    }

    #[test]
    fn q_s1_publishes_and_keeps_interactive() {
        let a = part_a(json!([
            mode("interactive", 8, 0.9, 100.0, 1.0),
            mode("round-robin-47", 8, 0.95, 120.0, 1.0),
        ]));
        let v = frame_class(&a);
        assert_eq!(v["dec_130"]["round_robin_meets_the_condition"], true);
        let a = part_a(json!([
            mode("interactive", 8, 0.9, 100.0, 15.0),
            mode("round-robin-47", 8, 0.95, 120.0, 1.0),
        ]));
        assert_eq!(frame_class(&a)["read"], "in the noise");
        // The p10s a step of the clock apart, neither moving (rounded to the step): below the
        // clock's resolution, by the common rule, not « in the noise »; the noise block and the
        // field say the same, and the slice is published with the step.
        let mut rounded = part_a(json!([
            mode("interactive", 8, 0.9, 5e8, 0.0),
            mode("round-robin-47", 8, 0.95, 5e8 + 100_000.0, 0.0),
        ]));
        rounded["clock_step"] = json!({ "step_ns": 125.0 / 3.0 });
        rounded["slice_us"] = json!(200);
        let v = frame_class(&rounded);
        assert_eq!(v["read"], "below the clock's resolution");
        assert_eq!(v["noise"]["read"], "below the clock's resolution");
        assert_eq!(v["slice_us"], 200);
        assert_eq!(v["dec_130"]["round_robin_faster_beyond_the_noise"], false);
        assert_eq!(v["dec_130"]["round_robin_meets_the_condition"], false);
        assert_eq!(
            frame_class(&json!({ "method_operative": false }))["verdict"]
                .as_str()
                .map(|v| v.starts_with("method inoperative")),
            Some(true)
        );
    }

    fn frame_run(mode: &str, p50: f64, iqr: f64, progress: f64) -> Value {
        json!({ "mode": mode, "threads": 12, "pose_failures": 0, "roles": {
            "frame": {
                "thread_p50_iterations_per_second": { "count": 8, "p50": p50, "iqr": iqr },
                "pooled_iterations_per_second": { "p50": p50, "iqr": iqr },
            },
            "service": { "least_slices_per_second": progress },
        }})
    }

    /// The run of the frame threads alone beside `mix`.
    fn alone_beside(mix: &str, p50: f64) -> Value {
        let mut run = frame_run(FRAME_ALONE, p50, 0.1, 0.0);
        run["beside"] = json!(mix);
        run
    }

    #[test]
    fn q_s2_reads_each_mix_against_the_run_beside_it() {
        // The utility mix's run alone after it, the background's before it: each found by
        // `beside`, not by its place.
        let a = part_a(json!([
            frame_run(MIX_UTILITY, 100.1, 0.1, 0.0),
            alone_beside(MIX_UTILITY, 100.0),
            alone_beside(MIX_BACKGROUND, 50.0),
            frame_run(MIX_BACKGROUND, 49.0, 0.1, 2.0),
        ]));
        let v = service_class(&a);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|d| d.starts_with("in the noise: utility"))
        );
        assert_eq!(v["frame_p50_iterations_per_second"]["alone"], 100.0);
        assert_eq!(v["background"]["frame_slowdown"], 1.0 - 49.0 / 50.0);
        let a = part_a(json!([
            alone_beside(MIX_UTILITY, 100.0),
            frame_run(MIX_UTILITY, 90.0, 0.1, 0.0),
            alone_beside(MIX_BACKGROUND, 100.0),
            frame_run(MIX_BACKGROUND, 99.0, 0.1, 2.0),
        ]));
        assert_eq!(service_class(&a)["verdict"], "background");
        // A run alone that is not beside the mix is not read against it.
        let a = part_a(json!([
            frame_run(FRAME_ALONE, 100.0, 0.1, 0.0),
            frame_run(MIX_UTILITY, 98.0, 0.1, 0.0),
        ]));
        assert_eq!(service_class(&a)["verdict"], bench_runner::NOT_MEASURED);
    }

    #[test]
    fn q_s2_publishes_its_reading_by_dec_130() {
        // 2 % slower beyond the noise: whatever the gap (DEC-130), past the utility class,
        // background, its threads progressing; the verdict is that reading.
        let a = part_a(json!([
            frame_run(MIX_UTILITY, 98.0, 0.1, 0.0),
            alone_beside(MIX_UTILITY, 100.0),
            alone_beside(MIX_BACKGROUND, 100.0),
            frame_run(MIX_BACKGROUND, 100.0, 0.1, 2.0),
        ]));
        let v = service_class(&a);
        assert_eq!(v["verdict"], "background");
        assert_eq!(v["dec_130"], "background");
        assert!(
            v["dec_130_rule"]
                .as_str()
                .is_some_and(|r| r.starts_with("DEC-130"))
        );
        // Faster beside the service, and in the noise: utility.
        let faster = part_a(json!([
            frame_run(MIX_UTILITY, 102.0, 0.1, 0.0),
            alone_beside(MIX_UTILITY, 100.0),
        ]));
        assert!(
            service_class(&faster)["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with("utility"))
        );
        let noise = part_a(json!([
            frame_run(MIX_UTILITY, 99.9, 1.0, 0.0),
            alone_beside(MIX_UTILITY, 100.0),
        ]));
        assert!(
            service_class(&noise)["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with("in the noise"))
        );
        // The frame threads a step of the clock slower, neither range moving (the medians rounded
        // to the step): by the common rule with the clock's case, below the clock, the fallback;
        // to the letter, past the noise, background, its threads progressing.
        let mut rounded = part_a(json!([
            frame_run(MIX_UTILITY, 5e8 - 104_000.0, 0.0, 0.0),
            alone_beside(MIX_UTILITY, 5e8),
            alone_beside(MIX_BACKGROUND, 5e8),
            frame_run(MIX_BACKGROUND, 5e8, 0.0, 2.0),
        ]));
        if let Some(runs) = rounded["runs"].as_array_mut() {
            for run in runs {
                run["roles"]["frame"]["thread_p50_iterations_per_second"]["iqr"] = json!(0.0);
            }
        }
        rounded["clock_step"] = json!({ "step_ns": 125.0 / 3.0 });
        rounded["slice_us"] = json!(200);
        let v = service_class(&rounded);
        assert!(
            v["dec_130_with_the_clock_case"]
                .as_str()
                .is_some_and(|d| d.starts_with("below the clock's resolution"))
        );
        assert_eq!(
            v["noise_with_the_clock_case"]["read"],
            "below the clock's resolution"
        );
        // To the letter, without suffix: the reading, its block and its field say the same.
        assert_eq!(v["dec_130"], "background");
        assert_eq!(v["noise"]["read"], "the second lower beyond the noise");
        // The block to the letter shows the step and the gap in steps too, for information.
        assert!(
            v["noise"]["gap_in_clock_ticks"]
                .as_f64()
                .is_some_and(|g| (g - 1.0).abs() < 0.01)
        );
        assert_eq!(v["noise"]["clock_tick_read_by_the_rule"], false);
        assert_eq!(v["in_the_noise"], false);
    }

    /// A run of D2nd of `candidate` at `threads`, D1 only, its frame p50 and spread.
    fn d_run(candidate: &str, threads: u64, p50: f64, iqr: f64) -> Value {
        json!({ "candidate": candidate, "threads": threads, "pose_failures": 0,
            "pool_threads_in_another_class": 0,
            "loads": [{ "load": "D1", "frame_ns": { "p50": p50, "p99": p50 * 2.0, "iqr": iqr },
                "allocations_per_frame": { "mean": 0.0 } }] })
    }

    #[test]
    fn the_second_pass_reads_its_bar_on_four_libraries() {
        let d = json!({
            "threads_resolved": { "fastest_level_cores": 4 },
            "runs": [
                d_run(SEQUENTIAL, 1, 400.0, 1.0),
                d_run("rayon-core", 4, 120.0, 1.0),
                d_run("chili", 4, 150.0, 1.0),
                d_run("forte", 4, 100.0, 1.0),
                d_run("bevy-tasks", 4, 130.0, 1.0),
                d_run("rayon-core", 2, 200.0, 1.0),
                d_run("bevy-tasks", 2, 201.0, 1.0),
                json!({ "candidate": "forte", "threads": 40, "not_run": "at most 32" }),
            ],
        });
        let v = speed_bar_second_pass(&d);
        // forte sets the bar at 4 threads, beyond the noise; at 2, bevy_tasks is in it.
        assert_eq!(v["bars"][1]["best_p50"]["candidate"], "forte");
        let compared = v["second_pass"]["compared"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(compared.len(), 2);
        assert_eq!(
            compared[0]["second_pass_raises_the_bar_beyond_the_noise"],
            false
        );
        assert_eq!(
            compared[1]["second_pass_raises_the_bar_beyond_the_noise"],
            true
        );
        assert!(
            v["second_pass"]["dec_130"]
                .as_str()
                .is_some_and(|t| t.contains("D1 at 4 threads (forte)"))
        );
        // The efficiency at the cores of the fastest level, the run not made apart.
        assert_eq!(v["efficiency_threads"], 4);
        assert_eq!(v["efficiency"][0]["threads"], 4);
        assert_eq!(v["not_run"][0]["candidate"], "forte");
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("published"))
        );
        assert_eq!(
            speed_bar_second_pass(&Value::Null)["verdict"],
            bench_runner::NOT_MEASURED
        );
    }

    /// A series of C4 of `queue` at `blocks` and `p`, its frame p50 and spread, its allocating
    /// frames.
    fn c4_series(queue: &str, blocks: u64, p: u64, p50: f64, allocating: u64) -> Value {
        json!({ "load": "C4", "queue": queue, "blocks_per_participant": blocks, "participants": p,
            "pose_failures": 0, "every_item_taken_once": true,
            "frame_ns": { "p50": p50, "p99": p50, "iqr": 1.0 },
            "allocations_steady": { "frames_with_allocations": allocating },
            "operations": {} })
    }

    #[test]
    fn c4_and_c5_say_no_block_queue_and_read_admissibility() {
        let c4 = json!({ "series": [
            c4_series(CHASE_LEV, 64, 2, 100.0, 0),
            c4_series("st3", 64, 2, 90.0, 0),
            c4_series(CHASE_LEV, 1024, 2, 1000.0, 0),
            c4_series("st3", 1024, 2, 1000.5, 0),
        ]});
        let mut c5_one = c4_series(CHASE_LEV, 0, 2, 5.0, 3);
        c5_one["load"] = json!("C5");
        c5_one["way"] = json!("one-owner");
        let c5 = json!({ "series": [c5_one] });
        let v = stealing(&c4, &c5);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("no block-based"))
        );
        let compared = v["c4_compared"].as_array().cloned().unwrap_or_default();
        assert_eq!(compared[0]["dec_130"], "st3 faster beyond the noise");
        assert_eq!(compared[1]["dec_130"], "in the noise");
        let admissible = |part: &str, queue: &str| {
            v["admissibility"].as_array().and_then(|a| {
                a.iter()
                    .find(|x| x["part"] == part && x["queue"] == queue)
                    .map(|x| x["admissible_as_the_engines_local_queue"].clone())
            })
        };
        assert_eq!(admissible("C4", CHASE_LEV), Some(json!(true)));
        assert_eq!(admissible("C5", CHASE_LEV), Some(json!(false)));
        // A series broken, or a size the rule reads missing: no verdict.
        let mut broken = c4.clone();
        broken["series"][0]["every_item_taken_once"] = json!(false);
        assert!(
            stealing(&broken, &Value::Null)["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with(bench_runner::NOT_MEASURED))
        );
        let short = json!({ "series": [c4_series(CHASE_LEV, 64, 2, 100.0, 0)] });
        assert!(
            stealing(&short, &Value::Null)["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not read"))
        );
        assert_eq!(
            stealing(&Value::Null, &Value::Null)["verdict"],
            bench_runner::NOT_MEASURED
        );
    }

    /// A service series of Aservice: its frame and service medians.
    fn service_run(kind: &str, frame: f64, service: f64) -> Value {
        json!({ "service_series": kind, "pose_failures": 0, "roles": {
            "frame": { "thread_p50_iterations_per_second": { "p50": frame, "iqr": 1.0 } },
            "service": { "thread_iterations_per_second_of_the_measure": { "p50": service, "iqr": 1.0 },
                "class_switches_per_second": 240.0 },
        }})
    }

    #[test]
    fn the_service_series_are_read_on_two_criteria() {
        let read = |runs: Value| service_series(&json!({ "runs": runs }))["dec_130"].clone();
        // idle wins the frame, economy the service: published, not decided.
        assert!(
            read(json!([
                service_run("economy", 100.0, 50.0),
                service_run("idle", 110.0, 10.0),
                service_run("idle-while-imaging", 105.0, 30.0),
            ]))
            .as_str()
            .is_some_and(|d| d.starts_with("each wins on a different criterion"))
        );
        // The combination wins on the frame, the service in the noise: the combination.
        assert!(
            read(json!([
                service_run("economy", 100.0, 50.0),
                service_run("idle", 100.5, 50.5),
                service_run("idle-while-imaging", 110.0, 50.2),
            ]))
            .as_str()
            .is_some_and(|d| d.starts_with("idle-while-imaging"))
        );
        assert_eq!(
            read(json!([
                service_run("economy", 100.0, 50.0),
                service_run("idle", 100.5, 50.5),
                service_run("idle-while-imaging", 100.2, 50.2),
            ])),
            "in the noise on both criteria: fallback, economy"
        );
        // Frame medians a step of the clock apart, none moving (rounded to the step): below the
        // clock with the step, the fallback, by the common rule; to the letter, the combination.
        let still = |kind: &str, frame: f64| {
            json!({ "service_series": kind, "pose_failures": 0, "roles": {
                "frame": { "thread_p50_iterations_per_second": { "p50": frame, "iqr": 0.0 } },
                "service": { "thread_iterations_per_second_of_the_measure": { "p50": 50.0, "iqr": 1.0 } },
            }})
        };
        let v = service_series(&json!({
            "clock_step": { "step_ns": 125.0 / 3.0 }, "slice_us": 200,
            "runs": [still("economy", 5e8), still("idle", 5e8), still("idle-while-imaging", 5e8 + 100_000.0)],
        }));
        assert_eq!(
            v["dec_130_with_the_clock_case"],
            "in the noise (or below the clock's resolution) on both criteria: fallback, economy"
        );
        assert_eq!(
            v["winner_on_the_frame_speed_with_the_clock_case"],
            Value::Null
        );
        // To the letter, without suffix: the verdict and the winner say the same.
        assert!(
            v["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with("idle-while-imaging"))
        );
        assert_eq!(v["winner_on_the_frame_speed"], "idle-while-imaging");
        // The verdict follows the letter while question 7 is open, the other reading beside.
        assert!(v["verdict"].as_str().is_some_and(|d| {
            d.starts_with("idle-while-imaging")
                && d.contains("published beside, dec_130_with_the_clock_case")
                && d.contains("question 7")
        }));
        // The two readings agreeing, the verdict says so.
        let v = service_series(&json!({
            "clock_step": { "step_ns": 125.0 / 3.0 }, "slice_us": 200,
            "runs": [still("economy", 5e8), still("idle", 5e8), still("idle-while-imaging", 5e8 + 1e7)],
        }));
        // Agreeing, the verdict says so, and nothing of a reading that would depend on question 7.
        let agrees = |v: &Value| {
            v["verdict"].as_str().is_some_and(|d| {
                d.contains("the two readings agree")
                    && !d.contains("question 7")
                    && !d.contains("published beside")
            })
        };
        assert!(agrees(&v));
        // Both falling back, the clock's case named in one of them only: they agree.
        let v = service_series(&json!({
            "clock_step": { "step_ns": 125.0 / 3.0 }, "slice_us": 200,
            "runs": [still("economy", 5e8), still("idle", 5e8), still("idle-while-imaging", 5e8)],
        }));
        assert!(agrees(&v));
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|d| d.starts_with("in the noise on both"))
        );
        // The issues, not the words: w on both criteria to the letter, on one only with the
        // clock's case (its frame lead a step of the clock), retained both ways: they agree.
        let with_service = |kind: &str, frame: f64, service: f64| {
            let mut run = still(kind, frame);
            run["roles"]["service"]["thread_iterations_per_second_of_the_measure"]["p50"] =
                json!(service);
            run
        };
        let clocked = |runs: Value| {
            service_series(&json!({
                "clock_step": { "step_ns": 125.0 / 3.0 }, "slice_us": 200, "runs": runs,
            }))
        };
        let v = clocked(json!([
            with_service("economy", 5e8, 50.0),
            with_service("idle", 5e8, 50.0),
            with_service("idle-while-imaging", 5e8 + 100_000.0, 60.0),
        ]));
        assert!(
            v["dec_130"]
                .as_str()
                .is_some_and(|d| d.contains("wins on both criteria"))
        );
        assert!(
            v["dec_130_with_the_clock_case"]
                .as_str()
                .is_some_and(|d| d.contains("wins on one criterion"))
        );
        assert!(agrees(&v));
        // Economy the winner to the letter, the fallback economy with the clock's case: they
        // agree.
        let v = clocked(json!([
            with_service("economy", 5e8 + 100_000.0, 50.0),
            with_service("idle", 5e8, 50.0),
            with_service("idle-while-imaging", 5e8, 50.0),
        ]));
        assert!(
            v["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with("economy: it wins on one criterion"))
        );
        assert!(
            v["dec_130_with_the_clock_case"]
                .as_str()
                .is_some_and(|d| d.contains("fallback, economy"))
        );
        assert!(agrees(&v));
        // The combination wins on the frame, no series wins the service, but economy progresses
        // faster than it beyond the noise: published, not decided.
        assert!(
            read(json!([
                service_run("economy", 100.0, 50.0),
                service_run("idle", 100.5, 49.0),
                service_run("idle-while-imaging", 110.0, 44.0),
            ]))
            .as_str()
            .is_some_and(|d| d.ends_with("published, not decided"))
        );
        // No winner on either, but idle and the combination compute the frames faster than
        // economy beyond the noise: the fallback does not hold.
        assert!(
            read(json!([
                service_run("economy", 100.0, 50.0),
                service_run("idle", 104.0, 50.5),
                service_run("idle-while-imaging", 104.5, 50.2),
            ]))
            .as_str()
            .is_some_and(|d| d.ends_with("published, not decided"))
        );
        assert_eq!(
            service_series(&Value::Null)["verdict"],
            bench_runner::NOT_MEASURED
        );
        assert_eq!(
            service_series(&json!({ "runs": [service_run("economy", 1.0, 1.0)] }))["verdict"],
            bench_runner::NOT_MEASURED
        );
    }

    #[test]
    fn the_speed_probe_publishes_each_case_it_holds() {
        // A play: its phases, each its rates.
        let play = |rates: &[f64]| {
            let phases: Vec<Value> = rates
                .iter()
                .map(|r| json!({ "flag_rate": r, "rate_per_probe": r }))
                .collect();
            json!({ "phases": phases, "pose_failures": 0, "settings": { "interval_ms": 2 } })
        };
        let parts = json!({
            "Aprobe": { "result": play(&[0.0, 0.01]) },
            "A5": { "result": { "runs": [
                { "bridle": "background", "command_prefix": "taskpolicy -b",
                  "result": { "speed_probe": play(&[0.9]), "process_class_of_main_thread": "interactive" } },
                { "bridle": "utility", "command_prefix": "taskpolicy -c utility",
                  "result": { "speed_probe": play(&[0.95]), "process_class_of_main_thread": "utility" } },
            ] } },
            "A5start": { "result": {
                "bridle_asked": "taskpolicy -c utility, typed by the maintainer",
                "bridle_verified": "verified",
                "speed_probe_against_the_unbridled_reference": "not played: no unbridled reference",
                "speed_probe_launched_bridled": play(&[0.0]),
            } },
        });
        let v = speed_probe(&parts);
        let cases = v["cases"].as_array().cloned().unwrap_or_default();
        assert_eq!(cases.len(), 6);
        // One play, two phases: the second read in the loaded case, the same reference.
        assert_eq!(cases[1]["case"], "loaded");
        assert_eq!(cases[1]["flag_rate"], 0.01);
        assert!(
            cases[0]["rate_reads_as"]
                .as_str()
                .is_some_and(|r| r.starts_with("false alarm rate"))
        );
        assert!(
            cases[2]["rate_reads_as"]
                .as_str()
                .is_some_and(|r| r.starts_with("detection rate"))
        );
        assert!(
            cases[2]["bridle_verified"]
                .as_str()
                .is_some_and(|b| b.starts_with("bridle typed, not verified"))
        );
        assert!(
            cases[3]["bridle_verified"]
                .as_str()
                .is_some_and(|b| b.starts_with("verified"))
        );
        // The launch already bridled: not played without the reference; against its own, a
        // limit of the design, never a rate.
        assert!(cases[4].get("not_played").is_some());
        assert!(cases[5].get("flag_rate").is_none());
        assert_eq!(cases[5]["flag_rate_not_a_rate"], 0.0);
        assert!(
            cases[5]["rate_reads_as"]
                .as_str()
                .is_some_and(|r| r.starts_with("a limit of the design"))
        );
        assert_eq!(
            speed_probe(&json!({}))["verdict"],
            bench_runner::NOT_MEASURED
        );
        // Only cases not played: not measured, the cases published.
        let v = speed_probe(&json!({ "A5": { "result": {
            "speed_probe_not_played": "not played: no unbridled reference" } } }));
        assert_eq!(v["verdict"], bench_runner::NOT_MEASURED);
        assert_eq!(v["cases"].as_array().map(Vec::len), Some(1));
        assert_eq!(speed_probe(&parts)["cases_played"], 5);
        // A play blocked because the ratio of the levels is not measured: counted apart, its
        // reason and what its measure read published.
        let blocked = json!({
            "blocked": "the ratio of the levels of cores is neither given nor measured",
            "blocked_reason": "level_ratio_unmeasured",
            "threshold": { "unmeasured": "level_ratio_unmeasured" },
            "pose_failures": 0,
        });
        let mut parts = parts;
        parts["A5start"]["result"]["speed_probe_launched_bridled"] = blocked;
        let v = speed_probe(&parts);
        assert_eq!(v["cases_played"], 4);
        assert_eq!(v["cases_not_played_or_blocked"], 2);
        assert_eq!(v["cases"][5]["blocked_reason"], "level_ratio_unmeasured");
        assert_eq!(
            v["cases"][5]["threshold"]["unmeasured"],
            "level_ratio_unmeasured"
        );
    }

    #[test]
    fn the_methods_of_b4_keep_the_guards_of_the_verdict() {
        // Both methods at 200 round trips in each calm start, each launch posed.
        let calibration_of = |method: &str, value: f64, failures: u64| {
            json!({ "round_trips": 200, "method": method, "value_ns": value, "duration_ms": 5.0,
                "launch_pose_failures": failures })
        };
        let starts = |short_failures: u64| -> Vec<Value> {
            (0..4)
                .map(|i| {
                    json!({ "pose_failures": short_failures, "calibrations": [
                        calibration_of(BACK_TO_BACK, 1_200.0 + f64::from(i), 0),
                        calibration_of(AFTER_A_SHORT_SLEEP, 1_000.0 + f64::from(i), short_failures),
                    ] })
                })
                .collect()
        };
        // At rest, every launch posed: a reading.
        let v = calibration(&at_rest(starts(0)), &b1_at_1000_ns());
        assert!(
            v["methods"]["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with(AFTER_A_SHORT_SLEEP))
        );
        // Not at rest: not measured, the reading kept beside.
        let mut busy = at_rest(starts(0));
        busy["calm_machine"] = json!({ "at_rest": false, "not_at_rest_because": ["load 80 %"] });
        let v = calibration(&busy, &b1_at_1000_ns());
        assert!(
            v["methods"]["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with("not measured: the machine was not at rest"))
        );
        assert!(
            v["methods"]["reading_on_this_machine"]
                .as_str()
                .is_some_and(|d| d.starts_with(AFTER_A_SHORT_SLEEP))
        );
        // A launch of the short sleep not posed: the methods not measured; the verdict, which
        // reads the back-to-back launches, still read.
        let v = calibration(&at_rest(starts(1)), &b1_at_1000_ns());
        assert!(
            v["methods"]["dec_130"]
                .as_str()
                .is_some_and(|d| d.contains("4 of the calm calibrations read"))
        );
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|d| !d.contains("not posed as asked"))
        );
    }

    #[test]
    fn c3_is_decided_by_the_series_that_fits_the_processors() {
        let run = |producers: u64, p999: f64| {
            let figures = json!({ "p999": p999, "p99": p999, "p90": p999, "p50": p999,
                "count": 1_000_000 });
            json!({ "producers": producers, "consumers": 8, "pose_failures": 0,
                "push_ns": figures, "pop_item_ns": figures })
        };
        let c = |many: f64, fitting: Value| json!({ "c3_array_queue": { "runs": [run(12, many)] }, "c3_fitting": fitting });
        let fitting =
            |fits: bool, p999: f64| json!({ "processors": 12, "fits": fits, "run": run(7, p999) });
        let verdict = |c: Value| bounded_queue(&c)["verdict"].as_str().map(str::to_owned);
        // Its own decided_by: the absolute budget, written from its constants.
        assert!(
            bounded_queue(&c(5_000.0, fitting(true, 5_000.0)))["decided_by"]
                .as_str()
                .is_some_and(
                    |d| d.contains(&format!("at most {} µs", QUEUE_P999_NS / 1e3))
                        && d.contains(&format!("at {C3_PRODUCERS} producers"))
                )
        );
        // Not measured (no series at C3_PRODUCERS producers): the same decided_by.
        let none = bounded_queue(&json!({ "c3_array_queue": { "runs": [] } }));
        assert_eq!(none["verdict"], bench_runner::NOT_MEASURED);
        assert_eq!(none["decided_by"], bounded_queue_decided_by());
        // The series of 12 misses, the fitting one holds: the queue is kept.
        assert!(
            verdict(c(40_000.0, fitting(true, 5_000.0)))
                .is_some_and(|v| v.contains("the bounded queue is kept"))
        );
        // Both miss: the rule applies.
        assert!(
            verdict(c(40_000.0, fitting(true, 30_000.0)))
                .is_some_and(|v| v.contains("the rule applies"))
        );
        // The fitting one alone misses: published, not applied.
        assert!(
            verdict(c(5_000.0, fitting(true, 30_000.0)))
                .is_some_and(|v| v.contains("the rule not applied"))
        );
        // It does not fit: not readable, the series of 12 says.
        assert!(
            verdict(c(40_000.0, fitting(false, 5_000.0)))
                .is_some_and(|v| v.starts_with("not readable"))
        );
        // No fitting series: not measured.
        assert!(
            verdict(c(40_000.0, Value::Null))
                .is_some_and(|v| v.starts_with(bench_runner::NOT_MEASURED))
        );
    }

    #[test]
    fn a_broken_series_of_c4_or_c5_enters_no_rule() {
        let series = |queue: &str, p: u64, failures: u64, allocating: u64| {
            json!({ "load": "C4", "queue": queue, "participants": p, "blocks_per_participant": 64,
                "pose_failures": failures, "every_item_taken_once": true,
                "frame_ns": { "p50": 1_000.0, "p99": 1_100.0, "iqr": 10.0 },
                "allocations_steady": { "frames_with_allocations": allocating } })
        };
        let c4 = json!({ "series": [
            series(CHASE_LEV, 2, 0, 0),
            series(FIXED_CAPACITY, 2, 0, 0),
            series(CHASE_LEV, 4, 1, 3),
            series(FIXED_CAPACITY, 4, 0, 0),
        ] });
        let v = stealing(&c4, &Value::Null);
        // The broken series of Chase and Lev at 4 does not make the form allocate.
        let chase_lev = v["admissibility"]
            .as_array()
            .and_then(|a| a.iter().find(|k| k["queue"] == CHASE_LEV))
            .map(|k| k["allocates_in_steady_state"].clone());
        assert_eq!(chase_lev, Some(json!(false)));
        // Nor is it compared: one comparison, at 2 participants.
        assert_eq!(v["c4_compared"].as_array().map(Vec::len), Some(1));
        assert_eq!(v["series_set_apart"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn the_two_methods_of_b4_are_read_by_their_gap_to_b1() {
        let figures = |p50: f64, iqr: f64| json!({ "value_ns": { "p50": p50, "iqr": iqr } });
        let under = [true, true];
        // B1 at 7 500 ns: the short sleep nearer, beyond the noise.
        let v = methods_read(
            &figures(1_200.0, 50.0),
            &figures(7_000.0, 300.0),
            Some(7_500.0),
            Some(3_000.0),
            under,
        );
        assert!(
            v["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with(AFTER_A_SHORT_SLEEP))
        );
        let v = methods_read(
            &figures(1_200.0, 500.0),
            &figures(1_300.0, 500.0),
            Some(7_500.0),
            Some(3_000.0),
            under,
        );
        assert!(
            v["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with("in the noise"))
        );
        // Past the duration in too many starts: out, whatever its gap.
        let v = methods_read(
            &figures(1_200.0, 50.0),
            &figures(7_000.0, 300.0),
            Some(7_500.0),
            Some(3_000.0),
            [false, true],
        );
        assert!(
            v["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with(AFTER_A_SHORT_SLEEP))
        );
        let v = methods_read(
            &figures(1_200.0, 50.0),
            &figures(7_000.0, 300.0),
            Some(7_500.0),
            Some(3_000.0),
            [true, false],
        );
        assert!(
            v["dec_130"]
                .as_str()
                .is_some_and(|d| d.starts_with(BACK_TO_BACK))
        );
    }

    /// `run` with the spread of its slices pooled at `iqr`.
    fn slices_spread(mut run: Value, iqr: f64) -> Value {
        run["roles"]["frame"]["pooled_iterations_per_second"]["iqr"] = json!(iqr);
        run
    }

    #[test]
    fn q_s2_reads_the_noise_on_the_medians_of_the_frame_threads() {
        // A slowdown of 5 %: the slices of 200 µs spread by 20 (twice that covers the gap of 5),
        // the medians of the 8 frame threads by 1: beyond the noise, the rule reads it, and the
        // frame threads are slower beyond the noise.
        let a = part_a(json!([
            slices_spread(alone_beside(MIX_UTILITY, 100.0), 20.0),
            slices_spread(frame_run(MIX_UTILITY, 95.0, 1.0, 0.0), 20.0),
        ]));
        let v = service_class(&a);
        assert_eq!(v["in_the_noise"], false);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("neither condition holds"))
        );
        assert_eq!(v["noise"]["noise_threshold"], 2.0);
        assert_eq!(v["noise"]["gap"], 5.0);
        // The dispersion of the medians, published; the slices pooled, beside.
        assert_eq!(
            v["frame_thread_medians"]["with_utility_service"]["iqr"],
            1.0
        );
        assert_eq!(v["frame_thread_medians"]["alone"]["count"], 8);
        assert_eq!(v["pooled_slices_not_read"]["alone"]["iqr"], 20.0);
        // The medians of the threads spread by 3: twice that covers the gap, in the noise.
        let a = part_a(json!([
            alone_beside(MIX_UTILITY, 100.0),
            frame_run(MIX_UTILITY, 95.0, 3.0, 0.0),
        ]));
        let v = service_class(&a);
        assert_eq!(v["in_the_noise"], true);
        assert_eq!(v["verdict"], "in the noise: utility, the fallback too");
        // Without the medians of its threads, a run has no figures.
        let mut bare = frame_run(MIX_UTILITY, 95.0, 1.0, 0.0);
        bare["roles"]["frame"]["thread_p50_iterations_per_second"] = json!({ "count": 0 });
        let a = part_a(json!([alone_beside(MIX_UTILITY, 100.0), bare]));
        assert_eq!(service_class(&a)["verdict"], bench_runner::NOT_MEASURED);
    }

    #[test]
    fn the_verdicts_follow_dec_130_without_a_relative_threshold() {
        let reads_dec_130 = |v: &Value| {
            v["dec_130_rule"]
                .as_str()
                .is_some_and(|t| t.contains("DEC-130") && t.contains("DEC-103"))
        };
        let by_the_demand = |v: &Value| {
            v["decided_by"]
                .as_str()
                .is_some_and(|t| t.contains("DEC-130 rewrote it") && !t.contains("architect"))
                && reads_dec_130(v)
        };
        // Q-S1: a gain of 5 % beyond the noise, with a share at least the interactive one: the
        // condition is met, whatever the gain.
        let a = part_a(json!([
            mode("interactive", 8, 0.9, 100.0, 1.0),
            mode("round-robin-47", 8, 0.95, 105.0, 1.0),
        ]));
        let v = frame_class(&a);
        assert_eq!(v["dec_130"]["round_robin_meets_the_condition"], true);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|d| d.starts_with("the round robin meets the condition"))
        );
        assert!(by_the_demand(&v));
        // Slower, or with a smaller share: not met.
        let a = part_a(json!([
            mode("interactive", 8, 0.9, 100.0, 1.0),
            mode("round-robin-47", 8, 0.8, 105.0, 1.0),
        ]));
        assert_eq!(
            frame_class(&a)["dec_130"]["round_robin_meets_the_condition"],
            false
        );
        // Q-S4: the chain 10 % later beyond the noise: the burst, whatever the gap.
        let burst = |policy: &str, p50: f64| json!({ "policy": policy, "sleepers": 7, "result": { "pose_failures": 0, "all_running_ns": { "p50": p50, "iqr": 1.0 } } });
        let policy = |chain: f64| {
            wake_policy(&json!({ "bursts": [burst("burst", 100.0), burst("chain", chain)] }))
        };
        let v = policy(110.0);
        assert_eq!(v["verdict"], "burst, up to the number of tasks pushed");
        assert_eq!(v["dec_130"], v["verdict"]);
        assert!(by_the_demand(&v));
        assert_eq!(policy(95.0)["verdict"], "chain");
        assert_eq!(policy(101.0)["verdict"], "in the noise: fallback, chain");
        // Q-S5: C1's figures the engine's queue is read against, without a margin.
        let mut at_1000 = c1(1000, 3);
        at_1000["steal_success_ns"] = json!({ "p50": 116.5, "iqr": 4.0 });
        at_1000["steal_clock_overhead_ns"] = json!({ "kept_mean": 16.5 });
        at_1000["push_plus_pop_ns_per_item"] = json!({ "p50": 5.1, "iqr": 0.3 });
        // The owner's pair, 20 ns, shared by 1 000 pushes and by 500 pops a frame that popped.
        at_1000["owner_clock_overhead_ns"] = json!({ "kept_mean": 20.0 });
        at_1000["push_ns_per_item"] = json!({ "p50": 3.02, "iqr": 0.2 });
        at_1000["pop_ns_per_item"] = json!({ "p50": 2.04, "iqr": 0.1 });
        at_1000["pop_frames_kept"] = json!(10);
        at_1000["popped_kept"] = json!(5_000);
        let c = json!({ "c1_worker_and_stealers": [c1(200, 1), at_1000],
            "c2_injector": [{ "producers": 1, "allocations_per_1000_items": 16.0, "pose_failures": 0 }] });
        let v = queues(&c);
        let at = &v["thresholds_for_bench_ordonnanceur"][1];
        assert_eq!(at.get("engine_queue_at_most_steal_ns"), None);
        assert_eq!(at.get("engine_queue_at_most_push_plus_pop_ns"), None);
        assert_eq!(
            at["dec_130"]["c1_steal_success_p50_less_the_clock_ns"],
            100.0
        );
        assert_eq!(at["dec_130"]["c1_iqr_ns"]["steal_success"], 4.0);
        assert_eq!(at["dec_130"]["c1_iqr_ns"]["push_plus_pop"], 0.3);
        // DEC-130 reads the median of the sums per packet, less the two clock costs (0.02 and
        // 0.04).
        let close = |v: &Value, want: f64| v.as_f64().is_some_and(|x| (x - want).abs() < 1e-9);
        assert!(close(
            &at["dec_130"]["c1_push_plus_pop_per_packet_p50_less_the_clock_ns"],
            5.04
        ));
        // The verdict is the rule of the allocations: the reading by DEC-130 gives figures only.
        assert_eq!(v["decided_by"], DECIDED_BY_QUEUES);
        assert!(reads_dec_130(&v));
    }

    #[test]
    fn q_s4_chain_or_burst() {
        let burst = |policy: &str, p50: f64| json!({ "policy": policy, "sleepers": 7, "result": { "pose_failures": 0, "all_running_ns": { "p50": p50, "iqr": 1.0 } } });
        let b = json!({ "bursts": [burst("burst", 100.0), burst("chain", 101.5)] });
        assert_eq!(wake_policy(&b)["verdict"], "in the noise: fallback, chain");
        let b = json!({ "bursts": [burst("burst", 100.0), burst("chain", 97.0)] });
        assert_eq!(wake_policy(&b)["verdict"], "chain");
        let b = json!({ "bursts": [burst("burst", 100.0), burst("chain", 103.0)] });
        assert_eq!(
            wake_policy(&b)["verdict"],
            "burst, up to the number of tasks pushed"
        );
        assert_eq!(
            wake_policy(&json!({}))["verdict"],
            bench_runner::NOT_MEASURED
        );
    }

    #[test]
    fn q_s7_cadence() {
        let e = |full: f64, key: f64| {
            json!({ "costs": {
                "full_reread": { "microseconds": { "p99": full } },
                "sysctl_perflevel0_logicalcpu": { "microseconds": { "p99": key } },
            }})
        };
        assert_eq!(
            reread(&e(10.0, 5.0))["verdict"],
            "2000 ms, the full reading"
        );
        assert_eq!(
            reread(&e(60.0, 5.0))["verdict"]
                .as_str()
                .map(|v| v.contains("alone")),
            Some(true)
        );
        assert_eq!(reread(&e(60.0, 55.0))["verdict"], "10000 ms");
    }

    #[test]
    fn a_centile_is_read_with_ten_samples_beyond_it() {
        let count = |n: u64| json!({ "count": n });
        assert!(!readable(&count(100), 0.99));
        assert!(readable(&count(1_000), 0.99));
        assert!(readable(&count(1_250), 0.99));
        assert!(!readable(&count(9_999), 0.999));
        assert!(readable(&count(10_000), 0.999));
        assert!(!readable(&json!({}), 0.99));
    }

    fn params() -> Params {
        match crate::params::read_in(false, &|_| Ok(None)) {
            Ok(p) => p,
            Err(_) => panic!("the defaults of a measure are valid"),
        }
    }

    fn wake_case(
        pair: &str,
        asleep_us: u64,
        wakes: u64,
        call_p99: f64,
        latency: (f64, f64, f64),
    ) -> Value {
        json!({ "primitive": B1, "pair": pair, "asleep_us": asleep_us, "result": {
            "pose_failures": 0,
            "call_ns": { "count": wakes, "p99": call_p99 },
            "latency_ns": { "count": wakes, "p50": latency.0, "iqr": latency.1, "p99": latency.2 },
            "allocations_per_wake": 0.0,
        }})
    }

    /// Every pair at every sleep of the demand, the call p99 given per sleep.
    fn part_b(call_p99: impl Fn(u64) -> f64) -> Value {
        let mut list = Vec::new();
        for pair in PAIRS {
            for (sleep, wakes) in [
                (50, 100_000),
                (1_000, 20_000),
                (16_000, 1_250),
                (200_000, 100),
            ] {
                list.push(wake_case(
                    pair,
                    sleep,
                    wakes,
                    call_p99(sleep),
                    (1_000.0, 100.0, 9_000.0),
                ));
            }
        }
        json!({ "cases": list })
    }

    #[test]
    fn q_s3_reads_the_three_pairs_at_three_sleeps_and_publishes_200_ms_apart() {
        let p = params();
        // A slow p99 at 200 ms is indicative and moves nothing.
        let b = part_b(|sleep| if sleep == 200_000 { 50_000.0 } else { 3_000.0 });
        let v = spin(&b, &p).unwrap_or_default();
        let primitive = &v["primitive"];
        assert_eq!(primitive["worst_call_p99_ns"], 3_000.0);
        assert!(
            primitive["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("B1 ("))
        );
        assert_eq!(primitive["read"].as_array().map(Vec::len), Some(9));
        assert_eq!(primitive["indicative"].as_array().map(Vec::len), Some(3));
        // A slow p99 at 16 ms counts.
        let b = part_b(|sleep| if sleep == 16_000 { 6_000.0 } else { 3_000.0 });
        assert!(
            spin(&b, &p).unwrap_or_default()["primitive"]["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("B1 exceeds"))
        );
        // The cap reads 1 ms: 33 µs above a p99 of 9 µs.
        assert!(
            spin(&b, &p).unwrap_or_default()["rotation_cap"]["verdict"]
                .as_str()
                .is_some_and(|t| t.ends_with("1/256 stays"))
        );
        // The service rotation reads only the p50 it can: 10 wakes asleep 200 ms, a p50 of
        // 2 ms, is indicative and moves nothing.
        let mut b = part_b(|_| 3_000.0);
        if let Some(list) = b["cases"].as_array_mut() {
            for c in list
                .iter_mut()
                .filter(|c| c["pair"] == "frame-service" && c["asleep_us"] == 200_000)
            {
                c["result"]["latency_ns"]["count"] = json!(10);
                c["result"]["latency_ns"]["p50"] = json!(2_000_000.0);
            }
        }
        let service = &spin(&b, &p).unwrap_or_default()["service_spin"];
        assert_eq!(service["verdict"], "0: service workers do not spin");
        assert_eq!(service["worst_p50_latency_ns_over_the_sleeps"], 1_000.0);
        assert_eq!(service["indicative"].as_array().map(Vec::len), Some(1));
        // A pair missing at a sleep of the rule: not read.
        let mut b = part_b(|_| 3_000.0);
        if let Some(list) = b["cases"].as_array_mut() {
            list.retain(|c| !(c["pair"] == "service-frame" && c["asleep_us"] == 16_000));
        }
        assert!(
            spin(&b, &p).unwrap_or_default()["primitive"]["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not read"))
        );
    }

    fn start(values: &[(u64, f64)]) -> Value {
        start_lasting(values, 1.0)
    }

    fn start_lasting(values: &[(u64, f64)], duration_ms: f64) -> Value {
        json!({ "pose_failures": 0, "calibrations": values.iter().map(|(trips, value)| json!({
            "round_trips": trips, "value_ns": value, "duration_ms": duration_ms, "used_fallback": false,
            "fallback_percentile_ns": value, "method": BACK_TO_BACK, "launch_pose_failures": 0,
        })).collect::<Vec<_>>() })
    }

    /// A B4 result of `calm` starts, on a machine at rest around them.
    fn at_rest(calm: Vec<Value>) -> Value {
        json!({ "calm": calm, "loaded": [], "calm_machine": { "at_rest": true, "not_at_rest_because": [] } })
    }

    /// B1 frame to frame asleep 50 µs: a median of 1 000 ns, an iqr of 10.
    fn b1_at_1000_ns() -> Value {
        let mut b = part_b(|_| 3_000.0);
        if let Some(list) = b["cases"].as_array_mut() {
            for c in list.iter_mut().filter(|c| c["pair"] == "frame-frame") {
                c["result"]["latency_ns"]["p50"] = json!(1_000.0);
                c["result"]["latency_ns"]["iqr"] = json!(10.0);
            }
        }
        b
    }

    #[test]
    fn q_s9_gives_no_verdict_when_the_calm_starts_were_not_at_rest() {
        let b = b1_at_1000_ns();
        let calm: Vec<Value> = [1_200.0, 1_201.0, 1_202.0, 1_203.0]
            .iter()
            .map(|v| start(&[(200, *v), (400, 5_000.0)]))
            .collect();
        // At rest, the calibration within 30 % of B1 is kept.
        let kept = calibration(&at_rest(calm.clone()), &b);
        assert_eq!(kept["verdict"], "the calibration is kept (200 round trips)");
        assert_eq!(kept["calm_machine"]["reading_on_this_machine"], Value::Null);
        // The same starts on a machine under load: no verdict, the reading beside.
        let loaded = json!({ "calm": calm.clone(), "calm_machine": {
            "at_rest": false, "not_at_rest_because": ["the load before the calm starts was 650 %, the limit 400 %"] } });
        let v = calibration(&loaded, &b);
        assert!(
            v["verdict"].as_str().is_some_and(|t| t.starts_with(
                "not measured: the machine was not at rest around the calm starts (the load before"
            )),
            "{}",
            v["verdict"]
        );
        assert_eq!(
            v["calm_machine"]["reading_on_this_machine"],
            "the calibration is kept (200 round trips)"
        );
        // A state never read is not at rest.
        let unread = calibration(&json!({ "calm": calm }), &b);
        assert!(
            unread["verdict"]
                .as_str()
                .is_some_and(|t| t.contains("(its state was not read)"))
        );
    }

    #[test]
    fn q_s9_compares_with_b1_asleep_50_us_found_by_round_trips() {
        let mut b = part_b(|_| 3_000.0);
        // B1 frame to frame: 1 000 ns asleep 50 µs (iqr 10), 8 000 ns asleep 1 ms.
        if let Some(list) = b["cases"].as_array_mut() {
            for c in list.iter_mut().filter(|c| c["pair"] == "frame-frame") {
                let (p50, iqr) = if c["asleep_us"] == 50 {
                    (1_000.0, 10.0)
                } else {
                    (8_000.0, 10.0)
                };
                c["result"]["latency_ns"]["p50"] = json!(p50);
                c["result"]["latency_ns"]["iqr"] = json!(iqr);
            }
        }
        // The 400 given first: found by its count, not its place.
        // Apart from B1 beyond the noise, within 30 %.
        let spread = [1_200.0, 1_201.0, 1_202.0, 1_203.0];
        let calm: Vec<Value> = spread
            .iter()
            .map(|v| start(&[(400, 5_000.0), (200, *v)]))
            .collect();
        let v = calibration(&at_rest(calm), &b);
        assert_eq!(v["verdict"], "the calibration is kept (200 round trips)");
        assert_eq!(
            v["b1_frame_frame_median_latency_ns"]["asleep_50_us"],
            1_000.0
        );
        // Within the noise of a wide B1: kept by the fallback, before the other cases.
        if let Some(list) = b["cases"].as_array_mut() {
            for c in list
                .iter_mut()
                .filter(|c| c["pair"] == "frame-frame" && c["asleep_us"] == 50)
            {
                c["result"]["latency_ns"]["iqr"] = json!(3_000.0);
            }
        }
        let calm: Vec<Value> = spread
            .iter()
            .map(|v| start(&[(200, v * 3.0), (400, 5_000.0)]))
            .collect();
        let v = calibration(&at_rest(calm), &b);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("in the noise"))
        );
        // Beside, without a verdict: the gap alone (3 600 ns against 1 000) would not keep it.
        assert!(
            v["without_the_noise_rule"]["reading"]
                .as_str()
                .is_some_and(|t| t.starts_with("neither"))
        );
        // In the noise, but lasting 25 ms: the noise rule does not keep it, the other cases read.
        let calm: Vec<Value> = spread
            .iter()
            .map(|v| start_lasting(&[(200, v * 3.0), (400, 5_000.0)], 25.0))
            .collect();
        let v = calibration(&at_rest(calm), &b);
        assert_eq!(v["noise"]["in_the_noise"], true);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("neither"))
        );
    }

    fn c1(n: u64, frames_with_allocations: u64) -> Value {
        json!({ "items_per_frame": n, "pose_failures": 0, "allocations_steady": { "frames_with_allocations": frames_with_allocations } })
    }

    #[test]
    fn q_s5_reads_200_and_1000_and_c3_at_12_producers() {
        let c2 = json!([{ "producers": 1, "allocations_per_1000_items": 16.0, "pose_failures": 0,
            "push_ns": { "p50": 42 },
            "per_operation": { "push": { "per_packet_ns": { "p50": 30.5 }, "p50_less_the_clock_ns": 14.0 } } }]);
        let c3 = |producers: u64, p999: f64| {
            json!({ "producers": producers, "pose_failures": 0,
            "push_ns": { "count": 1_200_000, "p999": p999 }, "pop_item_ns": { "count": 1_200_000, "p999": 100.0 } })
        };
        // 64 does not allocate, 1000 does: the rule holds.
        let mut at_1000 = c1(1000, 3);
        at_1000["steal_success_ns"] = json!({ "p50": 116.5 });
        // The mean without the interruptions is the one taken off, not the raw one.
        at_1000["steal_clock_overhead_ns"] = json!({ "mean": 116.5, "kept_mean": 16.5 });
        // The owner's pair: 20 ns, shared by 1 000 pushes, and by 500 pops a frame that popped.
        at_1000["owner_clock_overhead_ns"] = json!({ "mean": 120.0, "kept_mean": 20.0 });
        at_1000["push_ns_per_item"] = json!({ "p50": 3.02 });
        at_1000["pop_ns_per_item"] = json!({ "p50": 2.04 });
        at_1000["pop_frames_kept"] = json!(10);
        at_1000["popped_kept"] = json!(5_000);
        let c = json!({ "c1_worker_and_stealers": [c1(32, 0), c1(64, 0), c1(200, 0), at_1000],
            "c2_injector": c2, "c3_array_queue": { "runs": [c3(12, 30_000.0), c3(16, 100.0)] },
            "clock_step": { "step_ns": 41.67 } });
        let v = queues(&c);
        assert_eq!(v["c1_allocates_in_steady_state_where_it_must_grow"], true);
        // C2 and C3 per operation, by packets, beside the step of the clock.
        assert_eq!(v["clock_step_ns"], 41.67);
        let first = &v["c2_c3_per_operation"][0];
        assert_eq!(first["queue"], "C2");
        assert_eq!(first["push"]["p50_ns"], 30.5);
        assert_eq!(first["push"]["p50_less_the_clock_ns"], 14.0);
        assert_eq!(first["push"]["single_operation_p50_ns"], 42);
        assert_eq!(v["c2_c3_per_operation"][1]["queue"], "C3");
        let near = |value: &Value, expected: f64| {
            value.as_f64().is_some_and(|t| (t - expected).abs() < 1e-9)
        };
        // The steal's figure: its p50 less the mean cost of its pair of reads, without a margin.
        let at = &v["thresholds_for_bench_ordonnanceur"][3];
        assert_eq!(at["steal_success_p50_less_the_clock_ns"], 100.0);
        assert_eq!(at.get("engine_queue_at_most_steal_ns"), None);
        // The push's: its p50 less 20 ÷ 1 000; the pop's: its p50 less 20 ÷ 500.
        assert!(near(&at["push_p50_less_the_clock_ns"], 3.0));
        assert!(near(&at["pop_p50_less_the_clock_ns"], 2.0));
        assert!(near(&at["push_plus_pop_p50_less_the_clock_ns"], 5.0));
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("the work-stealing queue"))
        );
        // The series at 12 producers, not the largest.
        assert!(
            v["c3"]["verdict_at_the_producers"]
                .as_str()
                .is_some_and(|t| t.starts_with("above"))
        );
        let c = json!({ "c1_worker_and_stealers": [c1(64, 5), c1(200, 0), c1(1000, 0)], "c2_injector": c2 });
        assert_eq!(
            queues(&c)["c1_allocates_in_steady_state_where_it_must_grow"],
            false
        );
        assert_eq!(queues(&c)["c3"]["verdict"], bench_runner::NOT_MEASURED);
    }

    #[test]
    fn q_s10_falls_back_when_part_a_is_inoperative() {
        let a = part_a(json!([]));
        let v = bridled(&json!({ "method_inoperative": "no reference speeds" }), &a);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("method inoperative"))
        );
        let run = |start: &str| {
            json!({ "bridle": "utility", "result": { "runs": [{ "mode": "mix-utility", "pose_failures": 0, "roles": { "frame": {
                "classes_read_at_start": [start, "interactive"],
                "classes_read_at_end": ["interactive", "interactive"],
                "classification": [{ "pooled_median_is_performance": false }],
            }}}]}})
        };
        let v = bridled(&json!({ "runs": [run("interactive")] }), &a);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("the threads still read"))
        );
        let v = bridled(&json!({ "runs": [run("utility")] }), &a);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("the class read back"))
        );
    }

    /// Whether `verdict` says "not measured" because a class was not posed as asked.
    fn not_posed_verdict(verdict: &Value) -> bool {
        let text = |v: &Value| v.as_str().map(str::to_owned);
        let said = match (text(&verdict["verdict"]), text(&verdict["why"])) {
            (Some(v), Some(why)) => format!("{v}: {why}"),
            (Some(v), None) => v,
            _ => String::new(),
        };
        said.starts_with(bench_runner::NOT_MEASURED)
            && said.contains("a class was not posed as asked")
    }

    /// `value` with its count of failed poses at `pose_failures`.
    fn failing(mut value: Value, pose_failures: Value) -> Value {
        value["pose_failures"] = pose_failures;
        value
    }

    #[test]
    fn a_failed_pose_makes_the_rules_that_read_its_series_not_measured() {
        // Q-S1: the round robin not posed, or the calibration whose references class the slices.
        let interactive = mode("interactive", 8, 0.9, 100.0, 1.0);
        let round_robin = mode("round-robin-47", 8, 0.95, 120.0, 1.0);
        let a = part_a(json!([interactive, failing(round_robin.clone(), json!(1))]));
        assert!(not_posed_verdict(&frame_class(&a)));
        let mut a = part_a(json!([interactive, round_robin]));
        a["calibrations"][0]["figures"]["pose_failures"] = json!(2);
        assert!(not_posed_verdict(&frame_class(&a)));
        // A series without its count counts as one where a pose failed.
        let a = part_a(json!([interactive, failing(round_robin, Value::Null)]));
        assert!(not_posed_verdict(&frame_class(&a)));
        // Q-S2: the utility mix not posed; the background mix, when the rule reaches it; the
        // orientation at 4 threads.
        let a = part_a(json!([
            failing(frame_run(MIX_UTILITY, 98.0, 0.1, 0.0), json!(1)),
            alone_beside(MIX_UTILITY, 100.0),
        ]));
        assert!(not_posed_verdict(&service_class(&a)));
        let a = part_a(json!([
            alone_beside(MIX_UTILITY, 100.0),
            frame_run(MIX_UTILITY, 90.0, 0.1, 0.0),
            alone_beside(MIX_BACKGROUND, 100.0),
            failing(frame_run(MIX_BACKGROUND, 99.0, 0.1, 2.0), json!(1)),
        ]));
        assert!(
            service_class(&a)["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not measured: a class was not posed as asked"))
        );
        let a = part_a(json!([
            frame_run(MIX_UTILITY, 102.0, 0.1, 0.0),
            alone_beside(MIX_UTILITY, 100.0),
            failing(mode(UTILITY, 4, 0.05, 50.0, 1.0), json!(1)),
        ]));
        let v = service_class(&a);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|d| d.starts_with("utility"))
        );
        assert!(
            v["orientation"]["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not measured: a class was not posed as asked"))
        );
        // Q-S10: a bridled mix not posed.
        let a5 = json!({ "runs": [{ "bridle": "background", "result": { "runs": [
            { "mode": MIX_UTILITY, "pose_failures": 3, "roles": { "frame": {} } },
        ]}}]});
        assert!(not_posed_verdict(&bridled(&a5, &part_a(json!([])))));
        // Q-S3, Q-S9: a case of B1 the rules read not posed.
        let mut b = b1_at_1000_ns();
        if let Some(list) = b["cases"].as_array_mut() {
            for c in list.iter_mut().filter(|c| c["asleep_us"] == 50) {
                c["result"]["pose_failures"] = json!(1);
            }
        }
        let p = params();
        let v = spin(&b, &p).unwrap_or_default();
        // Each case not posed says so in the same words as the rules, named by its pair and its
        // sleep.
        let unposed = v["primitive"]["indicative"]
            .as_array()
            .and_then(|list| {
                list.iter()
                    .find(|e| e["pair"] == "frame-frame" && e["asleep_us"] == 50)
            })
            .map(|e| e["why"].clone());
        assert_eq!(
            unposed,
            Some(json!(not_posed_said(
                "the case of std-park frame-frame asleep 50 µs"
            )))
        );
        assert!(
            v["primitive"]["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not measured: a class was not posed as asked"))
        );
        assert!(
            v["service_spin"]["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not measured: a class was not posed as asked"))
        );
        let calm: Vec<Value> = [1_200.0, 1_201.0]
            .iter()
            .map(|v| start(&[(200, *v), (400, 5_000.0)]))
            .collect();
        let v = calibration(&at_rest(calm.clone()), &b);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not measured: a class was not posed as asked"))
        );
        // Q-S9: a calm start not posed.
        let mut calm = calm;
        calm[1]["pose_failures"] = json!(1);
        // Its launches failed: each calibration carries its launch's failures.
        if let Some(calibrations) = calm[1]["calibrations"].as_array_mut() {
            for c in calibrations {
                c["launch_pose_failures"] = json!(1);
            }
        }
        let v = calibration(&at_rest(calm), &b1_at_1000_ns());
        assert_eq!(v["starts_with_a_failed_pose"]["calm"], 1);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.contains("2 of the calm calibrations read"))
        );
        // Q-S4: a burst not posed.
        let burst = |policy: &str, failures: u64| json!({ "policy": policy, "sleepers": 7, "result": { "pose_failures": failures, "all_running_ns": { "p50": 100.0, "iqr": 1.0 } } });
        let b = json!({ "bursts": [burst("burst", 0), burst("chain", 1)] });
        assert!(not_posed_verdict(&wake_policy(&b)));
        // Q-S5: C1 at a size the rule reads, C2, and C3 at 12 producers.
        let c2 =
            json!([{ "producers": 1, "allocations_per_1000_items": 16.0, "pose_failures": 0 }]);
        let c = json!({ "c1_worker_and_stealers": [c1(200, 1), failing(c1(1000, 1), json!(1))],
            "c2_injector": c2 });
        let v = queues(&c);
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.contains("C1 n=1000"))
        );
        assert_eq!(v["thresholds_for_bench_ordonnanceur"][1]["posed"], false);
        let c = json!({ "c1_worker_and_stealers": [c1(200, 1), c1(1000, 1)],
            "c2_injector": [failing(c2[0].clone(), json!(2))],
            "c3_array_queue": { "runs": [{ "producers": 12, "pose_failures": 1 }] } });
        let v = queues(&c);
        assert!(v["verdict"].as_str().is_some_and(|t| t.contains("C2 p=1")));
        assert!(not_posed_verdict(&v["c3"]));
        // Q-S6: a run whose driver did not pose its class.
        let d = json!({ "runs": [
            { "candidate": SEQUENTIAL, "threads": 1, "pose_failures": 0, "loads": [] },
            { "candidate": "chili", "threads": 8, "pose_failures": 1, "loads": [] },
        ]});
        let v = speed_bar(&d, Some(AT_THREADS));
        assert!(v["verdict"].as_str().is_some_and(|t| {
            t.starts_with("not measured: a class was not posed as asked")
                && t.contains("chili at 8")
        }));
        let d = json!({ "runs": [
            { "candidate": SEQUENTIAL, "threads": 1, "pose_failures": 0,
              "pool_threads_in_another_class": 0, "loads": [] },
            { "candidate": "chili", "threads": 8, "pose_failures": 0,
              "pool_threads_in_another_class": 0, "loads": [] },
        ]});
        assert!(
            speed_bar(&d, Some(AT_THREADS))["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("published"))
        );
    }

    #[test]
    fn q_s6_reads_its_bars_on_the_candidates_whose_threads_are_in_the_class() {
        let run = |candidate: &str, threads: u64, other: Value, p50: f64| {
            json!({ "candidate": candidate, "threads": threads, "pose_failures": 0,
                "pool_threads_in_another_class": other,
                "pool_classes_read": { "classes": ["interactive", "default"] },
                "pool_classes_read_at_end": { "classes": ["interactive", "default"] },
                "loads": [{ "load": "D1", "frame_ns": { "p50": p50, "p99": p50 * 2.0 },
                    "allocations_per_frame": { "mean": 0.0 } }] })
        };
        // chili faster, but a thread of its pool in the default class: set apart, rayon-core's
        // bar read alone.
        let d = json!({ "runs": [
            run(SEQUENTIAL, 1, json!(0), 800.0),
            run("rayon-core", 8, json!(0), 200.0),
            run("chili", 8, json!(1), 100.0),
        ]});
        let v = speed_bar(&d, Some(AT_THREADS));
        assert!(v["verdict"].as_str().is_some_and(|t| {
            t.starts_with("published") && t.contains("set apart") && t.contains("chili at 8")
        }));
        assert_eq!(v["bars"][0]["best_p50"]["candidate"], "rayon-core");
        assert_eq!(v["bars"][0]["best_p50"]["frame_ns"], 200.0);
        assert_eq!(v["efficiency"].as_array().map(Vec::len), Some(1));
        let apart = &v["not_comparable"][0];
        assert_eq!(apart["candidate"], "chili");
        assert_eq!(apart["label"], "default class, not comparable");
        assert_eq!(apart["frames"][0]["frame_ns_p50"], 100.0);
        assert!(
            v["decided_by"]
                .as_str()
                .is_some_and(|t| t.contains("conducting P1") && t.contains("architect"))
        );
        // A run without the count is set apart too; none comparable left: not measured.
        let d = json!({ "runs": [
            run(SEQUENTIAL, 1, json!(0), 800.0),
            run("rayon-core", 8, Value::Null, 200.0),
            run("chili", 8, json!(1), 100.0),
        ]});
        let v = speed_bar(&d, Some(AT_THREADS));
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not measured: no comparable candidate"))
        );
        assert_eq!(v["not_comparable"].as_array().map(Vec::len), Some(2));
        assert_eq!(v["bars"].as_array().map(Vec::len), Some(0));
        // A thread of chili's pool that no posing pass reached, its readback all interactive:
        // still the default class.
        let mut unreached = run("chili", 12, json!(1), 100.0);
        unreached["pool_threads_not_posed"] = json!(1);
        unreached["pool_classes_read"] = json!({ "classes": ["interactive"] });
        unreached["pool_classes_read_at_end"] = json!({ "classes": ["interactive"] });
        assert_eq!(
            not_comparable(&unreached)["label"],
            "default class, not comparable"
        );
        // The sequential witness alone, every pool set apart: no comparable library left, not
        // measured.
        let d = json!({ "runs": [run(SEQUENTIAL, 1, json!(0), 800.0), run("chili", 2, json!(1), 500.0)] });
        let v = speed_bar(&d, Some(AT_THREADS));
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not measured: no comparable candidate"))
        );
        let d = json!({ "runs": [run(SEQUENTIAL, 1, json!(0), 800.0)] });
        assert!(
            speed_bar(&d, Some(AT_THREADS))["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("not measured: no comparable candidate"))
        );
        // Every pool in the class: nothing set apart.
        let d = json!({ "runs": [run(SEQUENTIAL, 1, json!(0), 800.0), run("chili", 2, json!(0), 500.0)] });
        let v = speed_bar(&d, Some(AT_THREADS));
        assert!(
            v["verdict"]
                .as_str()
                .is_some_and(|t| t.starts_with("published") && !t.contains("set apart"))
        );
        assert_eq!(v["not_comparable"].as_array().map(Vec::len), Some(0));
        // chili's heartbeat thread, neither posed nor read back, is published beside: chili
        // stays comparable on its workers.
        let mut chili = run("chili", 2, json!(0), 500.0);
        chili["posing_passes"] = json!({ "heartbeat_thread_class": "default, not posed" });
        let d = json!({ "runs": [run(SEQUENTIAL, 1, json!(0), 800.0), chili] });
        let v = speed_bar(&d, Some(AT_THREADS));
        assert_eq!(v["heartbeat_thread_class"], "default, not posed");
        assert!(v["heartbeat_thread"].is_string());
        assert_eq!(v["bars"][0]["best_p50"]["candidate"], "chili");
        // Without a run of chili, nothing about its heartbeat thread.
        let d = json!({ "runs": [run(SEQUENTIAL, 1, json!(0), 800.0), run("rayon-core", 2, json!(0), 500.0)] });
        let v = speed_bar(&d, Some(AT_THREADS));
        assert_eq!(v.get("heartbeat_thread"), None);
        assert_eq!(v.get("heartbeat_thread_class"), None);
    }
}
