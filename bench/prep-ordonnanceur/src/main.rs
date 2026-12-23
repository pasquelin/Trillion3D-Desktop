//! The command of the preparatory bench `prep-ordonnanceur`: the libraries and platform calls
//! that `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/` relies on, measured on the measuring machine (README.md
//! of the bench, the demand `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own:
//!
//! - it reads and checks every setting before anything is built (`params.rs`);
//! - it builds the measured program (`probe/`) once, at the level of the measuring machine,
//!   with the release profile of the engine given by `--config`, and checks what it was built
//!   for; it refuses an environment that would change a build behind that;
//! - it reads the low power mode, never changes it: off for a measure of every part but E2, on
//!   for E2 (the maintainer switches it himself, between two commands: README.md, « Partie
//!   E »), at the build and again at the start of the run;
//! - it runs the parts asked, in order, each by one or more launches of the probe, the
//!   conditions of the machine read before each; A5 launches the probe under `taskpolicy`;
//!   the series of A, A5, B, C and D run in an order drawn from a seed the result writes,
//!   and so does the side of the run of the frame threads alone next to each mix of A;
//! - part F copies the witness (`weight/`) under the root's `target/` and times its builds;
//! - the second pass of the demand (C4, C5, D2nd), run alone, writes a result of its own beside
//!   the main one (`SECOND_PASS_OUTPUT`);
//! - it applies the demand's rules to what was measured (`rules.rs`).

// The candidates of part D, one file for both.
#[path = "../probe/src/candidates.rs"]
mod candidates;
// The probe's conversion of a count of a `Duration`, one file for both.
#[path = "../probe/src/count.rs"]
mod count;
// The fields of the probe's parts that the rules read, one file for both.
#[path = "../probe/src/fields.rs"]
mod fields;
// The names of the runs of part A, one file for both.
#[path = "../probe/src/mixes.rs"]
mod mixes;
mod params;
// The percentiles of a summary, one file for both.
#[path = "../probe/src/percentiles.rs"]
mod percentiles;
// The options the command gives the probe, one file for both.
#[path = "../probe/src/probe_options.rs"]
mod probe_options;
mod rules;
mod weight;

use bench_runner::{
    Bench, CheckedBuild, Context, SplitMix64, Stop, TimedProgram, VariantOutput, chosen_part,
    named_level, recorded_versions, text_in,
};
use params::{PREFIX, Params, Run};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::process::{Child, Command, ExitCode};
use std::time::{Duration, Instant};

/// The measured program: its folder, its build folder and its name.
const PROBE_BUILD: TimedProgram<'static> = bench_runner::timed_program!("probe", &[]);
/// The folder of the measured program, relative to the root, and its name.
const PROBE: &str = PROBE_BUILD.folder;
const PROBE_PROGRAM: &str = PROBE_BUILD.program;

/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[PROBE_PROGRAM, "prep-ordonnanceur-weight"];

/// The packages whose resolved versions the result writes.
const WANTED: [&str; 17] = [
    "gdt-cpus",
    "objc2-foundation",
    "objc2",
    "sysctl",
    fields::RAYON_CORE,
    fields::CHILI,
    fields::CROSSBEAM_DEQUE,
    "crossbeam-queue",
    "crossbeam-utils",
    "crossbeam-epoch",
    "stats_alloc",
    "serde_json",
    "libc",
    fields::FORTE,
    "bevy_tasks",
    "async-executor",
    fields::ST3,
];

#[derive(Default)]
struct PrepOrdonnanceur {
    params: Option<Params>,
    versions: Value,
    toolchain: Value,
    /// The build of the probe, as a line that runs again from the root: built for the host and
    /// at the level read in the build.
    probe_build: Option<String>,
    energy_at_build: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepOrdonnanceur::default())
}

const MAIN_OUTPUT: &str = bench_runner::result_file!("P1");
/// The result of the main run: [`MAIN_OUTPUT`] when it runs every part of the main measure,
/// otherwise named after the parts run ([`main_variant_parts`]).
static MAIN_RESULT: VariantOutput = VariantOutput::new(MAIN_OUTPUT);
/// The result of the remeasure on a calm machine, and the reference of the speed probe.
const CALM_OUTPUT: &str = bench_runner::result_file!("P1", "-calme");
/// The result of the second half of part E, the low power mode on (E2 alone), beside the main one.
const LOW_POWER_OUTPUT: &str = bench_runner::result_file!("P1", "-basse-consommation");
/// The result of the second pass alone (C4, C5 and D2nd), beside the main one: the main result
/// was measured before it (the demand, « Seconde passe (2026-11-18) »).
const SECOND_PASS_OUTPUT: &str = bench_runner::result_file!("P1", "-tour2");

/// What the command of `run` sets or types before the line of the tool
/// (`bench_runner::launch_line`): the low power mode on, E2 alone; the second pass alone (C4, C5
/// and D2nd); the remeasures before the gate of `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (§3.25, §12), each by its name
/// in `RUN`: on a calm machine (A with its service series and the speed probe, A5, B, B4 with its
/// two methods, C with its fitting series, D); a launch already bridled, the maintainer typing
/// `taskpolicy` before `cargo`, never the bench; E2 again, on mains power.
fn run_command(run: Run) -> String {
    let parts = || {
        format!(
            "{PREFIX}{}={} ",
            params::PARTS_SETTING,
            params::parts_of(run)
        )
    };
    let named = || format!("{PREFIX}{}={} ", params::RUN_SETTING, params::run_name(run));
    match run {
        Run::Main => String::new(),
        Run::LowPower | Run::SecondPass => parts(),
        Run::Calm | Run::LowPowerOnMains => named(),
        Run::BridledUtility => format!("{}taskpolicy -c utility ", named()),
        Run::BridledBackground => format!("{}taskpolicy -b ", named()),
    }
}

/// What the result file of the main run adds to the published name: nothing when `parts` has every
/// part of the main measure, with parts of the second pass or not; else the parts run.
fn main_variant_parts(parts: &[&str]) -> Vec<String> {
    let whole: Vec<&str> = params::parts_of(Run::Main)
        .split(bench_runner::LIST_SEPARATOR)
        .collect();
    chosen_part(&whole, &|part| parts.contains(&part))
        .map(|_| parts.join("-"))
        .into_iter()
        .collect()
}

/// The result of `run`: each remeasure has its own.
fn run_output(run: Run) -> &'static str {
    match run {
        Run::Main => MAIN_RESULT.get(),
        Run::LowPower => LOW_POWER_OUTPUT,
        Run::SecondPass => SECOND_PASS_OUTPUT,
        Run::Calm => CALM_OUTPUT,
        Run::BridledUtility => bench_runner::result_file!("P1", "-bride-au-lancement-utility"),
        Run::BridledBackground => {
            bench_runner::result_file!("P1", "-bride-au-lancement-background")
        }
        Run::LowPowerOnMains => bench_runner::result_file!("P1", "-basse-consommation-secteur"),
    }
}

impl PrepOrdonnanceur {
    /// Whether this run measures with the low power mode on (E2; the settings are read before
    /// the machine side asks for the result file and the command).
    fn low_power_command(&self) -> bool {
        matches!(self.run_asked(), Run::LowPower | Run::LowPowerOnMains)
    }

    /// Whether a launch is bridled as its run says, as far as a reading tells: under `taskpolicy
    /// -c utility`, the main thread of a process it launches reads the utility class, and reads
    /// another class otherwise; refused when the two disagree, but for a trial, which goes on and
    /// says so. Under `taskpolicy -b` nothing read tells (the main thread reads interactive, A5):
    /// not verified, the result says so. The bench never bridles anything itself.
    fn bridle_as_wanted(&self, state: &Value, trial: bool) -> Result<(), Stop> {
        let reads_utility = state[fields::CLASS_OF_THE_MAIN_THREAD] == fields::UTILITY;
        let wants_utility = self.run_asked() == Run::BridledUtility;
        if reads_utility == wants_utility {
            return Ok(());
        }
        let message = match self.run_asked() {
            Run::BridledUtility => format!(
                "this run measures a launch bridled by `taskpolicy -c utility`, and the main thread of the measured program reads {}: launch it as README.md says (« Remesures »)",
                state[fields::CLASS_OF_THE_MAIN_THREAD]
            ),
            Run::BridledBackground => "this run measures a launch bridled by `taskpolicy -b`, and the main thread of the measured program reads the utility class: `taskpolicy -c utility` was typed instead? launch it as README.md says (« Remesures »)".to_owned(),
            _ => "the main thread of the measured program reads the utility class: the launch is bridled (`taskpolicy -c utility`?), and this run is not the run of a bridled launch; launch it as README.md says".to_owned(),
        };
        if !trial {
            return Err(Stop::Refused(message));
        }
        bench_runner::say!("trial: {message}");
        Ok(())
    }

