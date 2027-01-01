//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build. The machine side's own settings are `bench-runner`'s.

use crate::fields;
use crate::pieces::Resume;
use bench_runner::{DERIVED, Stop, setting_text, whole_setting, wholes_setting_in};
use serde_json::{Value, json};

/// The parts, in the order they run by default.
pub const PARTS: [&str; 4] = ["A", "B", "C", "D"];
/// The loads of part A, by the demand's names.
pub const LOADS: [&str; 3] = ["A-repos", "A-charge", "A-charge-12"];
/// The forms of part A; `W3` stands for one form per margin; `W5`, the semaphore of the dispatch
/// library of Apple (`002-boucle-d-image` A22.7, way A2'), and `W6`, the strict timer of its kernel
/// (way A3), on Apple's systems only.
pub const FORMS: [&str; 7] = [
    fields::W1,
    fields::W2,
    "W3",
    fields::W4_DEFAULT,
    fields::W4_SPIN_HINT,
    fields::W5,
    fields::W6,
];
/// The forms by default: the five of the demand, as the published measure ran them; `W5` and `W6` are
/// asked by name (« Mesure du retard du réveil » of the fiche).
const DEFAULT_FORMS: [&str; 5] = [
    fields::W1,
    fields::W2,
    "W3",
    fields::W4_DEFAULT,
    fields::W4_SPIN_HINT,
];
/// The wakes of part B: B1 to B3, then B1 on a flag (`B1F`) and the write of the flag alone
/// (`B1F-store`, read by no comparison of Q-W4), measured in the same launches as B1
/// (`002-boucle-d-image` A32.3).
pub const WAKES: [&str; 5] = [
    fields::B1,
    fields::B2,
    fields::B3,
    fields::B1F,
    fields::B1F_STORE,
];
/// The states of the waker of part B: sleeping, or computing, between two wakes.
pub const WAKER_STATES: [&str; 2] = [fields::IDLE, fields::COMPUTING];
/// The states of the conductor of part B when the wake comes: in its wait, or spinning.
pub const CONDUCTOR_STATES: [&str; 2] = [fields::ASLEEP, fields::AWAKE];
pub const PASSES: [&str; 2] = [fields::D1, fields::D2];
/// The classes of the waiting threads of part A, one thread each: none posed (the class of a new
/// thread), the highest of the platform (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5, Q-W2), or a POSIX policy of fixed
/// priority at its highest priority (`002-boucle-d-image` A22.7, way A4'). Several classes are
/// measured in the same launch, in turn; `critical` is read against `unset` (`rules.rs`,
/// `conductor_class`). The load threads take their classes among the same.
pub const CONDUCTOR_CLASSES: [&str; 4] = [
    fields::UNSET,
    fields::CRITICAL,
    fields::FIFO,
    fields::ROUND_ROBIN,
];
/// The classes by default: none posed, on a new thread; the published measure waited on the
/// main thread.
const DEFAULT_CONDUCTOR_CLASSES: [&str; 1] = [fields::UNSET];
/// The classes of the load threads by default: none posed, as the published measure ran them.
const DEFAULT_LOAD_CLASSES: [&str; 1] = [fields::UNSET];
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
/// The waits of every series of the second pass of part A, run only for the way chosen among those
/// that hold the budget on the first pass (spec 380, the choices of the maintainer of
/// 2026-12-21): the 10⁵ of `002-boucle-d-image` A22.7.
const DEFAULT_SECOND_PASS_WAITS: u64 = 100_000;
/// The least waits per series of a measure: a 99.9th percentile needs a thousand. A series
/// with fewer (a long deadline cut by the series limit, a short grid) publishes no 99.9th
/// percentile.
const LEAST_WAITS: u64 = 1000;
const DEFAULT_SERIES_LIMIT_S: u64 = 40;
const DEFAULT_ROUND_WAITS: u64 = 20;
pub const DEFAULT_GRID_HZ: &str = "30,60,120,144,240";
const DEFAULT_GRID_SECONDS: u64 = 60;
const DEFAULT_WARMUP_WAITS: u64 = 10;
const DEFAULT_SETTLE_MS: u64 = 2000;
/// No limit on the time of a command that resumes part A.
const NO_TIME_LIMIT: u64 = 0;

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

