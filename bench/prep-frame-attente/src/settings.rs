//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build. The machine side's own settings are `bench-runner`'s.

use bench_runner::{Lookup, Stop, setting_text, text, whole_setting, wholes_setting_in};
use serde_json::{Value, json};

/// The parts, in the order they run by default.
pub const PARTS: [&str; 4] = ["A", "B", "C", "D"];
/// The loads of part A, by the demand's names.
pub const LOADS: [&str; 3] = ["A-repos", "A-charge", "A-charge-12"];
/// The forms of part A; `W3` stands for one form per margin.
pub const FORMS: [&str; 5] = ["W1", "W2", "W3", "W4-default", "W4-spin-hint"];
/// The wakes of part B: B1 to B3, then B1 on a flag (`B1F`) and the write of the flag alone
/// (`B1F-store`, read by no comparison of Q-W4), measured in the same launches as B1
/// (`frame.md` amendment 32 point 3).
pub const WAKES: [&str; 5] = ["B1", "B2", "B3", "B1F", "B1F-store"];
/// The states of the waker of part B: sleeping, or computing, between two wakes.
pub const WAKER_STATES: [&str; 2] = ["idle", "computing"];
/// The states of the conductor of part B when the wake comes: in its wait, or spinning.
pub const CONDUCTOR_STATES: [&str; 2] = ["asleep", "awake"];
pub const PASSES: [&str; 2] = ["D1", "D2"];
/// The classes of the waiting threads of part A, one thread each: none posed (the class of a new
/// thread), or the highest of the platform (`frame.md` §3.5, Q-W2). Two classes are measured in
/// the same launch, in turn, and read against each other (`rules.rs`, `conductor_class`).
pub const CONDUCTOR_CLASSES: [&str; 2] = ["unset", "critical"];
/// The classes by default: none posed, on a new thread; the published measure waited on the
/// main thread.
const DEFAULT_CONDUCTOR_CLASSES: [&str; 1] = ["unset"];
/// "No deadline" in the list of periods of part C.
pub const NO_DEADLINE: &str = "none";

const DEFAULT_SEED: u64 = 20_261_117;
/// The steps per second of a new game (DEC-116): the rate at which Q-W1 reads the CPU cost of
/// W3.
const DEFAULT_STEPS_PER_SECOND: u64 = 120;
/// The images per second by which Q-W7 multiplies the time of a pass: the demand's 120.
const DEFAULT_IMAGES_PER_SECOND: u64 = 120;

const DEFAULT_LOAD_THREADS: u64 = 8;
const DEFAULT_MARGINS_US: &str = "25,50,100,200,500";
pub const DEFAULT_DEADLINES_NS: &str = "500000,1000000,4000000,8333333,16666667,33333333,100000000";
const DEFAULT_WAITS: u64 = 1000;
/// The least waits per series of a measure: a 99.9th percentile needs a thousand. A series
/// with fewer (a long deadline cut by the series limit, a short grid) publishes no 99.9th
/// percentile.
const LEAST_WAITS: u64 = 1000;
const DEFAULT_SERIES_LIMIT_S: u64 = 40;
const DEFAULT_ROUND_WAITS: u64 = 20;
pub const DEFAULT_GRID_HZ: &str = "60,120,144,240";
const DEFAULT_GRID_SECONDS: u64 = 60;
const DEFAULT_WARMUP_WAITS: u64 = 10;
const DEFAULT_SETTLE_MS: u64 = 2000;

const DEFAULT_B_WAKES: u64 = 100_000;
const LEAST_B_WAKES: u64 = 1000;
const DEFAULT_B_ROUND_WAKES: u64 = 10_000;
const DEFAULT_B_WARMUP_WAKES: u64 = 100;
const DEFAULT_B_SETTLE_US: u64 = 200;
const DEFAULT_B_CHANNEL_CAPACITY: u64 = 1;
const DEFAULT_B_TIMEOUT_MS: u64 = 1000;
const DEFAULT_B_CLOCK_PAIRS: u64 = 1000;
/// The share of the cheapest wake calls, in percent, whose mean the cost gates of Q-W3 read.
/// On a guess: the 1 % left out would hold the calls a preemption stretches, which are not
/// counted (more may be under load, and the cut also takes the true tail of the call); the p99
/// of `waker_cost_ns`, published, shows what is left out (`rules.rs`, Q-W3).
const DEFAULT_B_KEPT_PERCENT: u64 = 99;
/// A share in percent is at most the whole.
const WHOLE_PERCENT: u64 = 100;