    /// Whether a measure of a run that reads the unbridled reference of the speed probe in
    /// another result finds it (the launches already bridled, E2 on mains): refused otherwise,
    /// before anything is built; a trial goes on and plays the probe against no reference.
    fn reference_found(&self, context: &Context) -> Result<(), Stop> {
        let p = self.params()?;
        if context.trial || !refuses_without_reference(p.run()) {
            return Ok(());
        }
        match probe_reference(context, p, None) {
            Ok(_) => Ok(()),
            Err(why) => Err(Stop::Refused(format!(
                "this run plays the speed probe against the unbridled reference and the ratio of the levels of cores of the calm result: {why}; replay command 6 first ({PREFIX}{}={}, README.md « Commandes de la mesure »)",
                params::RUN_SETTING,
                params::run_name(Run::Calm)
            ))),
        }
    }

    /// The run asked; the main one before the settings are read.
    fn run_asked(&self) -> Run {
        self.params.as_ref().map_or(Run::Main, Params::run)
    }

    fn params(&self) -> Result<&Params, Stop> {
        bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)
    }

    /// Whether the low power mode read in `state` is the one this command measures with; when
    /// not, refused, but for a trial, which goes on and says so. The mode is only read: the
    /// maintainer alone switches it.
    fn low_power_as_wanted(&self, state: &Value, trial: bool) -> Result<(), Stop> {
        let low_power = state[fields::LOW_POWER_MODE] == json!(true);
        let wants_low_power = self.low_power_command();
        if low_power == wants_low_power {
            return Ok(());
        }
        let message = if wants_low_power {
            "E2 measures with the low power mode on, and it is off: switch it on (System \
             Settings, Battery, Low Power Mode: Always), then launch again; switch it off \
             afterwards (README.md, « Partie E »)"
        } else {
            "the low power mode is on: every part but E2 measures with it off (System \
             Settings, Battery, Low Power Mode: Never); switch it off, then launch again"
        };
        if !trial {
            return Err(Stop::Refused(message.to_owned()));
        }
        bench_runner::say!("trial: {message}");
        Ok(())
    }
}

/// One launch of the probe: `part` with `args`, under `prefix` (`taskpolicy …`) when given;
/// its JSON, kept in the raw folder as `<label>.json`.
fn probe(
    context: &Context,
    label: &str,
    part: &str,
    args: &[(&str, String)],
    prefix: &[&str],
) -> Result<Value, Stop> {
    let output = context.raw.join(format!("{label}.json"));
    let program = PROBE_BUILD.program_path(&context.root);
    let mut command = match prefix.split_first() {
        Some((first, rest)) => {
            let mut c = Command::new(first);
            c.args(rest).arg(&program);
            c
        }
        None => Command::new(&program),
    };
    command
        .arg(part)
        .arg(bench_runner::OUTPUT_OPTION)
        .arg(&output);
    for (name, value) in args {
        command.arg(format!("--{name}")).arg(value);
    }
    let status = command
        .status()
        .map_err(bench_runner::not_run(PROBE_PROGRAM))?;
    if !status.success() {
        return Err(Stop::Failed(format!(
            "the probe failed on {label} ({status})"
        )));
    }
    bench_runner::read_json(&output).map_err(|e| Stop::Failed(format!("{label}: {e}")))
}

/// The probe's options `(option, setting)`, each given the text of its setting.
fn forwarded(p: &Params, pairs: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    pairs
        .iter()
        .map(|&(option, setting)| (option, p.text(setting).to_owned()))
        .collect()
}

/// The settings of the probe's part A in A5 and A5start: those of part A at its slice, no mode nor
/// thread count, the mix in the utility class alone, without the frame threads alone beside it.
fn a5_args(p: &Params) -> Vec<(&'static str, String)> {
    let mut args = placement_args(p, params::A_SLICE_US_SETTING);
    args.extend([
        (fields::MODES, String::new()),
        (fields::THREADS, String::new()),
        (fields::MIXES, mixes::MIX_UTILITY.to_owned()),
        (fields::FRAME_ALONE_BESIDE_MIXES, "no".to_owned()),
    ]);
    args
}

/// The settings of the probe's part A, but the modes, the thread counts, the mixes, the
/// kernel and the calibration; its slice from `slice`, `A_SLICE_US` or, in Aservice,
/// `A_SERVICE_SLICE_US`.
fn placement_args(p: &Params, slice: &str) -> Vec<(&'static str, String)> {
    forwarded(
        p,
        &[
            (
                fields::MIX_FRAME_THREADS,
                params::A_MIX_FRAME_THREADS_SETTING,
            ),
            (
                fields::MIX_SERVICE_THREADS,
                params::A_MIX_SERVICE_THREADS_SETTING,
            ),
            (fields::WARMUP_MS, params::A_WARMUP_MS_SETTING),
            (fields::MEASURE_MS, params::A_MEASURE_MS_SETTING),
            (fields::SLICE_US_OPTION, slice),
            (fields::CHUNK, params::A_CHUNK_SETTING),
            (fields::INTERRUPT_FACTOR, params::A_INTERRUPT_FACTOR_SETTING),
            (fields::PAUSE_MS, params::A_PAUSE_MS_SETTING),
            (fields::CALIBRATION_MS, params::A_CALIBRATION_MS_SETTING),
            (fields::LEAST_SEPARATION, params::A_LEAST_SEPARATION_SETTING),
        ],
    )
}

/// The settings of the speed probe (the probe's `throttle.rs`), as its options take them.
fn probe_args(p: &Params) -> Vec<(&'static str, String)> {
    forwarded(
        p,
        &[
            (probe_options::COUNT, params::PROBE_COUNT_SETTING),
            (probe_options::ITERATIONS, params::PROBE_ITERATIONS_SETTING),
            (
                probe_options::RESOLUTION_MULTIPLE,
                params::RESOLUTION_MULTIPLE_SETTING,
            ),
            (
                probe_options::CALIBRATION_RUNS,
                params::PROBE_CALIBRATION_RUNS_SETTING,
            ),
            (
                probe_options::MOST_ITERATIONS,
                params::PROBE_MOST_ITERATIONS_SETTING,
            ),
            (
                probe_options::INTERVAL_MS,
                params::PROBE_INTERVAL_MS_SETTING,
            ),
            (probe_options::WARM_US, params::PROBE_WARM_US_SETTING),
            (
                probe_options::CONFIRMATIONS,
                params::PROBE_CONFIRMATIONS_SETTING,
            ),
            (probe_options::LEVELS_MARGIN, params::LEVELS_MARGIN_SETTING),
            (
                probe_options::LEVEL_CALIBRATION_MS,
                probe_options::LEVEL_CALIBRATION_SETTING,
            ),
            // The rule of part A that tells an interrupted loop of the saturated measure.
            (
                probe_options::INTERRUPT_FACTOR,
                params::A_INTERRUPT_FACTOR_SETTING,
            ),
            (
                probe_options::LEVEL_LEAST_DURATIONS,
                probe_options::LEVEL_LEAST_DURATIONS_SETTING,
            ),
            (
                probe_options::LEVEL_MOST_ROOM_BYTES,
                probe_options::LEVEL_MOST_ROOM_BYTES_SETTING,
            ),
        ],
    )
}

/// The main result (`E2_MAIN_RESULT`), when found: E2 compares with it, and a launch already
/// bridled classes its slices by its reference speeds.
fn main_result(context: &Context, p: &Params) -> Option<Value> {
    read_result(context, p.text(params::E2_MAIN_RESULT_SETTING))
}

/// The result at `path` (relative to the root of the repository, or absolute), when found.
fn read_result(context: &Context, path: &str) -> Option<Value> {
    bench_runner::read_json(&context.root.join(path)).ok()
}

