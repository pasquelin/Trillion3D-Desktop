//! The speed probe against a bridled process (`ordonnanceur.md` §3.25 point 3), played as the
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
//! - its threshold, strictly above the ratio of the two levels of cores, times one plus a margin:
//!   the performance reference speed over the efficiency one, when the bench's command gives
//!   them; without them, the design's rule on the levels read (one level, 1; levels without a
//!   given capacity, as on macOS, an assumed ratio, 4 by default); a probe stops as soon as it
//!   lasts past the threshold times the reference (it is above it: no need to go on);
//! - a slowdown flagged after `confirmations` probes in a row slower than the threshold times
//!   the reference.
//!
//! Each probe runs on one thread posed interactive, after a slice of work (a worker that has just
//! worked: a warm core), `interval` after the one before. The design probes once per reread of
//! the topology (2 000 ms by default) on a worker about to sleep: the rate of runs in a row
//! published here holds for the interval played, the rate per probe for any interval. The part
//! `throttle` plays it in one go, on the machine as it is, then beside a load on every logical
//! processor, the same reference throughout; part A plays it after its series when asked (A5
//! under each bridle and E2, with the reference given; a launch already bridled, its own).

use crate::args::Args;
use crate::platform::{self, Class};
use crate::stats::{clock_overhead, clock_step, quantile, summary, to_u64};
use crate::wake;
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The constants of the integer loop (a step of a linear congruential sequence): they define the
/// loop, not settings (README.md, « Ce qui n'est pas un réglage »).
const LOOP_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
const LOOP_INCREMENT: u64 = 1_442_695_040_888_963_407;
/// The pieces a probe is cut in, to read the clock between them and stop past the threshold: part
/// of the probe's definition, not a setting.
const PROBE_PIECES: u64 = 16;
/// The steps of the integer loop between two reads of the clock in the slice of work before a
/// probe: part of what the slice is, not a setting (README.md, « Ce qui n'est pas un réglage »).
const WARM_STEPS: u64 = 1024;

/// `iterations` dependent steps of the integer loop from `value`.
fn integer_loop(mut value: u64, iterations: u64) -> u64 {
    for _ in 0..iterations {
        value = value
            .wrapping_mul(LOOP_MULTIPLIER)
            .wrapping_add(LOOP_INCREMENT);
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
    /// The ratio of the levels assumed where the system gives no capacity of the levels.
    assumed_level_ratio: f64,
}

/// A reference given to the probe: the loop's length and its best duration, taken elsewhere
/// (unbridled, the low power mode off), and where it comes from.
#[derive(Clone)]
pub struct Given {
    iterations: u64,
    best_ns: f64,
    source: String,
}

impl Settings {
    /// The probe's settings, when `--probe-count` is given.
    pub fn read(args: &mut Args) -> Result<Option<Settings>, String> {
        let Some(count) = args.optional("probe-count") else {
            return Ok(None);
        };
        let settings = Settings {
            count: count
                .parse()
                .map_err(|_| format!("--probe-count: cannot read '{count}'"))?,
            iterations: args.value("probe-iterations")?,
            most_iterations: args.value("probe-most-iterations")?,
            resolution_multiple: args.value("probe-resolution-multiple")?,
            calibration_runs: args.value("probe-calibration-runs")?,
            interval: Duration::from_millis(args.value("probe-interval-ms")?),
            warm: Duration::from_micros(args.value("probe-warm-us")?),
            confirmations: args.value("probe-confirmations")?,
            levels_margin: args.value("probe-levels-margin")?,
            assumed_level_ratio: args.value("probe-assumed-level-ratio")?,
        };
        if settings.count == 0
            || settings.iterations == 0
            || settings.most_iterations < settings.iterations
            || settings.calibration_runs == 0
            || settings.confirmations == 0
            || settings.levels_margin <= 0.0
            || settings.assumed_level_ratio < 1.0
        {
            return Err("the probe's count, iterations, calibration runs and confirmations must be positive, its most iterations at least its iterations, its margin above 0 and its assumed ratio of the levels at least 1".into());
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
            "interval_ms": to_u64(self.interval.as_millis()),
            "warm_us": to_u64(self.warm.as_micros()),
            "confirmations": self.confirmations,
            "levels_margin": self.levels_margin,
            "assumed_level_ratio": self.assumed_level_ratio,
            "pieces_of_a_probe": PROBE_PIECES,
            "steps_between_clock_reads_of_the_warm_slice": WARM_STEPS,
        })
    }
}

/// The reference speeds the threshold is drawn from: the performance and efficiency speeds of a
/// calibration of part A, and where they come from.
pub struct Speeds {
    performance: f64,
    efficiency: f64,
    from: String,
}

