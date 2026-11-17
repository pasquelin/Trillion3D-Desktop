//! The command of the preparatory bench `prep-reglages-formats`: the formats and the readers of
//! the settings files, compared on the reference machine (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-reglages-formats/Cargo.toml --target-dir target/bench/prep-reglages-formats -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own:
//!
//! - it reads and checks every setting before anything is built;
//! - it builds the measured program (`work/`) twice, without and with the `span` option of kdl,
//!   at the level of the reference machine, the release profile restated by `--config`, and
//!   checks each build;
//! - it copies the minimal program (`minimal/`) into a scratch folder outside the repository,
//!   with the toolchain file and the Cargo configuration of the root, and builds it there in
//!   release once per set of candidates for its size (F6);
//! - it runs the measured program several times, the two builds in turn, and puts the samples
//!   of the runs of a build together (F1 to F4), then reads F7 from each build;
//! - it times the cold and the incremental builds of the minimal program, one set of
//!   candidates after the other in an order drawn again at every round (F5);
//! - it removes its scratch folder, whatever the end of the run.
//!
//! Settings, besides those of `bench-runner` (a trial takes the second default):
//!
//! | Variable | Default (trial) | Meaning |
//! |----------|-----------------|---------|
//! | `T3DD_PREP_REGLAGES_FORMATS_FLAT_SIZES` | `100,1000,10000` | keys of the flat files of F1 (C1) |
//! | `T3DD_PREP_REGLAGES_FORMATS_PROFILES` | 50 | profiles of the profile file of F2 (C2) |
//! | `T3DD_PREP_REGLAGES_FORMATS_PROFILE_KEYS` | 200 | keys of each profile |
//! | `T3DD_PREP_REGLAGES_FORMATS_USER_KEYS` | 200 | keys of the user file of F3, F5, F6 (C3) |
//! | `T3DD_PREP_REGLAGES_FORMATS_EDIT_KEYS` | 1000 | keys of the file of F4 (C4) |
//! | `T3DD_PREP_REGLAGES_FORMATS_SAMPLES` | 30 (3) | samples kept per case of F1 to F4, over all runs; at least 10 for a measure |
//! | `T3DD_PREP_REGLAGES_FORMATS_WARMUP_SAMPLES` | 5 (1) | warm-up samples per case in each run, not kept |
//! | `T3DD_PREP_REGLAGES_FORMATS_RUNS` | 3 (1) | runs of each build of the measured program, alternated; at most the samples |
//! | `T3DD_PREP_REGLAGES_FORMATS_SAMPLE_MS` | 20 (2) | least duration of a sample, in ms |
//! | `T3DD_PREP_REGLAGES_FORMATS_BUILD_SAMPLES` | 30 (1) | builds kept per set of candidates of F5, cold and incremental each; at least 5 for a measure |
//! | `T3DD_PREP_REGLAGES_FORMATS_BUILD_WARMUP` | 5 (0) | rounds of builds before them, not kept |
//! | `T3DD_PREP_REGLAGES_FORMATS_SEED` | 20261117 | seed of the files and of the orders |
//! | `T3DD_PREP_REGLAGES_FORMATS_SCRATCH` | the system's temporary folder, `t3dd-prep-reglages-formats` | folder of the builds of F5 and F6; outside the repository |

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
}

const VARIANTS: [Variant; 2] = [
    // Every candidate, kdl without its positions.
    Variant {
        name: "base",
        features: "",
    },
    // kdl with its positions, `toml_edit` beside it.
    Variant {
        name: "kdl-span",
        features: "kdl-span",
    },
];

/// The folder of the measured program, relative to the root, and the way back.
const WORK: &str = "bench/prep-reglages-formats/work";
const WORK_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-reglages-formats-work";
const PROGRAM: &str = "prep-reglages-formats-work";
/// The minimal program of F5 and F6, and the files of the root its copy takes.
const MINIMAL: &str = "bench/prep-reglages-formats/minimal";
const MINIMAL_PROGRAM: &str = "prep-reglages-formats-minimal";
const ROOT_FILES: [&str; 2] = ["rust-toolchain.toml", ".cargo/config.toml"];
/// The programs the bench runs, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[PROGRAM, MINIMAL_PROGRAM];
/// The level of the reference machine, for the timed program (an M2 Max).
const CPU: &str = "apple-m2";

