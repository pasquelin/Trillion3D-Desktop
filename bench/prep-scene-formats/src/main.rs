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
//! - it makes a run folder in its own folder under the scratch folder (outside the repository),
//!   writes the scene files there, runs the parts in turn, the conditions of the machine read
//!   after each and every result written to the raw folder as it comes, and removes the run
//!   folder at the end, whatever the end;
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
//! | `T3DD_PREP_SCENE_FORMATS_KDL_MEMORY_LIMIT` | 8589934592 | bytes: kdl is not read at a size whose foreseen peak passes this |
//! | `T3DD_PREP_SCENE_FORMATS_KDL_FIRST_FACTOR` | 100 | the peak of kdl foreseen at the smallest size, times its file: no peak is measured below it to foresee from |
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
//! | `T3DD_PREP_SCENE_FORMATS_SCRATCH` | the system's temporary folder | the folder under which the bench writes its files, in a folder of its own (`t3dd-prep-scene-formats`); outside the repository |
//! | `T3DD_PREP_SCENE_FORMATS_DURABLE_DIR` | the system's temporary folder | the same for the saves of Q-SC6, which time the disk: keep it on the machine's volume |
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
/// The start of the ids of the toml_parser cases.
pub(crate) const PARSER_CASES: &str = "toml_parser/";
/// The folder of its own the bench works in, under each folder it is given: it removes
/// nothing outside it.
const BENCH_FOLDER: &str = "t3dd-prep-scene-formats";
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
    kdl_first_factor: u64,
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
    /// The bench's own folders under the folders given: the files, and the saves of Q-SC6.
    scratch: PathBuf,
    durable_dir: PathBuf,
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