/// The unbridled reference of the speed probe and the ratio of the levels of cores of its
/// threshold, both from one play: part Aprobe of this run when it ran (`this_run`), otherwise
/// that of the result `PROBE_REFERENCE_RESULT` (the calm remeasure), as the probe's options take
/// them (the loop's length, its best duration, the ratio, and where they come from); otherwise
/// exactly why not: the result not found, an Aprobe blocked (and why), or a result of before the
/// ratio was measured with the probe's loop. What a bridle posed after the probe's start would be
/// read against: the ratio read there, unbridled, never one taken under the bridle.
fn probe_reference(
    context: &Context,
    p: &Params,
    this_run: Option<&Value>,
) -> Result<Vec<(&'static str, String)>, String> {
    let found;
    let (aprobe, source) = match this_run {
        Some(aprobe) => (aprobe, "this run".to_owned()),
        None => {
            let path = p.text(params::PROBE_REFERENCE_RESULT_SETTING);
            found = read_result(context, path).ok_or_else(|| {
                format!(
                    "the calm result {path} is not found (or not readable): no unbridled reference"
                )
            })?;
            let commit = found["commit"].as_str().unwrap_or("unknown");
            (
                &found[fields::RESULT]["parts"]["Aprobe"][fields::RESULT],
                format!("the calm result {path}, commit {commit}"),
            )
        }
    };
    reference_of(aprobe)
        .map(|(iterations, best_ns, ratio, read_as)| {
            let from = format!("part Aprobe of {source}");
            vec![
                (probe_options::REFERENCE_ITERATIONS, iterations.to_string()),
                (probe_options::REFERENCE_NS, best_ns.to_string()),
                (probe_options::REFERENCE_SOURCE, from.clone()),
                (probe_options::LEVEL_RATIO, ratio.to_string()),
                (
                    probe_options::LEVEL_RATIO_SOURCE,
                    format!("{from}: {read_as}"),
                ),
            ]
        })
        .map_err(|why| format!("{source} has no ratio of the levels of cores: {why}"))
}

/// The unbridled reference of a part Aprobe, `aprobe`: the loop's length, its best duration, the
/// ratio of the levels and how it was read; otherwise why there is none.
fn reference_of(aprobe: &Value) -> Result<(u64, f64, f64, String), String> {
    if aprobe.is_null() {
        return Err("it has no part Aprobe".to_owned());
    }
    if let Some(blocked) = aprobe.get(fields::BLOCKED) {
        let reason = aprobe[fields::BLOCKED_REASON]
            .as_str()
            .unwrap_or("the clock too coarse");
        // What its measure of the ratio said, every reason joined: a list, or a lone text (an
        // older result).
        let said = &aprobe[fields::THRESHOLD][fields::LEVEL_RATIO_MEASURE][fields::WHY];
        let why: Vec<&str> = match said.as_str() {
            Some(alone) => vec![alone],
            None => said
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect(),
        };
        let why = if why.is_empty() {
            String::new()
        } else {
            format!(" ({})", why.join("; "))
        };
        return Err(format!(
            "its Aprobe was blocked ({reason}: {}{why})",
            blocked.as_str().unwrap_or("no reason given")
        ));
    }
    let reference = &aprobe[fields::UNBRIDLED_REFERENCE];
    let (Some(iterations), Some(best_ns)) = (
        reference[fields::ITERATIONS].as_u64(),
        reference[fields::BEST_NS].as_f64(),
    ) else {
        return Err("its Aprobe gave no unbridled reference".to_owned());
    };
    let (Some(ratio), Some(read_as)) = (
        reference[fields::LEVELS_RATIO].as_f64(),
        reference[fields::LEVELS_RATIO_READ_AS].as_str(),
    ) else {
        return Err(
            "it precedes the ratio measured with the probe's loop (no unbridled_reference.levels_ratio or levels_ratio_read_as)"
                .to_owned(),
        );
    };
    Ok((iterations, best_ns, ratio, read_as.to_owned()))
}

/// The probe's options for a bridled process or the low power mode: its settings, the unbridled
/// reference and the ratio of the levels of its threshold, from one play; none, and exactly why,
/// without them (a reference taken there would be slowed as the probes are, and would detect
/// nothing). `found`: what [`probe_reference`] gave.
fn probe_args_with_reference(
    p: &Params,
    found: Result<Vec<(&'static str, String)>, String>,
) -> Result<Vec<(&'static str, String)>, Value> {
    let found = found.map_err(|why| {
        // Only the runs that refuse without it say they refuse (in a measure; a trial goes on).
        let then = if refuses_without_reference(p.run()) {
            "in a measure, the run refuses to start: replay command 6 first"
        } else {
            "replay command 6 first to play it"
        };
        json!(format!("not played: {why}; {then}"))
    })?;
    let mut args = probe_args(p);
    args.extend(found);
    Ok(args)
}

/// The probe's options of part Aprobe: its settings, the load beside its second phase, whether it
/// plays unbridled, and, in the calm run only, the comparison of the measures at the engine's
/// length to a long one.
fn aprobe_args(p: &Params) -> Vec<(&'static str, String)> {
    let mut args = probe_args(p);
    args.push((
        fields::LOAD_THREADS,
        p.text(params::PROBE_LOAD_THREADS_SETTING).to_owned(),
    ));
    let run = p.run();
    args.push((fields::UNBRIDLED, unbridled_flag(run).to_owned()));
    if run == Run::Calm {
        args.extend(forwarded(
            p,
            &[
                (probe_options::LEVEL_STARTS, params::LEVEL_STARTS_SETTING),
                (
                    probe_options::LEVEL_LONG_CALIBRATION_MS,
                    params::LEVEL_LONG_CALIBRATION_SETTING,
                ),
                (
                    probe_options::LEVEL_START_PAUSE_MS,
                    params::LEVEL_START_PAUSE_SETTING,
                ),
            ],
        ));
    }
    args
}

/// Whether the speed probe of `run` plays unbridled, as the probe's `--unbridled` takes it: only
/// the calm run and the main one are launched without a bridle and with the low power mode off;
/// only then is its reference the one the bridled cases are read against.
fn unbridled_flag(run: Run) -> &'static str {
    match run {
        Run::Calm | Run::Main => "yes",
        _ => "no",
    }
}

/// Whether a measure of `run` refuses to start without the unbridled reference of the speed probe
/// in `PROBE_REFERENCE_RESULT`: the launches already bridled and E2 on mains, which play the probe
/// against it only.
fn refuses_without_reference(run: Run) -> bool {
    matches!(
        run,
        Run::BridledUtility | Run::BridledBackground | Run::LowPowerOnMains
    )
}

/// The kernel and the reference speeds of the main result's part A, when it has them.
fn main_references(main: Option<&Value>) -> Option<(String, String)> {
    main.and_then(|m| references_of(&m[fields::RESULT]["parts"]["A"][fields::RESULT]))
}

/// The mixes of part A, each run next to its frame threads alone (the probe draws the side from
/// the seed), so that each mix is read against the run beside it.
const MIXES: &str = "mix-utility,mix-background";

/// The kernel and the two reference speeds of a part A result, as the probe's `--kernel` and
/// `--references` take them: those of its operative calibration.
fn references_of(a: &Value) -> Option<(String, String)> {
    if a[fields::METHOD_OPERATIVE] != json!(true) {
        return None;
    }
    let calibration = a[fields::CALIBRATIONS]
        .as_array()?
        .iter()
        .find(|c| c[fields::OPERATIVE] == json!(true))?;
    let figures = &calibration[fields::FIGURES];
    let p = figures[fields::PERFORMANCE_REFERENCE][fields::ITERATIONS_PER_SECOND][fields::P50]
        .as_f64()?;
    let e = figures[fields::EFFICIENCY_REFERENCE][fields::ITERATIONS_PER_SECOND][fields::P50]
        .as_f64()?;
    Some((
        a[fields::KERNEL_USED].as_str()?.to_owned(),
        format!("{p},{e}"),
    ))
}

/// The `taskpolicy` options of a bridle of A5.
fn bridle(name: &str) -> &'static [&'static str] {
    match name {
        fields::BACKGROUND => &["taskpolicy", "-b"],
        _ => &["taskpolicy", "-c", fields::UTILITY],
    }
}

/// The seed of the order of the series, as the probe's `--seed` takes it.
fn seed(p: &Params) -> (&'static str, String) {
    (fields::SEED, p.text(params::ORDER_SEED_SETTING).to_owned())
}

/// The launches of B4's start `start`, in their order: each pair of a count of round trips and a
/// method its own launch, a fresh process, so that no calibration runs warm after another in the
/// same process (the design calibrates once, at its start); the list of the pairs turned by one
/// place from a start to the next, so that no pair always runs right after the launch of another.
fn b4_launch_order<T: Clone>(launches: &[T], start: u64) -> Vec<T> {
    let mut order = launches.to_vec();
    if let Some(turn) = usize::try_from(start)
        .ok()
        .and_then(|s| s.checked_rem(order.len()))
    {
        order.rotate_left(turn);
    }
    order
}