/// The sets of candidates of F5, each with the file of the minimal program that holds its
/// `MARK`, the line an incremental build changes.
const BUILD_SETS: [(&str, &str, &str); 7] = [
    ("none", "", "src/main.rs"),
    ("serde_json", "json", "src/with_json.rs"),
    ("toml_edit", "toml-edit", "src/with_toml_edit.rs"),
    ("toml", "toml", "src/with_toml.rs"),
    ("ron", "ron", "src/with_ron.rs"),
    ("kdl", "kdl", "src/with_kdl.rs"),
    ("kdl-span", "kdl-span", "src/with_kdl.rs"),
];
/// The sets of candidates of F6: `serde_json` alone, then with each candidate (the first three
/// are the demand's; the others are written for information).
const SIZE_SETS: [(&str, &str); 7] = [
    ("serde_json", "json"),
    ("serde_json+toml_edit", "json,toml-edit"),
    ("serde_json+kdl", "json,kdl"),
    ("serde_json+kdl-span", "json,kdl-span"),
    ("serde_json+toml", "json,toml"),
    ("serde_json+ron", "json,ron"),
    ("none", ""),
];

/// The release profile of `work/Cargo.toml` and `minimal/Cargo.toml`, given again by
/// `--config`: a configuration file of Cargo would change it otherwise, while `--config`
/// comes before every file.
const PINNED_RELEASE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];
/// The development profile of the root (`[profile.dev]`, `[profile.dev.package."*"]`), the one
/// C-1 measures, given again by `--config` for F5.
const PINNED_DEV: [&str; 5] = [
    "profile.dev.opt-level=1",
    "profile.dev.debug=\"line-tables-only\"",
    "profile.dev.incremental=true",
    "profile.dev.package.\"*\".opt-level=3",
    "profile.dev.package.\"*\".debug=false",
];

// The three lists below come from `xtask/src/provenance.rs`, like those of `prep-maths`: a test
// (`the_variable_lists_follow_xtask`) reads that file and fails when the two part.

/// Variables that change a build behind the `--config` and the profiles the bench gives.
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

/// The least samples of a measure (the demand: median and p95 of 30; the noise rule needs
/// quartiles), of a measure of build times, and of a trial.
const LEAST_SAMPLES: u64 = 10;
const LEAST_BUILD_SAMPLES: u64 = 5;
const LEAST_TRIAL_SAMPLES: u64 = 1;

/// The settings of the bench, as read.
struct Params {
    flat_sizes: Vec<u64>,
    profiles: u64,
    profile_keys: u64,
    user_keys: u64,
    edit_keys: u64,
    samples: u64,
    warmup_samples: u64,
    runs: u64,
    sample_ms: u64,
    build_samples: u64,
    build_warmup: u64,
    seed: u64,
    scratch: PathBuf,
    recorded: Map<String, Value>,
}

impl Params {
    /// The settings of a run of the measured program.
    fn work_settings(&self, samples: u64, run: u64) -> String {
        json!({
            "seed": self.seed,
            "order_seed": self.seed.wrapping_add(run),
            "samples": samples,
            "warmup_samples": self.warmup_samples,
            "sample_ms": self.sample_ms,
            "flat_sizes": self.flat_sizes,
            "profiles": self.profiles,
            "profile_keys": self.profile_keys,
            "user_keys": self.user_keys,
            "edit_keys": self.edit_keys,
        })
        .to_string()
    }
}

/// The run folder in the scratch folder, removed when dropped, whatever the end of the run.
struct RunFolder(PathBuf);

impl Drop for RunFolder {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!(
                "prep-reglages-formats: could not remove {}: {e}",
                bench_runner::hide_personal(&self.0.display().to_string())
            );
        }
    }
}

#[derive(Default)]
struct PrepReglagesFormats {
    params: Option<Params>,
    run_folder: Option<RunFolder>,
    removed_left_runs: Vec<String>,
    versions: Value,
    toolchain: Value,
    sizes: Value,
    loads: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepReglagesFormats::default())
}