/// A list of whole numbers of at least `least`, sorted, without repeats.
fn list_setting(name: &str, default: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    let mut list: Vec<u64> = text
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| Stop::Usage(format!("{name}: cannot read '{text}'")))?;
    list.sort_unstable();
    list.dedup();
    if list.is_empty() || list.iter().any(|&n| n < least) {
        return Err(Stop::Usage(format!(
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
                    Stop::Usage(format!(
                        "T3DD_PREP_SCENE_FORMATS_PARTS: unknown part '{name}'; known: {}",
                        PARTS.join(", ")
                    ))
                })?;
                chosen.push(*part);
            }
            // Always in the order of PARTS, each once: the peak part sets what the reading skips.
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
        return Err(Stop::Usage(format!(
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
        return Err(Stop::Usage(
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
        kdl_first_factor: whole_setting("T3DD_PREP_SCENE_FORMATS_KDL_FIRST_FACTOR", 100, 1)?,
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
        scratch: bench_folder(root, "T3DD_PREP_SCENE_FORMATS_SCRATCH")?,
        durable_dir: bench_folder(root, "T3DD_PREP_SCENE_FORMATS_DURABLE_DIR")?,
        time: setting_text("T3DD_PREP_SCENE_FORMATS_TIME")?
            .unwrap_or_else(|| "/usr/bin/time".into()),
        git: setting_text("T3DD_PREP_SCENE_FORMATS_GIT")?.unwrap_or_else(|| "git".into()),
        recorded: build_environment()?,
    })
}

/// The bench's own folder under the folder the setting `name` gives (by default, the system's
/// temporary folder), placed by [`nearest_existing`]; refused inside the repository.
fn bench_folder(root: &Path, name: &str) -> Result<PathBuf, Stop> {
    let given = match setting_text(name)? {
        Some(path) => PathBuf::from(path),
        None => std::env::temp_dir(),
    };
    let absolute = if given.is_absolute() {
        given
    } else {
        std::env::current_dir()
            .map_err(|e| Stop::Failed(e.to_string()))?
            .join(given)
    };
    let placed = nearest_existing(&absolute.join(BENCH_FOLDER));
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if placed.starts_with(&canonical_root) {
        return Err(Stop::Usage(format!(
            "{name} must be outside the repository, not {}",
            absolute.display()
        )));
    }
    Ok(placed)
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

/// A run folder in the bench's own folder: made by the run, removed when dropped whatever the
/// end of the run, and the bench's folder with it when nothing else is left there.
struct RunFolder {
    run: PathBuf,
    bench: PathBuf,
}

impl RunFolder {
    /// Removes the run folders an interrupted run left in `bench`, then makes this run's:
    /// returns it and the names removed.
    fn make(bench: &Path) -> Result<(Self, Vec<String>), Stop> {
        std::fs::create_dir_all(bench)
            .map_err(|e| Stop::Failed(format!("{}: {e}", bench.display())))?;
        let left = remove_left_runs(bench)?;
        let run = bench.join(format!("run-{}", std::process::id()));
        std::fs::create_dir(&run).map_err(|e| Stop::Failed(format!("{}: {e}", run.display())))?;
        let folder = RunFolder {
            run,
            bench: bench.to_path_buf(),
        };
        Ok((folder, left))
    }
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.run) {
            eprintln!(
                "prep-scene-formats: could not remove {}: {e}",
                bench_runner::hide_personal(&self.run.display().to_string())
            );
        }
        // The bench's own folder, when nothing else is left in it.
        let _ = std::fs::remove_dir(&self.bench);
    }
}

/// The run folders an interrupted run left in the bench's own folder: this bench holds the
/// machine's lock, no other run of it is going on. Nothing outside that folder is touched.
fn remove_left_runs(bench: &Path) -> Result<Vec<String>, Stop> {
    let mut removed = Vec::new();
    let Ok(entries) = std::fs::read_dir(bench) else {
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
    sample_ms: u64,
    warmup_ms: u64,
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

    /// The arguments a timed part ends with: its samples, the seed of their order, and the
    /// least duration and warm-up of a sample.
    fn timed(&self, samples: u64, order_seed: u64) -> [String; 8] {
        [
            "--samples".into(),
            samples.to_string(),
            "--order-seed".into(),
            order_seed.to_string(),
            "--sample-ms".into(),
            self.sample_ms.to_string(),
            "--warmup-ms".into(),
            self.warmup_ms.to_string(),
        ]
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
            "kdl_first_factor": p.kdl_first_factor,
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
            "durable_dir": p.durable_dir.display().to_string(),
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
            let parser_winnow_simd = winnow_simd_on(&tree);
            if parser_winnow_simd != variant.simd {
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
                "parser_winnow_simd": parser_winnow_simd,
            }));
        }
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let mut progress = Progress::new();
        let measured = self.measure(context, &mut progress);
        measured.map_err(|stop| kept_on_failure(stop, &progress, context))
    }
}

/// What a run has measured so far: the raw results of the parts, and the log of the parts.
struct Progress {
    out: Map<String, Value>,
    log: Vec<Value>,
    /// The start of the part going on.
    clock: Instant,
}

impl Progress {
    fn new() -> Self {
        Progress {
            out: Map::new(),
            log: Vec::new(),
            clock: Instant::now(),
        }
    }

    /// Records the end of a part: its duration and the conditions of the machine after it; the
    /// log written again to the raw folder.
    fn done(&mut self, context: &Context, mut entry: Value) -> Result<(), Stop> {
        entry["seconds"] = json!(self.clock.elapsed().as_secs_f64());
        entry["conditions_after"] = context.machine.conditions();
        self.log.push(entry);
        self.clock = Instant::now();
        write_raw(context, "parts", &json!(self.log)).map_err(Stop::Failed)
    }

    /// The raw result `key`, kept and written to the raw folder under `name`.
    fn keep(&mut self, context: &Context, key: &str, name: &str, value: Value) -> Result<(), Stop> {
        write_raw(context, name, &value).map_err(Stop::Failed)?;
        self.out.insert(key.into(), value);
        Ok(())
    }
}