const DEFAULT_C_PERIODS_NS: &str = "none,10000000000,1000000000,100000000,16666667,8333333";
const DEFAULT_C_SECONDS: u64 = 60;
const DEFAULT_C_TOP_INTERVAL_S: u64 = 1;
const DEFAULT_C_SETTLE_S: u64 = 2;
/// The fewest wakes, over the span `top` saw, by which a period must outnumber the period with
/// no deadline for Q-W5 to divide by them: below, one count of `top` weighs 2 % or more, and
/// the CPU time of the process at rest falls on a handful of wakes (10 s: 6 wakes in 60 s).
const DEFAULT_C_LEAST_WAKE_GAP: u64 = 50;

const DEFAULT_D_SIZES: &str = "1000,10000,100000,1000000";
const DEFAULT_D_RUNS: u64 = 3;
const DEFAULT_D_SAMPLES: u64 = 21;
const LEAST_D_SAMPLES: u64 = 10;
const DEFAULT_D_SAMPLE_MS: u64 = 20;
const DEFAULT_D_WARMUP_MS: u64 = 100;
/// The last batches of a warm-up of part D whose fastest pace sets the passes of a sample. The
/// batches double, so the last three hold seven eighths of the warm-up's passes and none of its
/// first, cold pass once there are four batches or more; one of them slowed by a preemption is
/// outrun by the two others.
const DEFAULT_D_WARMUP_BATCHES_COMPARED: u64 = 3;
/// The least time of a warm-up batch of part D whose pace is compared: tied to the clock, not
/// to the warm-up, so that a batch slowed by a stop is never the only one kept. At 10 us, the
/// error due to the tick of the clock is at most `clock_tick_ns` / 10 us: under 0.5 % for the
/// measuring machine, whose time counter beats at 24 MHz (`sysctl hw.tbfrequency`: 24000000),
/// 41.67 ns a tick; the dry trial of the fiche read `clock_tick_ns` at 41 ns.
const DEFAULT_D_LEAST_BATCH_US: u64 = 10;
/// The largest size of part D: its index is a u32.
const LARGEST_D_SIZE: u64 = u32::MAX as u64;

/// The variable of the changes of the clock whose mean step of one tick gives the step of the
/// clock, read at the start of parts A, B and D: the noise rule needs it (bench/shared,
/// `clock_step_ns`).
const TICK_CHANGES: &str = "T3DD_PREP_FRAME_TICK_CHANGES";

/// "auto": a count read on the machine (DEC-105).
const AUTO: &str = "auto";

/// Nanoseconds in a second: the one conversion of seconds to nanoseconds of the command.
pub const NS_PER_SECOND: u64 = 1_000_000_000;
/// Nanoseconds in a millisecond: the one conversion of nanoseconds to milliseconds of the
/// command.
pub const NS_PER_MS: u64 = 1_000_000;

/// The settings, as read.
pub struct Settings {
    pub parts: Vec<String>,
    /// The classes of the waiting threads of part A, one thread each.
    pub conductor_classes: Vec<String>,
    pub seed: u64,
    pub steps_per_second: u64,
    pub images_per_second: u64,
    pub a: Value,
    pub loads: Vec<(String, u64)>,
    pub b: Value,
    pub c_periods_ns: Vec<u64>,
    pub c_seconds: u64,
    pub c_top_interval_s: u64,
    pub c_settle_s: u64,
    pub c_least_wake_gap: u64,
    pub d: Value,
    pub frame_workers: u64,
    pub frame_workers_from: String,
}