/// A whole-number setting whose default depends on the mode: a measure or a trial.
fn mode_setting(
    name: &str,
    trial: bool,
    measure: u64,
    in_trial: u64,
    least: u64,
) -> Result<u64, Stop> {
    whole_setting(name, if trial { in_trial } else { measure }, least)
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

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let name = "T3DD_PREP_REGLAGES_FORMATS_FLAT_SIZES";
    let text = setting_text(name)?.unwrap_or_else(|| "100,1000,10000".into());
    let mut flat_sizes: Vec<u64> = text
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| Stop::Usage(format!("{name}: cannot read '{text}'")))?;
    flat_sizes.sort_unstable();
    flat_sizes.dedup();
    if flat_sizes.is_empty() || flat_sizes.contains(&0) {
        return Err(Stop::Usage(format!(
            "{name}: at least one size, none of them 0"
        )));
    }
    let least = if trial {
        LEAST_TRIAL_SAMPLES
    } else {
        LEAST_SAMPLES
    };
    let samples = mode_setting("T3DD_PREP_REGLAGES_FORMATS_SAMPLES", trial, 30, 3, least)?;
    let runs = mode_setting("T3DD_PREP_REGLAGES_FORMATS_RUNS", trial, 3, 1, 1)?;
    if runs > samples {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_REGLAGES_FORMATS_RUNS ({runs}) must not exceed T3DD_PREP_REGLAGES_FORMATS_SAMPLES ({samples})"
        )));
    }
    let least_builds = if trial {
        LEAST_TRIAL_SAMPLES
    } else {
        LEAST_BUILD_SAMPLES
    };
    let scratch = match setting_text("T3DD_PREP_REGLAGES_FORMATS_SCRATCH")? {
        Some(path) => PathBuf::from(path),
        None => std::env::temp_dir().join("t3dd-prep-reglages-formats"),
    };
    let absolute = if scratch.is_absolute() {
        scratch
    } else {
        std::env::current_dir()
            .map_err(|e| Stop::Failed(e.to_string()))?
            .join(scratch)
    };
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if nearest_existing(&absolute).starts_with(&canonical_root) {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_REGLAGES_FORMATS_SCRATCH must be outside the repository, not {}",
            absolute.display()
        )));
    }
    Ok(Params {
        flat_sizes,
        profiles: whole_setting("T3DD_PREP_REGLAGES_FORMATS_PROFILES", 50, 1)?,
        profile_keys: whole_setting("T3DD_PREP_REGLAGES_FORMATS_PROFILE_KEYS", 200, 1)?,
        user_keys: whole_setting("T3DD_PREP_REGLAGES_FORMATS_USER_KEYS", 200, 6)?,
        // At least six keys: the edit checks need one value of each kind.
        edit_keys: whole_setting("T3DD_PREP_REGLAGES_FORMATS_EDIT_KEYS", 1000, 6)?,
        samples,
        warmup_samples: mode_setting("T3DD_PREP_REGLAGES_FORMATS_WARMUP_SAMPLES", trial, 5, 1, 0)?,
        runs,
        sample_ms: mode_setting("T3DD_PREP_REGLAGES_FORMATS_SAMPLE_MS", trial, 20, 2, 1)?,
        build_samples: mode_setting(
            "T3DD_PREP_REGLAGES_FORMATS_BUILD_SAMPLES",
            trial,
            30,
            1,
            least_builds,
        )?,
        build_warmup: mode_setting("T3DD_PREP_REGLAGES_FORMATS_BUILD_WARMUP", trial, 5, 0, 0)?,
        seed: whole_setting("T3DD_PREP_REGLAGES_FORMATS_SEED", 20_261_117, 0)?,
        scratch: absolute,
        recorded: build_environment()?,
    })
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
            "these variables would change the builds behind the bench's level and profiles; unset \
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

/// `--config` arguments for each of `settings`.
fn configs(settings: &[&str]) -> Vec<String> {
    settings
        .iter()
        .flat_map(|s| ["--config".to_owned(), (*s).to_owned()])
        .collect()
}

/// The build of `variant` of the measured program, run in its folder.
fn work_build_args(variant: &Variant) -> Vec<String> {
    let mut args: Vec<String> = [
        "build",
        "--release",
        "--locked",
        "--target-dir",
        &format!("{WORK_TO_ROOT}/{BUILD_FOLDER}/{}", variant.name),
        "--config",
        &format!("target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={CPU}\"]"),
    ]
    .map(str::to_owned)
    .to_vec();
    args.extend(configs(&PINNED_RELEASE));
    if !variant.features.is_empty() {
        args.extend(["--features".to_owned(), variant.features.to_owned()]);
    }
    args
}

/// The build of the minimal program with the candidates `features`, in release or dev, into
/// `target`, run in its copy.
fn minimal_build_args(features: &str, release: bool, target: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["build", "--frozen", "--no-default-features"]
        .map(str::to_owned)
        .to_vec();
    if release {
        args.push("--release".into());
    }
    if !features.is_empty() {
        args.extend(["--features".to_owned(), features.to_owned()]);
    }
    args.extend(["--target-dir".to_owned(), target.display().to_string()]);
    args.extend(configs(if release {
        &PINNED_RELEASE
    } else {
        &PINNED_DEV
    }));
    args
}

fn work_program(root: &Path, variant: &Variant) -> PathBuf {
    root.join(BUILD_FOLDER)
        .join(variant.name)
        .join("release")
        .join(PROGRAM)
}