/// One start of B4 from its `launches`, one per pair of `order` (a count of round trips and a
/// method): the first launch's settings, the calibrations of every launch, each found by its count
/// and its method and carrying its launch's failed poses, the process of each, and their failed
/// poses together (none counted when a launch lacks its count).
fn b4_start(order: &[Value], launches: Vec<Value>) -> Value {
    let processes: Vec<Value> = launches
        .iter()
        .map(|l| l[fields::PROCESS].clone())
        .collect();
    let pose_failures: Option<u64> = launches
        .iter()
        .map(|l| l[fields::POSE_FAILURES].as_u64())
        .sum();
    // Each calibration carries the failed poses of its launch: a rule reads them by method.
    let calibrations: Vec<Value> = launches
        .iter()
        .flat_map(|l| {
            let failures = l[fields::POSE_FAILURES].clone();
            l[fields::CALIBRATIONS]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(move |mut c| {
                    c["launch_pose_failures"] = failures.clone();
                    c
                })
        })
        .collect();
    let mut start = launches.into_iter().next().unwrap_or_else(|| json!({}));
    if let Some(fields) = start.as_object_mut() {
        fields.remove(fields::PROCESS);
    }
    start["launch_order"] = json!(order);
    start["processes"] = json!(processes);
    start[fields::POSE_FAILURES] = json!(pose_failures);
    start[fields::CALIBRATIONS] = json!(calibrations);
    start
}

/// What a load of B4 still running is; ended, the run fails: its starts would not be loaded.
fn still_running(load: &mut Child) -> Result<(), Stop> {
    match load.try_wait() {
        Ok(None) => Ok(()),
        Ok(Some(status)) => Err(Stop::Failed(format!(
            "the load of B4 ended before its starts were done ({status}): raise {PREFIX}{}",
            params::B4_LOAD_LIMIT_S_SETTING
        ))),
        Err(e) => Err(Stop::Failed(format!("the load of B4: {e}"))),
    }
}

impl PrepOrdonnanceur {
    fn part_a(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let mut args = placement_args(p, params::A_SLICE_US_SETTING);
        args.extend(forwarded(
            p,
            &[
                (fields::MODES, params::A_MODES_SETTING),
                (fields::THREADS, params::A_THREADS_SETTING),
                (fields::KERNEL, params::A_KERNEL_SETTING),
                (
                    fields::SATURATION_THREADS,
                    params::A_SATURATION_THREADS_SETTING,
                ),
            ],
        ));
        args.extend([
            (fields::MIXES, MIXES.to_owned()),
            (fields::FRAME_ALONE_BESIDE_MIXES, "yes".to_owned()),
            (fields::CALIBRATE, "yes".to_owned()),
            seed(p),
        ]);
        probe(context, "a-placement", fields::PLACEMENT, &args, &[])
    }

    /// A5: the mix under each bridle, and the speed probe there against the unbridled reference
    /// (`aprobe`, this run's part Aprobe when it ran): a bridle posed after the probe's start.
    fn part_a5(
        &self,
        context: &Context,
        p: &Params,
        a: &Value,
        aprobe: Option<&Value>,
    ) -> Result<Value, Stop> {
        let Some((kernel, references)) = references_of(a) else {
            return Ok(json!({
                "method_inoperative": "part A found no reference speeds (method not operative): A5 has none to class its slices"
            }));
        };
        let probe_options = probe_args_with_reference(p, probe_reference(context, p, aprobe));
        let mut bridles = p.names(params::A5_BRIDLES_SETTING);
        let order_seed: u64 = p.whole(params::ORDER_SEED_SETTING)?;
        SplitMix64::new(order_seed).shuffle(&mut bridles);
        let mut runs = Vec::new();
        for name in &bridles {
            let prefix = bridle(name);
            let mut args = a5_args(p);
            args.extend([
                (fields::CALIBRATE, "no".to_owned()),
                (fields::KERNEL, kernel.clone()),
                (fields::SATURATION_THREADS, "0".to_owned()),
                (fields::REFERENCES, references.clone()),
                seed(p),
            ]);
            // The speed probe, after the mix, in the bridled process.
            if let Ok(options) = &probe_options {
                args.extend(options.iter().cloned());
            }
            let result = probe(
                context,
                &format!("a5-{name}"),
                fields::PLACEMENT,
                &args,
                prefix,
            )?;
            runs.push(json!({
                "bridle": name,
                "command_prefix": prefix.join(" "),
                fields::RESULT: result,
            }));
        }
        Ok(json!({
            fields::KERNEL: kernel,
            fields::REFERENCES: references,
            "speed_probe_not_played": probe_options.err(),
            fields::ORDER_SEED: order_seed,
            fields::ORDER: "the bridles in the order they ran (drawn from the seed)",
            fields::RUNS: runs,
        }))
    }

    /// Aservice: the three service series of the calm remeasure (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point
    /// 1), images computed at `FRAME_RATE`, classed by part A's references.
    fn part_aservice(&self, context: &Context, p: &Params, a: &Value) -> Result<Value, Stop> {
        let Some((kernel, references)) = references_of(a) else {
            return Ok(json!({
                "method_inoperative": "part A found no reference speeds (method not operative): the service series have none to class their slices"
            }));
        };
        // Aservice's own slice, for its frame and service threads alike.
        let mut args = placement_args(p, params::A_SERVICE_SLICE_US_SETTING);
        args.extend([
            (fields::MODES, String::new()),
            (fields::THREADS, String::new()),
            (fields::MIXES, String::new()),
            (fields::FRAME_ALONE_BESIDE_MIXES, "no".to_owned()),
            (fields::CALIBRATE, "no".to_owned()),
            (fields::KERNEL, kernel),
            (fields::SATURATION_THREADS, "0".to_owned()),
            (fields::REFERENCES, references),
            (
                fields::SERVICE_SERIES_OPTION,
                p.text(params::A_SERVICE_SERIES_SETTING).to_owned(),
            ),
            (fields::IMAGE_PERIOD_US, p.image_period_us()?.to_string()),
            (
                fields::IMAGING_SHARE,
                p.text(params::A_IMAGING_SHARE_SETTING).to_owned(),
            ),
            seed(p),
        ]);
        probe(context, "a-service", fields::PLACEMENT, &args, &[])
    }

    /// Aprobe: the speed probe on the machine as it is, then beside a load on every logical
    /// processor; the ratio of the levels of its threshold measured in its play, by the saturated
    /// method with its loop (never part A's kernel: `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3).
    fn part_aprobe(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        probe(context, "a-probe", fields::THROTTLE, &aprobe_args(p), &[])
    }

    /// A5start: in a launch the maintainer bridled, the mix of A5 and the speed probe, classed by
    /// the main result's references (a calibration taken bridled would not tell the cores apart).
    fn part_a5start(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let main = main_result(context, p);
        let main_references = main_references(main.as_ref());
        let mut args = a5_args(p);
        args.extend([
            (
                fields::SATURATION_THREADS,
                p.text(params::A_SATURATION_THREADS_SETTING).to_owned(),
            ),
            seed(p),
        ]);
        match &main_references {
            Some((kernel, references)) => args.extend([
                (fields::CALIBRATE, "no".to_owned()),
                (fields::KERNEL, kernel.clone()),
                (fields::REFERENCES, references.clone()),
            ]),
            None => args.extend([
                (fields::CALIBRATE, "yes".to_owned()),
                (fields::KERNEL, p.text(params::A_KERNEL_SETTING).to_owned()),
            ]),
        }
        let placement = probe(context, "a5start", fields::PLACEMENT, &args, &[])?;
        // The speed probe twice, on the machine as it is: against the unbridled reference (a
        // bridle posed after its start), and against its own, taken bridled (the launch already
        // bridled: a limit of the design, never a rate of detection).
        // No load beside it. Against the unbridled reference, the reference and the ratio of the
        // levels from one play, the calm one's Aprobe. Against its own, everything taken in this
        // launch, bridled, as the design would take it at a start already bridled: its reference
        // and the ratio, measured in its play with its loop (blocked when it is not measured).
        // Neither play gives an unbridled reference: this launch is bridled.
        let beside = [
            (fields::LOAD_THREADS, "0".to_owned()),
            (fields::UNBRIDLED, "no".to_owned()),
        ];
        let against_the_unbridled =
            match probe_args_with_reference(p, probe_reference(context, p, None)) {
                Ok(mut asked) => {
                    asked.extend(beside.iter().cloned());
                    probe(
                        context,
                        "a5start-probe-unbridled",
                        fields::THROTTLE,
                        &asked,
                        &[],
                    )?
                }
                Err(why) => why,
            };
        let mut own = probe_args(p);
        own.extend(beside);
        let launched_bridled = probe(context, "a5start-probe-own", fields::THROTTLE, &own, &[])?;
        let run = self.run_asked();
        Ok(json!({
            "bridle_asked": match run {
                Run::BridledUtility => "taskpolicy -c utility, typed by the maintainer",
                _ => "taskpolicy -b, typed by the maintainer",
            },
            "bridle_verified": match run {
                Run::BridledUtility => "verified: the main thread of the measured program reads the utility class (the run refuses otherwise)",
                _ => rules::BRIDLE_NOT_VERIFIED,
            },
            rules::SPEED_PROBE_AGAINST_UNBRIDLED: against_the_unbridled,
            rules::SPEED_PROBE_LAUNCHED_BRIDLED: launched_bridled,
            "main_result": p.text(params::E2_MAIN_RESULT_SETTING),
            "main_result_found": main.is_some(),
            "main_result_commit": main.as_ref().map(|m| m["commit"].clone()),
            "classed_by": if main_references.is_some() { "the main result's references" } else { "a calibration taken bridled" },
            fields::PLACEMENT: placement,
        }))
    }