/// The names of a list setting, each one of `known`, none twice; the default when unset.
fn names(name: &str, default: &[&str], known: &[&str]) -> Result<Vec<String>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.join(","));
    let mut out: Vec<String> = Vec::new();
    for item in text.split(',').map(str::trim) {
        if !known.contains(&item) {
            return Err(Stop::Usage(format!(
                "{name}: unknown '{item}'; known: {}",
                known.join(", ")
            )));
        }
        if !out.iter().any(|o| o == item) {
            out.push(item.to_owned());
        }
    }
    Ok(out)
}

/// A count that is `auto` by default: read on the machine.
fn count(name: &str, auto: u64) -> Result<(u64, String), Stop> {
    match setting_text(name)?.as_deref() {
        None | Some(AUTO) => Ok((auto, AUTO.to_owned())),
        Some(text) => match text.parse::<u64>() {
            Ok(n) if n >= 1 => Ok((n, "set".to_owned())),
            _ => Err(Stop::Usage(format!(
                "{name} must be '{AUTO}' or a whole number of one at least, not '{text}'"
            ))),
        },
    }
}

/// `T3DD_PREP_FRAME_B_KEPT_PERCENT` as read, refused past the whole.
fn at_most_whole(kept_percent: u64) -> Result<u64, Stop> {
    if kept_percent > WHOLE_PERCENT {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_FRAME_B_KEPT_PERCENT must be at most {WHOLE_PERCENT}, not {kept_percent}"
        )));
    }
    Ok(kept_percent)
}

/// `T3DD_PREP_FRAME_B_WAKES` and `T3DD_PREP_FRAME_B_ROUND_WAKES` as read: whole rounds only, so
/// that the p99 of each round (`latency_p99_per_round`) is read on as many values in every round;
/// fewer wakes than a round make one round, whole too.
fn whole_rounds(wakes: u64, round_wakes: u64) -> Result<(u64, u64), Stop> {
    if wakes > round_wakes && !wakes.is_multiple_of(round_wakes) {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_FRAME_B_WAKES ({wakes}) must be a multiple of \
             T3DD_PREP_FRAME_B_ROUND_WAKES ({round_wakes}): a shorter last round would weigh as \
             much as a whole one in the p99 per round"
        )));
    }
    Ok((wakes, round_wakes))
}

/// [`TICK_CHANGES`] as `lookup` gives it: by default the setting every bench takes,
/// `T3DD_BENCH_CLOCK_STEP_CHANGES`, so that the result publishes the count the bench read; within
/// the bounds of that setting, or refused by its own name.
fn tick_changes(lookup: Lookup) -> Result<u64, Stop> {
    bench_runner::own_clock_step_changes(TICK_CHANGES, lookup)
}

/// What the result file of a measure adds to the published name: the parts run, when not all
/// (`a`, `d`, `ad`…); then the classes of part A, when they are not the default (`unset-critical`).
/// The classes are part of the name only when part A runs: [`read`] refuses them otherwise.
fn variant_parts(parts: &[String], conductor_classes: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if parts != PARTS {
        out.push(parts.iter().map(|p| p.to_lowercase()).collect());
    }
    if conductor_classes != DEFAULT_CONDUCTOR_CLASSES && parts.iter().any(|p| p == "A") {
        out.push(conductor_classes.join("-"));
    }
    out
}

/// Classes other than the default asked without part A: refused, they would measure nothing.
fn classes_need_part_a(parts: &[String], conductor_classes: &[String]) -> Result<(), Stop> {
    if conductor_classes != DEFAULT_CONDUCTOR_CLASSES && !parts.iter().any(|p| p == "A") {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES={} asks for part A, which \
             T3DD_PREP_FRAME_PARTS leaves out",
            conductor_classes.join(",")
        )));
    }
    Ok(())
}

/// The threads the machine runs at once.
pub fn available_parallelism() -> u64 {
    std::thread::available_parallelism()
        .ok()
        .and_then(|n| u64::try_from(usize::from(n)).ok())
        .unwrap_or(1)
}