/// Whether the build of `variant` is the one asked for: the extensions of the level of the
/// reference machine, the `span` option of kdl as asked, no debug assertions.
fn built_as_asked(variant: &Variant, compiled: &Value) -> bool {
    compiled["target_features"]["bf16"] == json!(true)
        && compiled["target_features"]["i8mm"] == json!(true)
        && compiled["kdl_span"] == json!(!variant.features.is_empty())
        && compiled["debug_assertions"] == json!(false)
}

/// The order of the builds in run `run`: A, B, then B, A…
fn variant_order(count: usize, run: usize) -> impl Iterator<Item = usize> {
    (0..count).map(move |k| (k + run) % count)
}

/// The samples of a run of `total` split over `runs`.
fn samples_of_run(total: u64, runs: u64, run: u64) -> u64 {
    total / runs + u64::from(run < total % runs)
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

/// SplitMix64, for the order of the sets of F5.
struct Order(u64);

impl Order {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

/// The crates a build compiled, from Cargo's progress lines.
fn compiled(log: &str) -> Vec<String> {
    log.lines()
        .filter_map(|l| l.trim_start().strip_prefix("Compiling "))
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// `text` with the `MARK` of the minimal program set to `mark`; `None` when it holds none.
fn with_mark(text: &str, mark: u64) -> Option<String> {
    let start = text.find("const MARK: i64 = ")? + "const MARK: i64 = ".len();
    let end = start + text[start..].find(';')?;
    Some(format!("{}{mark}{}", &text[..start], &text[end..]))
}

/// One build, timed: its wall time in seconds, and its log.
fn timed_build(folder: &Path, args: &[String]) -> Result<(f64, String), Stop> {
    let start = Instant::now();
    let output = Command::new("cargo")
        .args(args)
        .current_dir(folder)
        .output()
        .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
    let seconds = start.elapsed().as_secs_f64();
    let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return Err(Stop::Failed(format!(
            "cargo {} failed:\n{log}",
            command_line(args)
        )));
    }
    Ok((seconds, log))
}

impl PrepReglagesFormats {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }

    fn run_folder(&self) -> Result<&Path, Stop> {
        self.run_folder
            .as_ref()
            .map(|f| f.0.as_path())
            .ok_or_else(|| Stop::Failed("no run folder".into()))
    }

    /// The copy of the minimal program in the run folder.
    fn minimal_copy(&self) -> Result<PathBuf, Stop> {
        Ok(self.run_folder()?.join("minimal"))
    }

    /// F6: the minimal program built in release once per set; its size, and a run of it on the
    /// user file in each format.
    fn sizes(&self, loads: &Path) -> Result<Value, Stop> {
        let copy = self.minimal_copy()?;
        let mut out = Vec::new();
        for (set, features) in SIZE_SETS {
            eprintln!("prep-reglages-formats: F6, release build of {set}");
            let target = self.run_folder()?.join("f6").join(set);
            let args = minimal_build_args(features, true, &target);
            timed_build(&copy, &args)?;
            let program = target.join("release").join(MINIMAL_PROGRAM);
            let bytes = std::fs::metadata(&program)
                .map_err(|e| Stop::Failed(format!("{}: {e}", program.display())))?
                .len();
            let printed = output_of(MINIMAL_PROGRAM, Command::new(&program).arg(loads))
                .map_err(Stop::Failed)?;
            out.push(json!({
                "set": set,
                "features": features,
                "bytes": bytes,
                "output_bytes": printed.len(),
                "build": format!("(cd <minimal copy> && cargo {})", command_line(&args)),
            }));
        }
        let alone = out
            .iter()
            .find(|s| s["set"] == "serde_json")
            .and_then(|s| s["bytes"].as_u64())
            .unwrap_or_default();
        for s in &mut out {
            if let Some(bytes) = s["bytes"].as_u64() {
                s["bytes_added_to_serde_json_alone"] = json!(bytes as i64 - alone as i64);
            }
        }
        Ok(json!(out))
    }

    /// F5: the cold and the incremental builds of each set, in rounds whose order is drawn
    /// again each time; the first rounds are the warm-up, not kept.
    fn build_times(&self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let copy = self.minimal_copy()?;
        let mut cold: Vec<Vec<f64>> = vec![Vec::new(); BUILD_SETS.len()];
        let mut incremental: Vec<Vec<f64>> = vec![Vec::new(); BUILD_SETS.len()];
        let mut crates: Vec<usize> = vec![0; BUILD_SETS.len()];
        let mut order: Vec<usize> = (0..BUILD_SETS.len()).collect();
        let mut draw = Order(p.seed ^ 0xf5);
        let mut mark = 0u64;
        let rounds = p.build_warmup + p.build_samples;
        for round in 0..rounds {
            eprintln!("prep-reglages-formats: F5, round {} of {rounds}", round + 1);
            for k in (1..order.len()).rev() {
                order.swap(k, draw.below(k + 1));
            }
            for &k in &order {
                let (set, features, file) = BUILD_SETS[k];
                let target = self.run_folder()?.join("f5").join(set);
                if target.exists() {
                    std::fs::remove_dir_all(&target)
                        .map_err(|e| Stop::Failed(format!("{}: {e}", target.display())))?;
                }
                let args = minimal_build_args(features, false, &target);
                let (seconds, log) = timed_build(&copy, &args)?;
                let built = compiled(&log);
                if !built.iter().any(|c| c == MINIMAL_PROGRAM) {
                    return Err(Stop::Failed(format!(
                        "F5 {set}: the cold build compiled nothing:\n{log}"
                    )));
                }
                let keep = round >= p.build_warmup;
                if keep {
                    cold[k].push(seconds);
                    crates[k] = built.len();
                }
                mark += 1;
                let path = copy.join(file);
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))?;
                let changed = with_mark(&text, mark)
                    .ok_or_else(|| Stop::Failed(format!("{file}: no MARK")))?;
                std::fs::write(&path, changed)
                    .map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))?;
                let (seconds, log) = timed_build(&copy, &args)?;
                if compiled(&log) != [MINIMAL_PROGRAM] {
                    return Err(Stop::Failed(format!(
                        "F5 {set}: the incremental build compiled something else than the program:\n{log}"
                    )));
                }
                if keep {
                    incremental[k].push(seconds);
                }
            }
        }
        let conditions_after = context.machine.conditions();
        let sets: Vec<Value> = BUILD_SETS
            .iter()
            .enumerate()
            .map(|(k, (set, features, file))| {
                let ms = |s: &[f64]| s.iter().map(|x| x * 1e3).collect::<Vec<f64>>();
                json!({
                    "set": set,
                    "features": features,
                    "changed_file": file,
                    "crates_compiled_cold": crates[k],
                    "cold_ms": summary::statistics(&ms(&cold[k])),
                    "incremental_ms": summary::statistics(&ms(&incremental[k])),
                    "cold_samples_ms": ms(&cold[k]),
                    "incremental_samples_ms": ms(&incremental[k]),
                    "build": format!(
                        "(cd <minimal copy> && cargo {})",
                        command_line(&minimal_build_args(features, false, Path::new("<target>")))
                    ),
                })
            })
            .collect();
        Ok(json!({
            "profile": "dev (the root's [profile.dev] and [profile.dev.package.\"*\"], restated)",
            "cold": "an empty build folder; the sources of the dependencies already in Cargo's cache, never fetched",
            "incremental": "the MARK line of the candidate's file changed, right after the cold build",
            "rounds_of_warmup": p.build_warmup,
            "sets": sets,
            "conditions_after": conditions_after,
        }))
    }
}

