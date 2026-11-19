//! The command of the preparatory bench `prep-ordonnanceur`: the libraries and platform calls
//! that `docs/design/ordonnanceur.md` relies on, measured on the measuring machine (README.md
//! of the bench, the demand `docs/plan/P1-bancs-preparatoires/ordonnanceur.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- [--trial] [--output <file>]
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

// The probe's conversion of a count of a `Duration`, one file for both.
#[path = "../probe/src/count.rs"]
mod count;
// The probe's shuffle, one file for both: the order of A5 is drawn the same way.
#[path = "../probe/src/order.rs"]
mod order;
mod params;
mod rules;
mod weight;

use bench_runner::{Bench, Context, Stop, command_line, output_of, text_in};
use params::{PREFIX, Params, Run};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::time::{Duration, Instant};

/// The folder of the measured program, relative to the root, and its build folder.
const PROBE: &str = "bench/prep-ordonnanceur/probe";
const PROBE_TO_ROOT: &str = "../../..";
const PROBE_BUILD: &str = "target/bench/prep-ordonnanceur-probe";
const PROBE_PROGRAM: &str = "prep-ordonnanceur-probe";
/// The level of the measuring machine (the demand: `-C target-cpu=apple-m2`).
const PROBE_CPU: &str = "apple-m2";

/// The release profile of the engine (root Cargo.toml), given again by `--config`: a
/// configuration file of Cargo would change it otherwise (the same list as `prep-maths`).
const PINNED_PROFILE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];

/// [`PINNED_PROFILE`] as the arguments of a Cargo build.
fn pinned_profile_args() -> impl Iterator<Item = String> {
    PINNED_PROFILE
        .into_iter()
        .flat_map(|setting| ["--config".to_owned(), setting.to_owned()])
}

/// Runs the Cargo build `args` in `folder`, its output kept in `log`; the seconds it took,
/// from the start of Cargo to its end. `what` names the build in an error.
fn cargo_build(folder: &Path, args: &[String], log: &Path, what: &str) -> Result<f64, Stop> {
    let started = Instant::now();
    let output = Command::new("cargo")
        .args(args)
        .current_dir(folder)
        .output()
        .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
    let seconds = started.elapsed().as_secs_f64();
    let mut text = output.stdout;
    text.extend(output.stderr);
    std::fs::write(log, &text).map_err(|e| failed(log, e))?;
    if !output.status.success() {
        return Err(Stop::Failed(format!(
            "{what} failed; its log: {}",
            log.display()
        )));
    }
    Ok(seconds)
}

/// A failure on `path`.
fn failed(path: &Path, error: impl std::fmt::Display) -> Stop {
    Stop::Failed(format!("{}: {error}", path.display()))
}

/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[PROBE_PROGRAM, "prep-ordonnanceur-weight"];

// The three lists below come from `xtask/src/provenance.rs`, as in `prep-maths`: a test
// (`the_variable_lists_follow_xtask`) reads that file and fails when the two part.

/// Variables that change a build behind the `--config` and the profile the bench gives.
const BUILD_CHANGING_VARIABLES: [&str; 7] = [
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTC",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_BOOTSTRAP",
    "CARGO_INCREMENTAL",
];
const BUILD_CHANGING_PREFIXES: [&str; 4] = [
    "CARGO_BUILD_",
    "CARGO_PROFILE_",
    "CARGO_TARGET_",
    "CARGO_UNSTABLE_",
];
/// Variables recorded with a build, when set.
const RECORDED_VARIABLES: [&str; 6] = [
    "CARGO_HOME",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "SDKROOT",
    "RUSTUP_TOOLCHAIN",
    "CI",
];

/// The machine side's limits of a machine at rest (`bench/shared/README.md`), read from its own
/// settings with its own defaults: B4's calm starts count as calm by them. A test
/// (`the_limits_of_rest_follow_bench_runner`) reads the defaults in `bench/shared/src/lib.rs`
/// and fails when the two part.
const LOAD_LIMIT_SETTING: &str = "T3DD_BENCH_LOAD_LIMIT_PERCENT";
const DEFAULT_LOAD_LIMIT_PERCENT: u64 = 400;
const THERMAL_LIMIT_SETTING: &str = "T3DD_BENCH_THERMAL_PRESSURE_LIMIT";
const DEFAULT_THERMAL_PRESSURE_LIMIT: u64 = 0;

/// Why the machine was not at rest around B4's calm starts, judged as the machine side judges a
/// run: a trial never waits for a quiet machine; in each of `readings` (the conditions before
/// and after the calm starts), the load of the other programs under `load_limit` %, the thermal
/// pressure at most `thermal_limit`, a value not read never at rest, and no compiler, Cargo or
/// other bench running. Empty when at rest.
fn not_at_rest(
    trial: bool,
    load_limit: u64,
    thermal_limit: u64,
    readings: [(&str, &Value); 2],
) -> Vec<String> {
    let mut because = Vec::new();
    if trial {
        because.push("a trial does not wait for a quiet machine".to_owned());
    }
    for (when, conditions) in readings {
        match conditions["load_percent"].as_u64() {
            None => because.push(format!("the load {when} the calm starts was not read")),
            Some(load) if load >= load_limit => because.push(format!(
                "the load {when} the calm starts was {load} %, the limit {load_limit} %"
            )),
            Some(_) => {}
        }
        match conditions["thermal_pressure_level"].as_u64() {
            None => because.push(format!(
                "the thermal pressure {when} the calm starts was not read"
            )),
            Some(level) if level > thermal_limit => because.push(format!(
                "the thermal pressure {when} the calm starts was {level}, over the limit of {thermal_limit}"
            )),
            Some(_) => {}
        }
        for key in ["compilers_running", "benches_or_measured_programs_running"] {
            let running = &conditions[key];
            if running.as_array().is_none_or(|r| !r.is_empty()) {
                because.push(format!("{key} {when} the calm starts: {running}"));
            }
        }
    }
    because
}

/// The packages whose resolved versions the result writes.
const WANTED: [&str; 17] = [
    "gdt-cpus",
    "objc2-foundation",
    "objc2",
    "sysctl",
    "rayon-core",
    "chili",
    "crossbeam-deque",
    "crossbeam-queue",
    "crossbeam-utils",
    "crossbeam-epoch",
    "stats_alloc",
    "serde_json",
    "libc",
    "forte",
    "bevy_tasks",
    "async-executor",
    "st3",
];

#[derive(Default)]
struct PrepOrdonnanceur {
    params: Option<Params>,
    versions: Value,
    toolchain: Value,
    energy_at_build: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepOrdonnanceur::default())
}