/// The performance cores, as the system gives them; `None` on a machine with one kind of core
/// or none read.
fn performance_cores() -> Option<u64> {
    text("sysctl", &["-n", "hw.perflevel0.logicalcpu"])
        .ok()
        .and_then(|t| t.parse().ok())
        .filter(|&n| n >= 1)
}

pub fn read(trial: bool) -> Result<Settings, Stop> {
    let parts = names("T3DD_PREP_FRAME_PARTS", &PARTS, &PARTS)?;
    let seed = whole_setting("T3DD_PREP_FRAME_SEED", DEFAULT_SEED, 0)?;
    let steps_per_second = whole_setting(
        "T3DD_PREP_FRAME_STEPS_PER_SECOND",
        DEFAULT_STEPS_PER_SECOND,
        1,
    )?;
    let images_per_second = whole_setting(
        "T3DD_PREP_FRAME_IMAGES_PER_SECOND",
        DEFAULT_IMAGES_PER_SECOND,
        1,
    )?;
    let cores = available_parallelism();

    // Part A.
    let load_names = names("T3DD_PREP_FRAME_A_LOADS", &LOADS, &LOADS)?;
    let load_threads = whole_setting("T3DD_PREP_FRAME_A_LOAD_THREADS", DEFAULT_LOAD_THREADS, 1)?;
    let (full_threads, _) = count("T3DD_PREP_FRAME_A_FULL_LOAD_THREADS", cores)?;
    let loads = load_names
        .into_iter()
        .map(|l| {
            let threads = match l.as_str() {
                "A-repos" => 0,
                "A-charge" => load_threads,
                _ => full_threads,
            };
            (l, threads)
        })
        .collect();
    let margins = wholes_setting_in(
        &setting_text,
        "T3DD_PREP_FRAME_A_MARGINS_US",
        DEFAULT_MARGINS_US,
        1,
    )?;
    let forms: Vec<String> = names("T3DD_PREP_FRAME_A_FORMS", &FORMS, &FORMS)?
        .into_iter()
        .flat_map(|f| {
            if f == "W3" {
                margins.iter().map(|m| format!("W3-{m}")).collect()
            } else {
                vec![f]
            }
        })
        .collect();
    let least_waits = if trial { 1 } else { LEAST_WAITS };
    let conductor_classes = names(
        "T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES",
        &DEFAULT_CONDUCTOR_CLASSES,
        &CONDUCTOR_CLASSES,
    )?;
    classes_need_part_a(&parts, &conductor_classes)?;
    let tick_change_count = tick_changes(&setting_text)?;
    let a = json!({
        "conductor_classes": conductor_classes,
        "tick_changes": tick_change_count,
        "forms": forms,
        "margins_us": margins,
        "deadlines_ns": wholes_setting_in(&setting_text, "T3DD_PREP_FRAME_A_DEADLINES_NS", DEFAULT_DEADLINES_NS, 1)?,
        "waits": whole_setting("T3DD_PREP_FRAME_A_WAITS", DEFAULT_WAITS, least_waits)?,
        "series_limit_ns": whole_setting("T3DD_PREP_FRAME_A_SERIES_LIMIT_S", DEFAULT_SERIES_LIMIT_S, 1)?
            .saturating_mul(NS_PER_SECOND),
        "round_waits": whole_setting("T3DD_PREP_FRAME_A_ROUND_WAITS", DEFAULT_ROUND_WAITS, 1)?,
        "grid_hz": wholes_setting_in(&setting_text, "T3DD_PREP_FRAME_A_GRID_HZ", DEFAULT_GRID_HZ, 1)?,
        "grid_seconds": whole_setting("T3DD_PREP_FRAME_A_GRID_SECONDS", DEFAULT_GRID_SECONDS, 1)?,
        "warmup_waits": whole_setting("T3DD_PREP_FRAME_A_WARMUP_WAITS", DEFAULT_WARMUP_WAITS, 0)?,
        "settle_ms": whole_setting("T3DD_PREP_FRAME_A_SETTLE_MS", DEFAULT_SETTLE_MS, 0)?,
        "p99_9_least_waits": LEAST_WAITS,
        "seed": seed,
    });

    // Part B.
    let least_wakes = if trial { 1 } else { LEAST_B_WAKES };
    let kept_percent = at_most_whole(whole_setting(
        "T3DD_PREP_FRAME_B_KEPT_PERCENT",
        DEFAULT_B_KEPT_PERCENT,
        1,
    )?)?;
    let (wakes, round_wakes) = whole_rounds(
        whole_setting("T3DD_PREP_FRAME_B_WAKES", DEFAULT_B_WAKES, least_wakes)?,
        whole_setting("T3DD_PREP_FRAME_B_ROUND_WAKES", DEFAULT_B_ROUND_WAKES, 1)?,
    )?;
    let b = json!({
        "mechanisms": names("T3DD_PREP_FRAME_B_WAKES_COMPARED", &WAKES, &WAKES)?,
        "waker_states": names("T3DD_PREP_FRAME_B_WAKER_STATES", &WAKER_STATES, &WAKER_STATES)?,
        "conductor_states": names("T3DD_PREP_FRAME_B_CONDUCTOR_STATES", &CONDUCTOR_STATES, &CONDUCTOR_STATES)?,
        "wakes": wakes,
        "round_wakes": round_wakes,
        "warmup_wakes": whole_setting("T3DD_PREP_FRAME_B_WARMUP_WAKES", DEFAULT_B_WARMUP_WAKES, 0)?,
        "settle_us": whole_setting("T3DD_PREP_FRAME_B_SETTLE_US", DEFAULT_B_SETTLE_US, 1)?,
        "channel_capacity": whole_setting("T3DD_PREP_FRAME_B_CHANNEL_CAPACITY", DEFAULT_B_CHANNEL_CAPACITY, 1)?,
        "timeout_ms": whole_setting("T3DD_PREP_FRAME_B_TIMEOUT_MS", DEFAULT_B_TIMEOUT_MS, 1)?,
        "clock_pairs": whole_setting("T3DD_PREP_FRAME_B_CLOCK_PAIRS", DEFAULT_B_CLOCK_PAIRS, 1)?,
        "kept_percent": kept_percent,
        "tick_changes": tick_change_count,
        "seed": seed,
    });

    // Part C: "none" is written 0 for the sleeper.
    let periods_text = setting_text("T3DD_PREP_FRAME_C_PERIODS_NS")?
        .unwrap_or_else(|| DEFAULT_C_PERIODS_NS.into());
    let mut c_periods_ns = Vec::new();
    for item in periods_text.split(',').map(str::trim) {
        let period = if item == NO_DEADLINE {
            0
        } else {
            match item.parse::<u64>() {
                Ok(n) if n >= 1 => n,
                _ => {
                    return Err(Stop::Usage(format!(
                        "T3DD_PREP_FRAME_C_PERIODS_NS: '{item}' is neither '{NO_DEADLINE}' nor a \
                         whole number of nanoseconds"
                    )));
                }
            }
        };
        if !c_periods_ns.contains(&period) {
            c_periods_ns.push(period);
        }
    }
    let c_seconds = whole_setting("T3DD_PREP_FRAME_C_SECONDS", DEFAULT_C_SECONDS, 1)?;
    let c_top_interval_s = whole_setting(
        "T3DD_PREP_FRAME_C_TOP_INTERVAL_S",
        DEFAULT_C_TOP_INTERVAL_S,
        1,
    )?;
    // `top` takes `seconds / interval + 1` samples: the interval must divide the duration, or
    // fewer seconds would be watched than announced.
    if c_seconds % c_top_interval_s != 0 {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_FRAME_C_TOP_INTERVAL_S ({c_top_interval_s}) must divide \
             T3DD_PREP_FRAME_C_SECONDS ({c_seconds})"
        )));
    }
    let c_settle_s = whole_setting("T3DD_PREP_FRAME_C_SETTLE_S", DEFAULT_C_SETTLE_S, 0)?;
    let c_least_wake_gap = whole_setting(
        "T3DD_PREP_FRAME_C_LEAST_WAKE_GAP",
        DEFAULT_C_LEAST_WAKE_GAP,
        1,
    )?;

    // Part D.
    let mut threads: Vec<u64> = match setting_text("T3DD_PREP_FRAME_D_THREADS")?.as_deref() {
        None | Some(AUTO) => (1..=cores).collect(),
        Some(_) => wholes_setting_in(&setting_text, "T3DD_PREP_FRAME_D_THREADS", "", 1)?,
    };
    // The frame workers take every performance core (`ordonnanceur.md`, DEC-108 Q4).
    let performance = performance_cores();
    let (frame_workers, mut frame_workers_from) = count(
        "T3DD_PREP_FRAME_D_FRAME_WORKERS",
        performance.unwrap_or(cores),
    )?;
    if frame_workers_from == AUTO {
        frame_workers_from = match performance {
            Some(_) => "auto: hw.perflevel0.logicalcpu".to_owned(),
            None => "auto: available parallelism".to_owned(),
        };
    }
    // Q-W7 reads the publication on the frame workers: their count is always measured.
    if !threads.contains(&frame_workers) {
        threads.push(frame_workers);
    }
    threads.sort_unstable();
    let sizes = wholes_setting_in(&setting_text, "T3DD_PREP_FRAME_D_SIZES", DEFAULT_D_SIZES, 1)?;
    if let Some(big) = sizes.iter().find(|&&n| n > LARGEST_D_SIZE) {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_FRAME_D_SIZES: {big} is above {LARGEST_D_SIZE}"
        )));
    }
    let least_samples = if trial { 1 } else { LEAST_D_SAMPLES };
    let samples = whole_setting(
        "T3DD_PREP_FRAME_D_SAMPLES",
        DEFAULT_D_SAMPLES,
        least_samples,
    )?;
    let runs = whole_setting("T3DD_PREP_FRAME_D_RUNS", DEFAULT_D_RUNS, 1)?;
    if runs > samples {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_FRAME_D_RUNS ({runs}) must not exceed T3DD_PREP_FRAME_D_SAMPLES ({samples})"
        )));
    }
    let d = json!({
        "passes": names("T3DD_PREP_FRAME_D_PASSES", &PASSES, &PASSES)?,
        "sizes": sizes,
        "threads": threads,
        "runs": runs,
        "samples": samples,
        "sample_ms": whole_setting("T3DD_PREP_FRAME_D_SAMPLE_MS", DEFAULT_D_SAMPLE_MS, 1)?,
        "warmup_ms": whole_setting("T3DD_PREP_FRAME_D_WARMUP_MS", DEFAULT_D_WARMUP_MS, 1)?,
        "warmup_batches_compared": whole_setting("T3DD_PREP_FRAME_D_WARMUP_BATCHES_COMPARED", DEFAULT_D_WARMUP_BATCHES_COMPARED, 1)?,
        "least_batch_us": whole_setting("T3DD_PREP_FRAME_D_LEAST_BATCH_US", DEFAULT_D_LEAST_BATCH_US, 1)?,
        "tick_changes": tick_change_count,
        "seed": seed,
    });

    Ok(Settings {
        parts,
        conductor_classes,
        seed,
        steps_per_second,
        images_per_second,
        a,
        loads,
        b,
        c_periods_ns,
        c_seconds,
        c_top_interval_s,
        c_settle_s,
        c_least_wake_gap,
        d,
        frame_workers,
        frame_workers_from,
    })
}

