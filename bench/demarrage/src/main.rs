//! The command of the bench `demarrage`: how long the engine takes to start, when the measures of
//! the machine it leaves to the background end, and what the stopwatch costs before and after its
//! calibration (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/demarrage/Cargo.toml --target-dir target/bench/demarrage -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s. This
//! command does what is the bench's own: it reads its settings before anything is built
//! (`settings.rs`), builds the measured program (`timed/`) at the CPU level of the machine, launches
//! it once per case and per run in an order drawn at each round, and sums up its figures.

// The words both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;
mod settings;

use std::path::Path;
use std::process::ExitCode;

use bench_runner::{Bench, Context, SplitMix64, Stop, TimedBuild, TimedProgram};
use serde_json::{Map, Value, json};

/// The packages whose version the result records.
const RECORDED_PACKAGES: [&str; 1] = ["quanta"];

/// The measured program.
const TIMED_BUILD: TimedProgram<'static> =
    bench_runner::timed_program!("timed", &RECORDED_PACKAGES);

/// The start of a machine never seen: its folder of cache is empty.
const FIRST: &str = "first_start";
/// The start of a machine already measured: its folder of cache holds the saturation of the copies.
const KEPT: &str = "start_with_the_kept_measure";
/// The stopwatch alone, in a process without the engine.
const STOPWATCH: &str = "stopwatch";
/// Fixed (structure): the cases, each launched once a round.
const CASES: [&str; 3] = [FIRST, KEPT, STOPWATCH];

/// Fixed (structure): the figures of a start.
const START_FIGURES: [&[&str]; 6] = [
    &[fields::DECLARED_MS],
    &[fields::INSTALLED_MS],
    &[fields::SERVED_MS],
    &[fields::CALIBRATED_MS],
    &[fields::COPIES_MS],
    &[fields::COPIES_THREADS],
];
/// Fixed (structure): the figures of the stopwatch.
const STOPWATCH_FIGURES: [&[&str]; 5] = [
    &[fields::CALIBRATION_MS],
    &[fields::BEFORE, fields::START_ELAPSED_NS],
    &[fields::AFTER, fields::START_ELAPSED_NS],
    &[fields::BEFORE, fields::LAP_NS],
    &[fields::AFTER, fields::LAP_NS],
];

/// The bench: its settings once read, its program once built.
#[derive(Default)]
struct Start {
    settings: Option<Value>,
    built: TimedBuild,
}

fn main() -> ExitCode {
    bench_runner::main(&mut Start::default())
}

/// What a launch of `case` is given; `cache` is its folder of cache.
fn params(case: &str, cache: &Path, settings: &Value) -> Value {
    let mut given = settings.clone();
    given[fields::PART] = json!(if case == STOPWATCH {
        fields::STOPWATCH
    } else {
        fields::START
    });
    given[fields::CACHE] = json!(cache.to_string_lossy());
    given
}

/// Launches the program on `case` with an existing folder of cache `cache`, and gives its result.
fn launch(context: &Context, case: &str, cache: &Path, settings: &Value) -> Result<Value, Stop> {
    std::fs::create_dir_all(cache)
        .map_err(|error| Stop::Failed(format!("the folder of cache of {case}: {error}")))?;
    let mut command = std::process::Command::new(TIMED_BUILD.program_path(&context.root));
    // A shipped game opens the project of its working folder: an empty one here.
    command
        .args([
            bench_runner::PARAMS,
            &params(case, cache, settings).to_string(),
        ])
        .current_dir(cache);
    let before = context.machine.conditions();
    let read = bench_runner::printed_json(TIMED_BUILD.program, &mut command)?;
    let after = context.machine.conditions();
    let mut run = read["result"].clone();
    run["machine_not_at_rest"] =
        json!(context.not_at_rest_around(bench_runner::THE_LAUNCH, &before, &after));
    Ok(run)
}

/// The spread over `runs` of each figure of `figures`, a figure a path of fields: a run that holds
/// several samples of one gives them all.
fn together(runs: &[Value], figures: &[&[&str]]) -> Value {
    let spreads: Map<String, Value> = figures
        .iter()
        .map(|path| {
            let samples: Vec<f64> = runs
                .iter()
                .map(|run| path.iter().fold(run, |value, &field| &value[field]))
                .flat_map(|figure| match figure {
                    Value::Array(samples) => samples.iter().filter_map(Value::as_f64).collect(),
                    one => Vec::from_iter(one.as_f64()),
                })
                .collect();
            (path.join("."), bench_runner::spread(&samples))
        })
        .collect();
    Value::Object(spreads)
}