/// The versions of the candidates a project resolves, with their licence.
fn resolved_versions(folder: &Path) -> Result<Value, Stop> {
    let metadata = text_in(
        folder,
        "cargo",
        &["metadata", "--format-version", "1", "--locked"],
    )
    .map_err(Stop::Failed)?;
    let metadata: Value =
        serde_json::from_str(&metadata).map_err(|e| Stop::Failed(e.to_string()))?;
    let wanted = [
        "toml_edit",
        "toml",
        "toml_parser",
        "toml_writer",
        "toml_datetime",
        "winnow",
        "serde_json",
        "ron",
        "kdl",
        "miette",
        "serde",
        "serde_core",
    ];
    let mut versions: Vec<Value> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["name"].as_str().is_some_and(|n| wanted.contains(&n)))
        .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
        .collect();
    versions.sort_by_key(Value::to_string);
    Ok(json!(versions))
}

impl Bench for PrepReglagesFormats {
    fn name(&self) -> &'static str {
        "prep-reglages-formats"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-reglages-formats.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-reglages-formats/Cargo.toml --target-dir target/bench/prep-reglages-formats --"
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
            "flat_sizes": p.flat_sizes,
            "profiles": p.profiles,
            "profile_keys": p.profile_keys,
            "user_keys": p.user_keys,
            "edit_keys": p.edit_keys,
            "samples": p.samples,
            "warmup_samples": p.warmup_samples,
            "runs": p.runs,
            "sample_ms": p.sample_ms,
            "build_samples": p.build_samples,
            "build_warmup": p.build_warmup,
            "seed": p.seed,
            "scratch": bench_runner::hide_personal(&p.scratch.display().to_string()),
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let p = self.params()?;
        // The scratch folder: its run folder, removed at the end whatever happens; the run
        // folders an interrupted run left, removed first.
        std::fs::create_dir_all(&p.scratch)
            .map_err(|e| Stop::Failed(format!("{}: {e}", p.scratch.display())))?;
        let removed = remove_left_runs(&p.scratch)?;
        let folder = p.scratch.join(format!("run-{}", std::process::id()));
        std::fs::create_dir_all(&folder)
            .map_err(|e| Stop::Failed(format!("{}: {e}", folder.display())))?;
        self.removed_left_runs = removed;
        self.run_folder = Some(RunFolder(folder));