/// Writes `value` to `<name>.json` in the raw folder, in place of what was there.
fn write_raw(context: &Context, name: &str, value: &Value) -> Result<(), String> {
    let path = context.raw.join(format!("{name}.json"));
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

/// The stop of a run that failed, saying what was measured before it and where that is kept
/// (the result set aside says only what stopped the run). No raw result (the part `generate`,
/// logged, measures nothing), nothing is written and the stop is left as it is.
fn kept_on_failure(stop: Stop, progress: &Progress, context: &Context) -> Stop {
    if progress.out.is_empty() {
        return stop;
    }
    let name = "measured-before-the-failure";
    let kept = json!({ "results": progress.out, "parts": progress.log });
    let listed = |names: Vec<&str>| {
        if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(", ")
        }
    };
    let fate = match write_raw(context, name, &kept) {
        Ok(()) => format!(
            "measured before the failure (parts done: {}; results: {}), kept in {}",
            listed(
                progress
                    .log
                    .iter()
                    .map(|entry| entry["part"].as_str().unwrap_or("?"))
                    .collect()
            ),
            listed(progress.out.keys().map(String::as_str).collect()),
            context.raw.join(format!("{name}.json")).display()
        ),
        Err(e) => format!("what was measured before the failure could not be kept: {e}"),
    };
    let told = |message: String| format!("{message}; {fate}");
    match stop {
        Stop::Usage(m) => Stop::Usage(told(m)),
        Stop::Refused(m) => Stop::Refused(told(m)),
        Stop::Load(m) => Stop::Load(told(m)),
        Stop::Failed(m) => Stop::Failed(told(m)),
    }
}

impl PrepSceneFormats {
    /// The parts, in turn; each raw result kept in `progress` and in the raw folder as it comes.
    fn measure(&self, context: &Context, progress: &mut Progress) -> Result<Value, Stop> {
        let p = self.params()?;
        let (scratch_run, left) = RunFolder::make(&p.scratch)?;
        // Q-SC6's own run folder, unless its folder is the scratch's.
        let (durable_run, durable_left) = if p.runs_part("durable") && p.durable_dir != p.scratch {
            let (folder, left) = RunFolder::make(&p.durable_dir)?;
            (Some(folder), left)
        } else {
            (None, Vec::new())
        };
        let runner = Runner {
            context,
            run_folder: scratch_run.run.clone(),
            sample_ms: p.sample_ms,
            warmup_ms: p.warmup_ms,
        };
        let filesystem = filesystem_of(&p.scratch);
        let base = &VARIANTS[0];
        progress.clock = Instant::now();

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
            progress.done(context, json!({ "part": "generate" }))?;
            value
        } else {
            Value::Null
        };

        // The peak memory of kdl at each size, smallest first: a size whose peak, foreseen, passes
        // the limit is not read by kdl (the demand). The foresight adds to kdl's own peak the
        // other forms of the size, which the reading holds alongside.
        let mut kdl_skipped: Vec<u64> = Vec::new();
        if p.runs_part("read") || p.runs_part("peak") {
            let mut kdl_by_size = Vec::new();
            let mut last: Option<(u64, u64)> = None;
            for &n in &p.sizes {
                // Byte counts, below 2^53: the conversions drop nothing.
                let bytes =
                    |form: &str| summary::bytes_of(&generated, n, form).unwrap_or(0.0) as u64;
                let alongside: u64 = FORMS
                    .iter()
                    .filter(|f| **f != form_of(KDL_CASE))
                    .map(|f| bytes(f))
                    .sum();
                let (alone, from) = match last {
                    Some((size, peak)) => (
                        peak.saturating_mul(n) / size.max(1),
                        "kdl's peak measured at the size below, times the objects",
                    ),
                    None => (
                        bytes(form_of(KDL_CASE)).saturating_mul(p.kdl_first_factor),
                        "the kdl file times T3DD_PREP_SCENE_FORMATS_KDL_FIRST_FACTOR",
                    ),
                };
                let foreseen = alone.saturating_add(alongside);
                let skipped = foreseen > p.kdl_memory_limit;
                let mut entry = json!({
                    "objects": n,
                    "foreseen_peak_footprint": foreseen,
                    "foreseen_kdl_alone": alone,
                    "foreseen_from": from,
                    "other_forms_bytes_held_alongside": alongside,
                    "limit": p.kdl_memory_limit,
                    "skipped": skipped,
                });
                if skipped {
                    kdl_skipped.push(n);
                } else {
                    let measured = peak_runs(&runner, p, n, KDL_CASE)?;
                    if let Some(footprint) = measured["footprint"]["median"].as_f64() {
                        last = Some((n, footprint as u64));
                    }
                    entry["measured"] = measured;
                }
                kdl_by_size.push(entry);
                progress.keep(context, "kdl_by_size", "kdl-by-size", json!(kdl_by_size))?;
            }
            progress.done(context, json!({ "part": "kdl-peak" }))?;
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
            progress.keep(
                context,
                "q_sc3_raw",
                "peak",
                json!({ "cases": cases, "baselines": baselines }),
            )?;
            progress.done(context, json!({ "part": "peak" }))?;
        }

