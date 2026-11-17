//! The command of the preparatory bench `prep-scene-formats`: the forms and readers a large
//! scene file may take, and what a safe save costs, on the reference machine (README.md of the
//! bench, questions Q-SC1 to Q-SC7 of `docs/plan/P1-bancs-preparatoires/scene.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-scene-formats/Cargo.toml --target-dir target/bench/prep-scene-formats -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own:
//!
//! - it reads and checks every setting before anything is built;
//! - it builds the measured program (`work/`) without and with the `simd` option of
//!   toml_parser, each in a build folder of its own, the CPU level and the release profile
//!   given by `--config`; it refuses an environment that would change a build behind that, and
//!   checks that each build is the one asked for (option, level, no debug assertions, and
//!   whether winnow's `simd` feature is on);
//! - it makes a run folder in the scratch folder (outside the repository), writes the scene
//!   files there, runs the parts in turn, the conditions of the machine read after each, and
//!   removes the run folder at the end, whatever the end;
//! - it computes the statistics over the samples, the comparisons with the noise rule, and the
//!   numbers each rule of the demand reads.
//!
//! Settings, besides those of `bench-runner` (a trial has smaller defaults, given second):
//!
//! | Variable | Default (measure / trial) | Meaning |
//! |----------|---------------------------|---------|
//! | `T3DD_PREP_SCENE_FORMATS_PARTS` | all | the parts to run, by name: `read,peak,parallel,floats,write,merge,durable` |
//! | `T3DD_PREP_SCENE_FORMATS_SIZES` | `10000,100000,1000000` / `1000,5000` | object counts of the scene files; the largest is the one of Q-SC2, Q-SC3, Q-SC4 (whole file) and Q-SC7 |
//! | `T3DD_PREP_SCENE_FORMATS_SAMPLES` | 15 / 2 | samples per timed case; at least 10 for a measure |
//! | `T3DD_PREP_SCENE_FORMATS_RUNS` | 3 / 2 | launches of the reading part per build, the builds in turn; at most the samples |
//! | `T3DD_PREP_SCENE_FORMATS_SAMPLE_MS` | 200 / 1 | least duration of a sample, in ms |
//! | `T3DD_PREP_SCENE_FORMATS_WARMUP_MS` | 500 / 1 | warm-up of each case, in ms (at least one pass) |
//! | `T3DD_PREP_SCENE_FORMATS_SEED` | 20261117 | seed of the data and of the order of the samples |
//! | `T3DD_PREP_SCENE_FORMATS_CHUNKS` | `65536,262144,1048576,4194304` / `65536,1048576` | slice sizes of Q-SC2, in bytes |
//! | `T3DD_PREP_SCENE_FORMATS_THREADS` | `1,2,4,6,8` / `1,2` | thread counts of Q-SC2 |
//! | `T3DD_PREP_SCENE_FORMATS_BLOCK_CHUNK` | 1048576 | slice size of the one-thread reading block by block (Q-SC1, Q-SC3), in bytes |
//! | `T3DD_PREP_SCENE_FORMATS_PEAK_RUNS` | 3 / 1 | launches per case of the peak memory measure |
//! | `T3DD_PREP_SCENE_FORMATS_KDL_MEMORY_LIMIT` | 8589934592 | bytes: kdl is not read at a size whose peak, foreseen from the size below, passes this |
//! | `T3DD_PREP_SCENE_FORMATS_FLOAT_TIMING_VALUES` | 1048576 / 10000 | values per pass of the float timing |
//! | `T3DD_PREP_SCENE_FORMATS_FLOAT_EXACT_VALUES` | 10000000 / 100000 | values per type of the exactness check |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_TRIALS` | 1000 / 5 | trials per layout of Q-SC5 |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_BASE_OBJECTS` | 10000 / 1000 | objects of the base file of Q-SC5 |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_ADDED` | 20 | objects each author adds |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_CHANGED` | 50 | objects whose field each author changes |
//! | `T3DD_PREP_SCENE_FORMATS_MERGE_THREADS` | `auto` | threads of Q-SC5 (not timed); `auto`: the parallelism the system reports |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_COUNTS` | `1,16,256` / `1,16` | file counts of Q-SC6 |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_BYTES` | `65536,1048576` | file sizes of Q-SC6, in bytes |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_SAMPLES` | 11 / 2 | samples per configuration of Q-SC6; at least 10 for a measure |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_WARMUP_ROUNDS` | 1 | untimed rounds of Q-SC6 first |
//! | `T3DD_PREP_SCENE_FORMATS_SCRATCH` | `t3dd-prep-scene-formats` in the system's temporary folder | where the files are written; outside the repository |
//! | `T3DD_PREP_SCENE_FORMATS_TIME` | `/usr/bin/time` | the program that reads a process's peak memory (`-l`) |
//! | `T3DD_PREP_SCENE_FORMATS_GIT` | `git` | the git of Q-SC5 |

mod summary;

use bench_runner::{
    Bench, Context, Stop, command_line, output_of, setting_text, text_in, whole_setting,
};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

/// One build of the measured program.
struct Variant {
    name: &'static str,
    features: &'static str,
    simd: bool,
}

const VARIANTS: [Variant; 2] = [
    Variant {
        name: "base",
        features: "",
        simd: false,
    },
    // toml_parser's vectorised path (Q-SC1, rule 7): only its cases are timed in this build.
    Variant {
        name: "simd",
        features: "simd",
        simd: true,
    },
];