    fn part_b(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let mut args = forwarded(
            p,
            &[
                (fields::PRIMITIVES, params::B_PRIMITIVES_SETTING),
                (fields::PAIRS, params::B_PAIRS_SETTING),
                (fields::SLEEPS_US, params::B_SLEEPS_US_SETTING),
                (fields::WAKES, params::B_WAKES_SETTING),
                (fields::WARMUP_WAKES, params::B_WARMUP_WAKES_SETTING),
                (fields::WAKER_SPIN_US, params::B_WAKER_SPIN_US_SETTING),
                (fields::BURST_SIZES, params::B_BURST_SIZES_SETTING),
                (fields::BURST_ROUNDS, params::B_BURST_ROUNDS_SETTING),
                (
                    fields::BURST_WARMUP_ROUNDS,
                    params::B_BURST_WARMUP_ROUNDS_SETTING,
                ),
                (fields::BURST_SLEEP_US, params::B_BURST_SLEEP_US_SETTING),
            ],
        );
        args.push(seed(p));
        probe(context, "b-wake", fields::WAKE, &args, &[])
    }

    /// Part B4; `conditions_before` are the conditions read before the part, before its calm
    /// starts.
    fn part_b4(
        &self,
        context: &Context,
        p: &Params,
        conditions_before: &Value,
    ) -> Result<Value, Stop> {
        let args = forwarded(
            p,
            &[
                (fields::SPREAD_FACTOR, params::B4_SPREAD_FACTOR_SETTING),
                (
                    fields::FALLBACK_PERCENTILE,
                    params::B4_FALLBACK_PERCENTILE_SETTING,
                ),
                (fields::FRAME_RATE, params::FRAME_RATE_SETTING),
                (
                    probe_options::SPIN_FRACTION_DENOMINATOR,
                    params::SPIN_FRACTION_SETTING,
                ),
                (fields::WAKER_SPIN_US, params::B_WAKER_SPIN_US_SETTING),
            ],
        );
        let round_trips = p.wholes(params::B4_ROUND_TRIPS_SETTING)?;
        // The two methods: back to back (0), and each wake after a short sleep
        // (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 5).
        let methods = [0, p.whole(params::B4_ASLEEP_US_SETTING)?];
        // Every pair of a count of round trips and a method, one launch each.
        let pairs: Vec<(u64, u64)> = round_trips
            .iter()
            .flat_map(|&trips| methods.map(|asleep| (trips, asleep)))
            .collect();
        // One start: one launch of the probe per pair, each in a fresh process, the list of the
        // pairs turned by one place from a start to the next, so that no pair always runs right
        // after the launch of another.
        let one_start = |state: &str, start: u64| -> Result<Value, Stop> {
            let order = b4_launch_order(&pairs, start);
            let mut launches = Vec::with_capacity(order.len());
            for &(trips, asleep) in &order {
                let mut asked = args.clone();
                asked.extend([
                    (fields::ROUND_TRIPS_OPTION, trips.to_string()),
                    (fields::ASLEEP_US_OPTION, asleep.to_string()),
                ]);
                launches.push(probe(
                    context,
                    &format!("b4-{state}-{start}-{trips}-asleep-{asleep}"),
                    fields::CALIBRATE,
                    &asked,
                    &[],
                )?);
            }
            let order: Vec<Value> = order
                .iter()
                .map(|(trips, asleep)| json!({ fields::ROUND_TRIPS: trips, fields::ASLEEP_US: asleep }))
                .collect();
            Ok(b4_start(&order, launches))
        };
        let starts = p.whole(params::B4_STARTS_SETTING)?;
        let mut calm = Vec::new();
        for start in 0..starts {
            calm.push(one_start("calm", start)?);
        }
        let conditions_before_load = context.machine.conditions();
        // The calm starts are calm only on a machine at rest around them (Q-S9 reads them so),
        // by the rule and the limits a run is judged by.
        let calm_not_at_rest = context.not_at_rest_around(
            "the calm starts",
            conditions_before,
            &conditions_before_load,
        );
        let threads = p.whole(params::B4_LOAD_THREADS_SETTING)?;
        // The load runs until stopped; its own limit only bounds a load left behind by a
        // command stopped meanwhile.
        let mut load = Command::new(PROBE_BUILD.program_path(&context.root))
            .arg(fields::BURN)
            .arg(bench_runner::OUTPUT_OPTION)
            .arg(context.raw.join("b4-load.json"))
            .args(["--threads", &threads.to_string()])
            .args(["--seconds", p.text(params::B4_LOAD_LIMIT_S_SETTING)])
            .spawn()
            .map_err(|e| Stop::Failed(format!("{PROBE_PROGRAM} burn: {e}")))?;
        std::thread::sleep(Duration::from_millis(
            p.whole(params::B4_LOAD_SETTLE_MS_SETTING)?,
        ));
        // The load is watched: still running before the first loaded start and after each.
        let mut loaded = Vec::new();
        let mut run_loaded_starts = || -> Result<(), Stop> {
            still_running(&mut load)?;
            for start in 0..starts {
                loaded.push(one_start("loaded", start)?);
                still_running(&mut load)?;
            }
            Ok(())
        };
        let outcome = run_loaded_starts();
        let conditions_under_load = context.machine.conditions();
        let stopped = load.kill().and_then(|()| load.wait());
        outcome?;
        stopped.map_err(|e| Stop::Failed(format!("the load of B4 could not be stopped: {e}")))?;
        Ok(json!({
            "starts_per_machine_state": starts,
            "launches": "one launch of the probe, a fresh process, per pair of a count of round trips and a method of a start (asleep_us 0: back to back; otherwise each wake after that sleep), four by start at the design's two counts (each start's launch_order); the list of the pairs turned by one place from a start to the next",
            "calm_machine": {
                "at_rest": calm_not_at_rest.is_empty(),
                "not_at_rest_because": calm_not_at_rest,
                "conditions": "before: the part's conditions_before; after: load.conditions_before",
            },
            fields::LOAD: {
                fields::THREADS: threads,
                fields::CLASS: "none asked",
                fields::SETTLE_MS: p.whole(params::B4_LOAD_SETTLE_MS_SETTING)?,
                "conditions_before": conditions_before_load,
                "conditions_under_load": conditions_under_load,
            },
            "calm": calm,
            "loaded": loaded,
        }))
    }

    fn part_c(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let mut args = forwarded(
            p,
            &[
                (fields::SIZES, params::C_SIZES_SETTING),
                (fields::FRAMES, params::C_FRAMES_SETTING),
                (fields::WARMUP_FRAMES, params::C_WARMUP_FRAMES_SETTING),
                (fields::STEALERS, params::C_STEALERS_SETTING),
                (fields::PRODUCERS, params::C_PRODUCERS_SETTING),
                (fields::CONSUMERS, params::C_CONSUMERS_SETTING),
                (fields::ITEMS, params::C_ITEMS_SETTING),
                (fields::CAPACITY, params::C_CAPACITY_SETTING),
                (fields::PACKET_ITEMS, params::C_PACKET_ITEMS_SETTING),
                (fields::PACKET_OPS, params::C_PACKET_OPS_SETTING),
                (fields::PACKET_ROOM, params::C_PACKET_ROOM_SETTING),
            ],
        );
        args.push(seed(p));
        probe(context, "c-queues", fields::QUEUES, &args, &[])
    }

    /// Part C4 or C5 (`load`): one launch of the probe.
    fn part_stealing(&self, context: &Context, p: &Params, load: &str) -> Result<Value, Stop> {
        let (frames, warmup, size) = match load {
            fields::C4 => (
                params::C4_FRAMES_SETTING,
                params::C4_WARMUP_FRAMES_SETTING,
                (fields::BLOCKS, params::C4_BLOCKS_SETTING),
            ),
            _ => (
                params::C5_FRAMES_SETTING,
                params::C5_WARMUP_FRAMES_SETTING,
                (fields::TASKS, params::C5_TASKS_SETTING),
            ),
        };
        let mut args = forwarded(
            p,
            &[
                (fields::QUEUES, params::C45_QUEUES_SETTING),
                (fields::PARTICIPANTS, params::C45_PARTICIPANTS_SETTING),
                (fields::FRAMES, frames),
                (fields::WARMUP_FRAMES, warmup),
                size,
            ],
        );
        // A block of C4 costs the work of one chunk of D1: the first two numbers of its shape.
        let shape = p.wholes(params::D_SHAPE_SETTING)?;
        args.extend([
            (fields::LOAD, load.to_owned()),
            (
                fields::CHUNK_LEN,
                shape.first().copied().unwrap_or(0).to_string(),
            ),
            (fields::FMAS, shape.get(1).copied().unwrap_or(0).to_string()),
            seed(p),
        ]);
        probe(
            context,
            &format!("{}-stealing", load.to_lowercase()),
            fields::STEALING,
            &args,
            &[],
        )
    }

