//! The speed probe against a bridled process (`ordonnanceur.md` §3.25 point 3), played as the
//! design describes it, so that the bench publishes how often it would flag a slowdown that is
//! not there (false alarms) and one that is (detections):
//!
//! - an integer loop without memory, its length calibrated at the start until its median
//!   duration is at least `resolution_multiple` times the resolution of the clock (the step of
//!   `Instant`, measured), from a declared length doubled as long as needed;
//! - its reference, the best duration seen since its start, which never goes back up;
//! - its threshold, strictly above the ratio of the two levels of cores (the performance
//!   reference speed over the efficiency one, given by the bench's command): that ratio times
//!   one plus a margin; without the two references, a declared factor;
//! - a slowdown flagged after `confirmations` probes in a row slower than the threshold times
//!   the reference.
//!
//! Each probe runs on one fresh thread posed interactive (a frame worker at rest), `interval`
//! apart. The part `throttle` plays it on the machine as it is, then beside a load on every
//! logical processor; part A plays it after its series when asked (A5 under each bridle, E2
//! with the low power mode on, a launch already bridled).

use crate::args::Args;
use crate::platform::{self, Class};
use crate::stats::{clock_step, quantile, summary, to_u64};
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The constants of the integer loop (a step of a linear congruential sequence): they define the
/// loop, not settings (README.md, « Ce qui n'est pas un réglage »).
const LOOP_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
const LOOP_INCREMENT: u64 = 1_442_695_040_888_963_407;

/// `iterations` dependent steps of the integer loop from `value`.
fn integer_loop(mut value: u64, iterations: u64) -> u64 {
    for _ in 0..iterations {
        value = value
            .wrapping_mul(LOOP_MULTIPLIER)
            .wrapping_add(LOOP_INCREMENT);
    }
    value
}

/// The duration of one run of the loop, in nanoseconds.
fn one_run(iterations: u64, seed: &mut u64) -> f64 {
    let start = Instant::now();
    *seed = black_box(integer_loop(black_box(*seed), iterations));
    to_u64(start.elapsed().as_nanos()) as f64
}

/// The settings of the probe.
#[derive(Clone, Copy)]
pub struct Settings {
    /// The declared length of the loop, the start of the calibration.
    iterations: u64,
    resolution_multiple: f64,
    calibration_runs: usize,
    count: usize,
    interval: Duration,
    confirmations: usize,
    levels_margin: f64,
    fallback_factor: f64,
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
            resolution_multiple: args.value("probe-resolution-multiple")?,
            calibration_runs: args.value("probe-calibration-runs")?,
            interval: Duration::from_millis(args.value("probe-interval-ms")?),
            confirmations: args.value("probe-confirmations")?,
            levels_margin: args.value("probe-levels-margin")?,
            fallback_factor: args.value("probe-fallback-factor")?,
        };
        if settings.count == 0
            || settings.iterations == 0
            || settings.calibration_runs == 0
            || settings.confirmations == 0
            || settings.levels_margin <= 0.0
            || settings.fallback_factor <= 1.0
        {
            return Err("the probe's count, iterations, calibration runs and confirmations must be positive, its margin above 0 and its fallback factor above 1".into());
        }
        Ok(Some(settings))
    }

    fn described(&self) -> Value {
        json!({
            "declared_iterations": self.iterations,
            "resolution_multiple": self.resolution_multiple,
            "calibration_runs": self.calibration_runs,
            "probes": self.count,
            "interval_ms": to_u64(self.interval.as_millis()),
            "confirmations": self.confirmations,
            "levels_margin": self.levels_margin,
            "fallback_factor": self.fallback_factor,
        })
    }
}