/// The folder of the measured program, relative to the root, and the build folders.
const WORK: &str = "bench/prep-scene-formats/work";
const WORK_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-scene-formats-work";
const PROGRAM: &str = "prep-scene-formats-work";
const MEASURED_PROGRAMS: &[&str] = &[PROGRAM];
/// The winnow that toml_parser reads with, as `Cargo.lock` of `work/` pins it: its `simd`
/// feature is what the `simd` option turns on.
const PARSER_WINNOW: &str = "winnow@1.0.5";

/// The reading cases of `work/src/read.rs` (a test reads them there), the toml_parser ones
/// first: those are the only ones the `simd` build times.
pub(crate) const READ_CASES: [&str; 8] = [
    "toml_parser/direct/whole",
    "toml_parser/direct/blocks",
    "toml_parser/value-events/whole",
    "toml_parser/value-events/blocks",
    "toml/tree",
    "serde_json/jsonl",
    "ron/serde",
    "kdl/tree",
];
const KDL_CASE: &str = "kdl/tree";
/// The file forms, by extension, and the form each case reads.
pub(crate) const FORMS: [&str; 4] = ["toml", "jsonl", "ron", "kdl"];

pub(crate) fn form_of(case: &str) -> &'static str {
    match case.split('/').next() {
        Some("serde_json") => "jsonl",
        Some("ron") => "ron",
        Some("kdl") => "kdl",
        _ => "toml",
    }
}

const PARTS: [&str; 7] = [
    "read", "peak", "parallel", "floats", "write", "merge", "durable",
];

/// The release profile of `work/Cargo.toml`, given again by `--config` (a configuration file
/// of Cargo would change it otherwise; `--config` comes before every file).
const PINNED_PROFILE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];
/// The CPU level of every build (the demand: `apple-m2`).
const CPU: &str = "apple-m2";

// The three lists below are those of `bench/prep-maths/src/main.rs`, which come from
// `xtask/src/provenance.rs`: a test (`the_variable_lists_follow_xtask`) reads that file.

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

/// The least number of samples of a measure (the demand: at least ten), and of a trial.
const LEAST_SAMPLES: u64 = 10;
const LEAST_TRIAL_SAMPLES: u64 = 1;

/// The settings of the bench, as read.
struct Params {
    parts: Vec<&'static str>,
    sizes: Vec<u64>,
    samples: u64,
    runs: u64,
    sample_ms: u64,
    warmup_ms: u64,
    seed: u64,
    chunks: Vec<u64>,
    threads: Vec<u64>,
    block_chunk: u64,
    peak_runs: u64,
    kdl_memory_limit: u64,
    float_timing_values: u64,
    float_exact_values: u64,
    merge_trials: u64,
    merge_base_objects: u64,
    merge_added: u64,
    merge_changed: u64,
    merge_threads: u64,
    merge_threads_from: &'static str,
    durable_counts: Vec<u64>,
    durable_bytes: Vec<u64>,
    durable_samples: u64,
    durable_warmup_rounds: u64,
    scratch: PathBuf,
    time: String,
    git: String,
    recorded: Map<String, Value>,
}

impl Params {
    fn largest(&self) -> u64 {
        self.sizes.iter().copied().max().unwrap_or(0)
    }

    fn runs_part(&self, part: &str) -> bool {
        self.parts.contains(&part)
    }

    fn variants(&self) -> impl Iterator<Item = &'static Variant> {
        let simd = self.runs_part("read");
        VARIANTS.iter().filter(move |v| !v.simd || simd)
    }
}

#[derive(Default)]
struct PrepSceneFormats {
    params: Option<Params>,
    versions: Value,
    toolchain: Value,
    builds: Vec<Value>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepSceneFormats::default())
}

fn usage(message: String) -> Stop {
    Stop::Usage(message)
}

/// A list of whole numbers of at least `least`, sorted, without repeats.
fn list_setting(name: &str, default: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    let mut list: Vec<u64> = text
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| usage(format!("{name}: cannot read '{text}'")))?;
    list.sort_unstable();
    list.dedup();
    if list.is_empty() || list.iter().any(|&n| n < least) {
        return Err(usage(format!(
            "{name}: whole numbers of at least {least}, not '{text}'"
        )));
    }
    Ok(list)
}