    /// Part D, or D2nd (`second`: its candidates, its thread counts, the efficiency and the ramp
    /// read at the cores of the fastest level, DEC-148).
    fn part_d(&self, context: &Context, p: &Params, second: bool) -> Result<Value, Stop> {
        // The demand's ramp: until 8 threads work (or all, when fewer); in the second pass, until
        // the cores of the fastest level work, the count its efficiency is read at.
        let (threads, candidates, ramp, label) = if second {
            (
                params::D2ND_THREADS_SETTING,
                params::D2ND_CANDIDATES_SETTING,
                rules::SECOND_PASS_EFFICIENCY_THREADS.to_owned(),
                "d2nd-pools",
            )
        } else {
            (
                params::D_THREADS_SETTING,
                params::D_CANDIDATES_SETTING,
                rules::AT_THREADS.to_string(),
                "d-pools",
            )
        };
        let mut args = forwarded(
            p,
            &[
                (fields::THREADS, threads),
                (fields::CANDIDATES, candidates),
                (fields::LOADS, params::D_LOADS_SETTING),
                (fields::CHUNKS, params::D_CHUNKS_SETTING),
                (fields::FRAMES, params::D_FRAMES_SETTING),
                (fields::WARMUP_FRAMES, params::D_WARMUP_FRAMES_SETTING),
                (fields::POSE_PASSES, params::D_POSE_PASSES_SETTING),
                (fields::SETTLE_MS_OPTION, params::D_SETTLE_MS_SETTING),
                (fields::PAUSE_MS, params::D_PAUSE_MS_SETTING),
            ],
        );
        // The five numbers of the shape, in their order (checked when read).
        let shape = [
            fields::CHUNK_LEN,
            fields::FMAS,
            fields::LEAF_CHUNKS,
            fields::CHAINS,
            fields::CHAIN_LEN,
        ];
        args.extend(
            shape
                .into_iter()
                .zip(p.wholes(params::D_SHAPE_SETTING)?)
                .map(|(option, value)| (option, value.to_string())),
        );
        args.extend([(fields::RAMP_THREADS, ramp), seed(p)]);
        probe(context, label, fields::POOLS, &args, &[])
    }

    fn part_e(&self, context: &Context, p: &Params, costs: bool) -> Result<Value, Stop> {
        let reads = p.wholes(params::E_READS_SETTING)?;
        let args = [
            (
                fields::READS,
                reads.first().copied().unwrap_or(1).to_string(),
            ),
            (
                fields::WARMUP_READS,
                reads.get(1).copied().unwrap_or(0).to_string(),
            ),
            (
                fields::BATCH_READS,
                p.text(params::E_BATCH_READS_SETTING).to_owned(),
            ),
            (fields::COSTS, if costs { "yes" } else { "no" }.to_owned()),
        ];
        let label = if costs { "e-topology" } else { "e2-topology" };
        probe(context, label, fields::TOPOLOGY, &args, &[])
    }

    /// E2: with the low power mode on, what the topology reads, and part A at one thread
    /// count, against this run's calibration and, when the main result is found, against its
    /// reference speeds.
    fn part_e2(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let topology = self.part_e(context, p, false)?;
        let main = main_result(context, p);
        let main_references = main_references(main.as_ref());
        let mut args = placement_args(p, params::A_SLICE_US_SETTING);
        args.extend(forwarded(
            p,
            &[
                (fields::MODES, params::A_MODES_SETTING),
                (fields::THREADS, params::E2_A_THREADS_SETTING),
                (
                    fields::SATURATION_THREADS,
                    params::A_SATURATION_THREADS_SETTING,
                ),
            ],
        ));
        args.extend([
            (fields::MIXES, String::new()),
            (fields::FRAME_ALONE_BESIDE_MIXES, "no".to_owned()),
            (fields::CALIBRATE, "yes".to_owned()),
            seed(p),
        ]);
        // The kernel of the main result, when found, so that the two read the same speeds.
        match &main_references {
            Some((kernel, references)) => {
                args.push((fields::KERNEL, kernel.clone()));
                args.push((fields::REFERENCES, references.clone()));
            }
            None => args.push((fields::KERNEL, p.text(params::A_KERNEL_SETTING).to_owned())),
        }
        // The speed probe, the low power mode on, against the unbridled reference: a slowdown
        // that is not a bridle.
        let probe_options = probe_args_with_reference(p, probe_reference(context, p, None));
        if let Ok(options) = &probe_options {
            args.extend(options.iter().cloned());
        }
        let placement = probe(context, "e2-placement", fields::PLACEMENT, &args, &[])?;
        let main_values = main
            .as_ref()
            .map(|m| m[fields::RESULT]["parts"]["E"][fields::RESULT][fields::VALUES].clone());
        Ok(json!({
            "main_result": p.text(params::E2_MAIN_RESULT_SETTING),
            "main_result_found": main.is_some(),
            "main_result_commit": main.as_ref().map(|m| m["commit"].clone()),
            "main_values": main_values,
            "speed_probe_not_played": probe_options.err(),
            fields::TOPOLOGY: topology,
            fields::PLACEMENT: placement,
        }))
    }
}

/// The energy state as the probe reads it, kept as `energy-<when>.json`.
fn energy(context: &Context, when: &str) -> Result<Value, Stop> {
    probe(context, &format!("energy-{when}"), fields::ENERGY, &[], &[])
}

impl Bench for PrepOrdonnanceur {
    bench_runner::bench_identity! {
        programs: MEASURED_PROGRAMS,
    }