        let work = root.join(WORK);
        let mut versions = Map::new();
        versions.insert("work".into(), resolved_versions(&work)?);
        versions.insert("minimal".into(), resolved_versions(&root.join(MINIMAL))?);
        self.versions = Value::Object(versions);
        let toolchain = text_in(&work, "rustc", &["-vV"]).map_err(Stop::Failed)?;

        for variant in &VARIANTS {
            eprintln!(
                "prep-reglages-formats: building the measured program, {}",
                variant.name
            );
            let args = work_build_args(variant);
            let output = Command::new("cargo")
                .args(&args)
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
                Command::new(work_program(root, variant)).arg("describe"),
            )
            .map_err(Stop::Failed)?;
            let compiled: Value =
                serde_json::from_str(&described).map_err(|e| Stop::Failed(e.to_string()))?;
            if !built_as_asked(variant, &compiled) {
                return Err(Stop::Failed(format!(
                    "the build {} is not the one asked for (level {CPU}, options '{}', no debug \
                     assertions): it was compiled for {compiled}",
                    variant.name, variant.features
                )));
            }
        }

        // The minimal program, copied with the files of the root that set its toolchain and
        // its level; its dependencies fetched now, so that no build of F5 reaches the network.
        text_in(&root.join(MINIMAL), "cargo", &["fetch", "--locked"]).map_err(Stop::Failed)?;
        let copy = self.minimal_copy()?;
        let source = root.join(MINIMAL);
        for file in ["Cargo.toml", "Cargo.lock"] {
            copy_file(&source.join(file), &copy.join(file))?;
        }
        let sources = std::fs::read_dir(source.join("src"))
            .map_err(|e| Stop::Failed(format!("{}: {e}", source.display())))?;
        for entry in sources.flatten() {
            copy_file(&entry.path(), &copy.join("src").join(entry.file_name()))?;
        }
        for file in ROOT_FILES {
            copy_file(&root.join(file), &copy.join(file))?;
        }
        let copied_toolchain = text_in(&copy, "rustc", &["-vV"]).map_err(Stop::Failed)?;
        if copied_toolchain != toolchain {
            return Err(Stop::Failed(format!(
                "the copy of the minimal program does not build with the toolchain of the \
                 repository:\n{copied_toolchain}\nagainst\n{toolchain}"
            )));
        }
        self.toolchain = json!({
            "rustc": toolchain,
            "cargo": text_in(&work, "cargo", &["-V"]).map_err(Stop::Failed)?,
        });

        let loads = self.run_folder()?.join("loads");
        std::fs::create_dir_all(&loads)
            .map_err(|e| Stop::Failed(format!("{}: {e}", loads.display())))?;
        let written = output_of(
            PROGRAM,
            Command::new(work_program(root, &VARIANTS[0]))
                .args(["loads", &self.params()?.work_settings(1, 0)])
                .arg(&loads),
        )
        .map_err(Stop::Failed)?;
        self.loads = serde_json::from_str(&written).map_err(|e| Stop::Failed(e.to_string()))?;
        self.sizes = self.sizes(&loads)?;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let mut outputs: Vec<(usize, PathBuf)> = Vec::new();
        let mut runs_log = Vec::new();
        for run in 0..p.runs {
            let samples = samples_of_run(p.samples, p.runs, run);
            for k in variant_order(VARIANTS.len(), run as usize) {
                let variant = &VARIANTS[k];
                eprintln!(
                    "prep-reglages-formats: F1 to F4, run {run}, {}",
                    variant.name
                );
                let output = context.raw.join(format!("{}-run{run}.json", variant.name));
                let status = Command::new(work_program(&context.root, variant))
                    .arg("measure")
                    .arg(p.work_settings(samples, run))
                    .arg(&output)
                    .status()
                    .map_err(|e| Stop::Failed(format!("{PROGRAM}: {e}")))?;
                if !status.success() {
                    return Err(Stop::Failed(format!(
                        "the measured program, {}, failed ({status})",
                        variant.name
                    )));
                }
                runs_log.push(json!({
                    "run": run,
                    "build": variant.name,
                    "samples": samples,
                    "conditions_after": context.machine.conditions(),
                }));
                outputs.push((k, output));
            }
        }
        let mut merged: Vec<Option<Value>> = vec![None; VARIANTS.len()];
        for (k, output) in outputs {
            let read = std::fs::read_to_string(&output)
                .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
            let mut result: Value =
                serde_json::from_str(&read).map_err(|e| Stop::Failed(e.to_string()))?;
            match &mut merged[k] {
                Some(base) => summary::merge_run(base, &result).map_err(Stop::Failed)?,
                None => {
                    summary::first_run(&mut result);
                    merged[k] = Some(result);
                }
            }
        }
        for result in merged.iter_mut().flatten() {
            summary::summarise(result);
        }

        let mut faults = Vec::new();
        for variant in &VARIANTS {
            let output = context.raw.join(format!("{}-faults.json", variant.name));
            output_of(
                PROGRAM,
                Command::new(work_program(&context.root, variant))
                    .arg("faults")
                    .arg(&output),
            )
            .map_err(Stop::Failed)?;
            let read = std::fs::read_to_string(&output)
                .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
            let record: Value =
                serde_json::from_str(&read).map_err(|e| Stop::Failed(e.to_string()))?;
            faults.push((variant.name.to_owned(), record));
        }

        let build_times = self.build_times(context)?;

        let comparisons: Vec<Value> = VARIANTS
            .iter()
            .zip(&merged)
            .filter_map(|(v, r)| r.as_ref().map(|r| summary::compare(v.name, r)))
            .flatten()
            .collect();
        let rules = summary::rules(merged[0].as_ref(), merged[1].as_ref(), &faults, &self.sizes);
        let builds: Vec<Value> = VARIANTS
            .iter()
            .zip(merged)
            .map(|(v, result)| {
                json!({
                    "name": v.name,
                    "features": v.features,
                    "cpu": CPU,
                    "build": format!("(cd {WORK} && {})", command_line(
                        &std::iter::once("cargo".to_owned()).chain(work_build_args(v)).collect::<Vec<_>>()
                    )),
                    "result": result,
                })
            })
            .collect();
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "removed_left_runs": self.removed_left_runs,
            "noise_rule": "a gap between two medians is read only past twice the larger interquartile range of the two; otherwise: in the noise (DEC-103)",
            "loads_c3": self.loads,
            "runs": runs_log,
            "f1_to_f4": builds,
            "comparisons": comparisons,
            "f5_build_times": build_times,
            "f6_sizes": self.sizes,
            "f7_faults": faults.into_iter().map(|(b, f)| json!({ "build": b, "record": f })).collect::<Vec<_>>(),
            "rules": rules,
        }))
    }
}