/// A whole-number setting whose default depends on the mode.
fn mode_setting(
    name: &str,
    trial: bool,
    measure: u64,
    in_trial: u64,
    least: u64,
) -> Result<u64, Stop> {
    whole_setting(name, if trial { in_trial } else { measure }, least)
}

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let pick =
        |measure: &'static str, in_trial: &'static str| if trial { in_trial } else { measure };
    let parts_text = setting_text("T3DD_PREP_SCENE_FORMATS_PARTS")?;
    let parts: Vec<&'static str> = match &parts_text {
        None => PARTS.to_vec(),
        Some(text) => {
            let mut chosen = Vec::new();
            for name in text.split(',').map(str::trim) {
                let part = PARTS.iter().find(|p| **p == name).ok_or_else(|| {
                    usage(format!(
                        "T3DD_PREP_SCENE_FORMATS_PARTS: unknown part '{name}'; known: {}",
                        PARTS.join(", ")
                    ))
                })?;
                if !chosen.contains(part) {
                    chosen.push(*part);
                }
            }
            // Always in the order of PARTS: the peak part sets what the reading skips.
            PARTS
                .iter()
                .copied()
                .filter(|p| chosen.contains(p))
                .collect()
        }
    };
    let least_samples = if trial {
        LEAST_TRIAL_SAMPLES
    } else {
        LEAST_SAMPLES
    };
    let samples = mode_setting(
        "T3DD_PREP_SCENE_FORMATS_SAMPLES",
        trial,
        15,
        2,
        least_samples,
    )?;
    let runs = mode_setting("T3DD_PREP_SCENE_FORMATS_RUNS", trial, 3, 2, 1)?;
    if runs > samples {
        return Err(usage(format!(
            "T3DD_PREP_SCENE_FORMATS_RUNS ({runs}) must not exceed T3DD_PREP_SCENE_FORMATS_SAMPLES ({samples})"
        )));
    }
    let merge_base_objects = mode_setting(
        "T3DD_PREP_SCENE_FORMATS_MERGE_BASE_OBJECTS",
        trial,
        10_000,
        1000,
        1,
    )?;
    let merge_changed = whole_setting("T3DD_PREP_SCENE_FORMATS_MERGE_CHANGED", 50, 1)?;
    if 2 * merge_changed >= merge_base_objects {
        return Err(usage(
            "T3DD_PREP_SCENE_FORMATS_MERGE_BASE_OBJECTS must exceed twice T3DD_PREP_SCENE_FORMATS_MERGE_CHANGED".into(),
        ));
    }
    let (merge_threads, merge_threads_from) =
        match setting_text("T3DD_PREP_SCENE_FORMATS_MERGE_THREADS")?.as_deref() {
            None | Some("auto") => (
                std::thread::available_parallelism().map_or(1, |n| n.get() as u64),
                "auto: std::thread::available_parallelism",
            ),
            Some(_) => (
                whole_setting("T3DD_PREP_SCENE_FORMATS_MERGE_THREADS", 1, 1)?,
                "set",
            ),
        };
    let scratch = match setting_text("T3DD_PREP_SCENE_FORMATS_SCRATCH")? {
        Some(path) => PathBuf::from(path),
        None => std::env::temp_dir().join("t3dd-prep-scene-formats"),
    };
    let absolute = if scratch.is_absolute() {
        scratch.clone()
    } else {
        std::env::current_dir()
            .map_err(|e| Stop::Failed(e.to_string()))?
            .join(&scratch)
    };
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let canonical_scratch = nearest_existing(&absolute);
    if canonical_scratch.starts_with(&canonical_root) {
        return Err(usage(format!(
            "T3DD_PREP_SCENE_FORMATS_SCRATCH must be outside the repository, not {}",
            absolute.display()
        )));
    }
    Ok(Params {
        parts,
        sizes: list_setting(
            "T3DD_PREP_SCENE_FORMATS_SIZES",
            pick("10000,100000,1000000", "1000,5000"),
            // At least two objects: the parallel reading needs a block after the first.
            2,
        )?,
        samples,
        runs,
        sample_ms: mode_setting("T3DD_PREP_SCENE_FORMATS_SAMPLE_MS", trial, 200, 1, 1)?,
        warmup_ms: mode_setting("T3DD_PREP_SCENE_FORMATS_WARMUP_MS", trial, 500, 1, 1)?,
        seed: whole_setting("T3DD_PREP_SCENE_FORMATS_SEED", 20_261_117, 0)?,
        chunks: list_setting(
            "T3DD_PREP_SCENE_FORMATS_CHUNKS",
            pick("65536,262144,1048576,4194304", "65536,1048576"),
            1,
        )?,
        threads: list_setting(
            "T3DD_PREP_SCENE_FORMATS_THREADS",
            pick("1,2,4,6,8", "1,2"),
            1,
        )?,
        block_chunk: whole_setting("T3DD_PREP_SCENE_FORMATS_BLOCK_CHUNK", 1_048_576, 1)?,
        peak_runs: mode_setting("T3DD_PREP_SCENE_FORMATS_PEAK_RUNS", trial, 3, 1, 1)?,
        kdl_memory_limit: whole_setting("T3DD_PREP_SCENE_FORMATS_KDL_MEMORY_LIMIT", 8 << 30, 1)?,
        float_timing_values: mode_setting(
            "T3DD_PREP_SCENE_FORMATS_FLOAT_TIMING_VALUES",
            trial,
            1 << 20,
            10_000,
            1,
        )?,
        float_exact_values: mode_setting(
            "T3DD_PREP_SCENE_FORMATS_FLOAT_EXACT_VALUES",
            trial,
            10_000_000,
            100_000,
            1,
        )?,
        merge_trials: mode_setting("T3DD_PREP_SCENE_FORMATS_MERGE_TRIALS", trial, 1000, 5, 1)?,
        merge_base_objects,
        merge_added: whole_setting("T3DD_PREP_SCENE_FORMATS_MERGE_ADDED", 20, 1)?,
        merge_changed,
        merge_threads,
        merge_threads_from,
        durable_counts: list_setting(
            "T3DD_PREP_SCENE_FORMATS_DURABLE_COUNTS",
            pick("1,16,256", "1,16"),
            1,
        )?,
        durable_bytes: list_setting("T3DD_PREP_SCENE_FORMATS_DURABLE_BYTES", "65536,1048576", 1)?,
        durable_samples: mode_setting(
            "T3DD_PREP_SCENE_FORMATS_DURABLE_SAMPLES",
            trial,
            11,
            2,
            least_samples,
        )?,
        durable_warmup_rounds: whole_setting(
            "T3DD_PREP_SCENE_FORMATS_DURABLE_WARMUP_ROUNDS",
            1,
            0,
        )?,
        scratch: absolute,
        time: setting_text("T3DD_PREP_SCENE_FORMATS_TIME")?
            .unwrap_or_else(|| "/usr/bin/time".into()),
        git: setting_text("T3DD_PREP_SCENE_FORMATS_GIT")?.unwrap_or_else(|| "git".into()),
        recorded: build_environment()?,
    })
}

