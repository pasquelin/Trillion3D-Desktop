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
//! - it builds the measured program (`work/`) three times: without and with the `span` option
//!   of kdl, the parser of TOML with its `simd` option (the chain the engine links), then
//!   without that option, for information; at the level of the reference machine, the release
//!   profile restated by `--config`, and checks each build;
//! - it copies the minimal program (`minimal/`) into a scratch folder outside the repository,
//!   with the toolchain file and the Cargo configuration of the root, and builds it there in
//!   release twice per set of candidates, with and without the common part of the standard
//!   library, for its size (F6);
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
//! | `T3DD_PREP_REGLAGES_FORMATS_SCRATCH` | the system's temporary folder | folder of the builds of F5 and F6, in its `t3dd-prep-reglages-formats`; outside the repository |

mod summary;

use bench_runner::{
    Bench, Context, Resolved, Stop, command_line, in_repository, output_of, resolved, setting_text,
    text_in, whole_setting,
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

/// The option of the parser of TOML the engine links (`toml_parser/simd`): on in the main
/// measure, off in the variant published beside it without a verdict.
const SIMD: &str = "simd";

const VARIANTS: [Variant; 3] = [
    // Every candidate, kdl without its positions, the parser of TOML with `simd`.
    Variant {
        name: "base",
        features: "simd",
    },
    // kdl with its positions, `toml_edit` beside it.
    Variant {
        name: "kdl-span",
        features: "simd,kdl-span",
    },
    // Every candidate, the parser of TOML without `simd`: for information, no rule reads it.
    Variant {
        name: "no-simd",
        features: "",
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
const CARGO_CONFIG: &str = ".cargo/config.toml";
const ROOT_FILES: [&str; 2] = ["rust-toolchain.toml", CARGO_CONFIG];
/// The programs the bench runs, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[PROGRAM, MINIMAL_PROGRAM];
/// The level of the reference machine, for the timed program (an M2 Max).
const CPU: &str = "apple-m2";
/// The folder of the bench in the scratch folder, its run folders `run-<pid>` in it, and the
/// file that marks a run folder as one of this bench's: only a marked folder is removed.
const SCRATCH_FOLDER: &str = "t3dd-prep-reglages-formats";
const RUN_PREFIX: &str = "run-";
const RUN_MARKER: &str = ".prep-reglages-formats-run";
/// The common part of the standard library of the minimal program (F6), an option of its own.
const COMMON_STD: &str = "common-std";

/// The sets of candidates of F5, each with the file of the minimal program that holds its
/// `MARK`, the line an incremental build changes.
/// `toml_edit` and `toml` with the parser's `simd`, the chain the engine links; `toml_edit`
/// also without it, for information.
const BUILD_SETS: [(&str, &str, &str); 8] = [
    ("none", "", "src/main.rs"),
    ("serde_json", "json", "src/with_json.rs"),
    ("toml_edit", "toml-edit,simd", "src/with_toml_edit.rs"),
    ("toml_edit-no-simd", "toml-edit", "src/with_toml_edit.rs"),
    ("toml", "toml,simd", "src/with_toml.rs"),
    ("ron", "ron", "src/with_ron.rs"),
    ("kdl", "kdl", "src/with_kdl.rs"),
    ("kdl-span", "kdl-span", "src/with_kdl.rs"),
];
/// The sets of candidates of F6: `serde_json` alone, then with each candidate (the first three
/// are the demand's; the others are written for information, `toml_edit` without the parser's
/// `simd` among them).
const SIZE_SETS: [(&str, &str); 8] = [
    ("serde_json", "json"),
    ("serde_json+toml_edit", "json,toml-edit,simd"),
    ("serde_json+kdl", "json,kdl"),
    ("serde_json+toml_edit-no-simd", "json,toml-edit"),
    ("serde_json+kdl-span", "json,kdl-span"),
    ("serde_json+toml", "json,toml,simd"),
    ("serde_json+ron", "json,ron"),
    ("none", ""),
];

/// The two builds of each set of F6: with the common part of the standard library, and
/// without it: the option each adds to the set.
const BASES: [(&str, Option<&str>); 2] = [
    (summary::F6_INFORMATION_BASE, Some(COMMON_STD)),
    (summary::F6_JUDGED_BASE, None),
];

/// The release profile of `work/Cargo.toml` and `minimal/Cargo.toml`, given again by
/// `--config`: a configuration file of Cargo would change it otherwise, while `--config`
/// comes before every file. `strip` with the others: F6 reads a size, which it changes.
const PINNED_RELEASE: [&str; 8] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.strip=\"symbols\"",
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
    /// The bench's own folder in the scratch folder, and the folders making it makes.
    scratch: Resolved,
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

/// The run folder in the bench's folder, removed when dropped, whatever the end of the run;
/// then the bench's folder when nothing else is left there, and the folders that making it
/// made, while they are empty.
struct RunFolder {
    run: PathBuf,
    bench: Resolved,
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.run)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!(
                "prep-reglages-formats: could not remove {}: {e}",
                bench_runner::hide_personal(&self.run.display().to_string())
            );
        }
        // The bench's own folder, when nothing else is left in it.
        let _ = std::fs::remove_dir(&self.bench.folder);
        self.bench.remove_made();
    }
}