        if p.runs_part("read") {
            let variants: Vec<&Variant> = p.variants().collect();
            let skip: Vec<String> = kdl_skipped
                .iter()
                .map(|n| format!("{KDL_CASE}@{n}"))
                .collect();
            // The toml_parser cases, the same list in both builds (rule 7 compares them), the
            // builds in turn; then the other cases, in the base build, in a launch of their own.
            let (parser_cases, other_cases): (Vec<&str>, Vec<&str>) = READ_CASES
                .iter()
                .copied()
                .partition(|c| c.starts_with(PARSER_CASES));
            let mut runs = Vec::new();
            for run in 0..p.runs {
                let samples = samples_of_run(p.samples, p.runs, run);
                let launches = variant_order(variants.len(), run as usize)
                    .map(|k| (variants[k], &parser_cases, "toml_parser"))
                    .chain(std::iter::once((base, &other_cases, "others")));
                for (variant, cases, group) in launches {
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
                    ];
                    args.extend(runner.timed(samples, p.seed.wrapping_add(run)));
                    let result = runner.part(
                        variant,
                        "read",
                        &args,
                        &format!("read-{}-{group}-run{run}", variant.name),
                    )?;
                    runs.push(json!({ "build": variant.name, "cases": group, "run": run, "samples": samples, "result": result }));
                    progress.out.insert(
                        "q_sc1_raw".into(),
                        json!({ "runs": runs, "kdl_skipped_at": kdl_skipped }),
                    );
                    progress.done(
                        context,
                        json!({ "part": "read", "build": variant.name, "cases": group, "run": run }),
                    )?;
                }
            }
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
            ];
            args.extend(runner.timed(p.samples, p.seed));
            let value = runner.part(base, "parallel", &args, "parallel")?;
            progress.out.insert("q_sc2_raw".into(), value);
            progress.done(context, json!({ "part": "parallel" }))?;
        }

        if p.runs_part("floats") {
            let mut args = vec![
                "--timing-values".into(),
                p.float_timing_values.to_string(),
                "--exact-values".into(),
                p.float_exact_values.to_string(),
                "--seed".into(),
                p.seed.to_string(),
            ];
            args.extend(runner.timed(p.samples, p.seed));
            let value = runner.part(base, "floats", &args, "floats")?;
            progress.out.insert("q_sc4_floats_raw".into(), value);
            progress.done(context, json!({ "part": "floats" }))?;
        }

        if p.runs_part("write") {
            let mut args = vec![
                "--objects".into(),
                p.largest().to_string(),
                "--seed".into(),
                p.seed.to_string(),
            ];
            args.extend(runner.timed(p.samples, p.seed));
            let value = runner.part(base, "write", &args, "write")?;
            progress.out.insert("q_sc4_write_raw".into(), value);
            progress.done(context, json!({ "part": "write" }))?;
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
            let value = runner.part(base, "merge", &args, "merge")?;
            progress.out.insert("q_sc5".into(), value);
            progress.done(context, json!({ "part": "merge" }))?;
        }

        let durable_filesystem = if p.runs_part("durable") {
            let run_folder = durable_run.as_ref().unwrap_or(&scratch_run);
            let args = vec![
                "--dir".into(),
                run_folder.run.join("durable").display().to_string(),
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
            let filesystem = filesystem_of(&p.durable_dir);
            let value = runner.part(base, "durable", &args, "durable")?;
            progress.out.insert("q_sc6_raw".into(), value);
            progress.done(context, json!({ "part": "durable" }))?;
            filesystem
        } else {
            Value::Null
        };
        drop(durable_run);
        drop(scratch_run);

        let summary = summary::summarise(&progress.out, &generated, p.largest());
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
            "durable": {
                "folder": p.durable_dir.display().to_string(),
                "filesystem": durable_filesystem,
                "left_by_an_interrupted_run_and_removed": durable_left,
            },
            "noise_rule": summary::NOISE_RULE,
            "dataset": generated,
            "parts": progress.log,
            "results": summary,
        }))
    }
}

