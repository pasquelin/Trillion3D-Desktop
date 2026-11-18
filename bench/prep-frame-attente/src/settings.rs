//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build. The machine side's own settings are `bench-runner`'s.

use bench_runner::{Stop, setting_text, text, whole_setting};
use serde_json::{Value, json};

/// The parts, in the order they run by default.
pub const PARTS: [&str; 4] = ["A", "B", "C", "D"];
/// The loads of part A, by the demand's names.
pub const LOADS: [&str; 3] = ["A-repos", "A-charge", "A-charge-12"];
/// The forms of part A; `W3` stands for one form per margin.
pub const FORMS: [&str; 5] = ["W1", "W2", "W3", "W4-default", "W4-spin-hint"];
pub const WAKES: [&str; 3] = ["B1", "B2", "B3"];
/// The states of the waker of part B: sleeping, or computing, between two wakes.
pub const WAKER_STATES: [&str; 2] = ["idle", "computing"];
/// The states of the conductor of part B when the wake comes: in its wait, or spinning.
pub const CONDUCTOR_STATES: [&str; 2] = ["asleep", "awake"];
pub const PASSES: [&str; 2] = ["D1", "D2"];
/// The classes of the waiting thread of part A: none posed, as in the published measure, or the
/// highest of the platform (`frame.md` §3.5, Q-W2).
pub const CONDUCTOR_CLASSES: [&str; 2] = ["unset", "critical"];
/// The class by default: none posed, so that a run with the defaults stays comparable with the
/// published result.
pub const DEFAULT_CONDUCTOR_CLASS: &str = "unset";
/// The result part A is read against when its waiting thread has a class: the published measure,
/// none posed (commit `838186d`).
const DEFAULT_BASELINE: &str = PUBLISHED_OUTPUT;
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

/// The result file of a measure with the defaults: the published one.
pub const PUBLISHED_OUTPUT: &str = "bench/resultats/P1/prep-frame-attente.json";
const OUTPUT_EXTENSION: &str = ".json";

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
    /// The class of the waiting thread of part A.
    pub conductor_class: String,
    /// The result part A is read against, relative to the root, when the class is not the
    /// default.
    pub baseline: String,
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

/// A setting that names one of `known`; the default when unset.
fn one_of(name: &str, default: &str, known: &[&str]) -> Result<String, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    if known.contains(&text.trim()) {
        Ok(text.trim().to_owned())
    } else {
        Err(Stop::Usage(format!(
            "{name}: unknown '{text}'; known: {}",
            known.join(", ")
        )))
    }
}