/// A command of the bench, from the root of the repository: what `before` sets or types, then
/// the command of a measure, written once.
macro_rules! launch {
    ($before:literal) => {
        concat!(
            $before,
            "cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --"
        )
    };
}

/// The command of a measure.
const LAUNCH: &str = launch!("");
const MAIN_OUTPUT: &str = "bench/resultats/P1/prep-ordonnanceur.json";
/// The command of the second half of part E, the low power mode on: E2 alone, and its own
/// result beside the main one.
const LOW_POWER_LAUNCH: &str = launch!("T3DD_PREP_ORDONNANCEUR_PARTS=E2 ");
const LOW_POWER_OUTPUT: &str = "bench/resultats/P1/prep-ordonnanceur-basse-consommation.json";
/// The command of the second pass alone (C4, C5 and D2nd), and its own result beside the main
/// one: the main result was measured before it (the demand, « Seconde passe (2026-11-18) »).
const SECOND_PASS_LAUNCH: &str = launch!("T3DD_PREP_ORDONNANCEUR_PARTS=C4,C5,D2nd ");
const SECOND_PASS_OUTPUT: &str = "bench/resultats/P1/prep-ordonnanceur-tour2.json";

/// The command and the result of `run`. The remeasures before the gate of `ordonnanceur.md`
/// (§3.25, §12) each have theirs: on a calm machine (A with its service series and the speed
/// probe, A5, B, B4 with its two methods, C with its fitting series, D); a launch already
/// bridled, the maintainer typing `taskpolicy` before `cargo`, never the bench; E2 again, on
/// mains power.
fn run_command(run: Run) -> (&'static str, &'static str) {
    match run {
        Run::Main => (LAUNCH, MAIN_OUTPUT),
        Run::LowPower => (LOW_POWER_LAUNCH, LOW_POWER_OUTPUT),
        Run::SecondPass => (SECOND_PASS_LAUNCH, SECOND_PASS_OUTPUT),
        Run::Calm => (
            launch!("T3DD_PREP_ORDONNANCEUR_RUN=calm "),
            "bench/resultats/P1/prep-ordonnanceur-calme.json",
        ),
        Run::BridledUtility => (
            launch!("T3DD_PREP_ORDONNANCEUR_RUN=bridled-utility taskpolicy -c utility "),
            "bench/resultats/P1/prep-ordonnanceur-bride-au-lancement-utility.json",
        ),
        Run::BridledBackground => (
            launch!("T3DD_PREP_ORDONNANCEUR_RUN=bridled-background taskpolicy -b "),
            "bench/resultats/P1/prep-ordonnanceur-bride-au-lancement-background.json",
        ),
        Run::LowPowerOnMains => (
            launch!("T3DD_PREP_ORDONNANCEUR_RUN=low-power-on-mains "),
            "bench/resultats/P1/prep-ordonnanceur-basse-consommation-secteur.json",
        ),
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
        let reads_utility = state["class_of_the_main_thread"] == "utility";
        let wants_utility = self.run_asked() == Run::BridledUtility;
        if reads_utility == wants_utility {
            return Ok(());
        }
        let message = match self.run_asked() {
            Run::BridledUtility => format!(
                "this run measures a launch bridled by `taskpolicy -c utility`, and the main thread of the measured program reads {}: launch it as README.md says (« Remesures »)",
                state["class_of_the_main_thread"]
            ),
            Run::BridledBackground => "this run measures a launch bridled by `taskpolicy -b`, and the main thread of the measured program reads the utility class: `taskpolicy -c utility` was typed instead? launch it as README.md says (« Remesures »)".to_owned(),
            _ => "the main thread of the measured program reads the utility class: the launch is bridled (`taskpolicy -c utility`?), and this run is not the run of a bridled launch; launch it as README.md says".to_owned(),
        };
        if !trial {
            return Err(Stop::Refused(message));
        }
        eprintln!("prep-ordonnanceur: trial: {message}");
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
                "this run plays the speed probe against the unbridled reference and the ratio of the levels of cores of the calm result: {why}; replay command 6 first ({}RUN=calm, README.md « Commandes de la mesure »)",
                params::PREFIX
            ))),
        }
    }

    /// The run asked; the main one before the settings are read.
    fn run_asked(&self) -> Run {
        self.params.as_ref().map_or(Run::Main, Params::run)
    }

    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }

    /// Whether the low power mode read in `state` is the one this command measures with; when
    /// not, refused, but for a trial, which goes on and says so. The mode is only read: the
    /// maintainer alone switches it.
    fn low_power_as_wanted(&self, state: &Value, trial: bool) -> Result<(), Stop> {
        let low_power = state["low_power_mode"] == json!(true);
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
        eprintln!("prep-ordonnanceur: trial: {message}");
        Ok(())
    }
}

/// The environment of the builds: refused when it would change a build, recorded otherwise.
fn build_environment() -> Result<Map<String, Value>, Stop> {
    let variables = std::env::vars_os().filter_map(|(name, value)| {
        Some((
            name.into_string().ok()?,
            value.to_string_lossy().into_owned(),
        ))
    });
    sort_environment(variables).map_err(|changing| {
        Stop::Usage(format!(
            "these variables would change the builds behind the bench's level and profile; unset \
             them: {}",
            changing.join(", ")
        ))
    })
}

/// The variables to record, or the names of those that would change a build, sorted.
fn sort_environment(
    variables: impl IntoIterator<Item = (String, String)>,
) -> Result<Map<String, Value>, Vec<String>> {
    let mut changing = Vec::new();
    let mut recorded = Map::new();
    for (name, value) in variables {
        if BUILD_CHANGING_VARIABLES.contains(&name.as_str())
            || BUILD_CHANGING_PREFIXES.iter().any(|p| name.starts_with(p))
        {
            changing.push(name);
        } else if RECORDED_VARIABLES.contains(&name.as_str()) {
            recorded.insert(name, json!(value));
        }
    }
    if changing.is_empty() {
        Ok(recorded)
    } else {
        changing.sort();
        Err(changing)
    }
}

/// The arguments of the build of the probe, run in its folder.
fn probe_build_args() -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{PROBE_TO_ROOT}/{PROBE_BUILD}"),
        "--config".to_owned(),
        format!("target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={PROBE_CPU}\"]"),
    ];
    args.extend(pinned_profile_args());
    args
}

/// The build of the probe, as a line that runs again from the root of the repository.
fn replay_probe_build() -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(probe_build_args());
    format!("(cd {PROBE} && {})", command_line(&words))
}

fn probe_program(root: &Path) -> PathBuf {
    root.join(PROBE_BUILD).join("release").join(PROBE_PROGRAM)
}