/// The volume of `folder`: its line of `df -P`, and the line of `mount` for its device.
fn filesystem_of(folder: &Path) -> Value {
    let df = text_in(folder, "df", &["-P", "."]).unwrap_or_else(|e| e);
    // The line of `mount` starts with the device `df` names first on its second line.
    let mount_line_start = df
        .lines()
        .nth(1)
        .and_then(|l| l.split_whitespace().next())
        .map(|device| format!("{device} on "));
    let mount = mount_line_start.and_then(|prefix| {
        let all = text_in(folder, "mount", &[]).ok()?;
        all.lines()
            .find(|l| l.starts_with(&prefix))
            .map(str::to_owned)
    });
    json!({ "df": df, "mount": mount })
}

/// The peak memory of `case` at `n` objects, over `peak_runs` launches under `time -l`, each
/// checked to come from the build asked for; written to the raw folder.
fn peak_runs(runner: &Runner, p: &Params, n: u64, case: &str) -> Result<Value, Stop> {
    let base = &VARIANTS[0];
    let mut footprints = Vec::new();
    let mut resident = Vec::new();
    let mut reading = Value::Null;
    for _ in 0..p.peak_runs {
        let output = Command::new(&p.time)
            .arg("-l")
            .arg(program(&runner.context.root, base))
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
        let mut printed: Value =
            serde_json::from_slice(&output.stdout).map_err(|e| Stop::Failed(e.to_string()))?;
        if !built_as_asked(base, &printed["compiled"]) {
            return Err(Stop::Failed(format!(
                "the peak of {case} at {n} ran a build other than {}",
                base.name
            )));
        }
        reading = printed["result"].take();
    }
    let value = json!({
        "footprint": summary::stats(&footprints),
        "max_resident": summary::stats(&resident),
        "footprint_samples": footprints,
        "max_resident_samples": resident,
        "reading": reading,
    });
    write_raw(
        runner.context,
        &format!("peak-{}-{n}", case.replace('/', "-")),
        &value,
    )
    .map_err(Stop::Failed)?;
    Ok(value)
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
    fn both_projects_take_the_toolchain_of_the_root_and_refuse_an_unused_dependency() {
        let toolchain = include_str!("../../../rust-toolchain.toml");
        let channel = toolchain
            .lines()
            .find_map(|l| l.trim().strip_prefix("channel = "))
            .map(|c| c.trim_matches('"'))
            .unwrap_or("");
        // `1.100.0` gives `1.100`, the form of `rust-version`.
        let minor: Vec<&str> = channel.split('.').take(2).collect();
        assert_eq!(minor.len(), 2, "{channel}");
        let rust_version = format!("\nrust-version = \"{}\"\n", minor.join("."));
        for (name, manifest) in [
            ("Cargo.toml", include_str!("../Cargo.toml")),
            ("work/Cargo.toml", include_str!("../work/Cargo.toml")),
        ] {
            assert!(manifest.contains(&rust_version), "{name}: {rust_version}");
            let cargo_lints = manifest
                .split("\n[lints.cargo]\n")
                .nth(1)
                .and_then(|rest| rest.split("\n[").next())
                .unwrap_or("");
            assert!(
                cargo_lints
                    .lines()
                    .any(|l| l.trim() == "unused_dependencies = \"deny\""),
                "{name}"
            );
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