/// The canonical form of the deepest existing folder of `path`, with the rest appended: a
/// folder not made yet is compared with the repository as it will be.
fn nearest_existing(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut rest = Vec::new();
    while !existing.exists() {
        match (
            existing.file_name().map(ToOwned::to_owned),
            existing.parent(),
        ) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                existing = parent.to_path_buf();
            }
            _ => break,
        }
    }
    let mut out = existing.canonicalize().unwrap_or(existing);
    out.extend(rest.iter().rev());
    out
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
        usage(format!(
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

/// The arguments of the build of `variant`, run in the folder of the measured program.
fn build_args(variant: &Variant) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{WORK_TO_ROOT}/{BUILD_FOLDER}/{}", variant.name),
        "--config".to_owned(),
        format!("target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={CPU}\"]"),
    ];
    for setting in PINNED_PROFILE {
        args.extend(["--config".to_owned(), setting.to_owned()]);
    }
    if !variant.features.is_empty() {
        args.extend(["--features".to_owned(), variant.features.to_owned()]);
    }
    args
}

/// The build of `variant`, as a line that runs again from the root of the repository.
fn replay_build(variant: &Variant) -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(build_args(variant));
    format!("(cd {WORK} && {})", command_line(&words))
}

fn program(root: &Path, variant: &Variant) -> PathBuf {
    root.join(BUILD_FOLDER)
        .join(variant.name)
        .join("release")
        .join(PROGRAM)
}

/// Whether the build of `variant` is the one asked for, from what it says it was compiled for.
fn built_as_asked(variant: &Variant, compiled: &Value) -> bool {
    let features = &compiled["target_features"];
    compiled["simd"] == json!(variant.simd)
        && compiled["debug_assertions"] == json!(false)
        && features["bf16"] == json!(true)
        && features["i8mm"] == json!(true)
}

/// Whether `cargo tree` shows winnow's `simd` feature on.
fn winnow_simd_on(tree: &str) -> bool {
    tree.lines()
        .any(|l| l.contains("feature \"simd\"") && l.contains("winnow"))
}

/// The order of the builds in run `run`: A, B, then B, A…
fn variant_order(count: usize, run: usize) -> impl Iterator<Item = usize> {
    (0..count).map(move |k| (k + run) % count)
}

/// The samples of a run of `total` split over `runs`: the first runs take one more when it
/// does not divide.
fn samples_of_run(total: u64, runs: u64, run: u64) -> u64 {
    total / runs + u64::from(run < total % runs)
}

/// The run folder in the scratch folder, removed when dropped, whatever the end of the run.
struct RunFolder(PathBuf);

impl Drop for RunFolder {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!(
                "prep-scene-formats: could not remove {}: {e}",
                bench_runner::hide_personal(&self.0.display().to_string())
            );
        }
    }
}

/// The run folders an interrupted run left: this bench holds the machine's lock, no other run
/// of it is going on.
fn remove_left_runs(scratch: &Path) -> Result<Vec<String>, Stop> {
    let mut removed = Vec::new();
    let Ok(entries) = std::fs::read_dir(scratch) else {
        return Ok(removed);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("run-") {
            std::fs::remove_dir_all(entry.path())
                .map_err(|e| Stop::Failed(format!("{}: {e}", entry.path().display())))?;
            removed.push(name);
        }
    }
    Ok(removed)
}

/// The peak memory a run of `time -l` reports: (`peak memory footprint`, `maximum resident set
/// size`), in bytes.
fn peak_of(report: &str) -> Option<(u64, u64)> {
    let find = |label: &str| {
        report.lines().find_map(|l| {
            l.trim()
                .strip_suffix(label)
                .and_then(|n| n.trim().parse::<u64>().ok())
        })
    };
    Some((
        find("peak memory footprint")?,
        find("maximum resident set size")?,
    ))
}

impl PrepSceneFormats {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }
}

/// What a part needs to run the measured program.
struct Runner<'a> {
    context: &'a Context,
    run_folder: PathBuf,
    protocol: Vec<String>,
}

impl Runner<'_> {
    /// Runs `part` of the build `variant` with `args`; its output in the raw folder under
    /// `name`; returns its result, after checking it comes from the build asked for.
    fn part(
        &self,
        variant: &Variant,
        part: &str,
        args: &[String],
        name: &str,
    ) -> Result<Value, Stop> {
        let output = self.context.raw.join(format!("{name}.json"));
        let status = Command::new(program(&self.context.root, variant))
            .arg(part)
            .args(args)
            .arg("--output")
            .arg(&output)
            .status()
            .map_err(|e| Stop::Failed(format!("{PROGRAM}: {e}")))?;
        if !status.success() {
            return Err(Stop::Failed(format!(
                "the part {part} of {} failed ({status})",
                variant.name
            )));
        }
        let text = std::fs::read_to_string(&output)
            .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
        let mut value: Value =
            serde_json::from_str(&text).map_err(|e| Stop::Failed(e.to_string()))?;
        if !built_as_asked(variant, &value["compiled"]) {
            return Err(Stop::Failed(format!(
                "the part {part} ran a build other than {}",
                variant.name
            )));
        }
        Ok(value["result"].take())
    }

    fn data(&self) -> PathBuf {
        self.run_folder.join("data")
    }
}