/// The speeds given by `--probe-references` (`performance,efficiency`) and
/// `--probe-references-source`, when given.
pub fn speeds(args: &mut Args) -> Result<Option<Speeds>, String> {
    let Some(list) = args.optional_list::<f64>("probe-references")? else {
        return Ok(None);
    };
    let from = args.text("probe-references-source")?;
    match list.as_slice() {
        &[performance, efficiency] if performance > 0.0 && efficiency > 0.0 => Ok(Some(Speeds {
            performance,
            efficiency,
            from,
        })),
        _ => Err("--probe-references needs two positive speeds: performance,efficiency".into()),
    }
}

/// The reference given by `--probe-reference-iterations`, `--probe-reference-ns` and
/// `--probe-reference-source`, when given.
pub fn given(args: &mut Args) -> Result<Option<Given>, String> {
    let Some(iterations) = args.optional("probe-reference-iterations") else {
        return Ok(None);
    };
    let iterations: u64 = iterations
        .parse()
        .map_err(|_| format!("--probe-reference-iterations: cannot read '{iterations}'"))?;
    let best_ns: f64 = args.value("probe-reference-ns")?;
    let source = args.text("probe-reference-source")?;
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

/// The most a derived threshold reaches, the upper bound of `tasks.throttle.slowdown_factor` in the
/// design: a factor derived above it (a very high ratio, a high margin) is brought back to it, and
/// the result says so (REG-6). Part of what the threshold is, not a setting.
const MOST_SLOWDOWN_FACTOR: f64 = 100.0;

/// The levels of cores as `gdt-cpus` reads them, for the threshold without reference speeds.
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

/// The threshold of the probe: strictly above the ratio of the levels of cores, times one plus
/// the margin, at most [`MOST_SLOWDOWN_FACTOR`]. The ratio: the reference speeds' when given;
/// otherwise the design's rule on the levels read: one level, 1; several levels (their capacity
/// not read) or levels not read, the assumed ratio. The levels are read (`levels`) only then.
fn threshold(
    settings: &Settings,
    speeds: Option<&Speeds>,
    levels: impl FnOnce() -> Levels,
) -> (f64, Value) {
    let margin = 1.0 + settings.levels_margin;
    let (ratio, mut described) = match speeds {
        Some(s) => {
            // The ratio as measured, published beside: under 1, the efficiency reference faster
            // than the performance one, an inversion the bounded ratio would hide.
            let measured = s.performance / s.efficiency;
            (
                measured.max(1.0),
                json!({
                    "branch": "the reference speeds given",
                    "references_from": s.from,
                    "levels_ratio_measured": measured,
                }),
            )
        }
        None => {
            let (ratio, branch) = match levels() {
                Levels::One => (1.0, "one level of cores (gdt-cpus: not hybrid): ratio 1"),
                Levels::WithoutCapacity => (
                    settings.assumed_level_ratio,
                    "several levels of cores, their capacity not read (the bench builds under macOS only, where the system gives none, and reads none elsewhere): the assumed ratio",
                ),
                Levels::Unread => (
                    settings.assumed_level_ratio,
                    "levels of cores not read: the assumed ratio",
                ),
            };
            (ratio, json!({ "branch": branch }))
        }
    };
    let derived = ratio * margin;
    let factor = derived.min(MOST_SLOWDOWN_FACTOR);
    described["from"] = json!("the ratio of the levels of cores, times one plus the margin");
    described["levels_ratio"] = json!(ratio);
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
        let median = quantile(&runs, 0.5);
        tries.push(json!({ "iterations": iterations, "median_ns": median }));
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

/// The probe played in one go on one fresh interactive thread: its calibration (or the length of
/// the reference `given`), then each phase, the reference carried from one to the next.
/// `speeds`: the performance and efficiency reference speeds, whose ratio sets the threshold.
pub fn play(
    settings: &Settings,
    speeds: Option<&Speeds>,
    given: Option<&Given>,
    phases: &[Phase],
) -> Value {
    let step = clock_step();
    let resolution = step["step_ns"].as_f64().unwrap_or(0.0);
    let (factor, factor_described) = threshold(settings, speeds, Levels::read);
    // The reference before the first probe: the one given, or none yet.
    let first_best = given.map_or(f64::INFINITY, |g| g.best_ns);
    let played = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let posed = platform::pose(Class::Interactive);
                // What a read of the clock costs here, beside the pieces of a probe that read it.
                let clock_read = clock_overhead();
                let mut seed = black_box(LOOP_INCREMENT);
                let (iterations, tries, holds) = match given {
                    Some(g) => (g.iterations, Vec::new(), true),
                    None => calibrate(settings, resolution, &mut seed),
                };
                let mut durations: Vec<Vec<f64>> = Vec::with_capacity(phases.len());
                if holds {
                    let mut best = first_best;
                    for phase in phases {
                        let stop = AtomicBool::new(false);
                        let mut probes = Vec::with_capacity(settings.count);
                        let started = AtomicUsize::new(0);
                        std::thread::scope(|inner| {
                            if let Phase::Loaded(threads) = *phase {
                                let (stop, started) = (&stop, &started);
                                inner.spawn(move || {
                                    wake::load(threads, started, &|| !stop.load(Ordering::Relaxed));
                                });
                                // The first probe waits for every thread of the load to run.
                                while started.load(Ordering::Acquire) < threads {
                                    std::thread::yield_now();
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
                (
                    posed,
                    platform::read_class(),
                    clock_read,
                    iterations,
                    tries,
                    holds,
                    durations,
                )
            })
            .join()
            .ok()
    });
    let Some((posed, class, clock_read, iterations, tries, holds, durations)) = played else {
        return json!({ "error": "the probe's thread was lost", "pose_failures": 1 });
    };
    let reference = match given {
        Some(g) => json!({ "from": g.source, "iterations": g.iterations, "best_ns": g.best_ns }),
        None => json!({ "from": "the best duration seen in this play, from its first probe" }),
    };
    let mut described = json!({
        "settings": settings.described(),
        "clock_resolution_ns": resolution,
        "clock_read_ns": clock_read,
        "calibration": tries,
        "iterations": iterations,
        "posed": posed,
        "pose_failures": usize::from(platform::pose_failed(&posed)),
        "class_read": class,
        "threshold": factor_described,
        "reference": reference,
        "reading": format!("a probe is slower than the threshold when it lasts more than the threshold times the reference (the best duration seen, or the one given); rate_per_probe is the share of the probes of a phase that are, for any interval; flag_rate the share of the probes that can end a run of `confirmations` in a row that do, for the interval played: a false alarm rate where nothing bridles the process, a detection rate where something does; a probe stops once it lasts past the threshold times the reference, cut in {PROBE_PIECES} pieces: its duration and its ratio stop about there"),
    });
    if !holds {
        described["blocked"] = json!(format!(
            "the loop does not last {} times the clock's resolution even at {} iterations, the declared most: the probe is blocked, as the design says of a clock too coarse",
            settings.resolution_multiple, settings.most_iterations
        ));
        return described;
    }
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
                "phase": match phase { Phase::AsIs => json!("as is"), Phase::Loaded(t) => json!({ "loaded_threads": t }) },
                "probes": probes.len(),
                "duration_ns": summary(&mut sorted),
                "median_over_the_resolution": quantile(&sorted, 0.5) / resolution,
                "ratio_to_the_reference": summary(&mut ratio_figures),
                "probes_above_the_threshold": above,
                "rate_per_probe": (!probes.is_empty()).then(|| above as f64 / probes.len() as f64),
                "probes_that_can_flag": flags_here.len(),
                "probes_that_flag": flagging,
                "flag_rate": (!flags_here.is_empty()).then(|| flagging as f64 / flags_here.len() as f64),
                // `flags_here[j]` is the flag of the probe `j` of the phase, plus those of its
                // first probes that cannot end a run yet (only in the first phase).
                "first_flag_at_probe": flags_here
                    .iter()
                    .position(|f| *f)
                    .map(|j| j + first_flag.saturating_sub(range.start)),
                "best_ns_at_the_end": best,
            })
        })
        .collect();
    described["phases"] = json!(phase_results);
    described
}