/// Whether the probe was built as asked: the extensions of the M2, no debug assertions.
fn built_as_asked(compiled: &Value) -> bool {
    compiled["target_features"]["bf16"] == json!(true)
        && compiled["target_features"]["i8mm"] == json!(true)
        && compiled["debug_assertions"] == json!(false)
}

/// The resolved versions and licences of `WANTED` in the project of `folder`.
fn versions_in(folder: &Path) -> Result<Vec<Value>, Stop> {
    let metadata = text_in(
        folder,
        "cargo",
        &["metadata", "--format-version", "1", "--locked"],
    )
    .map_err(Stop::Failed)?;
    let metadata: Value =
        serde_json::from_str(&metadata).map_err(|e| Stop::Failed(e.to_string()))?;
    let mut versions: Vec<Value> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["name"].as_str().is_some_and(|n| WANTED.contains(&n)))
        .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
        .collect();
    versions.sort_by_cached_key(Value::to_string);
    Ok(versions)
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
    let program = probe_program(&context.root);
    let mut command = match prefix.split_first() {
        Some((first, rest)) => {
            let mut c = Command::new(first);
            c.args(rest).arg(&program);
            c
        }
        None => Command::new(&program),
    };
    command.arg(part).arg("--output").arg(&output);
    for (name, value) in args {
        command.arg(format!("--{name}")).arg(value);
    }
    let status = command
        .status()
        .map_err(|e| Stop::Failed(format!("{PROBE_PROGRAM}: {e}")))?;
    if !status.success() {
        return Err(Stop::Failed(format!(
            "the probe failed on {label} ({status})"
        )));
    }
    let read = std::fs::read_to_string(&output).map_err(|e| failed(&output, e))?;
    serde_json::from_str(&read).map_err(|e| Stop::Failed(format!("{label}: {e}")))
}

/// The probe's options `(option, setting)`, each given the text of its setting.
fn forwarded(p: &Params, pairs: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    pairs
        .iter()
        .map(|&(option, setting)| (option, p.text(setting).to_owned()))
        .collect()
}

/// The settings of the probe's part A, but the modes, the thread counts, the mixes, the
/// kernel and the calibration; its slice from `slice`, `A_SLICE_US` or, in Aservice,
/// `A_SERVICE_SLICE_US`.
fn placement_args(p: &Params, slice: &str) -> Vec<(&'static str, String)> {
    forwarded(
        p,
        &[
            ("mix-frame-threads", "A_MIX_FRAME_THREADS"),
            ("mix-service-threads", "A_MIX_SERVICE_THREADS"),
            ("warmup-ms", "A_WARMUP_MS"),
            ("measure-ms", "A_MEASURE_MS"),
            ("slice-us", slice),
            ("chunk", "A_CHUNK"),
            ("interrupt-factor", "A_INTERRUPT_FACTOR"),
            ("pause-ms", "A_PAUSE_MS"),
            ("calibration-ms", "A_CALIBRATION_MS"),
            ("least-separation", "A_LEAST_SEPARATION"),
        ],
    )
}

/// The settings of the speed probe (the probe's `throttle.rs`), as its options take them.
fn probe_args(p: &Params) -> Vec<(&'static str, String)> {
    forwarded(
        p,
        &[
            ("probe-count", "PROBE_COUNT"),
            ("probe-iterations", "PROBE_ITERATIONS"),
            ("probe-resolution-multiple", "PROBE_RESOLUTION_MULTIPLE"),
            ("probe-calibration-runs", "PROBE_CALIBRATION_RUNS"),
            ("probe-most-iterations", "PROBE_MOST_ITERATIONS"),
            ("probe-interval-ms", "PROBE_INTERVAL_MS"),
            ("probe-warm-us", "PROBE_WARM_US"),
            ("probe-confirmations", "PROBE_CONFIRMATIONS"),
            ("probe-levels-margin", "PROBE_LEVELS_MARGIN"),
            ("probe-level-calibration-ms", "PROBE_LEVEL_CALIBRATION_MS"),
            // The rule of part A that tells an interrupted loop of the saturated measure.
            ("probe-interrupt-factor", "A_INTERRUPT_FACTOR"),
            ("probe-level-least-durations", "PROBE_LEVEL_LEAST_DURATIONS"),
            ("probe-level-most-room-bytes", "PROBE_LEVEL_MOST_ROOM_BYTES"),
        ],
    )
}

/// The main result (`E2_MAIN_RESULT`), when found: E2 compares with it, and a launch already
/// bridled classes its slices by its reference speeds.
fn main_result(context: &Context, p: &Params) -> Option<Value> {
    read_result(context, p.text("E2_MAIN_RESULT"))
}