/// The whole numbers of a list setting, each at least `least`, in the order given, none twice.
fn wholes(name: &str, default: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    let mut out: Vec<u64> = Vec::new();
    for item in text.split(',').map(str::trim) {
        let value: u64 = item
            .parse()
            .map_err(|_| Stop::Usage(format!("{name}: cannot read '{item}' in '{text}'")))?;
        if value < least {
            return Err(Stop::Usage(format!("{name}: {value} is below {least}")));
        }
        if !out.contains(&value) {
            out.push(value);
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

/// The result file of a measure: the published name with the defaults; otherwise the parts run,
/// when not all, and the class of the waiting thread, when one is posed, so that a measure again
/// never takes the name of the published one.
fn output_of(parts: &[String], conductor_class: &str) -> String {
    let mut name = PUBLISHED_OUTPUT
        .strip_suffix(OUTPUT_EXTENSION)
        .unwrap_or(PUBLISHED_OUTPUT)
        .to_owned();
    if parts != PARTS {
        name.push('-');
        name.extend(parts.iter().map(|p| p.to_lowercase()));
    }
    if conductor_class != DEFAULT_CONDUCTOR_CLASS {
        name.push('-');
        name.push_str(conductor_class);
    }
    name.push_str(OUTPUT_EXTENSION);
    name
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
    let margins = wholes("T3DD_PREP_FRAME_A_MARGINS_US", DEFAULT_MARGINS_US, 1)?;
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
    let conductor_class = one_of(
        "T3DD_PREP_FRAME_A_CONDUCTOR_CLASS",
        DEFAULT_CONDUCTOR_CLASS,
        &CONDUCTOR_CLASSES,
    )?;
    let baseline =
        setting_text("T3DD_PREP_FRAME_A_BASELINE")?.unwrap_or_else(|| DEFAULT_BASELINE.to_owned());
    let a = json!({
        "conductor_class": conductor_class,
        "forms": forms,
        "margins_us": margins,
        "deadlines_ns": wholes("T3DD_PREP_FRAME_A_DEADLINES_NS", DEFAULT_DEADLINES_NS, 1)?,
        "waits": whole_setting("T3DD_PREP_FRAME_A_WAITS", DEFAULT_WAITS, least_waits)?,
        "series_limit_ns": whole_setting("T3DD_PREP_FRAME_A_SERIES_LIMIT_S", DEFAULT_SERIES_LIMIT_S, 1)?
            .saturating_mul(NS_PER_SECOND),
        "round_waits": whole_setting("T3DD_PREP_FRAME_A_ROUND_WAITS", DEFAULT_ROUND_WAITS, 1)?,
        "grid_hz": wholes("T3DD_PREP_FRAME_A_GRID_HZ", DEFAULT_GRID_HZ, 1)?,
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
    let b = json!({
        "mechanisms": names("T3DD_PREP_FRAME_B_WAKES_COMPARED", &WAKES, &WAKES)?,
        "waker_states": names("T3DD_PREP_FRAME_B_WAKER_STATES", &WAKER_STATES, &WAKER_STATES)?,
        "conductor_states": names("T3DD_PREP_FRAME_B_CONDUCTOR_STATES", &CONDUCTOR_STATES, &CONDUCTOR_STATES)?,
        "wakes": whole_setting("T3DD_PREP_FRAME_B_WAKES", DEFAULT_B_WAKES, least_wakes)?,
        "round_wakes": whole_setting("T3DD_PREP_FRAME_B_ROUND_WAKES", DEFAULT_B_ROUND_WAKES, 1)?,
        "warmup_wakes": whole_setting("T3DD_PREP_FRAME_B_WARMUP_WAKES", DEFAULT_B_WARMUP_WAKES, 0)?,
        "settle_us": whole_setting("T3DD_PREP_FRAME_B_SETTLE_US", DEFAULT_B_SETTLE_US, 1)?,
        "channel_capacity": whole_setting("T3DD_PREP_FRAME_B_CHANNEL_CAPACITY", DEFAULT_B_CHANNEL_CAPACITY, 1)?,
        "timeout_ms": whole_setting("T3DD_PREP_FRAME_B_TIMEOUT_MS", DEFAULT_B_TIMEOUT_MS, 1)?,
        "clock_pairs": whole_setting("T3DD_PREP_FRAME_B_CLOCK_PAIRS", DEFAULT_B_CLOCK_PAIRS, 1)?,
        "kept_percent": kept_percent,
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
        Some(_) => wholes("T3DD_PREP_FRAME_D_THREADS", "", 1)?,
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
    let sizes = wholes("T3DD_PREP_FRAME_D_SIZES", DEFAULT_D_SIZES, 1)?;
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
        "seed": seed,
    });

    Ok(Settings {
        parts,
        conductor_class,
        baseline,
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
    /// Whether part A runs with a class on its waiting thread, and is then read against the
    /// baseline.
    pub fn reads_a_baseline(&self) -> bool {
        self.conductor_class != DEFAULT_CONDUCTOR_CLASS && self.parts.iter().any(|p| p == "A")
    }

    /// The result file of a measure ([`output_of`]).
    pub fn output(&self) -> String {
        output_of(&self.parts, &self.conductor_class)
    }

    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        json!({
            "parts": self.parts,
            "a_baseline": self.reads_a_baseline().then_some(&self.baseline),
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

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let parts =
            |list: &[&str]| -> Vec<String> { list.iter().map(|p| (*p).to_owned()).collect() };
        assert_eq!(output_of(&parts(&PARTS), "unset"), PUBLISHED_OUTPUT);
        assert_eq!(
            output_of(&parts(&["A"]), "critical"),
            "bench/resultats/P1/prep-frame-attente-a-critical.json"
        );
        assert_eq!(
            output_of(&parts(&PARTS), "critical"),
            "bench/resultats/P1/prep-frame-attente-critical.json"
        );
        assert_eq!(
            output_of(&parts(&["D"]), "unset"),
            "bench/resultats/P1/prep-frame-attente-d.json"
        );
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