    fn default_output(&self) -> &'static str {
        run_output(self.run_asked())
    }

    /// The main result, whatever the run: no other run and no part of the main one takes its name.
    fn full_output(&self) -> &'static str {
        MAIN_OUTPUT
    }

    /// What the run sets before, then the line of the tool.
    fn launch(&self) -> String {
        format!(
            "{}{}",
            run_command(self.run_asked()),
            bench_runner::launch_line(self.name())
        )
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = params::read(trial)?;
        if p.run() == Run::Main {
            MAIN_RESULT.name(&main_variant_parts(&p.names(params::PARTS_SETTING)));
        }
        let recorded = bench_runner::rust_build_environment_or_stop()?;
        let mut written = p.to_json();
        written["build_environment"] = json!(recorded);
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.reference_found(context)?;
        let root = &context.root;
        let folder = root.join(PROBE);
        let mut versions = json!({ "probe": recorded_versions(&folder, &WANTED)? });
        // The level of the build, read by the compiler on this machine, never assumed (its
        // `rustc -vV` is the toolchain's): a level this machine does not run is refused before
        // the build.
        let cpu = named_level(&folder, bench_runner::PREPARATORY_CPU_LEVEL)?;
        self.toolchain = cpu.toolchain()?;
        bench_runner::say!("building the probe");
        // At the level read, its extensions on exactly as the compiler sets them there, no debug
        // assertions (DEC-148).
        let built = CheckedBuild {
            folder: &folder,
            from_root: Some(PROBE),
            args: &PROBE_BUILD.build_args(&cpu),
            log: &context.raw.join("build-probe.log"),
            what: &cpu.build_named("the build of the probe"),
            program: &PROBE_BUILD.program_path(root),
            describe: &[bench_runner::DESCRIBE_OPTION],
        }
        .run(&|compiled| cpu.check_release_described(compiled))?;
        self.probe_build = Some(built.replay);
        if self.params()?.has_part("F") {
            let witness = root.join(weight::WITNESS);
            versions["weight"] = json!(recorded_versions(&witness, &WANTED)?);
            text_in(&witness, bench_runner::CARGO, &["fetch", "--locked"]).map_err(Stop::Failed)?;
        }
        self.versions = versions;

        let state = energy(context, "build")?;
        self.low_power_as_wanted(&state, context.trial)?;
        self.bridle_as_wanted(&state, context.trial)?;
        self.energy_at_build = state;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let energy_at_start = energy(context, fields::START)?;
        // Read again after the pause and the wait of the machine side: the mode may have been
        // switched since the build.
        self.low_power_as_wanted(&energy_at_start, context.trial)?;
        let p = self.params()?;
        let pause = Duration::from_secs(p.whole(params::PAUSE_BETWEEN_PARTS_S_SETTING)?);
        let mut parts = Map::new();
        // What the parts that read part A read when it gave nothing.
        let no_result = Value::Null;
        for (index, part) in p.names(params::PARTS_SETTING).into_iter().enumerate() {
            if index > 0 {
                std::thread::sleep(pause);
            }
            bench_runner::say!("part {part}");
            let conditions_before = context.machine.conditions();
            let started = Instant::now();
            // What part A gave, read by Aservice and A5.
            let a = parts.get("A").map_or(&no_result, |v| &v[fields::RESULT]);
            let result = match part {
                "A" => self.part_a(context, p)?,
                "Aservice" => self.part_aservice(context, p, a)?,
                "Aprobe" => self.part_aprobe(context, p)?,
                "A5" => {
                    let aprobe = parts.get("Aprobe").map(|v| &v[fields::RESULT]);
                    self.part_a5(context, p, a, aprobe)?
                }
                "A5start" => self.part_a5start(context, p)?,
                "B" => self.part_b(context, p)?,
                "B4" => self.part_b4(context, p, &conditions_before)?,
                "C" => self.part_c(context, p)?,
                fields::C4 | fields::C5 => self.part_stealing(context, p, part)?,
                "D" => self.part_d(context, p, false)?,
                "D2nd" => self.part_d(context, p, true)?,
                "E" => self.part_e(context, p, true)?,
                "E2" => self.part_e2(context, p)?,
                "F" => weight::run(context, p)?,
                other => return Err(Stop::Failed(format!("unknown part {other}"))),
            };
            parts.insert(
                part.to_owned(),
                json!({
                    "conditions_before": conditions_before,
                    fields::SECONDS: started.elapsed().as_secs_f64(),
                    fields::RESULT: result,
                }),
            );
        }
        let energy_at_end = energy(context, "end")?;
        if energy_at_end[fields::LOW_POWER_MODE] != energy_at_start[fields::LOW_POWER_MODE]
            && !context.trial
        {
            return Err(Stop::Failed(
                "the low power mode changed during the run: its figures mix two states".into(),
            ));
        }
        let parts = Value::Object(parts);
        let verdicts = rules::decide(&parts, p)?;
        Ok(json!({
            "probe_build": bench_runner::read_before(&self.probe_build, "the build of the probe")?,
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            fields::ENERGY: {
                "at_build": self.energy_at_build,
                "at_start": energy_at_start,
                "at_end": energy_at_end,
            },
            "noise_rule": rules::noise_rule(),
            "verdicts": verdicts,
            "parts": parts,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use bench_runner::PINNED_RELEASE;
    use bench_runner::test_support::{self, pinned_profile_mismatch};

    #[test]
    fn each_run_types_the_words_it_typed_before() {
        let typed = [
            (Run::Main, ""),
            (Run::LowPower, "T3DD_PREP_ORDONNANCEUR_PARTS=E2 "),
            (Run::SecondPass, "T3DD_PREP_ORDONNANCEUR_PARTS=C4,C5,D2nd "),
            (Run::Calm, "T3DD_PREP_ORDONNANCEUR_RUN=calm "),
            (
                Run::BridledUtility,
                "T3DD_PREP_ORDONNANCEUR_RUN=bridled-utility taskpolicy -c utility ",
            ),
            (
                Run::BridledBackground,
                "T3DD_PREP_ORDONNANCEUR_RUN=bridled-background taskpolicy -b ",
            ),
            (
                Run::LowPowerOnMains,
                "T3DD_PREP_ORDONNANCEUR_RUN=low-power-on-mains ",
            ),
        ];
        for (run, words) in typed {
            assert_eq!(run_command(run), words, "{run:?}");
        }
    }

    /// The settings read with the one setting `setting` (its name without the prefix, as
    /// `params::RUN_SETTING`) set to `value`, the others left to their defaults, in a trial or not
    /// (`trial`); `None` when they are refused.
    fn params_with(trial: bool, setting: &str, value: &str) -> Option<Params> {
        let key = format!("{}{setting}", params::PREFIX);
        params::read_in(trial, &|name| Ok((name == key).then(|| value.to_owned()))).ok()
    }

    /// The bench holding the settings of [`params_with`], as the launcher holds them once read.
    fn bench_with(trial: bool, setting: &str, value: &str) -> PrepOrdonnanceur {
        PrepOrdonnanceur {
            params: params_with(trial, setting, value),
            ..PrepOrdonnanceur::default()
        }
    }

    /// The command of `run`, as the bench writes it (`Bench::launch`), for settings that name it
    /// (`RUN`).
    fn launch_of(run: Run) -> String {
        let name = params::RUNS
            .iter()
            .find(|(r, _, _)| *r == run)
            .map_or("", |(_, name, _)| *name);
        bench_with(false, params::RUN_SETTING, name).launch()
    }

    /// The probe is built for the host read, at its level, never for a host written here.
    #[test]
    fn the_probe_is_built_for_the_host_read() {
        let cpu = test_support::x86_64_level("x86-64-v3", &[]);
        let line = bench_runner::replay_in(PROBE, PROBE_BUILD.build_args(&cpu));
        assert!(line.contains(
            "'target.\"x86_64-unknown-linux-gnu\".rustflags=[\"-C\",\"target-cpu=x86-64-v3\"]'"
        ));
        assert!(!line.contains("aarch64"));
    }

    /// The release profile pinned by `--config` is the one of the probe's manifest, and of the
    /// root's (T-BUILD-1).
    #[test]
    fn the_pinned_profile_is_the_one_of_the_probe() {
        for manifest in [
            include_str!("../probe/Cargo.toml"),
            include_str!("../weight/Cargo.toml"),
        ] {
            assert_eq!(
                pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
                None
            );
        }
    }

    #[test]
    fn the_low_power_command_replays_its_part() {
        let low_power = launch_of(Run::LowPower);
        assert!(low_power.ends_with(&launch_of(Run::Main)));
        assert!(low_power.starts_with(&format!("{}PARTS=E2 ", params::PREFIX)));
    }

    #[test]
    fn a_bridle_reads_as_its_run_says() {
        let with_run = |run: &str| bench_with(true, params::RUN_SETTING, run);
        let utility = json!({ "class_of_the_main_thread": "utility" });
        let interactive = json!({ "class_of_the_main_thread": "interactive" });
        assert!(
            with_run("bridled-utility")
                .bridle_as_wanted(&utility, false)
                .is_ok()
        );
        assert!(
            with_run("bridled-utility")
                .bridle_as_wanted(&interactive, false)
                .is_err()
        );
        // A run that is not bridled refuses a main thread bridled by mistake.
        assert!(with_run("calm").bridle_as_wanted(&utility, false).is_err());
        assert!(
            with_run("calm")
                .bridle_as_wanted(&interactive, false)
                .is_ok()
        );
        // Under -b nothing read tells: not refused.
        assert!(
            with_run("bridled-background")
                .bridle_as_wanted(&interactive, false)
                .is_ok()
        );
        // A trial goes on and says so.
        assert!(with_run("calm").bridle_as_wanted(&utility, true).is_ok());
    }

    #[test]
    fn only_the_runs_that_refuse_say_they_refuse() {
        let said = |run: &str| {
            params_with(true, params::RUN_SETTING, run)
                .and_then(|p| probe_args_with_reference(&p, Err("a test".to_owned())).err())
                .and_then(|why| why.as_str().map(str::to_owned))
        };
        assert!(said("bridled-background").is_some_and(|w| w.contains("refuses to start")));
        assert!(said("low-power-on-mains").is_some_and(|w| w.contains("refuses to start")));
        for run in ["main", "low-power", "calm"] {
            assert!(
                said(run).is_some_and(|w| !w.contains("refuses") && w.ends_with("to play it")),
                "{run}"
            );
        }
        // The reason given is said, exactly.
        assert!(
            said("calm").is_some_and(|w| w.starts_with("not played: a test; replay command 6"))
        );
    }

    #[test]
    fn only_the_calm_and_main_runs_play_the_probe_unbridled() {
        let table = [
            (Run::Main, "yes"),
            (Run::LowPower, "no"),
            (Run::SecondPass, "no"),
            (Run::Calm, "yes"),
            (Run::BridledUtility, "no"),
            (Run::BridledBackground, "no"),
            (Run::LowPowerOnMains, "no"),
        ];
        for (run, name, _) in params::RUNS {
            let expected = table.iter().find(|(r, _)| *r == run).map(|(_, e)| *e);
            assert_eq!(Some(unbridled_flag(run)), expected, "{name}");
        }
    }

    #[test]
    fn only_the_calm_run_asks_the_comparison() {
        let options =
            |run: &str| params_with(true, params::RUN_SETTING, run).map(|p| aprobe_args(&p));
        let asks = |run: &str| {
            options(run).map(|args| args.iter().any(|(o, _)| *o == probe_options::LEVEL_STARTS))
        };
        assert_eq!(asks("calm"), Some(true));
        for run in [
            "main",
            "low-power",
            "second-pass",
            "bridled-utility",
            "bridled-background",
            "low-power-on-mains",
        ] {
            assert_eq!(asks(run), Some(false), "{run}");
        }
        // The calm run's: the pause between two starts too.
        assert!(options("calm").is_some_and(|args| {
            args.iter()
                .any(|(o, v)| *o == probe_options::LEVEL_START_PAUSE_MS && v == "10")
        }));
    }

    #[test]
    fn a_calm_result_without_a_ratio_says_exactly_why() {
        let reference = json!({ "unbridled_reference": {
            "iterations": 4096, "best_ns": 4167.0,
            "levels_ratio": 1.36, "levels_ratio_read_as": "measured with the probe's loop" } });
        assert_eq!(
            reference_of(&reference),
            Ok((
                4096,
                4167.0,
                1.36,
                "measured with the probe's loop".to_owned()
            ))
        );
        // An Aprobe blocked, and why.
        let blocked = json!({ "blocked": "neither given nor measured", "blocked_reason": "level_ratio_unmeasured" });
        assert!(
            reference_of(&blocked).is_err_and(|w| w
                == "its Aprobe was blocked (level_ratio_unmeasured: neither given nor measured)")
        );
        // The reasons its measure gave, joined.
        let blocked = json!({ "blocked": "neither given nor measured",
            "blocked_reason": "level_ratio_unmeasured",
            "threshold": { "level_ratio_measure": { "why": ["not parted", "not covered"] } } });
        assert!(reference_of(&blocked).is_err_and(|w| w
            == "its Aprobe was blocked (level_ratio_unmeasured: neither given nor measured (not parted; not covered))"));
        // A lone text, as an older result writes it: kept as the one reason.
        let alone = json!({ "blocked": "neither given nor measured",
            "blocked_reason": "level_ratio_unmeasured",
            "threshold": { "level_ratio_measure": { "why": "not parted" } } });
        assert!(reference_of(&alone).is_err_and(|w| w
            == "its Aprobe was blocked (level_ratio_unmeasured: neither given nor measured (not parted))"));
        let coarse = json!({ "blocked": "the loop does not last" });
        assert!(reference_of(&coarse).is_err_and(|w| w.contains("the clock too coarse")));
        // A result of before this lot: a reference, no ratio.
        let older = json!({ "unbridled_reference": { "iterations": 4096, "best_ns": 4167.0 } });
        assert!(reference_of(&older).is_err_and(|w| w.starts_with("it precedes")));
        // No Aprobe at all.
        assert!(reference_of(&Value::Null).is_err_and(|w| w == "it has no part Aprobe"));
    }

    #[test]
    fn each_run_has_a_result_of_its_own_and_replays_itself() {
        let runs = params::RUNS.map(|(run, name, _)| (run, name));
        let mut outputs: Vec<&str> = runs.iter().map(|(r, _)| run_output(*r)).collect();
        outputs.sort_unstable();
        outputs.dedup();
        assert_eq!(outputs.len(), runs.len());
        for (run, name) in runs {
            let launch = launch_of(run);
            assert!(
                launch.ends_with(&bench_runner::launch_line(env!("CARGO_PKG_NAME"))),
                "{name}"
            );
            // A run named by RUN says so; the two of the parts alone keep their command.
            if !matches!(run, Run::Main | Run::LowPower | Run::SecondPass) {
                assert!(
                    launch.starts_with(&format!("{}RUN={name} ", params::PREFIX)),
                    "{name}"
                );
            }
        }
        // The bridle is in the command, typed by the maintainer.
        assert!(launch_of(Run::BridledUtility).contains(" taskpolicy -c utility cargo "));
        assert!(launch_of(Run::BridledBackground).contains(" taskpolicy -b cargo "));
    }

    #[test]
    fn the_second_pass_writes_its_own_result_and_replays_its_parts() {
        let second_pass = launch_of(Run::SecondPass);
        assert!(second_pass.ends_with(&launch_of(Run::Main)));
        assert!(second_pass.starts_with(&format!(
            "{}PARTS={} ",
            params::PREFIX,
            params::SECOND_PASS.join(",")
        )));
        let bench = |parts: &str| bench_with(false, params::PARTS_SETTING, parts);
        let second = bench("C4,C5,D2nd");
        assert_eq!(second.default_output(), SECOND_PASS_OUTPUT);
        // The name of the main result is refused to every other run.
        assert_eq!(second.full_output(), MAIN_OUTPUT);
        assert_eq!(second.launch(), second_pass);
        // With every part of the first pass, one run, the main result; with some, its own.
        let together = bench("A,A5,B,B4,C,C4,C5,D,D2nd,E,F");
        assert_eq!(together.default_output(), MAIN_OUTPUT);
        assert_eq!(together.full_output(), MAIN_OUTPUT);
        assert_eq!(together.launch(), launch_of(Run::Main));
        let named = |bench: &PrepOrdonnanceur| {
            let parts = bench
                .params
                .as_ref()
                .map(|p| p.names(params::PARTS_SETTING));
            main_variant_parts(&parts.unwrap_or_default())
        };
        assert!(named(&together).is_empty());
        assert_eq!(named(&bench("C,C4,C5,D,D2nd")), ["C-C4-C5-D-D2nd"]);
        assert_eq!(bench("E2").default_output(), LOW_POWER_OUTPUT);
        assert_ne!(SECOND_PASS_OUTPUT, MAIN_OUTPUT);
    }

    #[test]
    fn b4_launches_each_count_of_round_trips_alone_in_turn() {
        // One launch per pair, the order turned from one start to the next: over four starts,
        // each pair of count and method runs first once.
        let pairs = [(200, 0), (200, 50), (400, 0), (400, 50)];
        let firsts: Vec<(u64, u64)> = (0..4).map(|s| b4_launch_order(&pairs, s)[0]).collect();
        assert_eq!(firsts, pairs);
        assert_eq!(b4_launch_order(&[200, 400], 0), [200, 400]);
        assert_eq!(b4_launch_order(&[200, 400], 1), [400, 200]);
        assert_eq!(b4_launch_order(&[200, 400], 2), [200, 400]);
        assert_eq!(b4_launch_order(&[100, 200, 400], 4), [200, 400, 100]);
        assert!(b4_launch_order::<u64>(&[], 3).is_empty());
        // A start put together from its launches, each a process of its own: the rule finds
        // each calibration by its count.
        let launch = |process: u64, trips: u64| {
            json!({ "process": process, "spread_factor": 4.0, "pose_failures": process % 2,
                "calibrations": [{ "round_trips": trips, "value_ns": trips as f64 }] })
        };
        let order = [json!({ "round_trips": 400 }), json!({ "round_trips": 200 })];
        let start = b4_start(&order, vec![launch(11, 400), launch(12, 200)]);
        assert_eq!(start["launch_order"], json!(order));
        assert_eq!(start["processes"], json!([11, 12]));
        // The failed poses of the two launches together; a launch without its count: none.
        assert_eq!(start["pose_failures"], 1);
        let mut unread = launch(13, 200);
        unread["pose_failures"] = Value::Null;
        assert_eq!(
            b4_start(&order, vec![launch(12, 400), unread])["pose_failures"],
            Value::Null
        );
        assert_eq!(start["spread_factor"], 4.0);
        assert_eq!(start.get("process"), None);
        let found = |trips: u64| {
            start["calibrations"]
                .as_array()
                .and_then(|c| c.iter().find(|x| x["round_trips"] == trips))
                .map(|x| x["value_ns"].clone())
        };
        assert_eq!(found(200), Some(json!(200.0)));
        assert_eq!(found(400), Some(json!(400.0)));
    }

    #[test]
    fn references_need_an_operative_calibration() {
        let a = |operative: bool| {
            json!({
                "method_operative": operative,
                "kernel_used": "throughput",
                "calibrations": [
                    { "operative": false, "figures": {} },
                    { "operative": operative, "figures": {
                        "performance_reference": { "iterations_per_second": { "p50": 3.0 } },
                        "efficiency_reference": { "iterations_per_second": { "p50": 1.5 } },
                    }},
                ],
            })
        };
        assert_eq!(
            references_of(&a(true)),
            Some(("throughput".to_owned(), "3,1.5".to_owned()))
        );
        assert_eq!(references_of(&a(false)), None);
        assert_eq!(references_of(&Value::Null), None);
    }
}