/// The result at `path` (relative to the root of the repository, or absolute), when found.
fn read_result(context: &Context, path: &str) -> Option<Value> {
    std::fs::read_to_string(context.root.join(path))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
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
            let path = p.text("PROBE_REFERENCE_RESULT");
            found = read_result(context, path).ok_or_else(|| {
                format!(
                    "the calm result {path} is not found (or not readable): no unbridled reference"
                )
            })?;
            let commit = found["commit"].as_str().unwrap_or("unknown");
            (
                &found["result"]["parts"]["Aprobe"]["result"],
                format!("the calm result {path}, commit {commit}"),
            )
        }
    };
    reference_of(aprobe)
        .map(|(iterations, best_ns, ratio, read_as)| {
            let from = format!("part Aprobe of {source}");
            vec![
                ("probe-reference-iterations", iterations.to_string()),
                ("probe-reference-ns", best_ns.to_string()),
                ("probe-reference-source", from.clone()),
                ("probe-level-ratio", ratio.to_string()),
                ("probe-level-ratio-source", format!("{from}: {read_as}")),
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
    if let Some(blocked) = aprobe.get("blocked") {
        let reason = aprobe["blocked_reason"]
            .as_str()
            .unwrap_or("the clock too coarse");
        // What its measure of the ratio said, every reason joined: a list, or a lone text (an
        // older result).
        let said = &aprobe["threshold"]["level_ratio_measure"]["why"];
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
    let reference = &aprobe["unbridled_reference"];
    let (Some(iterations), Some(best_ns)) = (
        reference["iterations"].as_u64(),
        reference["best_ns"].as_f64(),
    ) else {
        return Err("its Aprobe gave no unbridled reference".to_owned());
    };
    let (Some(ratio), Some(read_as)) = (
        reference["levels_ratio"].as_f64(),
        reference["levels_ratio_read_as"].as_str(),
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
    args.push(("load-threads", p.text("PROBE_LOAD_THREADS").to_owned()));
    let run = p.run();
    args.push(("unbridled", unbridled_flag(run).to_owned()));
    if run == Run::Calm {
        args.extend(forwarded(
            p,
            &[
                ("probe-level-starts", "PROBE_LEVEL_STARTS"),
                (
                    "probe-level-long-calibration-ms",
                    "PROBE_LEVEL_LONG_CALIBRATION_MS",
                ),
                ("probe-level-start-pause-ms", "PROBE_LEVEL_START_PAUSE_MS"),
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
    main.and_then(|m| references_of(&m["result"]["parts"]["A"]["result"]))
}

/// The mixes of part A, each run next to its frame threads alone (the probe draws the side from
/// the seed), so that each mix is read against the run beside it.
const MIXES: &str = "mix-utility,mix-background";

/// The kernel and the two reference speeds of a part A result, as the probe's `--kernel` and
/// `--references` take them: those of its operative calibration.
fn references_of(a: &Value) -> Option<(String, String)> {
    if a["method_operative"] != json!(true) {
        return None;
    }
    let calibration = a["calibrations"]
        .as_array()?
        .iter()
        .find(|c| c["operative"] == json!(true))?;
    let figures = &calibration["figures"];
    let p = figures["performance_reference"]["iterations_per_second"]["p50"].as_f64()?;
    let e = figures["efficiency_reference"]["iterations_per_second"]["p50"].as_f64()?;
    Some((a["kernel_used"].as_str()?.to_owned(), format!("{p},{e}")))
}

/// The `taskpolicy` options of a bridle of A5.
fn bridle(name: &str) -> &'static [&'static str] {
    match name {
        "background" => &["taskpolicy", "-b"],
        _ => &["taskpolicy", "-c", "utility"],
    }
}

/// The seed of the order of the series, as the probe's `--seed` takes it.
fn seed(p: &Params) -> (&'static str, String) {
    ("seed", p.text("ORDER_SEED").to_owned())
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
    let processes: Vec<Value> = launches.iter().map(|l| l["process"].clone()).collect();
    let pose_failures: Option<u64> = launches.iter().map(|l| l["pose_failures"].as_u64()).sum();
    // Each calibration carries the failed poses of its launch: a rule reads them by method.
    let calibrations: Vec<Value> = launches
        .iter()
        .flat_map(|l| {
            let failures = l["pose_failures"].clone();
            l["calibrations"]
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
        fields.remove("process");
    }
    start["launch_order"] = json!(order);
    start["processes"] = json!(processes);
    start["pose_failures"] = json!(pose_failures);
    start["calibrations"] = json!(calibrations);
    start
}

/// What a load of B4 still running is; ended, the run fails: its starts would not be loaded.
fn still_running(load: &mut Child) -> Result<(), Stop> {
    match load.try_wait() {
        Ok(None) => Ok(()),
        Ok(Some(status)) => Err(Stop::Failed(format!(
            "the load of B4 ended before its starts were done ({status}): raise {PREFIX}B4_LOAD_LIMIT_S"
        ))),
        Err(e) => Err(Stop::Failed(format!("the load of B4: {e}"))),
    }
}

impl PrepOrdonnanceur {
    fn part_a(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let mut args = placement_args(p, "A_SLICE_US");
        args.extend(forwarded(
            p,
            &[
                ("modes", "A_MODES"),
                ("threads", "A_THREADS"),
                ("kernel", "A_KERNEL"),
                ("saturation-threads", "A_SATURATION_THREADS"),
            ],
        ));
        args.extend([
            ("mixes", MIXES.to_owned()),
            ("frame-alone-beside-mixes", "yes".to_owned()),
            ("calibrate", "yes".to_owned()),
            seed(p),
        ]);
        probe(context, "a-placement", "placement", &args, &[])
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
        let mut bridles = p.names("A5_BRIDLES");
        let order_seed: u64 = p.whole("ORDER_SEED");
        order::shuffle(&mut bridles, order_seed);
        let mut runs = Vec::new();
        for name in &bridles {
            let prefix = bridle(name);
            let mut args = placement_args(p, "A_SLICE_US");
            args.extend([
                ("modes", String::new()),
                ("threads", String::new()),
                ("mixes", "mix-utility".to_owned()),
                ("frame-alone-beside-mixes", "no".to_owned()),
                ("calibrate", "no".to_owned()),
                ("kernel", kernel.clone()),
                ("saturation-threads", "0".to_owned()),
                ("references", references.clone()),
                seed(p),
            ]);
            // The speed probe, after the mix, in the bridled process.
            if let Ok(options) = &probe_options {
                args.extend(options.iter().cloned());
            }
            let result = probe(context, &format!("a5-{name}"), "placement", &args, prefix)?;
            runs.push(json!({
                "bridle": name,
                "command_prefix": prefix.join(" "),
                "result": result,
            }));
        }
        Ok(json!({
            "kernel": kernel,
            "references": references,
            "speed_probe_not_played": probe_options.err(),
            "order_seed": order_seed,
            "order": "the bridles in the order they ran (drawn from the seed)",
            "runs": runs,
        }))
    }

    /// Aservice: the three service series of the calm remeasure (`ordonnanceur.md` §3.25 point
    /// 1), images computed at `FRAME_RATE`, classed by part A's references.
    fn part_aservice(&self, context: &Context, p: &Params, a: &Value) -> Result<Value, Stop> {
        let Some((kernel, references)) = references_of(a) else {
            return Ok(json!({
                "method_inoperative": "part A found no reference speeds (method not operative): the service series have none to class their slices"
            }));
        };
        // Aservice's own slice, for its frame and service threads alike.
        let mut args = placement_args(p, "A_SERVICE_SLICE_US");
        args.extend([
            ("modes", String::new()),
            ("threads", String::new()),
            ("mixes", String::new()),
            ("frame-alone-beside-mixes", "no".to_owned()),
            ("calibrate", "no".to_owned()),
            ("kernel", kernel),
            ("saturation-threads", "0".to_owned()),
            ("references", references),
            ("service-series", p.text("A_SERVICE_SERIES").to_owned()),
            ("image-period-us", format!("{}", p.image_period_us())),
            ("imaging-share", p.text("A_IMAGING_SHARE").to_owned()),
            seed(p),
        ]);
        probe(context, "a-service", "placement", &args, &[])
    }

    /// Aprobe: the speed probe on the machine as it is, then beside a load on every logical
    /// processor; the ratio of the levels of its threshold measured in its play, by the saturated
    /// method with its loop (never part A's kernel: `ordonnanceur.md` §3.25 point 3).
    fn part_aprobe(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        probe(context, "a-probe", "throttle", &aprobe_args(p), &[])
    }

    /// A5start: in a launch the maintainer bridled, the mix of A5 and the speed probe, classed by
    /// the main result's references (a calibration taken bridled would not tell the cores apart).
    fn part_a5start(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let main = main_result(context, p);
        let main_references = main_references(main.as_ref());
        let mut args = placement_args(p, "A_SLICE_US");
        args.extend([
            ("modes", String::new()),
            ("threads", String::new()),
            ("mixes", "mix-utility".to_owned()),
            ("frame-alone-beside-mixes", "no".to_owned()),
            (
                "saturation-threads",
                p.text("A_SATURATION_THREADS").to_owned(),
            ),
            seed(p),
        ]);
        match &main_references {
            Some((kernel, references)) => args.extend([
                ("calibrate", "no".to_owned()),
                ("kernel", kernel.clone()),
                ("references", references.clone()),
            ]),
            None => args.extend([
                ("calibrate", "yes".to_owned()),
                ("kernel", p.text("A_KERNEL").to_owned()),
            ]),
        }
        let placement = probe(context, "a5start", "placement", &args, &[])?;
        // The speed probe twice, on the machine as it is: against the unbridled reference (a
        // bridle posed after its start), and against its own, taken bridled (the launch already
        // bridled: a limit of the design, never a rate of detection).
        // No load beside it. Against the unbridled reference, the reference and the ratio of the
        // levels from one play, the calm one's Aprobe. Against its own, everything taken in this
        // launch, bridled, as the design would take it at a start already bridled: its reference
        // and the ratio, measured in its play with its loop (blocked when it is not measured).
        // Neither play gives an unbridled reference: this launch is bridled.
        let beside = [
            ("load-threads", "0".to_owned()),
            ("unbridled", "no".to_owned()),
        ];
        let against_the_unbridled =
            match probe_args_with_reference(p, probe_reference(context, p, None)) {
                Ok(mut asked) => {
                    asked.extend(beside.iter().cloned());
                    probe(context, "a5start-probe-unbridled", "throttle", &asked, &[])?
                }
                Err(why) => why,
            };
        let mut own = probe_args(p);
        own.extend(beside);
        let launched_bridled = probe(context, "a5start-probe-own", "throttle", &own, &[])?;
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
            "speed_probe_against_the_unbridled_reference": against_the_unbridled,
            "speed_probe_launched_bridled": launched_bridled,
            "main_result": p.text("E2_MAIN_RESULT"),
            "main_result_found": main.is_some(),
            "main_result_commit": main.as_ref().map(|m| m["commit"].clone()),
            "classed_by": if main_references.is_some() { "the main result's references" } else { "a calibration taken bridled" },
            "placement": placement,
        }))
    }

    fn part_b(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let mut args = forwarded(
            p,
            &[
                ("primitives", "B_PRIMITIVES"),
                ("pairs", "B_PAIRS"),
                ("sleeps-us", "B_SLEEPS_US"),
                ("wakes", "B_WAKES"),
                ("warmup-wakes", "B_WARMUP_WAKES"),
                ("waker-spin-us", "B_WAKER_SPIN_US"),
                ("burst-sizes", "B_BURST_SIZES"),
                ("burst-rounds", "B_BURST_ROUNDS"),
                ("burst-warmup-rounds", "B_BURST_WARMUP_ROUNDS"),
                ("burst-sleep-us", "B_BURST_SLEEP_US"),
            ],
        );
        args.push(seed(p));
        probe(context, "b-wake", "wake", &args, &[])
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
                ("spread-factor", "B4_SPREAD_FACTOR"),
                ("fallback-percentile", "B4_FALLBACK_PERCENTILE"),
                ("frame-rate", "FRAME_RATE"),
                ("spin-fraction-denominator", "SPIN_FRACTION_DENOMINATOR"),
                ("waker-spin-us", "B_WAKER_SPIN_US"),
            ],
        );
        let round_trips = p.wholes("B4_ROUND_TRIPS");
        // The two methods: back to back (0), and each wake after a short sleep
        // (`ordonnanceur.md` §3.25 point 5).
        let methods = [0, p.whole("B4_ASLEEP_US")];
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
                    ("round-trips", trips.to_string()),
                    ("asleep-us", asleep.to_string()),
                ]);
                launches.push(probe(
                    context,
                    &format!("b4-{state}-{start}-{trips}-asleep-{asleep}"),
                    "calibrate",
                    &asked,
                    &[],
                )?);
            }
            let order: Vec<Value> = order
                .iter()
                .map(|(trips, asleep)| json!({ "round_trips": trips, "asleep_us": asleep }))
                .collect();
            Ok(b4_start(&order, launches))
        };
        let starts = p.whole("B4_STARTS");
        let mut calm = Vec::new();
        for start in 0..starts {
            calm.push(one_start("calm", start)?);
        }
        let conditions_before_load = context.machine.conditions();
        // The calm starts are calm only on a machine at rest around them (Q-S9 reads them so).
        let calm_not_at_rest = not_at_rest(
            context.trial,
            bench_runner::whole_setting(LOAD_LIMIT_SETTING, DEFAULT_LOAD_LIMIT_PERCENT, 0)?,
            bench_runner::whole_setting(THERMAL_LIMIT_SETTING, DEFAULT_THERMAL_PRESSURE_LIMIT, 0)?,
            [
                ("before", conditions_before),
                ("after", &conditions_before_load),
            ],
        );
        let threads = p.whole("B4_LOAD_THREADS");
        // The load runs until stopped; its own limit only bounds a load left behind by a
        // command stopped meanwhile.
        let mut load = Command::new(probe_program(&context.root))
            .arg("burn")
            .arg("--output")
            .arg(context.raw.join("b4-load.json"))
            .args(["--threads", &threads.to_string()])
            .args(["--seconds", p.text("B4_LOAD_LIMIT_S")])
            .spawn()
            .map_err(|e| Stop::Failed(format!("{PROBE_PROGRAM} burn: {e}")))?;
        std::thread::sleep(Duration::from_millis(p.whole("B4_LOAD_SETTLE_MS")));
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
            "load": {
                "threads": threads,
                "class": "none asked",
                "settle_ms": p.whole("B4_LOAD_SETTLE_MS"),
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
                ("sizes", "C_SIZES"),
                ("frames", "C_FRAMES"),
                ("warmup-frames", "C_WARMUP_FRAMES"),
                ("stealers", "C_STEALERS"),
                ("producers", "C_PRODUCERS"),
                ("consumers", "C_CONSUMERS"),
                ("items", "C_ITEMS"),
                ("capacity", "C_CAPACITY"),
                ("packet-items", "C_PACKET_ITEMS"),
                ("packet-ops", "C_PACKET_OPS"),
                ("packet-room", "C_PACKET_ROOM"),
            ],
        );
        args.push(seed(p));
        probe(context, "c-queues", "queues", &args, &[])
    }

    /// Part C4 or C5 (`load`): one launch of the probe.
    fn part_stealing(&self, context: &Context, p: &Params, load: &str) -> Result<Value, Stop> {
        let (frames, warmup, size) = match load {
            "C4" => ("C4_FRAMES", "C4_WARMUP_FRAMES", ("blocks", "C4_BLOCKS")),
            _ => ("C5_FRAMES", "C5_WARMUP_FRAMES", ("tasks", "C5_TASKS")),
        };
        let mut args = forwarded(
            p,
            &[
                ("queues", "C45_QUEUES"),
                ("participants", "C45_PARTICIPANTS"),
                ("frames", frames),
                ("warmup-frames", warmup),
                size,
            ],
        );
        // A block of C4 costs the work of one chunk of D1: the first two numbers of its shape.
        let shape = p.wholes("D_SHAPE");
        args.extend([
            ("load", load.to_owned()),
            ("chunk-len", shape.first().copied().unwrap_or(0).to_string()),
            ("fmas", shape.get(1).copied().unwrap_or(0).to_string()),
            seed(p),
        ]);
        probe(
            context,
            &format!("{}-stealing", load.to_lowercase()),
            "stealing",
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
                "D2ND_THREADS",
                "D2ND_CANDIDATES",
                rules::SECOND_PASS_EFFICIENCY_THREADS.to_owned(),
                "d2nd-pools",
            )
        } else {
            (
                "D_THREADS",
                "D_CANDIDATES",
                rules::AT_THREADS.to_string(),
                "d-pools",
            )
        };
        let mut args = forwarded(
            p,
            &[
                ("threads", threads),
                ("candidates", candidates),
                ("loads", "D_LOADS"),
                ("chunks", "D_CHUNKS"),
                ("frames", "D_FRAMES"),
                ("warmup-frames", "D_WARMUP_FRAMES"),
                ("pose-passes", "D_POSE_PASSES"),
                ("settle-ms", "D_SETTLE_MS"),
                ("pause-ms", "D_PAUSE_MS"),
            ],
        );
        // The five numbers of the shape, in their order (checked when read).
        let shape = ["chunk-len", "fmas", "leaf-chunks", "chains", "chain-len"];
        args.extend(
            shape
                .into_iter()
                .zip(p.wholes("D_SHAPE"))
                .map(|(option, value)| (option, value.to_string())),
        );
        args.extend([("ramp-threads", ramp), seed(p)]);
        probe(context, label, "pools", &args, &[])
    }

    fn part_e(&self, context: &Context, p: &Params, costs: bool) -> Result<Value, Stop> {
        let reads = p.wholes("E_READS");
        let args = [
            ("reads", reads.first().copied().unwrap_or(1).to_string()),
            (
                "warmup-reads",
                reads.get(1).copied().unwrap_or(0).to_string(),
            ),
            ("batch-reads", p.text("E_BATCH_READS").to_owned()),
            ("costs", if costs { "yes" } else { "no" }.to_owned()),
        ];
        let label = if costs { "e-topology" } else { "e2-topology" };
        probe(context, label, "topology", &args, &[])
    }

    /// E2: with the low power mode on, what the topology reads, and part A at one thread
    /// count, against this run's calibration and, when the main result is found, against its
    /// reference speeds.
    fn part_e2(&self, context: &Context, p: &Params) -> Result<Value, Stop> {
        let topology = self.part_e(context, p, false)?;
        let main = main_result(context, p);
        let main_references = main_references(main.as_ref());
        let mut args = placement_args(p, "A_SLICE_US");
        args.extend(forwarded(
            p,
            &[
                ("modes", "A_MODES"),
                ("threads", "E2_A_THREADS"),
                ("saturation-threads", "A_SATURATION_THREADS"),
            ],
        ));
        args.extend([
            ("mixes", String::new()),
            ("frame-alone-beside-mixes", "no".to_owned()),
            ("calibrate", "yes".to_owned()),
            seed(p),
        ]);
        // The kernel of the main result, when found, so that the two read the same speeds.
        match &main_references {
            Some((kernel, references)) => {
                args.push(("kernel", kernel.clone()));
                args.push(("references", references.clone()));
            }
            None => args.push(("kernel", p.text("A_KERNEL").to_owned())),
        }
        // The speed probe, the low power mode on, against the unbridled reference: a slowdown
        // that is not a bridle.
        let probe_options = probe_args_with_reference(p, probe_reference(context, p, None));
        if let Ok(options) = &probe_options {
            args.extend(options.iter().cloned());
        }
        let placement = probe(context, "e2-placement", "placement", &args, &[])?;
        let main_values = main
            .as_ref()
            .map(|m| m["result"]["parts"]["E"]["result"]["values"].clone());
        Ok(json!({
            "main_result": p.text("E2_MAIN_RESULT"),
            "main_result_found": main.is_some(),
            "main_result_commit": main.as_ref().map(|m| m["commit"].clone()),
            "main_values": main_values,
            "speed_probe_not_played": probe_options.err(),
            "topology": topology,
            "placement": placement,
        }))
    }
}