use bench_runner::NANOS_PER_SECOND;

/// The settings, as read.
pub struct Settings {
    pub parts: Vec<&'static str>,
    /// The classes of the waiting threads of part A, one thread each.
    pub conductor_classes: Vec<&'static str>,
    /// The classes of the load threads of part A, taken in turn.
    pub load_classes: Vec<&'static str>,
    pub seed: u64,
    pub steps_per_second: u64,
    pub images_per_second: u64,
    pub a: Value,
    /// The waits of every series of the second pass of part A (`second_pass.rs`).
    pub a_second_pass_waits: u64,
    /// Part A in pieces kept from one command to the next (`pieces.rs`); `None`: in one go.
    pub a_resume: Option<Resume>,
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

/// The names of a list setting, each one of `known`, none twice, in the order given; the default
/// when unset.
fn names(name: &str, default: &[&str], known: &[&'static str]) -> Result<Vec<&'static str>, Stop> {
    bench_runner::names_given_in(&setting_text, name, default, known)
}

/// A count that is `auto` by default: read on the machine.
fn count(name: &str, auto: u64) -> Result<(u64, String), Stop> {
    Ok(match bench_runner::derived_or_whole(name)? {
        None => (auto, DERIVED.to_owned()),
        Some(n) => (n, "set".to_owned()),
    })
}

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `a_conductor_classes`.
const A_CONDUCTOR_CLASSES_VAR: &str = "T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES";
/// The variable of the setting `a_load_classes`.
const A_LOAD_CLASSES_VAR: &str = "T3DD_PREP_FRAME_A_LOAD_CLASSES";
/// The variable of the setting `a_resume`.
const A_RESUME_VAR: &str = "T3DD_PREP_FRAME_A_RESUME";
/// The variable of the time of a command that resumes part A.
const A_MINUTES_VAR: &str = "T3DD_PREP_FRAME_A_MINUTES";
/// What the name of a result says before the classes of the load threads.
const LOAD_CLASSES_IN_THE_NAME: &str = "charge";
/// The variable of the setting `b_kept_percent`.
const B_KEPT_PERCENT_VAR: &str = "T3DD_PREP_FRAME_B_KEPT_PERCENT";
/// The variable of the setting `b_round_wakes`.
const B_ROUND_WAKES_VAR: &str = "T3DD_PREP_FRAME_B_ROUND_WAKES";
/// The variable of the setting `b_wakes`.
const B_WAKES_VAR: &str = "T3DD_PREP_FRAME_B_WAKES";
/// The variable of the setting `c_periods_ns`.
const C_PERIODS_NS_VAR: &str = "T3DD_PREP_FRAME_C_PERIODS_NS";
/// The variable of the setting `c_seconds`.
const C_SECONDS_VAR: &str = "T3DD_PREP_FRAME_C_SECONDS";
/// The variable of the setting `c_top_interval_s`.
const C_TOP_INTERVAL_S_VAR: &str = "T3DD_PREP_FRAME_C_TOP_INTERVAL_S";
/// The variable of the setting `d_runs`.
const D_RUNS_VAR: &str = "T3DD_PREP_FRAME_D_RUNS";
/// The variable of the setting `d_samples`.
const D_SAMPLES_VAR: &str = "T3DD_PREP_FRAME_D_SAMPLES";
/// The variable of the setting `d_sizes`.
const D_SIZES_VAR: &str = "T3DD_PREP_FRAME_D_SIZES";
/// The variable of the setting `parts`.
const PARTS_VAR: &str = "T3DD_PREP_FRAME_PARTS";

/// `T3DD_PREP_FRAME_B_KEPT_PERCENT` as read, refused past the whole.
fn at_most_whole(kept_percent: u64) -> Result<u64, Stop> {
    if kept_percent > bench_runner::WHOLE_PERCENT {
        return Err(Stop::Usage(format!(
            "{B_KEPT_PERCENT_VAR} must be at most {}, not {kept_percent}",
            bench_runner::WHOLE_PERCENT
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
            "{B_WAKES_VAR} ({wakes}) must be a multiple of \
             {B_ROUND_WAKES_VAR} ({round_wakes}): a shorter last round would weigh as \
             much as a whole one in the p99 per round"
        )));
    }
    Ok((wakes, round_wakes))
}

/// What the result file of a measure adds to the published name: the parts run, when not all
/// (`a`, `d`, `ad`…); then the classes of the waiting threads of part A, when they are not the
/// default (`unset-critical`); then those of its load threads, when they are not the default
/// (`charge-critical`). The classes are part of the name only when part A runs: [`read`] refuses
/// them otherwise.
fn variant_parts(parts: &[&str], conductor_classes: &[&str], load_classes: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    if parts != PARTS {
        out.push(parts.iter().map(|p| p.to_lowercase()).collect());
    }
    if !parts.contains(&"A") {
        return out;
    }
    if conductor_classes != DEFAULT_CONDUCTOR_CLASSES {
        out.push(conductor_classes.join("-"));
    }
    if load_classes != DEFAULT_LOAD_CLASSES {
        out.push(format!(
            "{LOAD_CLASSES_IN_THE_NAME}-{}",
            load_classes.join("-")
        ));
    }
    out
}

/// Classes other than the default asked without part A: refused, they would measure nothing.
fn classes_need_part_a(
    parts: &[&str],
    conductor_classes: &[&str],
    load_classes: &[&str],
) -> Result<(), Stop> {
    if parts.contains(&"A") {
        return Ok(());
    }
    for (var, classes, default) in [
        (
            A_CONDUCTOR_CLASSES_VAR,
            conductor_classes,
            &DEFAULT_CONDUCTOR_CLASSES,
        ),
        (A_LOAD_CLASSES_VAR, load_classes, &DEFAULT_LOAD_CLASSES),
    ] {
        if classes != default {
            return Err(Stop::Usage(format!(
                "{var}={} asks for part A, which {PARTS_VAR} leaves out",
                classes.join(bench_runner::LIST_SEPARATOR)
            )));
        }
    }
    Ok(())
}

/// The resumption asked by `name` and `minutes`. The name is that of a folder: letters, digits and
/// dashes only. Part A alone runs in pieces: another part would run again at every command.
fn resume_of(parts: &[&str], name: Option<String>, minutes: u64) -> Result<Option<Resume>, Stop> {
    let Some(name) = name else {
        if minutes == NO_TIME_LIMIT {
            return Ok(None);
        }
        return Err(Stop::Usage(format!(
            "{A_MINUTES_VAR}={minutes} needs {A_RESUME_VAR}: what a command leaves is lost without it"
        )));
    };
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(Stop::Usage(format!(
            "{A_RESUME_VAR} must be letters, digits and dashes, not '{name}'"
        )));
    }
    if parts != ["A"] {
        return Err(Stop::Usage(format!(
            "{A_RESUME_VAR} resumes part A alone: set {PARTS_VAR}=A"
        )));
    }
    Ok(Some(Resume {
        name,
        minutes: (minutes != NO_TIME_LIMIT).then_some(minutes),
    }))
}

/// The performance cores, as the system gives them; `None` on a machine with one kind of core
/// or none read.
fn performance_cores() -> Option<u64> {
    bench_runner::sysctl_number(bench_runner::PERFORMANCE_LOGICAL_CORES_KEY).filter(|&n| n >= 1)
}

pub fn read(trial: bool) -> Result<Settings, Stop> {
    let parts = names(PARTS_VAR, &PARTS, &PARTS)?;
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
    let cores = bench_runner::pair::units_or_one();

    // Part A.
    let load_names = names("T3DD_PREP_FRAME_A_LOADS", &LOADS, &LOADS)?;
    let load_threads = whole_setting("T3DD_PREP_FRAME_A_LOAD_THREADS", DEFAULT_LOAD_THREADS, 1)?;
    let (full_threads, _) = count("T3DD_PREP_FRAME_A_FULL_LOAD_THREADS", cores)?;
    let loads = load_names
        .into_iter()
        .map(|l| {
            let threads = match l {
                "A-repos" => 0,
                "A-charge" => load_threads,
                _ => full_threads,
            };
            (l.to_owned(), threads)
        })
        .collect();
    let margins = wholes_setting_in(
        &setting_text,
        "T3DD_PREP_FRAME_A_MARGINS_US",
        DEFAULT_MARGINS_US,
        1,
    )?;
    let forms: Vec<String> = names("T3DD_PREP_FRAME_A_FORMS", &DEFAULT_FORMS, &FORMS)?
        .into_iter()
        .flat_map(|f| {
            if f == "W3" {
                margins.iter().map(|m| format!("W3-{m}")).collect()
            } else {
                vec![f.to_owned()]
            }
        })
        .collect();
    let least_waits = bench_runner::least_in(trial, LEAST_WAITS);
    let conductor_classes = names(
        A_CONDUCTOR_CLASSES_VAR,
        &DEFAULT_CONDUCTOR_CLASSES,
        &CONDUCTOR_CLASSES,
    )?;
    let load_classes = names(
        A_LOAD_CLASSES_VAR,
        &DEFAULT_LOAD_CLASSES,
        &CONDUCTOR_CLASSES,
    )?;
    classes_need_part_a(&parts, &conductor_classes, &load_classes)?;
    let tick_change_count = bench_runner::own_clock_step_changes(TICK_CHANGES, &setting_text)?;
    let a = json!({
        fields::CONDUCTOR_CLASSES: conductor_classes,
        fields::LOAD_CLASSES: load_classes,
        fields::TICK_CHANGES: tick_change_count,
        fields::FORMS: forms,
        "margins_us": margins,
        fields::DEADLINES_NS: wholes_setting_in(&setting_text, "T3DD_PREP_FRAME_A_DEADLINES_NS", DEFAULT_DEADLINES_NS, 1)?,
        fields::WAITS: whole_setting("T3DD_PREP_FRAME_A_WAITS", DEFAULT_WAITS, least_waits)?,
        fields::SERIES_LIMIT_NS: whole_setting("T3DD_PREP_FRAME_A_SERIES_LIMIT_S", DEFAULT_SERIES_LIMIT_S, 1)?
            .saturating_mul(NANOS_PER_SECOND),
        fields::ROUND_WAITS: whole_setting("T3DD_PREP_FRAME_A_ROUND_WAITS", DEFAULT_ROUND_WAITS, 1)?,
        fields::GRID_HZ: wholes_setting_in(&setting_text, "T3DD_PREP_FRAME_A_GRID_HZ", DEFAULT_GRID_HZ, 1)?,
        fields::GRID_RATES_BEFORE: 0,
        fields::GRID_SECONDS: whole_setting("T3DD_PREP_FRAME_A_GRID_SECONDS", DEFAULT_GRID_SECONDS, 1)?,
        fields::WARMUP_WAITS: whole_setting("T3DD_PREP_FRAME_A_WARMUP_WAITS", DEFAULT_WARMUP_WAITS, 0)?,
        fields::SETTLE_MS: whole_setting("T3DD_PREP_FRAME_A_SETTLE_MS", DEFAULT_SETTLE_MS, 0)?,
        fields::P99_9_LEAST_WAITS: LEAST_WAITS,
        fields::SEED: seed,
    });

    let a_second_pass_waits = whole_setting(
        "T3DD_PREP_FRAME_A_SECOND_PASS_WAITS",
        DEFAULT_SECOND_PASS_WAITS,
        least_waits,
    )?;
    let a_resume = resume_of(
        &parts,
        setting_text(A_RESUME_VAR)?,
        whole_setting(A_MINUTES_VAR, NO_TIME_LIMIT, 0)?,
    )?;

    // Part B.
    let least_wakes = bench_runner::least_in(trial, LEAST_B_WAKES);
    let kept_percent = at_most_whole(whole_setting(
        B_KEPT_PERCENT_VAR,
        DEFAULT_B_KEPT_PERCENT,
        1,
    )?)?;
    let (wakes, round_wakes) = whole_rounds(
        whole_setting(B_WAKES_VAR, DEFAULT_B_WAKES, least_wakes)?,
        whole_setting(B_ROUND_WAKES_VAR, DEFAULT_B_ROUND_WAKES, 1)?,
    )?;
    let b = json!({
        fields::MECHANISMS: names("T3DD_PREP_FRAME_B_WAKES_COMPARED", &WAKES, &WAKES)?,
        fields::WAKER_STATES: names("T3DD_PREP_FRAME_B_WAKER_STATES", &WAKER_STATES, &WAKER_STATES)?,
        fields::CONDUCTOR_STATES: names("T3DD_PREP_FRAME_B_CONDUCTOR_STATES", &CONDUCTOR_STATES, &CONDUCTOR_STATES)?,
        fields::WAKES: wakes,
        fields::ROUND_WAKES: round_wakes,
        fields::WARMUP_WAKES: whole_setting("T3DD_PREP_FRAME_B_WARMUP_WAKES", DEFAULT_B_WARMUP_WAKES, 0)?,
        fields::SETTLE_US: whole_setting("T3DD_PREP_FRAME_B_SETTLE_US", DEFAULT_B_SETTLE_US, 1)?,
        fields::CHANNEL_CAPACITY: whole_setting("T3DD_PREP_FRAME_B_CHANNEL_CAPACITY", DEFAULT_B_CHANNEL_CAPACITY, 1)?,
        fields::TIMEOUT_MS: whole_setting("T3DD_PREP_FRAME_B_TIMEOUT_MS", DEFAULT_B_TIMEOUT_MS, 1)?,
        fields::CLOCK_PAIRS: whole_setting("T3DD_PREP_FRAME_B_CLOCK_PAIRS", DEFAULT_B_CLOCK_PAIRS, 1)?,
        fields::KEPT_PERCENT: kept_percent,
        fields::TICK_CHANGES: tick_change_count,
        fields::SEED: seed,
    });

    // Part C: "none" is written 0 for the sleeper.
    let periods_text =
        setting_text(C_PERIODS_NS_VAR)?.unwrap_or_else(|| DEFAULT_C_PERIODS_NS.into());
    let mut c_periods_ns = Vec::new();
    for item in bench_runner::list_items(&periods_text) {
        let period = if item == NO_DEADLINE {
            0
        } else {
            match item.parse::<u64>() {
                Ok(n) if n >= 1 => n,
                _ => {
                    return Err(Stop::Usage(format!(
                        "{C_PERIODS_NS_VAR}: '{item}' is neither '{NO_DEADLINE}' nor a \
                         whole number of nanoseconds"
                    )));
                }
            }
        };
        if !c_periods_ns.contains(&period) {
            c_periods_ns.push(period);
        }
    }
    let c_seconds = whole_setting(C_SECONDS_VAR, DEFAULT_C_SECONDS, 1)?;
    let c_top_interval_s = whole_setting(C_TOP_INTERVAL_S_VAR, DEFAULT_C_TOP_INTERVAL_S, 1)?;
    // `top` takes `seconds / interval + 1` samples: the interval must divide the duration, or
    // fewer seconds would be watched than announced.
    if c_seconds % c_top_interval_s != 0 {
        return Err(Stop::Usage(format!(
            "{C_TOP_INTERVAL_S_VAR} ({c_top_interval_s}) must divide \
             {C_SECONDS_VAR} ({c_seconds})"
        )));
    }
    let c_settle_s = whole_setting("T3DD_PREP_FRAME_C_SETTLE_S", DEFAULT_C_SETTLE_S, 0)?;
    let c_least_wake_gap = whole_setting(
        "T3DD_PREP_FRAME_C_LEAST_WAKE_GAP",
        DEFAULT_C_LEAST_WAKE_GAP,
        1,
    )?;

    // Part D.
    let d_threads = "T3DD_PREP_FRAME_D_THREADS";
    let mut threads: Vec<u64> = match setting_text(d_threads)?.as_deref() {
        None | Some(DERIVED) => (1..=cores).collect(),
        Some(_) => wholes_setting_in(&setting_text, d_threads, "", 1)?,
    };
    // The frame workers take every performance core (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, DEC-108 Q4).
    let performance = performance_cores();
    let (frame_workers, mut frame_workers_from) = count(
        "T3DD_PREP_FRAME_D_FRAME_WORKERS",
        performance.unwrap_or(cores),
    )?;
    if frame_workers_from == DERIVED {
        frame_workers_from = match performance {
            Some(_) => format!("{DERIVED}: {}", bench_runner::PERFORMANCE_LOGICAL_CORES_KEY),
            None => format!("{DERIVED}: available parallelism"),
        };
    }
    // Q-W7 reads the publication on the frame workers: their count is always measured.
    if !threads.contains(&frame_workers) {
        threads.push(frame_workers);
    }
    threads.sort_unstable();
    let sizes = wholes_setting_in(&setting_text, D_SIZES_VAR, DEFAULT_D_SIZES, 1)?;
    if let Some(big) = sizes.iter().find(|&&n| n > LARGEST_D_SIZE) {
        return Err(Stop::Usage(format!(
            "{D_SIZES_VAR}: {big} is above {LARGEST_D_SIZE}"
        )));
    }
    let least_samples = bench_runner::least_in(trial, LEAST_D_SAMPLES);
    let samples = whole_setting(D_SAMPLES_VAR, DEFAULT_D_SAMPLES, least_samples)?;
    let runs = whole_setting(D_RUNS_VAR, DEFAULT_D_RUNS, 1)?;
    if runs > samples {
        return Err(Stop::Usage(format!(
            "{D_RUNS_VAR} ({runs}) must not exceed {D_SAMPLES_VAR} ({samples})"
        )));
    }
    let d = json!({
        fields::PASSES: names("T3DD_PREP_FRAME_D_PASSES", &PASSES, &PASSES)?,
        fields::SIZES: sizes,
        fields::THREADS: threads,
        fields::RUNS: runs,
        fields::SAMPLES: samples,
        fields::SAMPLE_MS: whole_setting("T3DD_PREP_FRAME_D_SAMPLE_MS", DEFAULT_D_SAMPLE_MS, 1)?,
        fields::WARMUP_MS: whole_setting("T3DD_PREP_FRAME_D_WARMUP_MS", DEFAULT_D_WARMUP_MS, 1)?,
        fields::WARMUP_BATCHES_COMPARED: whole_setting("T3DD_PREP_FRAME_D_WARMUP_BATCHES_COMPARED", DEFAULT_D_WARMUP_BATCHES_COMPARED, 1)?,
        fields::LEAST_BATCH_US: whole_setting("T3DD_PREP_FRAME_D_LEAST_BATCH_US", DEFAULT_D_LEAST_BATCH_US, 1)?,
        fields::TICK_CHANGES: tick_change_count,
        fields::SEED: seed,
    });

    Ok(Settings {
        parts,
        conductor_classes,
        load_classes,
        seed,
        steps_per_second,
        images_per_second,
        a,
        a_second_pass_waits,
        a_resume,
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
        variant_parts(&self.parts, &self.conductor_classes, &self.load_classes)
    }

    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        json!({
            "parts": self.parts,
            fields::SEED: self.seed,
            "steps_per_second": self.steps_per_second,
            "images_per_second": self.images_per_second,
            "a": self.a,
            "a_second_pass_waits": self.a_second_pass_waits,
            "a_resume": self.a_resume.as_ref().map(|r| json!({ "name": r.name, "minutes": r.minutes })),
            "a_loads": self.loads.iter().map(|(l, t)| json!({ fields::LOAD: l, fields::LOAD_THREADS: t })).collect::<Vec<_>>(),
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
            fields::AVAILABLE_PARALLELISM: bench_runner::pair::units_or_one(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let named_with = |parts: &[&str], classes: &[&str], loads: &[&str]| {
            bench_runner::variant_name(
                "bench/resultats/P1/prep-frame-attente.json",
                &variant_parts(parts, classes, loads),
            )
        };
        let named = |parts: &[&str], classes: &[&str]| named_with(parts, classes, &["unset"]);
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
        // The classes of the load threads, when not the default, after those of the waiting
        // threads: the two measures of the wake never take one name.
        assert_eq!(
            named_with(&["A"], &["unset", "critical", "fifo"], &["critical"]),
            "bench/resultats/P1/prep-frame-attente-a-unset-critical-fifo-charge-critical.json"
        );
        assert_eq!(
            named_with(
                &["A"],
                &["unset", "critical", "fifo"],
                &["unset", "critical"]
            ),
            "bench/resultats/P1/prep-frame-attente-a-unset-critical-fifo-charge-unset-critical.json"
        );
        assert_eq!(
            named_with(&["A"], &["unset", "critical", "fifo"], &["unset"]),
            "bench/resultats/P1/prep-frame-attente-a-unset-critical-fifo.json"
        );
    }

    /// A resumption is a folder name, for part A alone; a time without one is refused.
    #[test]
    fn a_resumption_is_a_plain_name_for_part_a_alone() {
        let night = || Some("night-1".to_owned());
        assert!(matches!(resume_of(&PARTS, None, 0), Ok(None)));
        assert!(matches!(
            resume_of(&["A"], night(), 0),
            Ok(Some(Resume { minutes: None, .. }))
        ));
        assert!(matches!(
            resume_of(&["A"], night(), 60),
            Ok(Some(Resume { name, minutes: Some(60) })) if name == "night-1"
        ));
        for (parts, name, minutes) in [
            (&["A"][..], None, 60),
            (&PARTS[..], night(), 0),
            (&["A"][..], Some("../out".to_owned()), 0),
            (&["A"][..], Some(String::new()), 0),
        ] {
            assert!(matches!(
                resume_of(parts, name, minutes),
                Err(Stop::Usage(_))
            ));
        }
    }

    /// Classes asked without part A: refused, and never in the name.
    #[test]
    fn classes_without_part_a_are_refused() {
        assert!(matches!(
            classes_need_part_a(&["D"], &["unset", "critical"], &["unset"]),
            Err(Stop::Usage(_))
        ));
        assert!(matches!(
            classes_need_part_a(&["D"], &["unset"], &["critical"]),
            Err(Stop::Usage(m)) if m.contains(A_LOAD_CLASSES_VAR)
        ));
        assert!(classes_need_part_a(&["D"], &["unset"], &["unset"]).is_ok());
        assert!(classes_need_part_a(&["A", "D"], &["critical"], &["critical"]).is_ok());
        assert_eq!(variant_parts(&["D"], &["critical"], &["critical"]), ["d"]);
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
        assert!(matches!(
            at_most_whole(bench_runner::WHOLE_PERCENT),
            Ok(100)
        ));
        assert!(matches!(
            at_most_whole(bench_runner::WHOLE_PERCENT + 1),
            Err(Stop::Usage(_))
        ));
    }
}