impl Settings {
    /// What the result file adds to the published name ([`variant_parts`]).
    pub fn variant_parts(&self) -> Vec<String> {
        variant_parts(&self.parts, &self.conductor_classes)
    }

    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        json!({
            "parts": self.parts,
            "seed": self.seed,
            "steps_per_second": self.steps_per_second,
            "images_per_second": self.images_per_second,
            "a": self.a,
            "a_loads": self.loads.iter().map(|(l, t)| json!({ "load": l, "load_threads": t })).collect::<Vec<_>>(),
            "b": self.b,
            "c": {
                "periods_ns": self.c_periods_ns,
                "seconds": self.c_seconds,
                "top_interval_s": self.c_top_interval_s,
                "settle_s": self.c_settle_s,
                "least_wake_gap": self.c_least_wake_gap,
            },
            "d": self.d,
            "d_frame_workers": self.frame_workers,
            "d_frame_workers_from": self.frame_workers_from,
            "available_parallelism": available_parallelism(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::owned;

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let named = |parts: &[&str], classes: &[&str]| {
            bench_runner::variant_name(
                "bench/resultats/P1/prep-frame-attente.json",
                &variant_parts(&owned(parts), &owned(classes)),
            )
        };
        assert_eq!(
            named(&PARTS, &["unset"]),
            "bench/resultats/P1/prep-frame-attente.json"
        );
        assert_eq!(
            named(&["A"], &["unset", "critical"]),
            "bench/resultats/P1/prep-frame-attente-a-unset-critical.json"
        );
        assert_eq!(
            named(&PARTS, &["critical"]),
            "bench/resultats/P1/prep-frame-attente-critical.json"
        );
        assert_eq!(
            named(&["D"], &["unset"]),
            "bench/resultats/P1/prep-frame-attente-d.json"
        );
    }

    /// Classes asked without part A: refused, and never in the name.
    #[test]
    fn classes_without_part_a_are_refused() {
        assert!(matches!(
            classes_need_part_a(&owned(&["D"]), &owned(&["unset", "critical"])),
            Err(Stop::Usage(_))
        ));
        assert!(classes_need_part_a(&owned(&["D"]), &owned(&["unset"])).is_ok());
        assert!(classes_need_part_a(&owned(&["A", "D"]), &owned(&["critical"])).is_ok());
        assert_eq!(variant_parts(&owned(&["D"]), &owned(&["critical"])), ["d"]);
    }

    /// The bench's own count of the changes of the clock is bounded as the setting every bench
    /// takes, and a value past the bound is refused by the bench's own name.
    #[test]
    fn a_count_of_tick_changes_past_its_bound_is_refused_by_its_name() {
        let past = (bench_runner::MOST_CLOCK_STEP_CHANGES + 1).to_string();
        let table = |name: &str| Ok((name == TICK_CHANGES).then(|| past.clone()));
        let refused = tick_changes(&table).map_err(|stop| (stop.code(), stop.message().to_owned()));
        assert!(
            matches!(&refused, Err((bench_runner::EXIT_USAGE, m)) if m.starts_with(TICK_CHANGES)),
            "{refused:?}"
        );
    }

    /// A count of wakes that leaves a shorter last round is refused, by the names of both
    /// settings; whole rounds, the defaults and fewer wakes than one round pass.
    #[test]
    fn wakes_that_leave_a_shorter_last_round_are_refused() {
        let refused = whole_rounds(105_000, DEFAULT_B_ROUND_WAKES);
        assert!(
            matches!(&refused, Err(Stop::Usage(m)) if m.contains("T3DD_PREP_FRAME_B_ROUND_WAKES")),
            "{:?}",
            refused.map_err(|stop| stop.message().to_owned())
        );
        assert!(whole_rounds(DEFAULT_B_WAKES, DEFAULT_B_ROUND_WAKES).is_ok());
        assert!(whole_rounds(200, 100).is_ok());
        assert!(whole_rounds(50, DEFAULT_B_ROUND_WAKES).is_ok());
    }

    #[test]
    fn a_kept_share_past_the_whole_is_refused() {
        assert!(matches!(at_most_whole(DEFAULT_B_KEPT_PERCENT), Ok(99)));
        assert!(matches!(at_most_whole(WHOLE_PERCENT), Ok(100)));
        assert!(matches!(
            at_most_whole(WHOLE_PERCENT + 1),
            Err(Stop::Usage(_))
        ));
    }
}