/// The ratio of each duration to the best seen before it and with it.
fn ratios_to_the_best(durations: &[f64]) -> Vec<f64> {
    let mut best = f64::INFINITY;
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

/// The threshold of the probe: strictly above the ratio of the levels of cores, when the two
/// reference speeds are given; otherwise the declared factor.
fn threshold(settings: &Settings, references: Option<(f64, f64)>) -> (f64, Value) {
    match references.filter(|(p, e)| *p > 0.0 && *e > 0.0) {
        Some((performance, efficiency)) => {
            let levels = performance / efficiency;
            let factor = levels.max(1.0) * (1.0 + settings.levels_margin);
            (
                factor,
                json!({ "from": "the ratio of the levels of cores, times one plus the margin", "levels_ratio": levels, "factor": factor }),
            )
        }
        None => (
            settings.fallback_factor,
            json!({ "from": "the declared factor: no reference speeds given", "factor": settings.fallback_factor }),
        ),
    }
}

/// The probe played on one fresh interactive thread: its calibration, its durations, and where it
/// flags a slowdown. `references`: the performance and efficiency reference speeds, whose ratio
/// sets the threshold.
pub fn play(settings: &Settings, references: Option<(f64, f64)>) -> Value {
    let step = clock_step();
    let resolution = step["step_ns"].as_f64().unwrap_or(0.0);
    let played = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let posed = platform::pose(Class::Interactive);
                let mut seed = black_box(LOOP_INCREMENT);
                // The calibration: the declared length, doubled until its median lasts at least
                // the multiple of the resolution asked.
                let mut iterations = settings.iterations;
                let mut tries = Vec::new();
                loop {
                    let mut runs: Vec<f64> = (0..settings.calibration_runs)
                        .map(|_| one_run(iterations, &mut seed))
                        .collect();
                    runs.sort_by(f64::total_cmp);
                    let median = quantile(&runs, 0.5);
                    tries.push(json!({ "iterations": iterations, "median_ns": median }));
                    if median >= settings.resolution_multiple * resolution
                        || iterations > u64::MAX / 2
                    {
                        break;
                    }
                    iterations *= 2;
                }
                let mut durations = Vec::with_capacity(settings.count);
                for _ in 0..settings.count {
                    durations.push(one_run(iterations, &mut seed));
                    std::thread::sleep(settings.interval);
                }
                (posed, platform::read_class(), iterations, tries, durations)
            })
            .join()
            .ok()
    });
    let Some((posed, class, iterations, tries, durations)) = played else {
        return json!({ "error": "the probe's thread was lost", "pose_failures": 1 });
    };
    let (factor, factor_described) = threshold(settings, references);
    let ratios = ratios_to_the_best(&durations);
    let flagged = flags(&ratios, factor, settings.confirmations);
    let flagged_count = flagged.iter().filter(|f| **f).count();
    // The durations and the ratios have given the flags: sorted in place by their summaries.
    let mut sorted = durations;
    let figures = summary(&mut sorted);
    let median = quantile(&sorted, 0.5);
    let mut ratio_figures = ratios;
    json!({
        "settings": settings.described(),
        "clock_resolution_ns": resolution,
        "calibration": tries,
        "iterations": iterations,
        "posed": posed,
        "pose_failures": usize::from(platform::pose_failed(&posed)),
        "class_read": class,
        "threshold": factor_described,
        "duration_ns": figures,
        "best_ns": sorted.first(),
        "median_over_the_resolution": median / resolution,
        "ratio_to_the_best_seen": summary(&mut ratio_figures),
        "probes_that_can_flag": flagged.len(),
        "probes_that_flag": flagged_count,
        "flag_rate": (!flagged.is_empty()).then(|| flagged_count as f64 / flagged.len() as f64),
        "first_flag_at_probe": flagged.iter().position(|f| *f).map(|i| i + settings.confirmations - 1),
        "reading": "the reference is the best duration seen since the start; a probe flags a slowdown when it ends a run of `confirmations` probes in a row slower than the threshold times the reference; flag_rate is the share of the probes that can end such a run (from the confirmations-th) that do: a false alarm rate where nothing bridles the process, a detection rate where something does",
    })
}

/// The part `throttle`: the probe on the machine as it is, then beside a load of `load-threads`
/// threads that spin the same integer loop, of no class asked.
pub fn run(args: &mut Args) -> Result<Value, String> {
    let Some(settings) = Settings::read(args)? else {
        return Err("--probe-count is missing".into());
    };
    let references = args.optional_list::<f64>("references")?;
    let references = match references.as_deref() {
        None => None,
        Some(&[p, e]) => Some((p, e)),
        Some(_) => return Err("--references needs two speeds: performance,efficiency".into()),
    };
    let load_threads: usize = args.value("load-threads")?;
    let unloaded = play(&settings, references);
    let stop = AtomicBool::new(false);
    let loaded = std::thread::scope(|scope| {
        for _ in 0..load_threads {
            let stop = &stop;
            scope.spawn(move || {
                let mut value = black_box(LOOP_MULTIPLIER);
                while !stop.load(Ordering::Relaxed) {
                    value = black_box(integer_loop(value, LOAD_STEPS));
                }
            });
        }
        let loaded = play(&settings, references);
        stop.store(true, Ordering::Relaxed);
        loaded
    });
    Ok(json!({
        "references": references.map(|(p, e)| json!({ "performance": p, "efficiency": e })),
        "load_threads": load_threads,
        "unloaded": unloaded,
        "loaded": loaded,
    }))
}

/// The steps of the load's loop between two reads of its stop: part of the load's definition,
/// not a setting.
const LOAD_STEPS: u64 = 4_096;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reference_is_the_best_seen_and_flags_need_runs_in_a_row() {
        let ratios = ratios_to_the_best(&[10.0, 8.0, 40.0, 40.0, 40.0, 8.0, 40.0]);
        assert_eq!(ratios, [1.0, 1.0, 5.0, 5.0, 5.0, 1.0, 5.0]);
        // Three in a row above 4: the fifth probe flags; one alone never does.
        assert_eq!(flags(&ratios, 4.0, 3), [false, false, true, false, false]);
        assert_eq!(flags(&ratios, 4.0, 1).iter().filter(|f| **f).count(), 4);
    }

    #[test]
    fn the_threshold_is_strictly_above_the_levels() {
        let settings = Settings {
            iterations: 64,
            resolution_multiple: 100.0,
            calibration_runs: 3,
            count: 10,
            interval: Duration::ZERO,
            confirmations: 3,
            levels_margin: 0.25,
            fallback_factor: 2.0,
        };
        assert_eq!(threshold(&settings, Some((400.0, 100.0))).0, 5.0);
        assert_eq!(threshold(&settings, None).0, 2.0);
        // Played here: its calibration stops at a length whose median lasts at least a hundred
        // steps of the clock.
        let played = play(&settings, Some((400.0, 100.0)));
        let resolution = played["clock_resolution_ns"].as_f64().unwrap_or(f64::NAN);
        let last = played["calibration"]
            .as_array()
            .and_then(|c| c.last())
            .and_then(|c| c["median_ns"].as_f64());
        assert!(last.is_some_and(|m| m >= 100.0 * resolution), "{played}");
        assert_eq!(played["probes_that_can_flag"], 8);
        assert_eq!(played["pose_failures"], 0);
    }
}