#[derive(Default)]
struct PrepReglagesFormats {
    params: Option<Params>,
    run_folder: Option<RunFolder>,
    removed_left_runs: Vec<String>,
    versions: Value,
    toolchain: Value,
    /// The level the minimal program is built at (F5, F6).
    floor_cpu: String,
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

/// The fewest keys of C4: two values of each kind, one with a comment at the end of its line
/// and one without, as the edit checks of F4 need (`EDIT_KEYS_LEAST` of `work/src/data.rs`,
/// held equal by a test).
const EDIT_KEYS_LEAST: u64 = 12;

/// The setting of the scratch folder.
const SCRATCH_SETTING: &str = "T3DD_PREP_REGLAGES_FORMATS_SCRATCH";

/// The bench's own folder in the scratch folder `given` (absolute), as the system will resolve
/// it (bench/shared, `resolved`): refused with a `..` after a folder not made yet, or inside the
/// repository. The bench's folder is the one compared, the one the bench makes and works in:
/// a link of that name in the scratch folder could lead into the repository.
fn bench_folder(root: &Path, given: &Path) -> Result<Resolved, Stop> {
    let own = resolved(&given.join(SCRATCH_FOLDER))
        .map_err(|e| Stop::Usage(format!("{SCRATCH_SETTING}: {e}")))?;
    if in_repository(root, &own.folder) {
        return Err(Stop::Usage(format!(
            "{SCRATCH_SETTING} must be outside the repository, not {}",
            given.display()
        )));
    }
    Ok(own)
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
    let scratch = match setting_text(SCRATCH_SETTING)? {
        Some(path) => PathBuf::from(path),
        None => std::env::temp_dir(),
    };
    let absolute = if scratch.is_absolute() {
        scratch
    } else {
        std::env::current_dir()
            .map_err(|e| Stop::Failed(e.to_string()))?
            .join(scratch)
    };
    let own = bench_folder(root, &absolute)?;
    Ok(Params {
        flat_sizes,
        profiles: whole_setting("T3DD_PREP_REGLAGES_FORMATS_PROFILES", 50, 1)?,
        profile_keys: whole_setting("T3DD_PREP_REGLAGES_FORMATS_PROFILE_KEYS", 200, 1)?,
        user_keys: whole_setting("T3DD_PREP_REGLAGES_FORMATS_USER_KEYS", 200, 6)?,
        edit_keys: whole_setting(
            "T3DD_PREP_REGLAGES_FORMATS_EDIT_KEYS",
            1000,
            EDIT_KEYS_LEAST,
        )?,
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
        scratch: own,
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
        "--no-default-features",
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

/// `features`, a list of options, with `option` added when there is one.
fn with_option(features: &str, option: Option<&str>) -> String {
    match option {
        Some(o) if features.is_empty() => o.to_owned(),
        Some(o) => format!("{features},{o}"),
        None => features.to_owned(),
    }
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
/// reference machine, the `span` option of kdl and the `simd` option of the parser of TOML as
/// asked, no debug assertions.
fn built_as_asked(variant: &Variant, compiled: &Value) -> bool {
    let has = |option: &str| variant.features.split(',').any(|f| f == option);
    compiled["target_features"]["bf16"] == json!(true)
        && compiled["target_features"]["i8mm"] == json!(true)
        && compiled["kdl_span"] == json!(has("kdl-span"))
        && compiled["toml_parser_simd"] == json!(has(SIMD))
        && compiled["debug_assertions"] == json!(false)
}

/// The order of the builds in run `run`: A, B, C, then B, C, A…
fn variant_order(count: usize, run: usize) -> impl Iterator<Item = usize> {
    (0..count).map(move |k| (k + run) % count)
}

/// The samples of a run of `total` split over `runs`.
fn samples_of_run(total: u64, runs: u64, run: u64) -> u64 {
    total / runs + u64::from(run < total % runs)
}

/// The run folders an interrupted run left in `own`, the bench's folder in the scratch folder:
/// this bench holds the machine's lock, no other run of it is going on. Only a folder that
/// holds the marker of a run is removed.
fn remove_left_runs(own: &Path) -> Result<Vec<String>, Stop> {
    let mut removed = Vec::new();
    let Ok(entries) = std::fs::read_dir(own) else {
        return Ok(removed);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if name.starts_with(RUN_PREFIX) && path.join(RUN_MARKER).is_file() {
            std::fs::remove_dir_all(&path).map_err(failed_at(&path))?;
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

/// The failure of a file operation on `path`.
fn failed_at(path: &Path) -> impl FnOnce(std::io::Error) -> Stop + '_ {
    move |e| Stop::Failed(format!("{}: {e}", path.display()))
}

/// `text` read as JSON.
fn parsed(text: &str) -> Result<Value, Stop> {
    serde_json::from_str(text).map_err(|e| Stop::Failed(e.to_string()))
}

/// The JSON file at `path`; a failure names it.
fn read_json(path: &Path) -> Result<Value, Stop> {
    let text = std::fs::read_to_string(path).map_err(failed_at(path))?;
    serde_json::from_str(&text).map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))
}

/// The level the minimal program is built at: the `target-cpu` of the root's
/// `.cargo/config.toml`, which its copy takes; its comments left out.
fn floor_cpu(config: &str) -> Option<&str> {
    config
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .find_map(|l| Some(l.split_once("target-cpu=")?.1.split_once('"')?.0))
}

/// The sizes of the sections of the program at `path`, segment by segment, as `size -m` gives
/// them (bytes, sections filled with zeros left out: they take no room in the file); and their
/// total.
fn section_sizes(path: &Path) -> Result<(Map<String, Value>, u64), Stop> {
    let text = output_of("size", Command::new("size").arg("-m").arg(path)).map_err(Stop::Failed)?;
    let sizes = sections_of(&text);
    let total = sizes.values().filter_map(Value::as_u64).sum();
    Ok((sizes, total))
}

/// The bytes of the sections of each segment, in the output of `size -m`.
fn sections_of(text: &str) -> Map<String, Value> {
    let mut bytes_of = std::collections::BTreeMap::<&str, u64>::new();
    let mut segment = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Segment ") {
            segment = rest.split(':').next();
        } else if let (Some(segment), Some(rest)) =
            (segment, line.trim_start().strip_prefix("Section "))
        {
            let Some((_, value)) = rest.split_once(": ") else {
                continue;
            };
            if value.contains("zerofill") {
                continue;
            }
            let bytes = value
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or_default();
            *bytes_of.entry(segment).or_default() += bytes;
        }
    }
    bytes_of
        .into_iter()
        .map(|(segment, bytes)| (segment.to_owned(), json!(bytes)))
        .collect()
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
            .map(|f| f.run.as_path())
            .ok_or_else(|| Stop::Failed("no run folder".into()))
    }

    /// The copy of the minimal program in the run folder.
    fn minimal_copy(&self) -> Result<PathBuf, Stop> {
        Ok(self.run_folder()?.join("minimal"))
    }

    /// F6: the minimal program built in release twice per set, with and without the common part
    /// of the standard library, all builds in one build folder (the dependencies of the sets
    /// built once); after each build, its size and the sizes of its sections, and a run of it
    /// on the user file in each format.
    fn sizes(&self, loads: &Path) -> Result<Value, Stop> {
        let copy = self.minimal_copy()?;
        let target = self.run_folder()?.join("f6");
        let program = target.join("release").join(MINIMAL_PROGRAM);
        let mut sets = Vec::new();
        for (set, features) in SIZE_SETS {
            let mut of_set = json!({ "set": set, "features": features });
            for (base, common) in BASES {
                eprintln!("prep-reglages-formats: F6, release build of {set}, {base}");
                let features = with_option(features, common);
                timed_build(&copy, &minimal_build_args(&features, true, &target))?;
                let bytes = std::fs::metadata(&program)
                    .map_err(failed_at(&program))?
                    .len();
                let (sections, section_bytes) = section_sizes(&program)?;
                let printed = output_of(MINIMAL_PROGRAM, Command::new(&program).arg(loads))
                    .map_err(Stop::Failed)?;
                of_set[base] = json!({
                    "features": features,
                    "bytes": bytes,
                    "section_bytes": section_bytes,
                    "section_bytes_by_segment": sections,
                    "output_bytes": printed.len(),
                    "build": format!(
                        "(cd <minimal copy> && cargo {})",
                        command_line(&minimal_build_args(&features, true, Path::new("<target>")))
                    ),
                });
            }
            sets.push(of_set);
        }
        for (base, _) in BASES {
            let alone = sets
                .iter()
                .find(|s| s["set"] == "serde_json")
                .map(|s| (s[base]["bytes"].as_u64(), s[base]["section_bytes"].as_u64()));
            let Some((Some(alone), Some(alone_sections))) = alone else {
                continue;
            };
            for s in &mut sets {
                let one = &mut s[base];
                if let (Some(bytes), Some(sections)) =
                    (one["bytes"].as_u64(), one["section_bytes"].as_u64())
                {
                    one["bytes_added_to_serde_json_alone"] = json!(bytes as i64 - alone as i64);
                    one["section_bytes_added_to_serde_json_alone"] =
                        json!(sections as i64 - alone_sections as i64);
                }
            }
        }
        Ok(json!({
            "cpu": self.floor_cpu,
            "size": "bytes: the length of the file, which the linker lays out in whole pages of 16 KiB; section_bytes: the sections of its segments, from `size -m`, to the byte",
            (summary::F6_JUDGED_BASE): "each set does only its candidates' work: against serde_json alone, the letter of the demand, which the rule 2 reads",
            (summary::F6_INFORMATION_BASE): "each set also does what a game already takes from the standard library (a float read and written as text, a hash map with a random seed): for information, no rule reads these",
            "sets": sets,
        }))
    }

    /// F5: the cold and the incremental builds of each set, in rounds whose order is drawn
    /// again each time; the first rounds are the warm-up, not kept.
    fn build_times(&self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let copy = self.minimal_copy()?;
        // The kept build times of each set, in ms.
        let mut cold: Vec<Vec<f64>> = vec![Vec::new(); BUILD_SETS.len()];
        let mut incremental: Vec<Vec<f64>> = vec![Vec::new(); BUILD_SETS.len()];
        let mut crates: Vec<usize> = vec![0; BUILD_SETS.len()];
        let mut order: Vec<usize> = (0..BUILD_SETS.len()).collect();
        let f5 = self.run_folder()?.join("f5");
        let mut draw = Order(p.seed ^ 0xf5);
        let mut mark = 0u64;
        let rounds = p.build_warmup + p.build_samples;
        let mut conditions_after_rounds = Vec::new();
        for round in 0..rounds {
            eprintln!("prep-reglages-formats: F5, round {} of {rounds}", round + 1);
            for k in (1..order.len()).rev() {
                order.swap(k, draw.below(k + 1));
            }
            for &k in &order {
                let (set, features, file) = BUILD_SETS[k];
                let target = f5.join(set);
                if target.exists() {
                    std::fs::remove_dir_all(&target).map_err(failed_at(&target))?;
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
                    cold[k].push(seconds * 1e3);
                    crates[k] = built.len();
                }
                mark += 1;
                let path = copy.join(file);
                let text = std::fs::read_to_string(&path).map_err(failed_at(&path))?;
                let changed = with_mark(&text, mark)
                    .ok_or_else(|| Stop::Failed(format!("{file}: no MARK")))?;
                std::fs::write(&path, changed).map_err(failed_at(&path))?;
                let (seconds, log) = timed_build(&copy, &args)?;
                if compiled(&log) != [MINIMAL_PROGRAM] {
                    return Err(Stop::Failed(format!(
                        "F5 {set}: the incremental build compiled something else than the program:\n{log}"
                    )));
                }
                if keep {
                    incremental[k].push(seconds * 1e3);
                }
            }
            conditions_after_rounds.push(json!({
                "round": round,
                "kept": round >= p.build_warmup,
                "conditions": context.machine.conditions(),
            }));
        }
        let sets: Vec<Value> = BUILD_SETS
            .iter()
            .enumerate()
            .map(|(k, (set, features, file))| {
                json!({
                    "set": set,
                    "features": features,
                    "changed_file": file,
                    "crates_compiled_cold": crates[k],
                    "cold_ms": summary::statistics(&cold[k]),
                    "incremental_ms": summary::statistics(&incremental[k]),
                    "cold_samples_ms": cold[k],
                    "incremental_samples_ms": incremental[k],
                    "build": format!(
                        "(cd <minimal copy> && cargo {})",
                        command_line(&minimal_build_args(features, false, Path::new("<target>")))
                    ),
                })
            })
            .collect();
        Ok(json!({
            "cpu": self.floor_cpu,
            "profile": "dev (the root's [profile.dev] and [profile.dev.package.\"*\"], restated)",
            "cold": "an empty build folder; the sources of the dependencies already in Cargo's cache, never fetched",
            "incremental": "the MARK line of the candidate's file changed, right after the cold build",
            "rounds_of_warmup": p.build_warmup,
            "sets": sets,
            "conditions_after_each_round": conditions_after_rounds,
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
    let metadata = parsed(&metadata)?;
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
            "scratch": bench_runner::hide_personal(&p.scratch.folder.display().to_string()),
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let p = self.params()?;
        // The bench's folder in the scratch folder: its run folder, marked, removed at the end
        // whatever happens; the run folders an interrupted run left, removed first.
        let bench = p.scratch.clone();
        let own = bench.folder.clone();
        let folder = own.join(format!("{RUN_PREFIX}{}", std::process::id()));
        // Kept before anything is made, so that the folders made are removed at the end even if
        // a step below fails.
        self.run_folder = Some(RunFolder {
            run: folder.clone(),
            bench,
        });
        std::fs::create_dir_all(&own).map_err(failed_at(&own))?;
        self.removed_left_runs = remove_left_runs(&own)?;
        std::fs::create_dir_all(&folder).map_err(failed_at(&folder))?;
        let marker = folder.join(RUN_MARKER);
        std::fs::write(&marker, "").map_err(failed_at(&marker))?;

        let work = root.join(WORK);
        let minimal = root.join(MINIMAL);
        let mut versions = Map::new();
        versions.insert("work".into(), resolved_versions(&work)?);
        versions.insert("minimal".into(), resolved_versions(&minimal)?);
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
            std::fs::write(&log, &text).map_err(failed_at(&log))?;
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
            let compiled = parsed(&described)?;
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
        text_in(&minimal, "cargo", &["fetch", "--locked"]).map_err(Stop::Failed)?;
        let copy = self.minimal_copy()?;
        for file in ["Cargo.toml", "Cargo.lock"] {
            copy_file(&minimal.join(file), &copy.join(file))?;
        }
        let sources_folder = minimal.join("src");
        let sources = std::fs::read_dir(&sources_folder).map_err(failed_at(&sources_folder))?;
        for entry in sources.flatten() {
            copy_file(&entry.path(), &copy.join("src").join(entry.file_name()))?;
        }
        for file in ROOT_FILES {
            copy_file(&root.join(file), &copy.join(file))?;
        }
        let config = copy.join(CARGO_CONFIG);
        let config = std::fs::read_to_string(&config).map_err(failed_at(&config))?;
        self.floor_cpu = floor_cpu(&config)
            .ok_or_else(|| Stop::Failed(format!("{CARGO_CONFIG}: no target-cpu")))?
            .to_owned();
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
        std::fs::create_dir_all(&loads).map_err(failed_at(&loads))?;
        let written = output_of(
            PROGRAM,
            Command::new(work_program(root, &VARIANTS[0]))
                .args(["loads", &self.params()?.work_settings(1, 0)])
                .arg(&loads),
        )
        .map_err(Stop::Failed)?;
        self.loads = parsed(&written)?;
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
            let mut result = read_json(&output)?;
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
            faults.push((variant.name.to_owned(), read_json(&output)?));
        }

        let build_times = self.build_times(context)?;

        let comparisons: Vec<Value> = VARIANTS
            .iter()
            .zip(&merged)
            .filter_map(|(v, r)| r.as_ref().map(|r| summary::compare(v.name, r)))
            .flatten()
            .collect();
        let rules = summary::rules(
            [merged[0].as_ref(), merged[1].as_ref(), merged[2].as_ref()],
            &faults,
            &self.sizes,
            &comparisons,
            p.user_keys,
        );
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
        std::fs::create_dir_all(parent).map_err(failed_at(parent))?;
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

    /// The lines of the table `header` of `manifest`, comments and blank lines left out.
    fn table(manifest: &str, header: &str) -> Vec<String> {
        manifest
            .split(&format!("\n{header}\n"))
            .nth(1)
            .unwrap_or("")
            .lines()
            .take_while(|l| !l.starts_with('['))
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(ToOwned::to_owned)
            .collect()
    }

    /// The options of a build, sorted.
    fn options(set: &str) -> Vec<String> {
        let mut all: Vec<String> = set
            .split(',')
            .map(str::trim)
            .filter(|o| !o.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        all.sort();
        all
    }

    /// The default options a `[features]` table names, sorted.
    fn defaults(features: &[String]) -> Vec<String> {
        let line = features
            .iter()
            .find_map(|l| l.strip_prefix("default = "))
            .unwrap_or("");
        options(&line.replace(['[', ']', '"'], ""))
    }

    #[test]
    fn the_build_with_kdl_positions_is_checked_as_the_bench_builds_it() {
        let read = |path: &str| {
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
                .unwrap_or_default()
        };
        let (work, span) = (read("work/Cargo.toml"), read("work-kdl-span/Cargo.toml"));
        let variant = |name: &str| {
            VARIANTS
                .iter()
                .find(|v| v.name == name)
                .map_or_else(Vec::new, |v| options(v.features))
        };
        // The same sources, edition, toolchain, dependencies, options and lints as the
        // measured program.
        assert!(span.contains("\npath = \"../work/src/main.rs\"\n"));
        let package = |manifest: &str| -> Vec<String> {
            table(manifest, "[package]")
                .into_iter()
                .filter(|l| l.starts_with("edition = ") || l.starts_with("rust-version = "))
                .collect()
        };
        assert_eq!(package(&work).len(), 2);
        assert_eq!(package(&span), package(&work));
        for header in [
            "[dependencies]",
            "[lints.rust]",
            "[lints.clippy]",
            "[lints.cargo]",
        ] {
            assert!(!table(&work, header).is_empty(), "{header}");
            assert_eq!(table(&span, header), table(&work, header), "{header}");
        }
        let without_default = |manifest: &str| -> Vec<String> {
            table(manifest, "[features]")
                .into_iter()
                .filter(|l| !l.starts_with("default = "))
                .collect()
        };
        assert_eq!(without_default(&span), without_default(&work));
        // The checks build each project with its defaults: those of the measured program are
        // the build `base`, those of this one the build `kdl-span`.
        assert_eq!(defaults(&table(&work, "[features]")), variant("base"));
        assert_eq!(defaults(&table(&span, "[features]")), variant("kdl-span"));
        assert_eq!(VARIANTS.len(), 3);
        // The build `no-simd` compiles no item the build `base` does not: no source of the
        // measured program, in any of its folders, names the parser's option but through
        // `cfg!(…)`, a value both builds compile.
        let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("work/src")];
        let mut read_sources = 0;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap_or_default();
                read_sources += 1;
                let named = source.matches("feature = \"simd\"").count();
                let as_a_value = source.matches("cfg!(feature = \"simd\")").count();
                assert_eq!(named, as_a_value, "{}", path.display());
            }
        }
        assert!(read_sources > 0);
        assert!(variant("no-simd").is_empty());
        // The same locked versions.
        let lock = |path: &str| {
            read(path).replace(
                "prep-reglages-formats-work-kdl-span",
                "prep-reglages-formats-work",
            )
        };
        assert!(!lock("work/Cargo.lock").is_empty());
        assert_eq!(lock("work-kdl-span/Cargo.lock"), lock("work/Cargo.lock"));
    }

    #[test]
    fn the_least_keys_of_the_edit_file_are_those_of_the_measured_program() {
        assert_eq!(
            bench_runner::whole_in_source(include_str!("../work/src/data.rs"), "EDIT_KEYS_LEAST"),
            Some(EDIT_KEYS_LEAST)
        );
    }

    #[test]
    fn the_folder_of_the_bench_is_the_one_compared_with_the_repository() {
        let base =
            std::env::temp_dir().join(format!("{SCRATCH_FOLDER}-test-own-{}", std::process::id()));
        let (repo, given) = (base.join("repo"), base.join("given"));
        let made = std::fs::create_dir_all(&repo)
            .and_then(|()| std::fs::create_dir_all(&given))
            .and_then(|()| std::os::unix::fs::symlink(&repo, given.join(SCRATCH_FOLDER)));
        // The scratch folder is outside, its bench folder a link into the repository.
        let through_a_link = bench_folder(&repo, &given).is_err();
        let elsewhere = bench_folder(&repo, &base.join("other"));
        let canonical_base = base.canonicalize();
        let _ = std::fs::remove_dir_all(&base);
        assert!(made.is_ok(), "{made:?}");
        assert!(through_a_link);
        assert_eq!(
            elsewhere.ok().map(|r| r.folder),
            canonical_base
                .ok()
                .map(|b| b.join("other").join(SCRATCH_FOLDER))
        );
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
                if manifest.starts_with("work") && header != "[profile.release]" {
                    continue;
                }
                let ours = section(&read(manifest), header);
                assert_eq!(ours, of_root, "{manifest} {header}");
            }
            for (key, value) in of_root {
                let given = pinned
                    .iter()
                    .find_map(|s| s.strip_prefix(&format!("{prefix}{key}=")));
                assert_eq!(given, Some(value.as_str()), "{header} {key}");
            }
        }
    }

    #[test]
    fn the_level_of_the_minimal_program_is_the_floor_of_the_root() {
        let config = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(CARGO_CONFIG),
        )
        .unwrap_or_default();
        assert_eq!(floor_cpu(&config), Some("apple-m1"));
        assert_eq!(floor_cpu("# \"target-cpu=apple-m2\"\nx = 1\n"), None);
    }