/// Copies `from` to `to`, making its folder.
fn copy_file(from: &Path, to: &Path) -> Result<(), Stop> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| Stop::Failed(format!("{}: {e}", parent.display())))?;
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| Stop::Failed(format!("{} → {}: {e}", from.display(), to.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_changed_on_its_line_only() {
        let text = "a\nconst MARK: i64 = 0;\nb\n";
        assert_eq!(
            with_mark(text, 17).as_deref(),
            Some("a\nconst MARK: i64 = 17;\nb\n")
        );
        assert_eq!(with_mark("nothing", 1), None);
        for (_, _, file) in BUILD_SETS {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("minimal")
                .join(file);
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(with_mark(&source, 1).is_some(), "{file}");
        }
    }

    #[test]
    fn the_crates_compiled_are_read_from_the_log() {
        let log = "   Compiling serde v1.0.229\n   Compiling prep-reglages-formats-minimal v0.0.0 (/x)\n    Finished `dev`";
        assert_eq!(compiled(log), vec!["serde", MINIMAL_PROGRAM]);
    }

    #[test]
    fn the_pinned_profiles_are_those_of_the_root_and_of_the_projects() {
        let read = |path: &str| {
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
                .unwrap_or_default()
        };
        let section = |manifest: &str, header: &str| -> Vec<(String, String)> {
            manifest
                .split(&format!("{header}\n"))
                .nth(1)
                .and_then(|rest| rest.split("\n[").next())
                .unwrap_or("")
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim())
                .filter(|l| !l.is_empty())
                .filter_map(|l| l.split_once(" = "))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect()
        };
        let root = read("../../Cargo.toml");
        for (header, pinned, prefix) in [
            ("[profile.release]", &PINNED_RELEASE[..], "profile.release."),
            ("[profile.dev]", &PINNED_DEV[..], "profile.dev."),
            (
                "[profile.dev.package.\"*\"]",
                &PINNED_DEV[..],
                "profile.dev.package.\"*\".",
            ),
        ] {
            let of_root = section(&root, header);
            assert!(of_root.len() >= 2, "{header}");
            for manifest in ["work/Cargo.toml", "minimal/Cargo.toml"] {
                let ours = section(&read(manifest), header);
                if manifest.starts_with("work") && header != "[profile.release]" {
                    continue;
                }
                assert_eq!(ours, of_root, "{manifest} {header}");
            }
            for (key, value) in of_root {
                if key == "strip" {
                    continue;
                }
                let given = pinned
                    .iter()
                    .find_map(|s| s.strip_prefix(&format!("{prefix}{key}=")));
                assert_eq!(given, Some(value.as_str()), "{header} {key}");
            }
        }
    }

    #[test]
    fn the_root_files_of_the_copy_exist() {
        for file in ROOT_FILES {
            assert!(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(file)
                    .is_file(),
                "{file}"
            );
        }
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let compiled = |m2: bool, span: bool, debug: bool| {
            json!({
                "target_features": { "bf16": m2, "i8mm": m2 },
                "kdl_span": span,
                "debug_assertions": debug,
            })
        };
        let (base, span) = (&VARIANTS[0], &VARIANTS[1]);
        assert!(built_as_asked(base, &compiled(true, false, false)));
        assert!(built_as_asked(span, &compiled(true, true, false)));
        assert!(!built_as_asked(base, &compiled(true, true, false)));
        assert!(!built_as_asked(span, &compiled(true, false, false)));
        assert!(!built_as_asked(base, &compiled(false, false, false)));
        assert!(!built_as_asked(base, &compiled(true, false, true)));
        assert!(!built_as_asked(base, &json!({})));
    }

    #[test]
    fn the_environment_is_refused_or_recorded() {
        let vars = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert_eq!(
            sort_environment(vars(&[("SDKROOT", "/sdk"), ("PATH", "/bin")]))
                .map(|m| m.keys().cloned().collect::<Vec<_>>()),
            Ok(vec!["SDKROOT".to_owned()])
        );
        assert_eq!(
            sort_environment(vars(&[("RUSTFLAGS", ""), ("CARGO_TARGET_DIR", "/t")])),
            Err(vec!["CARGO_TARGET_DIR".to_owned(), "RUSTFLAGS".to_owned()])
        );
    }

    /// What `xtask/src/provenance.rs` records and this bench neither refuses nor records: the
    /// C tools of a build script and their flags, the jobs shared with another build tool, and
    /// Cargo's own log. Nothing here builds C or runs a build tool beside Cargo.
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

    #[test]
    fn the_variable_lists_follow_xtask() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/src/provenance.rs");
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(!source.is_empty(), "{}", path.display());
        let prefixes = bench_runner::listed_in_source(&source, "RECORDED_VARIABLE_PREFIXES");
        assert_eq!(
            prefixes,
            Some(BUILD_CHANGING_PREFIXES.map(str::to_owned).to_vec())
        );
        let theirs =
            bench_runner::listed_in_source(&source, "RECORDED_VARIABLES").unwrap_or_default();
        assert!(theirs.len() > 10, "{theirs:?}");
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

    #[test]
    fn the_builds_take_turns_and_share_the_samples() {
        assert_eq!(variant_order(2, 0).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(variant_order(2, 1).collect::<Vec<_>>(), vec![1, 0]);
        assert_eq!((0..3).map(|r| samples_of_run(30, 3, r)).sum::<u64>(), 30);
        assert_eq!(
            (0..4).map(|r| samples_of_run(30, 4, r)).collect::<Vec<_>>(),
            vec![8, 8, 7, 7]
        );
    }

    #[test]
    fn the_way_back_to_the_root_matches_the_folder_of_the_program() {
        assert_eq!(
            WORK_TO_ROOT.split('/').count(),
            Path::new(WORK).components().count()
        );
    }

    #[test]
    fn a_level_and_the_profile_are_given_by_config() {
        let args = work_build_args(&VARIANTS[1]);
        let line = command_line(&args);
        assert!(line.contains(
            "--config 'target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
        assert!(line.ends_with("--features kdl-span"));
        let dev = minimal_build_args("json", false, Path::new("/t"));
        assert_eq!(
            dev.iter().filter(|a| *a == "--config").count(),
            PINNED_DEV.len()
        );
        assert!(!dev.contains(&"--release".to_owned()));
        let release = minimal_build_args("", true, Path::new("/t"));
        assert_eq!(
            release.iter().filter(|a| *a == "--config").count(),
            PINNED_RELEASE.len()
        );
        assert!(!release.contains(&"--features".to_owned()));
    }
}