/// The energy state as the probe reads it, kept as `energy-<when>.json`.
fn energy(context: &Context, when: &str) -> Result<Value, Stop> {
    probe(context, &format!("energy-{when}"), "energy", &[], &[])
}

impl Bench for PrepOrdonnanceur {
    fn name(&self) -> &'static str {
        "prep-ordonnanceur"
    }

    fn default_output(&self) -> &'static str {
        run_command(self.run_asked()).1
    }

    fn launch(&self) -> &'static str {
        run_command(self.run_asked()).0
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = params::read(trial)?;
        let recorded = build_environment()?;
        let mut written = p.to_json();
        written["build_environment"] = json!(recorded);
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.reference_found(context)?;
        let root = &context.root;
        let folder = root.join(PROBE);
        let mut versions = json!({ "probe": versions_in(&folder)? });
        self.toolchain = json!({
            "rustc": text_in(&folder, "rustc", &["-vV"]).map_err(Stop::Failed)?,
            "cargo": text_in(&folder, "cargo", &["-V"]).map_err(Stop::Failed)?,
        });
        eprintln!("prep-ordonnanceur: building the probe");
        cargo_build(
            &folder,
            &probe_build_args(),
            &context.raw.join("build-probe.log"),
            "the build of the probe",
        )?;
        let described = output_of(
            PROBE_PROGRAM,
            Command::new(probe_program(root)).arg("--describe"),
        )
        .map_err(Stop::Failed)?;
        let compiled: Value =
            serde_json::from_str(&described).map_err(|e| Stop::Failed(e.to_string()))?;
        if !built_as_asked(&compiled) {
            return Err(Stop::Failed(format!(
                "the probe is not built as asked (level {PROBE_CPU}, no debug assertions): \
                 {compiled}"
            )));
        }
        if self.params()?.has_part("F") {
            let witness = root.join(weight::WITNESS);
            versions["weight"] = json!(versions_in(&witness)?);
            text_in(&witness, "cargo", &["fetch", "--locked"]).map_err(Stop::Failed)?;
        }
        self.versions = versions;

        let state = energy(context, "build")?;
        self.low_power_as_wanted(&state, context.trial)?;
        self.bridle_as_wanted(&state, context.trial)?;
        self.energy_at_build = state;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let energy_at_start = energy(context, "start")?;
        // Read again after the pause and the wait of the machine side: the mode may have been
        // switched since the build.
        self.low_power_as_wanted(&energy_at_start, context.trial)?;
        let p = self.params()?;
        let pause = Duration::from_secs(p.whole("PAUSE_BETWEEN_PARTS_S"));
        let mut parts = Map::new();
        // What the parts that read part A read when it gave nothing.
        let no_result = Value::Null;
        for (index, part) in p.names("PARTS").into_iter().enumerate() {
            if index > 0 {
                std::thread::sleep(pause);
            }
            eprintln!("prep-ordonnanceur: part {part}");
            let conditions_before = context.machine.conditions();
            let started = Instant::now();
            // What part A gave, read by Aservice and A5.
            let a = parts.get("A").map_or(&no_result, |v| &v["result"]);
            let result = match part {
                "A" => self.part_a(context, p)?,
                "Aservice" => self.part_aservice(context, p, a)?,
                "Aprobe" => self.part_aprobe(context, p)?,
                "A5" => {
                    let aprobe = parts.get("Aprobe").map(|v| &v["result"]);
                    self.part_a5(context, p, a, aprobe)?
                }
                "A5start" => self.part_a5start(context, p)?,
                "B" => self.part_b(context, p)?,
                "B4" => self.part_b4(context, p, &conditions_before)?,
                "C" => self.part_c(context, p)?,
                "C4" | "C5" => self.part_stealing(context, p, part)?,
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
                    "seconds": started.elapsed().as_secs_f64(),
                    "result": result,
                }),
            );
        }
        let energy_at_end = energy(context, "end")?;
        if energy_at_end["low_power_mode"] != energy_at_start["low_power_mode"] && !context.trial {
            return Err(Stop::Failed(
                "the low power mode changed during the run: its figures mix two states".into(),
            ));
        }
        let parts = Value::Object(parts);
        let verdicts = rules::decide(&parts, p);
        Ok(json!({
            "probe_build": replay_probe_build(),
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "energy": {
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

    #[test]
    fn the_environment_is_refused_or_recorded() {
        let vars = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert!(sort_environment(vars(&[("SDKROOT", "/sdk"), ("PATH", "/bin")])).is_ok());
        assert_eq!(
            sort_environment(vars(&[
                ("RUSTFLAGS", ""),
                ("CARGO_PROFILE_DEV_OPT_LEVEL", "0")
            ])),
            Err(vec![
                "CARGO_PROFILE_DEV_OPT_LEVEL".to_owned(),
                "RUSTFLAGS".to_owned()
            ])
        );
    }

    /// What `xtask/src/provenance.rs` records and this bench neither refuses nor records: the
    /// C tools of a build script and their flags, the jobs shared with another build tool, and
    /// Cargo's own log. Neither the probe nor the witness builds C.
    const LEFT_OUT_OF_XTASK: [&str; 8] = [
        "AR",
        "CC",
        "CFLAGS",
        "CXX",
        "CXXFLAGS",
        "MAKEFLAGS",
        "CARGO_MAKEFLAGS",
        "CARGO_LOG",
    ];

    /// The lists of variables, read against those of `xtask/src/provenance.rs`, as in
    /// `prep-maths`.
    #[test]
    fn the_variable_lists_follow_xtask() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/src/provenance.rs");
        let source = std::fs::read_to_string(&path);
        assert!(source.is_ok(), "{}", path.display());
        let source = source.unwrap_or_default();
        let prefixes = bench_runner::listed_in_source(&source, "RECORDED_VARIABLE_PREFIXES");
        assert_eq!(
            prefixes,
            Some(BUILD_CHANGING_PREFIXES.map(str::to_owned).to_vec())
        );
        let theirs = bench_runner::listed_in_source(&source, "RECORDED_VARIABLES");
        assert!(theirs.as_ref().is_some_and(|l| l.len() > 10), "{theirs:?}");
        let theirs = theirs.unwrap_or_default();
        let ours: Vec<&str> = BUILD_CHANGING_VARIABLES
            .iter()
            .chain(&RECORDED_VARIABLES)
            .copied()
            .collect();
        for name in &ours {
            assert!(theirs.iter().any(|t| t == name), "{name} is not in xtask");
        }
        for name in &theirs {
            assert!(
                ours.contains(&name.as_str()) || LEFT_OUT_OF_XTASK.contains(&name.as_str()),
                "{name}: refuse it, record it, or leave it out with a reason"
            );
        }
    }

    /// The limits of a machine at rest are the machine side's, setting and default.
    #[test]
    fn the_limits_of_rest_follow_bench_runner() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/src/lib.rs");
        let source = std::fs::read_to_string(&path);
        assert!(source.is_ok(), "{}", path.display());
        let source = source.unwrap_or_default();
        let default_of = |name: &str| {
            let from = source.find(&format!("const {name}: u64 ="))?;
            let value = &source[from..];
            let value = &value[value.find('=')? + 1..value.find(';')?];
            value.trim().parse::<u64>().ok()
        };
        assert_eq!(
            default_of("DEFAULT_LOAD_LIMIT_PERCENT"),
            Some(DEFAULT_LOAD_LIMIT_PERCENT)
        );
        assert_eq!(
            default_of("DEFAULT_THERMAL_PRESSURE_LIMIT"),
            Some(DEFAULT_THERMAL_PRESSURE_LIMIT)
        );
        for setting in [LOAD_LIMIT_SETTING, THERMAL_LIMIT_SETTING] {
            assert!(source.contains(&format!("\"{setting}\"")), "{setting}");
        }
    }

    #[test]
    fn the_calm_starts_are_at_rest_only_as_a_run_would_be() {
        let quiet = json!({ "load_percent": 120, "thermal_pressure_level": 0,
            "compilers_running": [], "benches_or_measured_programs_running": [] });
        let at = |trial, before: &Value, after: &Value| {
            not_at_rest(trial, 400, 0, [("before", before), ("after", after)])
        };
        assert!(at(false, &quiet, &quiet).is_empty());
        assert_eq!(at(true, &quiet, &quiet).len(), 1);
        let mut loaded = quiet.clone();
        loaded["load_percent"] = json!(400);
        assert_eq!(
            at(false, &quiet, &loaded),
            ["the load after the calm starts was 400 %, the limit 400 %"]
        );
        // Unread values, a hot machine, a compiler: each one a reason.
        let unread = json!({ "thermal_pressure_level": 1, "compilers_running": ["rustc"] });
        let because = at(false, &unread, &quiet);
        assert_eq!(because.len(), 4);
        assert_eq!(because[0], "the load before the calm starts was not read");
        let unread_level = json!({ "load_percent": 120, "compilers_running": [],
            "benches_or_measured_programs_running": [] });
        assert_eq!(
            at(false, &quiet, &unread_level),
            ["the thermal pressure after the calm starts was not read"]
        );
    }

    /// The release profile pinned by `--config` is the one of the probe's manifest, and of the
    /// root's (T-BUILD-1).
    #[test]
    fn the_pinned_profile_is_the_one_of_the_probe() {
        for manifest in [
            include_str!("../probe/Cargo.toml"),
            include_str!("../weight/Cargo.toml"),
        ] {
            let release = manifest
                .split("[profile.release]")
                .nth(1)
                .and_then(|rest| rest.split("\n[").next())
                .unwrap_or("");
            let written: Vec<(&str, &str)> = release
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim())
                .filter(|l| !l.is_empty())
                .filter_map(|l| l.split_once(" = "))
                .collect();
            assert!(written.len() >= 4, "{written:?}");
            for (key, value) in written {
                if key == "strip" {
                    continue;
                }
                let pinned = PINNED_PROFILE
                    .iter()
                    .find_map(|s| s.strip_prefix(&format!("profile.release.{key}=")));
                assert_eq!(pinned, Some(value), "{key}");
            }
        }
    }

    #[test]
    fn the_way_back_to_the_root_matches_the_folder_of_the_probe() {
        assert_eq!(
            PROBE_TO_ROOT.split('/').count(),
            Path::new(PROBE).components().count()
        );
    }

    #[test]
    fn the_low_power_command_replays_its_part() {
        assert!(LOW_POWER_LAUNCH.ends_with(LAUNCH));
        assert!(LOW_POWER_LAUNCH.starts_with(&format!("{}PARTS=E2 ", params::PREFIX)));
    }

    #[test]
    fn a_bridle_reads_as_its_run_says() {
        let with_run = |run: &str| {
            let table = [(format!("{}RUN", params::PREFIX), run.to_owned())];
            let params = params::read_in(true, &move |name| {
                Ok(table
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone()))
            })
            .ok();
            PrepOrdonnanceur {
                params,
                ..PrepOrdonnanceur::default()
            }
        };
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
            let table = [(format!("{}RUN", params::PREFIX), run.to_owned())];
            params::read_in(true, &move |name| {
                Ok(table
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone()))
            })
            .ok()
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
        let options = |run: &str| {
            let table = [(format!("{}RUN", params::PREFIX), run.to_owned())];
            params::read_in(true, &move |name| {
                Ok(table
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone()))
            })
            .ok()
            .map(|p| aprobe_args(&p))
        };
        let asks = |run: &str| {
            options(run).map(|args| args.iter().any(|(o, _)| *o == "probe-level-starts"))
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
                .any(|(o, v)| *o == "probe-level-start-pause-ms" && v == "10")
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
        let mut outputs: Vec<&str> = runs.iter().map(|(r, _)| run_command(*r).1).collect();
        outputs.sort_unstable();
        outputs.dedup();
        assert_eq!(outputs.len(), runs.len());
        for (run, name) in runs {
            let launch = run_command(run).0;
            assert!(launch.ends_with(LAUNCH), "{name}");
            // A run named by RUN says so; the two of the parts alone keep their command.
            if !matches!(run, Run::Main | Run::LowPower | Run::SecondPass) {
                assert!(
                    launch.starts_with(&format!("{}RUN={name} ", params::PREFIX)),
                    "{name}"
                );
            }
        }
        // The bridle is in the command, typed by the maintainer.
        assert!(
            run_command(Run::BridledUtility)
                .0
                .contains(" taskpolicy -c utility cargo ")
        );
        assert!(
            run_command(Run::BridledBackground)
                .0
                .contains(" taskpolicy -b cargo ")
        );
    }

    #[test]
    fn the_second_pass_writes_its_own_result_and_replays_its_parts() {
        assert!(SECOND_PASS_LAUNCH.ends_with(LAUNCH));
        assert!(SECOND_PASS_LAUNCH.starts_with(&format!(
            "{}PARTS={} ",
            params::PREFIX,
            params::SECOND_PASS.join(",")
        )));
        let bench = |parts: &str| {
            let read = params::read_in(false, &|name| {
                Ok((name == format!("{}PARTS", params::PREFIX)).then(|| parts.to_owned()))
            });
            PrepOrdonnanceur {
                params: read.ok(),
                ..PrepOrdonnanceur::default()
            }
        };
        let second = bench("C4,C5,D2nd");
        assert_eq!(second.default_output(), SECOND_PASS_OUTPUT);
        assert_eq!(second.launch(), SECOND_PASS_LAUNCH);
        // With parts of the first pass, one run, the main result.
        let together = bench("C,C4,C5,D,D2nd");
        assert_eq!(together.default_output(), MAIN_OUTPUT);
        assert_eq!(together.launch(), LAUNCH);
        assert_eq!(bench("E2").default_output(), LOW_POWER_OUTPUT);
        assert_ne!(SECOND_PASS_OUTPUT, MAIN_OUTPUT);
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let compiled = |m2: bool, debug: bool| json!({ "target_features": { "bf16": m2, "i8mm": m2 }, "debug_assertions": debug });
        assert!(built_as_asked(&compiled(true, false)));
        assert!(!built_as_asked(&compiled(false, false)));
        assert!(!built_as_asked(&compiled(true, true)));
        assert!(!built_as_asked(&json!({})));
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