/// The part `throttle`: the probe in one go, on the machine as it is, then beside a load of
/// `load-threads` threads (none at 0), the same reference throughout: its own, or the one given.
/// Its own, what the first phase ends with (the loop's length and the best duration) is the
/// unbridled reference the bench's command gives to the bridled cases.
pub fn run(args: &mut Args) -> Result<Value, String> {
    let Some(settings) = Settings::read(args)? else {
        return Err("--probe-count is missing".into());
    };
    let given = given(args)?;
    let speeds = speeds(args)?;
    let load_threads: usize = args.value("load-threads")?;
    let phases: &[Phase] = if load_threads == 0 {
        &[Phase::AsIs]
    } else {
        &[Phase::AsIs, Phase::Loaded(load_threads)]
    };
    let mut played = play(&settings, speeds.as_ref(), given.as_ref(), phases);
    // A play blocked has no phase, and gives no reference.
    if given.is_none() && played["phases"].get(0).is_some() {
        played["unbridled_reference"] = json!({
            "iterations": played["iterations"],
            "best_ns": played["phases"][0]["best_ns_at_the_end"],
            "reading": "the loop's length and the best duration of the phase on the machine as it is: the reference given to the probe of the bridled cases and of the low power mode",
        });
    }
    played["load_threads"] = json!(load_threads);
    Ok(played)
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
            assumed_level_ratio: 4.0,
        }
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
    fn an_inversion_of_the_reference_speeds_is_published() {
        // The efficiency reference faster than the performance one: the ratio bounded to 1, the
        // measured one, 0.25, beside it.
        let inverted = Speeds {
            performance: 100.0,
            efficiency: 400.0,
            from: "a test".into(),
        };
        let (factor, described) = threshold(&settings(), Some(&inverted), || Levels::One);
        assert_eq!(factor, 1.25);
        assert_eq!(described["levels_ratio"], 1.0);
        assert_eq!(described["levels_ratio_measured"], 0.25);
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
    fn the_probe_is_played_in_one_go_and_blocked_past_its_most() {
        let s = settings();
        let speeds = Speeds {
            performance: 400.0,
            efficiency: 100.0,
            from: "a test".into(),
        };
        // With the reference speeds, the levels are not read.
        let any =
            || -> Levels { unreachable!("the levels are read without reference speeds only") };
        assert_eq!(threshold(&s, Some(&speeds), any).0, 5.0);
        assert_eq!(
            threshold(&s, Some(&speeds), any).1["references_from"],
            "a test"
        );
        // Without reference speeds, the design's rule: one level, 1 × 1.25; levels without a
        // given capacity (macOS), the assumed 4 × 1.25; the branch published.
        assert_eq!(threshold(&s, None, || Levels::One).0, 1.25);
        assert_eq!(threshold(&s, None, || Levels::WithoutCapacity).0, 5.0);
        assert_eq!(threshold(&s, None, || Levels::Unread).0, 5.0);
        assert!(
            threshold(&s, None, || Levels::One).1["branch"]
                .as_str()
                .is_some_and(|b| b.starts_with("one level"))
        );
        assert_ne!(Levels::read(), Levels::Unread);
        // A derived factor above the most is brought back to it, and the result says so.
        let wide = Speeds {
            performance: 500.0,
            efficiency: 1.0,
            from: "a test".into(),
        };
        let (factor, described) = threshold(&s, Some(&wide), any);
        assert_eq!(factor, MOST_SLOWDOWN_FACTOR);
        assert_eq!(described["brought_back_to_the_most"]["derived"], 625.0);
        let played = play(&s, Some(&speeds), None, &[Phase::AsIs, Phase::Loaded(1)]);
        let resolution = played["clock_resolution_ns"].as_f64().unwrap_or(f64::NAN);
        let last = played["calibration"]
            .as_array()
            .and_then(|c| c.last())
            .and_then(|c| c["median_ns"].as_f64());
        assert!(last.is_some_and(|m| m >= 100.0 * resolution), "{played}");
        // Ten probes a phase, the first run in a row ending at the third of the play.
        assert_eq!(played["phases"][0]["probes_that_can_flag"], 8);
        assert_eq!(played["phases"][1]["probes_that_can_flag"], 10);
        assert_eq!(played["pose_failures"], 0);
        // A most under what the clock needs: blocked, no probe.
        let blocked = Settings {
            iterations: 1,
            most_iterations: 1,
            ..s
        };
        let played = play(&blocked, None, None, &[Phase::AsIs]);
        assert!(played.get("blocked").is_some() && played.get("phases").is_none());
        // A reference given: no calibration, its length kept.
        let given = Given {
            iterations: 4096,
            best_ns: 1.0,
            source: "a test".into(),
        };
        let played = play(&s, None, Some(&given), &[Phase::AsIs]);
        assert_eq!(played["iterations"], 4096);
        // Every probe lasts more than twice a nanosecond: all above, all flagging after three.
        assert_eq!(played["phases"][0]["rate_per_probe"], 1.0);
        assert_eq!(played["phases"][0]["flag_rate"], 1.0);
        // The first flag ends the first run of three: the probe 2 of the phase; in a second
        // phase, its first probe already ends one.
        assert_eq!(played["phases"][0]["first_flag_at_probe"], 2);
        let played = play(&s, None, Some(&given), &[Phase::AsIs, Phase::AsIs]);
        assert_eq!(played["phases"][1]["first_flag_at_probe"], 0);
    }
}