    #[test]
    fn the_sections_are_read_segment_by_segment() {
        let text = "Segment __PAGEZERO: 4294967296 (zero fill) \nSegment __TEXT: 32768\n\tSection __text: 15384\n\tSection __const: 269\n\ttotal 15653\nSegment __DATA: 16384\n\tSection __data: 32\n\tSection __bss: 344 (zerofill)\n\ttotal 376\nSegment __LINKEDIT: 32768\ntotal 4295065600\n";
        let sections = sections_of(text);
        assert_eq!(sections.get("__TEXT"), Some(&json!(15653)));
        assert_eq!(sections.get("__DATA"), Some(&json!(32)));
        assert_eq!(sections.len(), 2);
    }

    #[test]
    fn an_option_is_added_to_a_set() {
        assert_eq!(with_option("", Some(COMMON_STD)), COMMON_STD);
        assert_eq!(with_option("json", Some(COMMON_STD)), "json,common-std");
        assert_eq!(with_option("json", None), "json");
    }

    #[test]
    fn only_the_marked_run_folders_are_removed() {
        let own =
            std::env::temp_dir().join(format!("{SCRATCH_FOLDER}-test-{}", std::process::id()));
        let (marked, unmarked) = (own.join("run-1"), own.join("run-2"));
        let made = std::fs::create_dir_all(&marked)
            .and_then(|()| std::fs::create_dir_all(&unmarked))
            .and_then(|()| std::fs::write(marked.join(RUN_MARKER), ""));
        assert!(made.is_ok(), "{made:?}");
        let removed = remove_left_runs(&own).map_err(|_| ());
        let kept = unmarked.is_dir();
        let _ = std::fs::remove_dir_all(&own);
        assert_eq!(removed, Ok(vec!["run-1".to_owned()]));
        assert!(kept);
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
        let compiled = |m2: bool, span: bool, simd: bool, debug: bool| {
            json!({
                "target_features": { "bf16": m2, "i8mm": m2 },
                "kdl_span": span,
                "toml_parser_simd": simd,
                "debug_assertions": debug,
            })
        };
        let (base, span, no_simd) = (&VARIANTS[0], &VARIANTS[1], &VARIANTS[2]);
        assert!(built_as_asked(base, &compiled(true, false, true, false)));
        assert!(built_as_asked(span, &compiled(true, true, true, false)));
        assert!(built_as_asked(
            no_simd,
            &compiled(true, false, false, false)
        ));
        assert!(!built_as_asked(base, &compiled(true, true, true, false)));
        assert!(!built_as_asked(base, &compiled(true, false, false, false)));
        assert!(!built_as_asked(
            no_simd,
            &compiled(true, false, true, false)
        ));
        assert!(!built_as_asked(span, &compiled(true, false, true, false)));
        assert!(!built_as_asked(base, &compiled(false, false, true, false)));
        assert!(!built_as_asked(base, &compiled(true, false, true, true)));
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
        assert!(line.ends_with("--features simd,kdl-span"));
        assert!(line.contains("--no-default-features"));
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
        assert!(release.contains(&"profile.release.strip=\"symbols\"".to_owned()));
        assert!(!release.contains(&"--features".to_owned()));
    }
}