/// Whether the start holds: its median, up to the first service, within the budget. Nothing when
/// there is no figure.
fn within_budget(start: &Value, budget_ms: u64) -> Option<bool> {
    let median = start[fields::SERVED_MS]["median"].as_f64()?;
    Some(median <= budget_ms as f64)
}

impl Bench for Start {
    bench_runner::bench_identity! {
        default_output: bench_runner::result_file!("P1"),
        programs: &[TIMED_BUILD.program],
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let read = settings::read(trial)?;
        self.settings = Some(read.clone());
        TimedBuild::with_build_environment(read)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.built.build_at_machine_level(&TIMED_BUILD, context)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = bench_runner::read_before(&self.settings, bench_runner::THE_SETTINGS)?;
        let whole = |name: &str| settings[name].as_u64().unwrap_or_default();
        let kept = context.raw.join(KEPT);
        // The launch that leaves the measure for the next ones: not counted.
        launch(context, KEPT, &kept, settings)?;
        let mut order = SplitMix64::new(whole(settings::SEED));
        let mut turns: Vec<usize> = (0..CASES.len()).collect();
        let mut runs = vec![Vec::new(); CASES.len()];
        for round in 0..whole(settings::RUNS) {
            order.shuffle(&mut turns);
            for &rank in &turns {
                let case = CASES[rank];
                let cache = if case == KEPT {
                    kept.clone()
                } else {
                    context.raw.join(format!("{case}-{round}"))
                };
                runs[rank].push(launch(context, case, &cache, settings)?);
            }
        }
        let budget_ms = whole(settings::BUDGET_MS);
        let cases: Map<String, Value> = CASES
            .iter()
            .zip(&runs)
            .map(|(&case, runs)| {
                let told = if case == STOPWATCH {
                    json!({ "together": together(runs, &STOPWATCH_FIGURES), "runs": runs })
                } else {
                    let together = together(runs, &START_FIGURES);
                    json!({
                        "served_within_budget": within_budget(&together, budget_ms),
                        "together": together,
                        "runs": runs,
                    })
                };
                (case.to_owned(), told)
            })
            .collect();
        self.built.result_with(json!({
            "noise_rule": bench_runner::noise_rule_text(),
            "cases": cases,
            "conditions_after": context.machine.conditions(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::PINNED_RELEASE;
    use bench_runner::test_support::pinned_profile_mismatch;

    #[test]
    fn the_pinned_profile_is_the_one_of_the_timed_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
    }

    /// Faults seen failing: a figure read of the first run alone; the samples of a run left out.
    #[test]
    fn the_runs_of_a_case_are_read_together() {
        let run = |served: f64, lap: [f64; 2]| {
            json!({
                fields::SERVED_MS: served,
                fields::BEFORE: { fields::LAP_NS: lap },
            })
        };
        let runs = [run(10.0, [1.0, 2.0]), run(30.0, [3.0, 4.0])];
        let read = together(
            &runs,
            &[&[fields::SERVED_MS], &[fields::BEFORE, fields::LAP_NS]],
        );
        assert_eq!(read[fields::SERVED_MS]["median"], 20.0, "{read}");
        assert_eq!(read["before.lap_ns"]["count"], 4, "{read}");
        assert_eq!(within_budget(&read, 20), Some(true));
        assert_eq!(within_budget(&read, 19), Some(false));
        assert_eq!(within_budget(&json!({}), 20), None, "no figure");
    }

    #[test]
    fn a_launch_knows_its_part_and_its_folder() {
        let settings = json!({ fields::CALLS: 5 });
        let start = params(FIRST, Path::new("cache"), &settings);
        assert_eq!(start[fields::PART], fields::START);
        assert_eq!(start[fields::CACHE], "cache");
        assert_eq!(start[fields::CALLS], 5);
        let stopwatch = params(STOPWATCH, Path::new("cache"), &settings);
        assert_eq!(stopwatch[fields::PART], fields::STOPWATCH);
    }
}