fn words<T: ToString>(list: &[T]) -> String {
    list.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

impl Bench for PrepSceneFormats {
    fn name(&self) -> &'static str {
        "prep-scene-formats"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-scene-formats.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-scene-formats/Cargo.toml --target-dir target/bench/prep-scene-formats --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        let written = json!({
            "parts": p.parts,
            "sizes": p.sizes,
            "samples": p.samples,
            "runs": p.runs,
            "sample_ms": p.sample_ms,
            "warmup_ms": p.warmup_ms,
            "seed": p.seed,
            "chunks": p.chunks,
            "threads": p.threads,
            "block_chunk": p.block_chunk,
            "peak_runs": p.peak_runs,
            "kdl_memory_limit": p.kdl_memory_limit,
            "float_timing_values": p.float_timing_values,
            "float_exact_values": p.float_exact_values,
            "merge_trials": p.merge_trials,
            "merge_base_objects": p.merge_base_objects,
            "merge_added": p.merge_added,
            "merge_changed": p.merge_changed,
            "merge_threads": p.merge_threads,
            "merge_threads_from": p.merge_threads_from,
            "durable_counts": p.durable_counts,
            "durable_bytes": p.durable_bytes,
            "durable_samples": p.durable_samples,
            "durable_warmup_rounds": p.durable_warmup_rounds,
            "scratch": p.scratch.display().to_string(),
            "time": p.time,
            "git": p.git,
            "cpu": CPU,
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let work = context.root.join(WORK);
        let metadata = text_in(
            &work,
            "cargo",
            &["metadata", "--format-version", "1", "--locked"],
        )
        .map_err(Stop::Failed)?;
        let metadata: Value =
            serde_json::from_str(&metadata).map_err(|e| Stop::Failed(e.to_string()))?;
        let wanted = [
            "toml_parser",
            "toml",
            "serde_json",
            "ron",
            "kdl",
            "zmij",
            "ryu",
            "memchr",
            "rustix",
            "winnow",
            "serde",
            "libc",
        ];
        let mut versions: Vec<Value> = metadata["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["name"].as_str().is_some_and(|n| wanted.contains(&n)))
            .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
            .collect();
        versions.sort_by_key(|v| v.to_string());
        self.versions = json!(versions);
        self.toolchain = json!({
            "rustc": text_in(&work, "rustc", &["-vV"]).map_err(Stop::Failed)?,
            "cargo": text_in(&work, "cargo", &["-V"]).map_err(Stop::Failed)?,
        });
        let variants: Vec<&Variant> = self.params()?.variants().collect();
        for variant in variants {
            eprintln!("prep-scene-formats: building {}", variant.name);
            let output = Command::new("cargo")
                .args(build_args(variant))
                .current_dir(&work)
                .output()
                .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
            let log = context.raw.join(format!("build-{}.log", variant.name));
            let mut text = output.stdout;
            text.extend(output.stderr);
            std::fs::write(&log, &text)
                .map_err(|e| Stop::Failed(format!("{}: {e}", log.display())))?;
            if !output.status.success() {
                return Err(Stop::Failed(format!(
                    "the build of {} failed; its log: {}",
                    variant.name,
                    log.display()
                )));
            }
            let described = output_of(
                PROGRAM,
                Command::new(program(&context.root, variant)).arg("describe"),
            )
            .map_err(Stop::Failed)?;
            let compiled: Value =
                serde_json::from_str(&described).map_err(|e| Stop::Failed(e.to_string()))?;
            if !built_as_asked(variant, &compiled) {
                return Err(Stop::Failed(format!(
                    "the build of {} is not the one asked for (simd {}, level {CPU}, no debug \
                     assertions): it was compiled for {compiled}",
                    variant.name, variant.simd
                )));
            }
            let mut tree_args = vec!["tree", "--locked", "-e", "features", "-i", PARSER_WINNOW];
            if !variant.features.is_empty() {
                tree_args.extend(["--features", variant.features]);
            }
            let tree = text_in(&work, "cargo", &tree_args).map_err(Stop::Failed)?;
            if winnow_simd_on(&tree) != variant.simd {
                return Err(Stop::Failed(format!(
                    "the build of {}: winnow's simd feature is {} ({PARSER_WINNOW}); cargo tree \
                     says:\n{tree}",
                    variant.name,
                    if variant.simd { "off" } else { "on" }
                )));
            }
            self.builds.push(json!({
                "name": variant.name,
                "features": variant.features,
                "cpu": CPU,
                "build": replay_build(variant),
                "compiled": compiled,
                "parser_winnow_simd": winnow_simd_on(&tree),
            }));
        }
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        std::fs::create_dir_all(&p.scratch)
            .map_err(|e| Stop::Failed(format!("{}: {e}", p.scratch.display())))?;
        let left = remove_left_runs(&p.scratch)?;
        let run_folder = p.scratch.join(format!("run-{}", std::process::id()));
        std::fs::create_dir(&run_folder)
            .map_err(|e| Stop::Failed(format!("{}: {e}", run_folder.display())))?;
        let guard = RunFolder(run_folder.clone());
        let runner = Runner {
            context,
            run_folder,
            protocol: vec![
                "--sample-ms".into(),
                p.sample_ms.to_string(),
                "--warmup-ms".into(),
                p.warmup_ms.to_string(),
            ],
        };
        let filesystem = filesystem_of(&p.scratch);
        let base = &VARIANTS[0];
        let mut log = Vec::new();
        let mut clock = Instant::now();
        let mut out = Map::new();

        let needs_files = ["read", "peak", "parallel"]
            .iter()
            .any(|part| p.runs_part(part));
        let generated = if needs_files {
            let value = runner.part(
                base,
                "generate",
                &[
                    "--dir".into(),
                    runner.data().display().to_string(),
                    "--sizes".into(),
                    words(&p.sizes),
                    "--seed".into(),
                    p.seed.to_string(),
                ],
                "generate",
            )?;
            done(&mut log, &mut clock, context, json!({ "part": "generate" }));
            value
        } else {
            Value::Null
        };

        // The peak memory of kdl at each size, smallest first: a size whose peak, foreseen from
        // the size below, passes the limit is not read by kdl (the demand).
        let mut kdl_skipped: Vec<u64> = Vec::new();
        let mut kdl_peaks = Vec::new();
        if p.runs_part("read") || p.runs_part("peak") {
            let mut last: Option<(u64, u64)> = None;
            for &n in &p.sizes {
                if let Some((size, peak)) = last {
                    let foreseen = peak.saturating_mul(n) / size.max(1);
                    if foreseen > p.kdl_memory_limit {
                        kdl_skipped.push(n);
                        kdl_peaks.push(json!({ "objects": n, "skipped": true, "foreseen_peak_footprint": foreseen }));
                        continue;
                    }
                }
                let measured = peak_runs(&runner, p, n, KDL_CASE)?;
                if let Some(footprint) = measured["footprint"]["median"].as_f64() {
                    last = Some((n, footprint as u64));
                }
                kdl_peaks.push(json!({ "objects": n, "measured": measured }));
            }
            done(&mut log, &mut clock, context, json!({ "part": "kdl-peak" }));
        }

        if p.runs_part("peak") {
            let n = p.largest();
            let mut cases = Vec::new();
            for case in READ_CASES.iter().filter(|c| **c != KDL_CASE) {
                cases.push(json!({ "case": case, "objects": n, "measured": peak_runs(&runner, p, n, case)? }));
            }
            let mut baselines = Vec::new();
            for form in FORMS {
                let case = format!("baseline/{form}");
                baselines.push(json!({ "form": form, "objects": n, "measured": peak_runs(&runner, p, n, &case)? }));
            }
            out.insert(
                "q_sc3_raw".into(),
                json!({ "cases": cases, "kdl": kdl_peaks, "baselines": baselines }),
            );
            done(&mut log, &mut clock, context, json!({ "part": "peak" }));
        }

        if p.runs_part("read") {
            let variants: Vec<&Variant> = p.variants().collect();
            let skip: Vec<String> = kdl_skipped
                .iter()
                .map(|n| format!("{KDL_CASE}@{n}"))
                .collect();
            let mut runs = Vec::new();
            for run in 0..p.runs {
                let samples = samples_of_run(p.samples, p.runs, run);
                for k in variant_order(variants.len(), run as usize) {
                    let variant = variants[k];
                    let cases: Vec<&str> = READ_CASES
                        .iter()
                        .copied()
                        .filter(|c| !variant.simd || c.starts_with("toml_parser/"))
                        .collect();
                    let mut args = vec![
                        "--dir".into(),
                        runner.data().display().to_string(),
                        "--sizes".into(),
                        words(&p.sizes),
                        "--cases".into(),
                        cases.join(","),
                        "--skip".into(),
                        if skip.is_empty() {
                            "-".into()
                        } else {
                            skip.join(",")
                        },
                        "--chunk".into(),
                        p.block_chunk.to_string(),
                        "--samples".into(),
                        samples.to_string(),
                        "--order-seed".into(),
                        p.seed.wrapping_add(run).to_string(),
                    ];
                    args.extend(runner.protocol.iter().cloned());
                    let result = runner.part(
                        variant,
                        "read",
                        &args,
                        &format!("read-{}-run{run}", variant.name),
                    )?;
                    runs.push(json!({ "build": variant.name, "run": run, "samples": samples, "result": result }));
                    done(
                        &mut log,
                        &mut clock,
                        context,
                        json!({ "part": "read", "build": variant.name, "run": run }),
                    );
                }
            }
            out.insert(
                "q_sc1_raw".into(),
                json!({ "runs": runs, "kdl_skipped_at": kdl_skipped }),
            );
        }

        if p.runs_part("parallel") {
            let mut args = vec![
                "--dir".into(),
                runner.data().display().to_string(),
                "--objects".into(),
                p.largest().to_string(),
                "--chunks".into(),
                words(&p.chunks),
                "--threads".into(),
                words(&p.threads),
                "--samples".into(),
                p.samples.to_string(),
                "--order-seed".into(),
                p.seed.to_string(),
            ];
            args.extend(runner.protocol.iter().cloned());
            out.insert(
                "q_sc2_raw".into(),
                runner.part(base, "parallel", &args, "parallel")?,
            );
            done(&mut log, &mut clock, context, json!({ "part": "parallel" }));
        }

        if p.runs_part("floats") {
            let mut args = vec![
                "--timing-values".into(),
                p.float_timing_values.to_string(),
                "--exact-values".into(),
                p.float_exact_values.to_string(),
                "--seed".into(),
                p.seed.to_string(),
                "--samples".into(),
                p.samples.to_string(),
                "--order-seed".into(),
                p.seed.to_string(),
            ];
            args.extend(runner.protocol.iter().cloned());
            out.insert(
                "q_sc4_floats_raw".into(),
                runner.part(base, "floats", &args, "floats")?,
            );
            done(&mut log, &mut clock, context, json!({ "part": "floats" }));
        }

        if p.runs_part("write") {
            let mut args = vec![
                "--objects".into(),
                p.largest().to_string(),
                "--seed".into(),
                p.seed.to_string(),
                "--samples".into(),
                p.samples.to_string(),
                "--order-seed".into(),
                p.seed.to_string(),
            ];
            args.extend(runner.protocol.iter().cloned());
            out.insert(
                "q_sc4_write_raw".into(),
                runner.part(base, "write", &args, "write")?,
            );
            done(&mut log, &mut clock, context, json!({ "part": "write" }));
        }

        if p.runs_part("merge") {
            let args = vec![
                "--trials".into(),
                p.merge_trials.to_string(),
                "--base-objects".into(),
                p.merge_base_objects.to_string(),
                "--added".into(),
                p.merge_added.to_string(),
                "--changed".into(),
                p.merge_changed.to_string(),
                "--seed".into(),
                p.seed.to_string(),
                "--scratch".into(),
                runner.run_folder.join("merge").display().to_string(),
                "--git".into(),
                p.git.clone(),
                "--threads".into(),
                p.merge_threads.to_string(),
            ];
            out.insert("q_sc5".into(), runner.part(base, "merge", &args, "merge")?);
            done(&mut log, &mut clock, context, json!({ "part": "merge" }));
        }

        if p.runs_part("durable") {
            let args = vec![
                "--dir".into(),
                runner.run_folder.join("durable").display().to_string(),
                "--counts".into(),
                words(&p.durable_counts),
                "--sizes".into(),
                words(&p.durable_bytes),
                "--warmup-rounds".into(),
                p.durable_warmup_rounds.to_string(),
                "--samples".into(),
                p.durable_samples.to_string(),
                "--order-seed".into(),
                p.seed.to_string(),
            ];
            out.insert(
                "q_sc6_raw".into(),
                runner.part(base, "durable", &args, "durable")?,
            );
            done(&mut log, &mut clock, context, json!({ "part": "durable" }));
        }
        drop(guard);
        // The scratch folder itself, when nothing else is left in it.
        let _ = std::fs::remove_dir(&p.scratch);

        let summary = summary::summarise(&out, &generated, p.largest());
        Ok(json!({
            "builds": self.builds,
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "scratch": {
                "folder": p.scratch.display().to_string(),
                "filesystem": filesystem,
                "left_by_an_interrupted_run_and_removed": left,
                "removed_at_the_end": true,
            },
            "noise_rule": summary::NOISE_RULE,
            "dataset": generated,
            "parts": log,
            "results": summary,
        }))
    }
}

/// The volume of `folder`: its line of `df -P`, and the line of `mount` for its device.
fn filesystem_of(folder: &Path) -> Value {
    let df = text_in(folder, "df", &["-P", "."]).unwrap_or_else(|e| e);
    let device = df
        .lines()
        .nth(1)
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or("")
        .to_owned();
    let mount = text_in(folder, "mount", &[]).ok().and_then(|all| {
        all.lines()
            .find(|l| !device.is_empty() && l.starts_with(&format!("{device} on ")))
            .map(str::to_owned)
    });
    json!({ "df": df, "mount": mount })
}

/// Records the end of a part: its duration and the conditions of the machine after it.
fn done(log: &mut Vec<Value>, clock: &mut Instant, context: &Context, mut entry: Value) {
    entry["seconds"] = json!(clock.elapsed().as_secs_f64());
    entry["conditions_after"] = context.machine.conditions();
    log.push(entry);
    *clock = Instant::now();
}

/// The peak memory of `case` at `n` objects, over `peak_runs` launches under `time -l`.
fn peak_runs(runner: &Runner, p: &Params, n: u64, case: &str) -> Result<Value, Stop> {
    let mut footprints = Vec::new();
    let mut resident = Vec::new();
    let mut checksum = Value::Null;
    for _ in 0..p.peak_runs {
        let output = Command::new(&p.time)
            .arg("-l")
            .arg(program(&runner.context.root, &VARIANTS[0]))
            .args(["peak", "--dir"])
            .arg(runner.data())
            .args([
                "--objects",
                &n.to_string(),
                "--case",
                case,
                "--chunk",
                &p.block_chunk.to_string(),
            ])
            .output()
            .map_err(|e| Stop::Failed(format!("{}: {e}", p.time)))?;
        let report = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            return Err(Stop::Failed(format!(
                "the peak of {case} at {n} failed: {report}"
            )));
        }
        let (footprint, rss) = peak_of(&report)
            .ok_or_else(|| Stop::Failed(format!("{}: no peak in its report: {report}", p.time)))?;
        footprints.push(footprint as f64);
        resident.push(rss as f64);
        checksum =
            serde_json::from_slice(&output.stdout).map_err(|e| Stop::Failed(e.to_string()))?;
    }
    Ok(json!({
        "footprint": summary::stats(&footprints),
        "max_resident": summary::stats(&resident),
        "footprint_samples": footprints,
        "reading": checksum,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_read_cases_are_those_of_the_measured_program() {
        let source = include_str!("../work/src/read.rs");
        let table = source
            .split("pub const CASES")
            .nth(1)
            .and_then(|rest| rest.split("];").next())
            .unwrap_or("");
        // Each case's id and form, in the order of the table, without the spaces rustfmt puts.
        let flat: String = table.split_whitespace().collect();
        let found: Vec<(&str, &str)> = flat
            .split("id:\"")
            .skip(1)
            .filter_map(|c| {
                let (id, rest) = c.split_once('"')?;
                let form = rest.split("form:\"").nth(1)?.split('"').next()?;
                Some((id, form))
            })
            .collect();
        let ours: Vec<(&str, &str)> = READ_CASES.iter().map(|c| (*c, form_of(c))).collect();
        assert_eq!(found, ours);
    }

    #[test]
    fn the_parser_winnow_is_the_locked_one() {
        let lock = include_str!("../work/Cargo.lock");
        let version = PARSER_WINNOW.trim_start_matches("winnow@");
        assert!(lock.contains(&format!("name = \"winnow\"\nversion = \"{version}\"")));
    }

    #[test]
    fn the_pinned_profile_is_the_one_of_the_work() {
        let manifest = include_str!("../work/Cargo.toml");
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

    #[test]
    fn the_variable_lists_are_those_of_prep_maths() {
        let source = include_str!("../../prep-maths/src/main.rs");
        for (name, ours) in [
            (
                "BUILD_CHANGING_VARIABLES",
                BUILD_CHANGING_VARIABLES.to_vec(),
            ),
            ("BUILD_CHANGING_PREFIXES", BUILD_CHANGING_PREFIXES.to_vec()),
            ("RECORDED_VARIABLES", RECORDED_VARIABLES.to_vec()),
        ] {
            let theirs = bench_runner::listed_in_source(source, name);
            assert_eq!(
                theirs,
                Some(ours.iter().map(|s| (*s).to_owned()).collect()),
                "{name}"
            );
        }
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let compiled = |simd: bool, m2: bool, debug: bool| json!({ "simd": simd, "debug_assertions": debug, "target_features": { "bf16": m2, "i8mm": m2 } });
        assert!(built_as_asked(&VARIANTS[0], &compiled(false, true, false)));
        assert!(built_as_asked(&VARIANTS[1], &compiled(true, true, false)));
        assert!(!built_as_asked(&VARIANTS[0], &compiled(true, true, false)));
        assert!(!built_as_asked(&VARIANTS[1], &compiled(true, false, false)));
        assert!(!built_as_asked(&VARIANTS[0], &compiled(false, true, true)));
        assert!(!built_as_asked(&VARIANTS[0], &json!({})));
    }

    #[test]
    fn winnow_simd_is_read_from_cargo_tree() {
        let on = "winnow v1.0.5\n└── winnow feature \"simd\"\n    └── toml_parser feature \"simd\"";
        let off = "winnow v1.0.5\n└── winnow feature \"std\"";
        assert!(winnow_simd_on(on));
        assert!(!winnow_simd_on(off));
    }

    #[test]
    fn the_peak_is_read_from_the_report_of_time() {
        let report = "        0.55 real         0.40 user         0.10 sys\n\
                       603668480  maximum resident set size\n\
                               0  average shared memory size\n\
                       602948424  peak memory footprint\n";
        assert_eq!(peak_of(report), Some((602_948_424, 603_668_480)));
        assert_eq!(peak_of("nothing"), None);
    }

    #[test]
    fn the_environment_is_refused_or_recorded() {
        let vars = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert!(
            sort_environment(vars(&[("SDKROOT", "/sdk"), ("PATH", "/bin")]))
                .is_ok_and(|m| m.len() == 1)
        );
        assert_eq!(
            sort_environment(vars(&[
                ("RUSTFLAGS", ""),
                ("CARGO_PROFILE_RELEASE_LTO", "off")
            ])),
            Err(vec![
                "CARGO_PROFILE_RELEASE_LTO".to_owned(),
                "RUSTFLAGS".to_owned()
            ])
        );
    }

    #[test]
    fn the_builds_take_turns_and_share_the_samples() {
        assert_eq!(variant_order(2, 0).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(variant_order(2, 1).collect::<Vec<_>>(), vec![1, 0]);
        assert_eq!((0..3).map(|r| samples_of_run(15, 3, r)).sum::<u64>(), 15);
        assert_eq!(
            (0..2).map(|r| samples_of_run(15, 2, r)).collect::<Vec<_>>(),
            vec![8, 7]
        );
    }

    #[test]
    fn a_level_is_given_by_config_and_replays() {
        let line = replay_build(&VARIANTS[1]);
        assert!(line.contains(
            "--config 'target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
        assert!(line.starts_with("(cd bench/prep-scene-formats/work && cargo build"));
        assert!(line.ends_with("--features simd)"));
        assert_eq!(
            WORK_TO_ROOT.split('/').count(),
            Path::new(WORK).components().count()
        );
    }

    #[test]
    fn a_folder_not_made_yet_is_placed() {
        let here = std::env::temp_dir().canonicalize().unwrap_or_default();
        let deep = nearest_existing(&std::env::temp_dir().join("not-made/yet"));
        assert_eq!(deep, here.join("not-made/yet"));
    }
}
