//! The command of the preparatory bench `prep-memoire`: the global allocators, the arenas of a
//! task, the pools, the clock, the reading of the memory pressure, the counting allocators, the
//! hash tables and the queues of a log, compared on the reference machine (README.md of the
//! bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own:
//!
//! - it reads and checks every setting before anything is built ([`SETTINGS`]);
//! - it refuses an environment that would change a build behind the bench's level and profile,
//!   or change an allocator while it runs;
//! - it builds the loads (`kernels/`) once per global allocator, each in a build folder of its
//!   own, at the level `apple-m2`, the release profile restated by `--config`, and checks that
//!   each build runs the allocator, the level and the options asked for;
//! - it runs each build several times, the builds in turn (A, B, C…, then B, C, …, A), with the
//!   conditions of the machine read between two launches; the readings of A5 and A6 are made in
//!   processes of their own, fresh;
//! - it merges the samples of every launch of a build, computes their statistics, and the
//!   comparisons the demand's questions read.

use bench_runner::{Bench, Context, Stop, command_line, output_of, setting_text, text_in};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// One build of the loads: one global allocator.
struct Variant {
    name: &'static str,
    /// The feature of `kernels/Cargo.toml` that chooses its allocator; empty for the system's.
    feature: &'static str,
    /// The parts it runs, A5 and A6 in processes of their own.
    parts: &'static [&'static str],
    /// A build whose allocator counts (part E): its threads for A1 are the counting ones.
    counting: bool,
    /// The major version of mimalloc it must run, when it runs mimalloc.
    mimalloc_major: Option<u32>,
}

const ALLOCATOR_PARTS: &[&str] = &["A1", "A2", "A3", "A4", "A5", "A6"];
const COUNTING_PARTS: &[&str] = &["A1", "B", "D2", "E"];

const VARIANTS: [Variant; 8] = [
    Variant {
        name: "system",
        feature: "",
        parts: ALLOCATOR_PARTS,
        counting: false,
        mimalloc_major: None,
    },
    Variant {
        name: "mimalloc3",
        feature: "mimalloc3",
        parts: &[
            "A1", "A2", "A3", "A4", "A5", "A6", "B", "C", "D1", "D2", "F", "G",
        ],
        counting: false,
        mimalloc_major: Some(3),
    },
    Variant {
        name: "mimalloc2",
        feature: "mimalloc2",
        parts: ALLOCATOR_PARTS,
        counting: false,
        mimalloc_major: Some(2),
    },
    Variant {
        name: "snmalloc",
        feature: "snmalloc",
        parts: ALLOCATOR_PARTS,
        counting: false,
        mimalloc_major: None,
    },
    Variant {
        name: "jemalloc",
        feature: "jemalloc",
        parts: ALLOCATOR_PARTS,
        counting: false,
        mimalloc_major: None,
    },
    Variant {
        name: "count-cap",
        feature: "count-cap",
        parts: COUNTING_PARTS,
        counting: true,
        mimalloc_major: Some(3),
    },
    Variant {
        name: "count-stats-alloc",
        feature: "count-stats-alloc",
        parts: COUNTING_PARTS,
        counting: true,
        mimalloc_major: None,
    },
    Variant {
        name: "count-allocation-counter",
        feature: "count-allocation-counter",
        parts: COUNTING_PARTS,
        counting: true,
        mimalloc_major: None,
    },
];

/// Every part, in the order of the demand.
const ALL_PARTS: [&str; 13] = [
    "A1", "A2", "A3", "A4", "A5", "A6", "B", "C", "D1", "D2", "E", "F", "G",
];

/// The modes of A5: the process sleeps between its readings, or keeps allocating a little.
const A5_MODES: [&str; 2] = ["idle", "active"];

/// The folder of the loads, relative to the root, and the build folders relative to it.
const KERNELS: &str = "bench/prep-memoire/kernels";
const KERNELS_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-memoire-kernels";
/// The level of CPU of every build: the reference machine's.
const CPU: &str = "apple-m2";

/// The release profile of `kernels/Cargo.toml`, given again by `--config` (see prep-maths: a
/// configuration file of Cargo would change it otherwise).
const PINNED_PROFILE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];

/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &["prep-memoire-kernels"];

// The four lists below come from `xtask/src/provenance.rs`, which records the same variables
// for the builds of the engine: a test (`the_variable_lists_follow_xtask`) reads that file and
// fails when they part.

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
/// The C tools and their flags: mimalloc, snmalloc and jemalloc are C libraries built by their
/// build scripts, which read these.
const C_BUILD_VARIABLES: [&str; 5] = ["AR", "CC", "CFLAGS", "CXX", "CXXFLAGS"];
/// Variables recorded with a build, when set.
const RECORDED_VARIABLES: [&str; 8] = [
    "CARGO_HOME",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "SDKROOT",
    "RUSTUP_TOOLCHAIN",
    "CI",
    "MAKEFLAGS",
    "CARGO_MAKEFLAGS",
];

/// Beyond `xtask`'s lists: what else changes the build of a C allocator, or an allocator while
/// it runs (its options read from the environment, a library put before it). Refused.
const ALLOCATOR_CHANGING_VARIABLES: [&str; 12] = [
    "CPPFLAGS",
    "LDFLAGS",
    "TARGET_CC",
    "TARGET_CXX",
    "TARGET_CFLAGS",
    "TARGET_CXXFLAGS",
    "TARGET_AR",
    "CRATE_CC_NO_DEFAULTS",
    "MALLOC_CONF",
    "_RJEM_MALLOC_CONF",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_LIBRARY_PATH",
];
const ALLOCATOR_CHANGING_PREFIXES: [&str; 11] = [
    "CC_",
    "CXX_",
    "CFLAGS_",
    "CXXFLAGS_",
    "AR_",
    "HOST_",
    "CMAKE_",
    "JEMALLOC_",
    "MIMALLOC_",
    "SNMALLOC_",
    "Malloc",
];

/// A setting of the bench: its variable, its key in the parameters of the loads, its default,
/// and its least value (for a list, of each item).
struct Setting {
    variable: &'static str,
    key: &'static str,
    default: SettingDefault,
    least: u64,
}

enum SettingDefault {
    Whole(u64),
    List(&'static [u64]),
    Text(&'static str),
}

const fn whole(variable: &'static str, key: &'static str, default: u64, least: u64) -> Setting {
    Setting {
        variable,
        key,
        default: SettingDefault::Whole(default),
        least,
    }
}

const fn text(variable: &'static str, key: &'static str, default: &'static str) -> Setting {
    Setting {
        variable,
        key,
        default: SettingDefault::Text(default),
        least: 0,
    }
}

const fn list(
    variable: &'static str,
    key: &'static str,
    default: &'static [u64],
    least: u64,
) -> Setting {
    Setting {
        variable,
        key,
        default: SettingDefault::List(default),
        least,
    }
}

/// The least number of samples of a measure (the demand: median and interquartile range of at
/// least ten samples), and of a trial.
const LEAST_SAMPLES: u64 = 10;
const LEAST_TRIAL_SAMPLES: u64 = 1;
/// The object sizes the loads build (`with_words!` in `kernels/src/main.rs`).
const OBJECT_SIZES: [u64; 6] = [16, 32, 64, 128, 256, 512];

/// Every setting of the bench but the lists of names (`T3DD_PREP_MEMOIRE_VARIANTS`,
/// `T3DD_PREP_MEMOIRE_PARTS`, `T3DD_PREP_MEMOIRE_A5_MODES`). The whole numbers marked « over
/// all runs » are split between the launches of a build; the others hold in each launch.
const SETTINGS: [Setting; 50] = [
    whole("T3DD_PREP_MEMOIRE_RUNS", "runs", 3, 1),
    // Over all runs; per case, and per thread for a threaded load. Its least is checked apart
    // (10 for a measure).
    whole("T3DD_PREP_MEMOIRE_SAMPLES", "samples_total", 21, 1),
    whole("T3DD_PREP_MEMOIRE_ROUNDS", "rounds", 2, 1),
    whole("T3DD_PREP_MEMOIRE_SAMPLE_MS", "sample_ms", 10, 1),
    whole("T3DD_PREP_MEMOIRE_WARMUP_MS", "warmup_ms", 100, 1),
    whole("T3DD_PREP_MEMOIRE_SEED", "seed", 20_261_117, 0),
    list(
        "T3DD_PREP_MEMOIRE_A_THREADS",
        "a_threads",
        &[1, 4, 8, 12],
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_COUNTING_THREADS",
        "counting_threads",
        &[1, 8],
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_A1_SIZES",
        "a1_sizes",
        &[16, 64, 256, 1024],
        1,
    ),
    whole("T3DD_PREP_MEMOIRE_A1_BATCH", "a1_batch", 1000, 1),
    list("T3DD_PREP_MEMOIRE_A2_PAIRS", "a2_pairs", &[1, 4], 1),
    whole(
        "T3DD_PREP_MEMOIRE_A2_QUEUE_CAPACITY",
        "a2_queue_capacity",
        1024,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_A2_OBJECTS_PER_SAMPLE",
        "a2_objects_per_sample",
        10_000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_A2_WARMUP_SAMPLES",
        "a2_warmup_samples",
        3,
        0,
    ),
    list(
        "T3DD_PREP_MEMOIRE_A3_TARGETS",
        "a3_targets",
        &[262_144, 4_194_304, 67_108_864],
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_A3_ALTERNATE",
        "a3_alternate",
        &[122_880, 139_264],
        1,
    ),
    // Over all runs, per thread.
    whole("T3DD_PREP_MEMOIRE_A3_CYCLES", "a3_cycles", 1000, 1),
    whole(
        "T3DD_PREP_MEMOIRE_A3_WARMUP_CYCLES",
        "a3_warmup_cycles",
        3,
        0,
    ),
    whole("T3DD_PREP_MEMOIRE_A3_PUSH_BYTES", "a3_push_bytes", 4096, 1),
    whole("T3DD_PREP_MEMOIRE_A5_BYTES", "a5_bytes", 1 << 30, 1),
    whole(
        "T3DD_PREP_MEMOIRE_A5_BLOCK_BYTES",
        "a5_block_bytes",
        65_536,
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_A5_TIMES_MS",
        "a5_times_ms",
        &[0, 10, 100, 1000, 5000],
        0,
    ),
    // Over all runs, per build and per mode: fresh processes of A5, each one also reads A6.
    whole("T3DD_PREP_MEMOIRE_A5_PROCESSES", "a5_processes", 10, 1),
    whole("T3DD_PREP_MEMOIRE_A5_ACTIVITY_MS", "a5_activity_ms", 1, 1),
    whole(
        "T3DD_PREP_MEMOIRE_A5_ACTIVITY_BYTES",
        "a5_activity_bytes",
        64,
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_B_COUNTS",
        "b_counts",
        &[1000, 100_000],
        1,
    ),
    list("T3DD_PREP_MEMOIRE_B_SIZES", "b_sizes", &[16, 64, 256], 16),
    list("T3DD_PREP_MEMOIRE_B_THREADS", "b_threads", &[1, 4, 8], 1),
    // Over all runs.
    whole("T3DD_PREP_MEMOIRE_B_FRAMES", "b_frames", 1000, 1),
    // Over all runs, in the counting builds.
    whole("T3DD_PREP_MEMOIRE_B_COUNT_FRAMES", "b_count_frames", 100, 1),
    whole(
        "T3DD_PREP_MEMOIRE_B_WARMUP_FRAMES",
        "b_warmup_frames",
        20,
        0,
    ),
    whole("T3DD_PREP_MEMOIRE_B_SMALL_SLICES", "b_small_slices", 16, 0),
    whole(
        "T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MIN",
        "b_small_slice_min",
        1024,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MAX",
        "b_small_slice_max",
        4096,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_B_LARGE_SLICE",
        "b_large_slice",
        1 << 20,
        1,
    ),
    list("T3DD_PREP_MEMOIRE_C_SIZES", "c_sizes", &[16, 64, 256], 16),
    list(
        "T3DD_PREP_MEMOIRE_C_COUNTS",
        "c_counts",
        &[1024, 65_536, 1_048_576],
        2,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_C_BLOCK_BYTES",
        "c_block_bytes",
        65_536,
        1,
    ),
    // Over all runs.
    whole(
        "T3DD_PREP_MEMOIRE_D1_MONOTONY_CALLS",
        "d1_monotony_calls",
        100_000_000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_D1_MONOTONY_THREADS",
        "d1_monotony_threads",
        8,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_D2_COUNT_READS",
        "d2_count_reads",
        1000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_E_EXACT_BLOCKS",
        "e_exact_blocks",
        1000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_E_EXACT_GROW_BYTES",
        "e_exact_grow_bytes",
        1 << 20,
        1,
    ),
    whole("T3DD_PREP_MEMOIRE_E_OTHER_THREADS", "e_other_threads", 7, 1),
    whole("T3DD_PREP_MEMOIRE_E_BUSY_BYTES", "e_busy_bytes", 64, 1),
    list(
        "T3DD_PREP_MEMOIRE_F_COUNTS",
        "f_counts",
        &[1024, 1_048_576],
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_G_WRITERS",
        "g_writers",
        &[1, 4, 8, 12],
        1,
    ),
    whole("T3DD_PREP_MEMOIRE_G_WINDOW_MS", "g_window_ms", 1000, 1),
    whole(
        "T3DD_PREP_MEMOIRE_G_RECORDS_PER_WRITER",
        "g_records_per_writer",
        4096,
        1,
    ),
    // The one text: the name of the pressure reading of D2.
    text(
        "T3DD_PREP_MEMOIRE_D2_SYSCTL_NAME",
        "d2_sysctl_name",
        "kern.memorystatus_vm_pressure_level",
    ),
];

/// The settings of the bench, as read.
struct Params {
    /// Every setting of [`SETTINGS`] by key.
    values: Map<String, Value>,
    variants: Vec<&'static Variant>,
    parts: Vec<&'static str>,
    a5_modes: Vec<&'static str>,
}

/// The whole number `key` of the settings read, 0 when it is not one.
fn whole_in(values: &Map<String, Value>, key: &str) -> u64 {
    values.get(key).and_then(Value::as_u64).unwrap_or(0)
}

impl Params {
    fn whole(&self, key: &str) -> u64 {
        whole_in(&self.values, key)
    }
    fn has(&self, part: &str) -> bool {
        self.parts.contains(&part)
    }
}

#[derive(Default)]
struct PrepMemoire {
    params: Option<Params>,
    versions: Value,
    toolchain: Value,
    described: Map<String, Value>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepMemoire::default())
}

impl PrepMemoire {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }
}

/// A setting read from `lookup` as its default says: a whole number, a list of them separated
/// by commas, or a text.
fn read_setting(
    lookup: &dyn Fn(&str) -> Result<Option<String>, Stop>,
    s: &Setting,
) -> Result<Value, Stop> {
    let given = lookup(s.variable)?;
    let number = |text: &str| -> Result<u64, Stop> {
        let n: u64 = text
            .trim()
            .parse()
            .map_err(|_| Stop::Usage(format!("{}: cannot read '{text}'", s.variable)))?;
        if n < s.least {
            return Err(Stop::Usage(format!(
                "{}: {n} is below {}",
                s.variable, s.least
            )));
        }
        Ok(n)
    };
    Ok(match (&s.default, given) {
        (SettingDefault::Whole(d), None) => json!(d),
        (SettingDefault::Whole(_), Some(text)) => json!(number(&text)?),
        (SettingDefault::List(d), None) => json!(d),
        (SettingDefault::List(_), Some(text)) => {
            let mut items: Vec<u64> = text.split(',').map(number).collect::<Result<_, _>>()?;
            items.sort_unstable();
            items.dedup();
            json!(items)
        }
        (SettingDefault::Text(d), None) => json!(d),
        (SettingDefault::Text(_), Some(text)) if !text.trim().is_empty() => json!(text.trim()),
        (SettingDefault::Text(_), Some(_)) => {
            return Err(Stop::Usage(format!("{} is empty", s.variable)));
        }
    })
}

/// A list of names among `known`, in the order of `known`; all of them when unset.
fn read_names(
    lookup: &dyn Fn(&str) -> Result<Option<String>, Stop>,
    variable: &str,
    known: &[&'static str],
) -> Result<Vec<&'static str>, Stop> {
    let Some(text) = lookup(variable)? else {
        return Ok(known.to_vec());
    };
    let asked: Vec<&str> = text.split(',').map(str::trim).collect();
    for name in &asked {
        if !known.contains(name) {
            return Err(Stop::Usage(format!(
                "{variable}: unknown '{name}'; known: {}",
                known.join(", ")
            )));
        }
    }
    let picked: Vec<&'static str> = known
        .iter()
        .copied()
        .filter(|k| asked.contains(k))
        .collect();
    if picked.is_empty() {
        return Err(Stop::Usage(format!("{variable} names nothing")));
    }
    Ok(picked)
}

fn read_params(
    lookup: &dyn Fn(&str) -> Result<Option<String>, Stop>,
    trial: bool,
) -> Result<Params, Stop> {
    let mut values = Map::new();
    for s in &SETTINGS {
        values.insert(s.key.to_owned(), read_setting(lookup, s)?);
    }
    let get = |key: &str| whole_in(&values, key);
    let least_samples = if trial {
        LEAST_TRIAL_SAMPLES
    } else {
        LEAST_SAMPLES
    };
    if get("samples_total") < least_samples {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_MEMOIRE_SAMPLES must be at least {least_samples} for a measure"
        )));
    }
    if get("runs") * get("rounds") > get("samples_total") {
        return Err(Stop::Usage(
            "T3DD_PREP_MEMOIRE_RUNS × T3DD_PREP_MEMOIRE_ROUNDS must not exceed T3DD_PREP_MEMOIRE_SAMPLES"
                .into(),
        ));
    }
    if get("runs") > get("a5_processes") {
        return Err(Stop::Usage(
            "T3DD_PREP_MEMOIRE_RUNS must not exceed T3DD_PREP_MEMOIRE_A5_PROCESSES".into(),
        ));
    }
    for key in ["b_sizes", "c_sizes"] {
        if values
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|s| !OBJECT_SIZES.contains(&s.as_u64().unwrap_or(0)))
        {
            return Err(Stop::Usage(format!(
                "{key}: object sizes among {OBJECT_SIZES:?} bytes only"
            )));
        }
    }
    if values
        .get("a3_alternate")
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() != 2)
    {
        return Err(Stop::Usage(
            "T3DD_PREP_MEMOIRE_A3_ALTERNATE: two sizes".into(),
        ));
    }
    if get("b_small_slice_min") > get("b_small_slice_max") {
        return Err(Stop::Usage(
            "T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MIN is above T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MAX"
                .into(),
        ));
    }
    let variant_names: Vec<&'static str> = VARIANTS.iter().map(|v| v.name).collect();
    let chosen = read_names(lookup, "T3DD_PREP_MEMOIRE_VARIANTS", &variant_names)?;
    Ok(Params {
        values,
        variants: VARIANTS
            .iter()
            .filter(|v| chosen.contains(&v.name))
            .collect(),
        parts: read_names(lookup, "T3DD_PREP_MEMOIRE_PARTS", &ALL_PARTS)?,
        a5_modes: read_names(lookup, "T3DD_PREP_MEMOIRE_A5_MODES", &A5_MODES)?,
    })
}

/// The environment of the builds and the runs: refused when it would change a build or an
/// allocator, recorded otherwise.
fn build_environment() -> Result<Map<String, Value>, Stop> {
    let variables = std::env::vars_os().filter_map(|(name, value)| {
        Some((
            name.into_string().ok()?,
            value.to_string_lossy().into_owned(),
        ))
    });
    sort_environment(variables).map_err(|changing| {
        Stop::Usage(format!(
            "these variables would change the builds or the allocators the bench measures; unset \
             them: {}",
            changing.join(", ")
        ))
    })
}

fn sort_environment(
    variables: impl IntoIterator<Item = (String, String)>,
) -> Result<Map<String, Value>, Vec<String>> {
    let mut changing = Vec::new();
    let mut recorded = Map::new();
    for (name, value) in variables {
        let n = name.as_str();
        if BUILD_CHANGING_VARIABLES.contains(&n)
            || C_BUILD_VARIABLES.contains(&n)
            || ALLOCATOR_CHANGING_VARIABLES.contains(&n)
            || BUILD_CHANGING_PREFIXES.iter().any(|p| n.starts_with(p))
            || ALLOCATOR_CHANGING_PREFIXES.iter().any(|p| n.starts_with(p))
        {
            changing.push(name);
        } else if RECORDED_VARIABLES.contains(&n) {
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

/// The arguments of the build of `variant`, run in the folder of the loads.
fn build_args(variant: &Variant) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{KERNELS_TO_ROOT}/{BUILD_FOLDER}/{}", variant.name),
        "--config".to_owned(),
        format!("target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={CPU}\"]"),
    ];
    for setting in PINNED_PROFILE {
        args.extend(["--config".to_owned(), setting.to_owned()]);
    }
    if !variant.feature.is_empty() {
        args.extend(["--features".to_owned(), variant.feature.to_owned()]);
    }
    args
}

/// The build of `variant`, as a line that runs again from the root of the repository.
fn replay_build(variant: &Variant) -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(build_args(variant));
    format!("(cd {KERNELS} && {})", command_line(&words))
}

fn program(root: &Path, variant: &Variant) -> PathBuf {
    root.join(BUILD_FOLDER)
        .join(variant.name)
        .join("release/prep-memoire-kernels")
}

/// Whether the build of `variant` is the one asked for, from what it says (`--describe`): its
/// allocator, the major version of mimalloc, the extensions of `apple-m2`, no debug assertions.
fn built_as_asked(variant: &Variant, compiled: &Value) -> bool {
    let features = &compiled["target_features"];
    let major = compiled["mimalloc_version"].as_u64().map(|v| v / 10_000);
    compiled["allocator"] == json!(variant.name)
        && major == variant.mimalloc_major.map(u64::from)
        && features["bf16"] == json!(true)
        && features["i8mm"] == json!(true)
        && compiled["debug_assertions"] == json!(false)
}

/// The order of the builds in run `run`: A, B, C, then B, C, A…
fn variant_order(count: usize, run: usize) -> impl Iterator<Item = usize> {
    (0..count).map(move |k| (k + run) % count)
}

/// The part `index` of `total` split over `parts`: the first parts take one more when it does
/// not divide.
fn split(total: u64, parts: u64, index: u64) -> u64 {
    let parts = parts.max(1);
    total / parts + u64::from(index < total % parts)
}

/// The parameters of one launch of `variant` in run `run`: the settings, the parts, and the
/// share of this launch of what is counted over all runs.
fn launch_params(p: &Params, variant: &Variant, run: u64, parts: &[&str], a5_mode: &str) -> Value {
    let runs = p.whole("runs");
    let mut values = p.values.clone();
    let share = |key: &str| split(p.whole(key), runs, run);
    values.insert("allocator".into(), json!(variant.name));
    values.insert("parts".into(), json!(parts));
    values.insert("samples".into(), json!(share("samples_total")));
    for key in [
        "a3_cycles",
        "b_frames",
        "b_count_frames",
        "d1_monotony_calls",
    ] {
        values.insert(key.into(), json!(share(key)));
    }
    let threads = if variant.counting {
        "counting_threads"
    } else {
        "a_threads"
    };
    values.insert("a_threads".into(), values[threads].clone());
    values.insert("a5_mode".into(), json!(a5_mode));
    values.insert(
        "order_seed".into(),
        json!(p.whole("seed").wrapping_add(run)),
    );
    Value::Object(values)
}

impl Bench for PrepMemoire {
    fn name(&self) -> &'static str {
        "prep-memoire"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-memoire.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(&setting_text, trial)?;
        let recorded = build_environment()?;
        let mut written = p.values.clone();
        written.insert(
            "variants".into(),
            json!(p.variants.iter().map(|v| v.name).collect::<Vec<_>>()),
        );
        written.insert("parts".into(), json!(p.parts));
        written.insert("a5_modes".into(), json!(p.a5_modes));
        written.insert("cpu".into(), json!(CPU));
        written.insert("build_environment".into(), Value::Object(recorded));
        self.params = Some(p);
        Ok(Value::Object(written))
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let kernels = root.join(KERNELS);
        let metadata = text_in(
            &kernels,
            "cargo",
            &[
                "metadata",
                "--format-version",
                "1",
                "--locked",
                "--all-features",
            ],
        )
        .map_err(Stop::Failed)?;
        let metadata: Value =
            serde_json::from_str(&metadata).map_err(|e| Stop::Failed(e.to_string()))?;
        let wanted = [
            "mimalloc",
            "libmimalloc-sys",
            "snmalloc-rs",
            "snmalloc-sys",
            "tikv-jemallocator",
            "tikv-jemalloc-sys",
            "bumpalo",
            "bumpalo-herd",
            "bump-scope",
            "blink-alloc",
            "slotmap",
            "slab",
            "thunderdome",
            "quanta",
            "sysctl",
            "cap",
            "stats_alloc",
            "allocation-counter",
            "hashbrown",
            "foldhash",
            "rustc-hash",
            "crossbeam-queue",
            "rtrb",
            "libproc",
            "memory-stats",
            "serde_json",
        ];
        let mut versions: Vec<Value> = metadata["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["name"].as_str().is_some_and(|n| wanted.contains(&n)))
            .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
            .collect();
        versions.sort_by_cached_key(Value::to_string);
        self.versions = json!(versions);
        self.toolchain = json!({
            "rustc": text_in(&kernels, "rustc", &["-vV"]).map_err(Stop::Failed)?,
            "cargo": text_in(&kernels, "cargo", &["-V"]).map_err(Stop::Failed)?,
            "cc": text_in(&kernels, "cc", &["--version"]).unwrap_or_else(|e| e),
            "cmake": text_in(&kernels, "cmake", &["--version"]).unwrap_or_else(|e| e),
        });

        let variants = self.params()?.variants.clone();
        for variant in variants {
            eprintln!("prep-memoire: building {}", variant.name);
            let output = Command::new("cargo")
                .args(build_args(variant))
                .current_dir(&kernels)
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
                "prep-memoire-kernels",
                Command::new(program(root, variant)).arg("--describe"),
            )
            .map_err(Stop::Failed)?;
            let compiled: Value =
                serde_json::from_str(&described).map_err(|e| Stop::Failed(e.to_string()))?;
            if !built_as_asked(variant, &compiled) {
                return Err(Stop::Failed(format!(
                    "the build of {} is not the one asked for (allocator, mimalloc {:?}, level \
                     {CPU}, no debug assertions): it describes itself as {compiled}",
                    variant.name, variant.mimalloc_major
                )));
            }
            self.described.insert(variant.name.to_owned(), compiled);
        }
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let runs = p.whole("runs");
        let mut outputs: Vec<(&'static Variant, PathBuf)> = Vec::new();
        let mut runs_log = Vec::new();
        let mut launch = |variant: &'static Variant,
                          run: u64,
                          label: String,
                          parts: &[&str],
                          mode: &str|
         -> Result<(), Stop> {
            let params_path = context.raw.join(format!("{label}.params.json"));
            let output = context.raw.join(format!("{label}.json"));
            let params = launch_params(p, variant, run, parts, mode);
            std::fs::write(&params_path, params.to_string())
                .map_err(|e| Stop::Failed(format!("{}: {e}", params_path.display())))?;
            let status = Command::new(program(&context.root, variant))
                .arg("--params")
                .arg(&params_path)
                .arg("--output")
                .arg(&output)
                .status()
                .map_err(|e| Stop::Failed(format!("prep-memoire-kernels: {e}")))?;
            if !status.success() {
                return Err(Stop::Failed(format!(
                    "the loads of {label} failed ({status}); their parameters: {}",
                    params_path.display()
                )));
            }
            runs_log.push(json!({
                "launch": label,
                "variant": variant.name,
                "run": run,
                "parts": parts,
                "conditions_after": context.machine.conditions(),
            }));
            outputs.push((variant, output));
            Ok(())
        };
        for run in 0..runs {
            for k in variant_order(p.variants.len(), run as usize) {
                let variant = p.variants[k];
                let main_parts: Vec<&str> = variant
                    .parts
                    .iter()
                    .copied()
                    .filter(|x| *x != "A5" && *x != "A6" && p.has(x))
                    .collect();
                if !main_parts.is_empty() {
                    launch(
                        variant,
                        run,
                        format!("{}-run{run}", variant.name),
                        &main_parts,
                        "idle",
                    )?;
                }
                let fresh = variant.parts.contains(&"A5") && (p.has("A5") || p.has("A6"));
                if fresh {
                    let count = split(p.whole("a5_processes"), runs, run);
                    for i in 0..count {
                        for mode in &p.a5_modes {
                            launch(
                                variant,
                                run,
                                format!("{}-run{run}-a5-{mode}-{i}", variant.name),
                                &["A5"],
                                mode,
                            )?;
                        }
                    }
                }
            }
        }
        let mut merged: BTreeMap<(String, String), Merged> = BTreeMap::new();
        for (variant, output) in &outputs {
            let read = std::fs::read_to_string(output)
                .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
            let result: Value =
                serde_json::from_str(&read).map_err(|e| Stop::Failed(e.to_string()))?;
            for case in result["cases"].as_array().into_iter().flatten() {
                let id = case["id"].as_str().unwrap_or("").to_owned();
                merged
                    .entry((variant.name.to_owned(), id))
                    .or_insert_with(|| Merged::new(variant.name, case))
                    .add(case)
                    .map_err(Stop::Failed)?;
            }
        }
        let cases: Vec<&Merged> = merged.values().collect();
        let comparisons = compare(&cases);
        let readings = readings(&cases);
        let summaries: Vec<Value> = cases.iter().map(|c| c.summary()).collect();
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": p.variants.iter().map(|v| json!({
                "variant": v.name,
                "feature": v.feature,
                "parts": v.parts,
                "build": replay_build(v),
                "described": self.described.get(v.name),
            })).collect::<Vec<_>>(),
            "noise_rule": "a gap between two medians is read only past twice the larger interquartile range of the two; otherwise: in the noise",
            "raw_samples": "every sample of every launch is in the raw folder of the run (bench/resultats/brut/prep-memoire/<date>/), one JSON per launch; this result holds their statistics",
            "launches": runs_log,
            "comparisons": comparisons,
            "readings": readings,
            "cases": summaries,
        }))
    }
}

/// A case of one build, its samples merged over every launch.
struct Merged {
    variant: &'static str,
    id: String,
    part: String,
    candidate: String,
    params: Value,
    units: BTreeMap<String, String>,
    samples: BTreeMap<String, Vec<f64>>,
    histograms: BTreeMap<String, BTreeMap<u64, u64>>,
    info: Vec<Value>,
}

impl Merged {
    fn new(variant: &'static str, case: &Value) -> Self {
        Self {
            variant,
            id: case["id"].as_str().unwrap_or("").to_owned(),
            part: case["part"].as_str().unwrap_or("").to_owned(),
            candidate: case["candidate"].as_str().unwrap_or("").to_owned(),
            params: case["params"].clone(),
            units: BTreeMap::new(),
            samples: BTreeMap::new(),
            histograms: BTreeMap::new(),
            info: Vec::new(),
        }
    }

    fn add(&mut self, case: &Value) -> Result<(), String> {
        let metrics = case["metrics"]
            .as_object()
            .ok_or_else(|| format!("{}: a launch has no metrics", self.id))?;
        for (name, metric) in metrics {
            self.units.insert(
                name.clone(),
                metric["unit"].as_str().unwrap_or("").to_owned(),
            );
            if let Some(list) = metric["samples"].as_array() {
                // A reading that failed is written `null`: kept apart, never a zero.
                self.samples
                    .entry(name.clone())
                    .or_default()
                    .extend(list.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)));
            } else if let Some(buckets) = metric["histogram"].as_array() {
                let h = self.histograms.entry(name.clone()).or_default();
                for b in buckets {
                    let (Some(lower), Some(count)) = (b[0].as_u64(), b[1].as_u64()) else {
                        return Err(format!(
                            "{}: a bucket of {name} is not two numbers",
                            self.id
                        ));
                    };
                    *h.entry(lower).or_default() += count;
                }
            } else {
                return Err(format!(
                    "{}: {name} has neither samples nor histogram",
                    self.id
                ));
            }
        }
        if let Some(info) = case["info"].as_array() {
            self.info.extend(info.iter().cloned());
        }
        Ok(())
    }

    /// The names of its metrics: those of samples, then those of histograms.
    fn metric_names(&self) -> impl Iterator<Item = &String> {
        self.samples.keys().chain(self.histograms.keys())
    }

    /// The statistics of `metric`, from its samples or its histogram.
    fn stats(&self, metric: &str) -> Option<Stats> {
        if let Some(values) = self.samples.get(metric) {
            return Stats::of_samples(values);
        }
        self.histograms.get(metric).and_then(Stats::of_histogram)
    }

    fn summary(&self) -> Value {
        let mut metrics = Map::new();
        for name in self.metric_names() {
            let mut m = self.stats(name).map_or(json!({}), |s| s.to_json());
            m["unit"] = json!(self.units.get(name));
            m["source"] = json!(if self.samples.contains_key(name) {
                "samples"
            } else {
                "histogram"
            });
            metrics.insert(name.clone(), m);
        }
        json!({
            "variant": self.variant,
            "id": self.id,
            "part": self.part,
            "candidate": self.candidate,
            "params": self.params,
            "metrics": metrics,
            "info": self.info,
        })
    }
}

/// The statistics of a metric: median, quartiles (interpolated between the nearest ranks),
/// interquartile range, 99th centile, extremes, count; the readings that failed are counted
/// apart.
struct Stats {
    median: f64,
    q1: f64,
    q3: f64,
    p99: f64,
    min: f64,
    max: f64,
    count: u64,
    failed: u64,
}

impl Stats {
    fn of_samples(values: &[f64]) -> Option<Self> {
        let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
        let failed = (values.len() - sorted.len()) as u64;
        sorted.sort_by(f64::total_cmp);
        let (first, last) = (*sorted.first()?, *sorted.last()?);
        Some(Self {
            median: quantile(&sorted, 0.5),
            q1: quantile(&sorted, 0.25),
            q3: quantile(&sorted, 0.75),
            p99: quantile(&sorted, 0.99),
            min: first,
            max: last,
            count: sorted.len() as u64,
            failed,
        })
    }

    /// From a histogram: each quantile is the lowest value of the bucket that holds its rank.
    fn of_histogram(h: &BTreeMap<u64, u64>) -> Option<Self> {
        let count: u64 = h.values().sum();
        if count == 0 {
            return None;
        }
        let at = |q: f64| -> f64 {
            // The rank of the quantile, rounded down; within 0..count.
            let rank = (q * (count - 1) as f64) as u64;
            let mut seen = 0;
            for (&lower, &n) in h {
                seen += n;
                if seen > rank {
                    return lower as f64;
                }
            }
            h.keys().last().copied().unwrap_or(0) as f64
        };
        Some(Self {
            median: at(0.5),
            q1: at(0.25),
            q3: at(0.75),
            p99: at(0.99),
            min: h.keys().next().copied().unwrap_or(0) as f64,
            max: h.keys().last().copied().unwrap_or(0) as f64,
            count,
            failed: 0,
        })
    }

    fn iqr(&self) -> f64 {
        self.q3 - self.q1
    }

    fn to_json(&self) -> Value {
        json!({
            "median": self.median,
            "q1": self.q1,
            "q3": self.q3,
            "iqr": self.iqr(),
            "p99": self.p99,
            "min": self.min,
            "max": self.max,
            "count": self.count,
            "failed_readings": self.failed,
        })
    }
}

/// The `q` quantile of sorted values, interpolated between the two nearest ranks.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len().saturating_sub(1)) as f64;
    // Whole numbers already, between 0 and the last rank (`q` is in [0, 1]).
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// One comparison the demand reads: which builds, part and candidates, which metrics, and
/// which cases (by their parameters).
struct Pairing {
    question: &'static str,
    part: &'static str,
    a: (&'static str, &'static str),
    b: (&'static str, &'static str),
    metrics: &'static [&'static str],
    /// A parameter that must have this value, or none.
    only: Option<(&'static str, u64)>,
}

const fn pairing(
    question: &'static str,
    part: &'static str,
    a: (&'static str, &'static str),
    b: (&'static str, &'static str),
    metrics: &'static [&'static str],
    only: Option<(&'static str, u64)>,
) -> Pairing {
    Pairing {
        question,
        part,
        a,
        b,
        metrics,
        only,
    }
}

const A_TIME: &[&str] = &["ns_per_pair"];
const A_CYCLE: &[&str] = &["us_per_cycle"];
const B_TIME: &[&str] = &["ns_per_object", "slices_us_per_frame", "reset_us_per_frame"];
const C_OPS: &[&str] = &[
    "get_valid_random_ns_per_op",
    "iterate_live_ns_per_op",
    "insert_ns_per_op",
    "remove_half_random_ns_per_op",
    "get_stale_free_slot_ns_per_op",
    "reinsert_half_ns_per_op",
    "get_stale_reused_slot_ns_per_op",
    "worst_growing_insert_us",
];
const F_OPS: &[&str] = &[
    "lookup_hit_ns_per_op",
    "lookup_miss_ns_per_op",
    "insert_ns_per_op",
];

/// Every comparison, `a` first: `ratio_b_over_a` above 1 means `a` is faster (smaller).
const PAIRINGS: &[Pairing] = &[
    // Q-A1: the system's allocator against mimalloc 3, at 8 threads (A2: four pairs).
    pairing(
        "Q-A1",
        "A1",
        ("system", "system"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        Some(("threads", 8)),
    ),
    pairing(
        "Q-A1",
        "A2",
        ("system", "system"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        Some(("threads", 8)),
    ),
    pairing(
        "Q-A1",
        "A3",
        ("system", "system"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        Some(("threads", 8)),
    ),
    pairing(
        "Q-A1 (information)",
        "A4",
        ("system", "system"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        Some(("threads", 8)),
    ),
    // Q-A2: mimalloc 2 against mimalloc 3, at 8 threads.
    pairing(
        "Q-A2",
        "A1",
        ("mimalloc2", "mimalloc2"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        Some(("threads", 8)),
    ),
    pairing(
        "Q-A2",
        "A2",
        ("mimalloc2", "mimalloc2"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        Some(("threads", 8)),
    ),
    pairing(
        "Q-A2 (information)",
        "A3",
        ("mimalloc2", "mimalloc2"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        Some(("threads", 8)),
    ),
    // The references, against mimalloc 3, at every thread count: information.
    pairing(
        "A, references",
        "A1",
        ("snmalloc", "snmalloc"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        None,
    ),
    pairing(
        "A, references",
        "A2",
        ("snmalloc", "snmalloc"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        None,
    ),
    pairing(
        "A, references",
        "A3",
        ("snmalloc", "snmalloc"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        None,
    ),
    pairing(
        "A, references",
        "A1",
        ("jemalloc", "jemalloc"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        None,
    ),
    pairing(
        "A, references",
        "A2",
        ("jemalloc", "jemalloc"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        None,
    ),
    pairing(
        "A, references",
        "A3",
        ("jemalloc", "jemalloc"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        None,
    ),
    // Q-B1 to Q-B3: every arena and witness against bumpalo.
    pairing(
        "Q-B1",
        "B",
        ("mimalloc3", "bump-scope"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        None,
    ),
    pairing(
        "Q-B1, Q-B2",
        "B",
        ("mimalloc3", "bumpalo-herd"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        None,
    ),
    pairing(
        "Q-B1, Q-B2",
        "B",
        ("mimalloc3", "bump-scope-pool"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        None,
    ),
    pairing(
        "Q-B1, Q-B2",
        "B",
        ("mimalloc3", "blink-alloc"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        None,
    ),
    pairing(
        "Q-B3",
        "B",
        ("mimalloc3", "kept-capacity"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        None,
    ),
    pairing(
        "Q-B (heap witness)",
        "B",
        ("mimalloc3", "heap-box"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        None,
    ),
    // Q-C1: the flat witness against slotmap; Q-C2: the blocks against the flat witness.
    pairing(
        "Q-C1",
        "C",
        ("mimalloc3", "witness-flat"),
        ("mimalloc3", "slotmap"),
        C_OPS,
        None,
    ),
    pairing(
        "Q-C1",
        "C",
        ("mimalloc3", "witness-flat"),
        ("mimalloc3", "slotmap-dense"),
        C_OPS,
        None,
    ),
    pairing(
        "Q-C (speed reference)",
        "C",
        ("mimalloc3", "witness-flat"),
        ("mimalloc3", "slab"),
        C_OPS,
        None,
    ),
    pairing(
        "Q-C (information)",
        "C",
        ("mimalloc3", "witness-flat"),
        ("mimalloc3", "thunderdome"),
        C_OPS,
        None,
    ),
    pairing(
        "Q-C2",
        "C",
        ("mimalloc3", "witness-blocks"),
        ("mimalloc3", "witness-flat"),
        C_OPS,
        None,
    ),
    // Q-D1: quanta against std.
    pairing(
        "Q-D1",
        "D1",
        ("mimalloc3", "quanta"),
        ("mimalloc3", "std"),
        &["ns_per_call"],
        None,
    ),
    // Q-E: the cost of each counter, against the allocator it wraps.
    pairing(
        "Q-E1",
        "A1",
        ("count-cap", "count-cap"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        None,
    ),
    pairing(
        "Q-E1",
        "A1",
        ("count-stats-alloc", "count-stats-alloc"),
        ("system", "system"),
        A_TIME,
        None,
    ),
    pairing(
        "Q-E2",
        "A1",
        ("count-allocation-counter", "count-allocation-counter"),
        ("system", "system"),
        A_TIME,
        None,
    ),
    // Q-F1: the three tables two by two.
    pairing(
        "Q-F1",
        "F",
        ("mimalloc3", "hashbrown-foldhash"),
        ("mimalloc3", "std-siphash"),
        F_OPS,
        None,
    ),
    pairing(
        "Q-F1",
        "F",
        ("mimalloc3", "hashbrown-foldhash"),
        ("mimalloc3", "hashbrown-rustc-hash"),
        F_OPS,
        None,
    ),
    pairing(
        "Q-F1",
        "F",
        ("mimalloc3", "hashbrown-rustc-hash"),
        ("mimalloc3", "std-siphash"),
        F_OPS,
        None,
    ),
    // Q-G1: the shared queue against one ring per writer.
    pairing(
        "Q-G1",
        "G",
        ("mimalloc3", "crossbeam-shared-queue"),
        ("mimalloc3", "rtrb-ring-per-writer"),
        &["write_ns"],
        None,
    ),
];

/// What a question reads that is not a comparison of two medians: a part, its metrics (all
/// when empty), in every build that ran it.
type Reading = (&'static str, &'static str, &'static [&'static str]);

const READINGS: &[Reading] = &[
    (
        "Q-A1, Q-A3, Q-A4: memory given back after a release (A5)",
        "A5",
        &[],
    ),
    ("A6: start of a process", "A6", &[]),
    (
        "Q-B1: global allocations per frame once warm (counting builds)",
        "B",
        &["global_allocations_per_frame", "global_bytes_per_frame"],
    ),
    (
        "Q-B: memory kept after the reset",
        "B",
        &[
            "footprint_kept_after_reset_mib",
            "resident_kept_after_reset_mib",
        ],
    ),
    (
        "Q-C1, Q-C2: stale handles answered after reuse, growths, worst insertion",
        "C",
        &[
            "stale_handles_answered_after_reuse",
            "growths_per_fill",
            "worst_insert_us",
        ],
    ),
    (
        "Q-D1: readings that went backwards, background threads",
        "D1-monotony",
        &[],
    ),
    ("Q-D2: one reading of the memory pressure", "D2", &[]),
    (
        "Q-E1, Q-E2: whether each counter counts right",
        "E-exact",
        &[],
    ),
    (
        "Q-G1: records lost, reader throughput",
        "G",
        &["lost_share", "reader_records_per_s"],
    ),
    (
        "Q-G1: cost of two clock readings around a write",
        "G-clock",
        &[],
    ),
];

/// The readings of [`READINGS`]: for each case, the median, extremes and count of each metric.
/// Their notes are with the case, in `cases`.
fn readings(cases: &[&Merged]) -> Vec<Value> {
    READINGS
        .iter()
        .map(|(question, part, metrics)| {
            let rows: Vec<Value> = cases
                .iter()
                .filter(|c| c.part == *part)
                .filter_map(|c| {
                    let mut picked = Map::new();
                    for name in c.metric_names() {
                        if !metrics.is_empty() && !metrics.contains(&name.as_str()) {
                            continue;
                        }
                        if let Some(s) = c.stats(name) {
                            picked.insert(
                                name.clone(),
                                json!({ "median": s.median, "min": s.min, "max": s.max, "count": s.count }),
                            );
                        }
                    }
                    (!picked.is_empty()).then(|| {
                        json!({
                            "variant": c.variant,
                            "candidate": c.candidate,
                            "params": c.params,
                            "metrics": picked,
                        })
                    })
                })
                .collect();
            json!({ "question": question, "part": part, "rows": rows })
        })
        .collect()
}

/// The comparisons of [`PAIRINGS`], always between cases of the same parameters.
fn compare(cases: &[&Merged]) -> Vec<Value> {
    let mut out = Vec::new();
    for pairing in PAIRINGS {
        let find = |(variant, candidate): (&'static str, &'static str)| {
            cases.iter().filter(move |c| {
                c.variant == variant && c.candidate == candidate && c.part == pairing.part
            })
        };
        for a in find(pairing.a) {
            if let Some((key, value)) = pairing.only
                && a.params[key] != json!(value)
            {
                continue;
            }
            for b in find(pairing.b).filter(|b| b.params == a.params) {
                for metric in pairing.metrics {
                    if let (Some(sa), Some(sb)) = (a.stats(metric), b.stats(metric)) {
                        out.push(pair(pairing.question, a, b, metric, &sa, &sb));
                    }
                }
            }
        }
    }
    out
}

fn pair(question: &str, a: &Merged, b: &Merged, metric: &str, sa: &Stats, sb: &Stats) -> Value {
    let noise = 2.0 * sa.iqr().max(sb.iqr());
    let verdict = if (sa.median - sb.median).abs() <= noise {
        "in the noise"
    } else if sa.median < sb.median {
        "a faster"
    } else {
        "b faster"
    };
    json!({
        "question": question,
        "part": a.part,
        "params": a.params,
        "metric": metric,
        "a": format!("{}:{}", a.variant, a.candidate),
        "b": format!("{}:{}", b.variant, b.candidate),
        "median_a": sa.median,
        "median_b": sb.median,
        "iqr_a": sa.iqr(),
        "iqr_b": sb.iqr(),
        "p99_a": sa.p99,
        "p99_b": sb.p99,
        "ratio_b_over_a": sb.median / sa.median,
        "noise_threshold": noise,
        "verdict": verdict,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(table: &[(&str, &str)]) -> impl Fn(&str) -> Result<Option<String>, Stop> {
        let owned: Vec<(String, String)> = table
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect();
        move |name: &str| {
            Ok(owned
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone()))
        }
    }

    #[test]
    fn the_defaults_are_read_and_bad_settings_refused() {
        let p = read_params(&lookup(&[]), false);
        assert!(p.is_ok());
        let p = p.ok();
        assert_eq!(p.as_ref().map(|p| p.whole("samples_total")), Some(21));
        assert_eq!(p.as_ref().map(|p| p.variants.len()), Some(VARIANTS.len()));
        assert_eq!(p.as_ref().map(|p| p.parts.len()), Some(ALL_PARTS.len()));
        for bad in [
            &[("T3DD_PREP_MEMOIRE_SAMPLES", "9")][..],
            &[("T3DD_PREP_MEMOIRE_RUNS", "0")],
            &[("T3DD_PREP_MEMOIRE_B_SIZES", "24")],
            &[("T3DD_PREP_MEMOIRE_A3_ALTERNATE", "1,2,3")],
            &[("T3DD_PREP_MEMOIRE_VARIANTS", "tcmalloc")],
            &[("T3DD_PREP_MEMOIRE_PARTS", "Z")],
            &[("T3DD_PREP_MEMOIRE_A1_SIZES", "x")],
            &[("T3DD_PREP_MEMOIRE_RUNS", "11")],
        ] {
            assert!(read_params(&lookup(bad), false).is_err(), "{bad:?}");
        }
        assert!(read_params(&lookup(&[("T3DD_PREP_MEMOIRE_SAMPLES", "6")]), true).is_ok());
    }

    #[test]
    fn names_keep_the_known_order() {
        let p = read_params(
            &lookup(&[
                ("T3DD_PREP_MEMOIRE_VARIANTS", "jemalloc,system"),
                ("T3DD_PREP_MEMOIRE_PARTS", "G,A1"),
            ]),
            false,
        );
        let p = p.ok();
        assert_eq!(
            p.as_ref()
                .map(|p| p.variants.iter().map(|v| v.name).collect::<Vec<_>>()),
            Some(vec!["system", "jemalloc"])
        );
        assert_eq!(p.map(|p| p.parts), Some(vec!["A1", "G"]));
    }

    #[test]
    fn a_launch_takes_its_share() {
        let p = read_params(&lookup(&[]), false).ok();
        let Some(p) = p else {
            panic!("defaults refused");
        };
        let counting = &VARIANTS[5];
        let shares: Vec<Value> = (0..3)
            .map(|run| launch_params(&p, counting, run, &["A1"], "idle"))
            .collect();
        let total: u64 = shares.iter().filter_map(|v| v["samples"].as_u64()).sum();
        assert_eq!(total, 21);
        let cycles: u64 = shares.iter().filter_map(|v| v["a3_cycles"].as_u64()).sum();
        assert_eq!(cycles, 1000);
        assert_eq!(shares[0]["a_threads"], json!([1, 8]));
        assert_eq!(shares[0]["allocator"], json!("count-cap"));
        assert_ne!(shares[0]["order_seed"], shares[1]["order_seed"]);
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let compiled = |allocator: &str, version: Option<u32>, m2: bool, debug: bool| {
            json!({
                "allocator": allocator,
                "mimalloc_version": version,
                "target_features": { "neon": true, "bf16": m2, "i8mm": m2 },
                "debug_assertions": debug,
            })
        };
        let (system, m3, m2) = (&VARIANTS[0], &VARIANTS[1], &VARIANTS[2]);
        assert!(built_as_asked(
            system,
            &compiled("system", None, true, false)
        ));
        assert!(built_as_asked(
            m3,
            &compiled("mimalloc3", Some(30302), true, false)
        ));
        assert!(built_as_asked(
            m2,
            &compiled("mimalloc2", Some(20302), true, false)
        ));
        assert!(!built_as_asked(
            m2,
            &compiled("mimalloc2", Some(30302), true, false)
        ));
        assert!(!built_as_asked(m3, &compiled("system", None, true, false)));
        assert!(!built_as_asked(
            m3,
            &compiled("mimalloc3", Some(30302), false, false)
        ));
        assert!(!built_as_asked(
            m3,
            &compiled("mimalloc3", Some(30302), true, true)
        ));
        assert!(!built_as_asked(system, &json!({})));
    }

    #[test]
    fn the_environment_is_refused_or_recorded() {
        let vars = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect()
        };
        let recorded = sort_environment(vars(&[
            ("SDKROOT", "/sdk"),
            ("PATH", "/bin"),
            ("MAKEFLAGS", "-j4"),
        ]));
        assert_eq!(
            recorded,
            Ok(json!({ "MAKEFLAGS": "-j4", "SDKROOT": "/sdk" })
                .as_object()
                .cloned()
                .unwrap_or_default())
        );
        assert_eq!(
            sort_environment(vars(&[
                ("RUSTFLAGS", ""),
                ("CC", "gcc"),
                ("MIMALLOC_PURGE_DELAY", "0"),
                ("MallocNanoZone", "0"),
                ("SDKROOT", "/sdk"),
            ])),
            Err(vec![
                "CC".to_owned(),
                "MIMALLOC_PURGE_DELAY".to_owned(),
                "MallocNanoZone".to_owned(),
                "RUSTFLAGS".to_owned(),
            ])
        );
    }

    /// What `xtask/src/provenance.rs` records and this bench neither refuses nor records: Cargo's
    /// own log, which changes no build.
    const LEFT_OUT_OF_XTASK: [&str; 1] = ["CARGO_LOG"];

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
            .chain(&C_BUILD_VARIABLES)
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
    fn the_pinned_profile_is_the_one_of_the_loads() {
        let manifest = include_str!("../kernels/Cargo.toml");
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
    fn every_feature_of_a_variant_is_in_the_manifest_of_the_loads() {
        let manifest = include_str!("../kernels/Cargo.toml");
        for v in &VARIANTS {
            if !v.feature.is_empty() {
                assert!(
                    manifest.contains(&format!("\n{} = [", v.feature)),
                    "{}",
                    v.feature
                );
            }
        }
    }

    #[test]
    fn every_setting_is_in_the_sheet() {
        let sheet = include_str!("../README.md");
        for s in &SETTINGS {
            assert!(sheet.contains(s.variable), "{}", s.variable);
        }
        for name in [
            "T3DD_PREP_MEMOIRE_VARIANTS",
            "T3DD_PREP_MEMOIRE_PARTS",
            "T3DD_PREP_MEMOIRE_A5_MODES",
        ] {
            assert!(sheet.contains(name), "{name}");
        }
    }

    #[test]
    fn histograms_and_samples_give_their_quantiles() {
        let s = Stats::of_samples(&[4.0, 1.0, f64::NAN, 3.0, 2.0]);
        assert!(
            s.as_ref()
                .is_some_and(|s| s.median == 2.5 && s.count == 4 && s.failed == 1)
        );
        let h: BTreeMap<u64, u64> = [(10, 50), (20, 49), (1000, 1)].into_iter().collect();
        let s = Stats::of_histogram(&h);
        assert!(
            s.as_ref().is_some_and(|s| s.median == 10.0
                && s.q3 == 20.0
                && s.p99 == 20.0
                && s.max == 1000.0)
        );
        assert!(Stats::of_samples(&[f64::NAN]).is_none());
    }

    #[test]
    fn comparisons_pair_the_same_parameters_only() {
        let case = |variant: &'static str, candidate: &str, threads: u64, median: f64| {
            let mut m = Merged::new(
                variant,
                &json!({
                    "id": format!("A1/{candidate}/{threads}"), "part": "A1", "candidate": candidate,
                    "params": { "bytes": 16, "threads": threads },
                }),
            );
            m.samples.insert("ns_per_pair".into(), vec![median; 5]);
            m
        };
        let cases = [
            case("system", "system", 8, 10.0),
            case("mimalloc3", "mimalloc3", 8, 5.0),
            case("mimalloc3", "mimalloc3", 4, 5.0),
            case("system", "system", 4, 10.0),
        ];
        let refs: Vec<&Merged> = cases.iter().collect();
        let found: Vec<Value> = compare(&refs)
            .into_iter()
            .filter(|c| c["question"] == "Q-A1")
            .collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["verdict"], "b faster");
        assert_eq!(found[0]["params"]["threads"], 8);
    }

    #[test]
    fn the_way_back_to_the_root_matches_the_folder_of_the_loads() {
        assert_eq!(
            KERNELS_TO_ROOT.split('/').count(),
            Path::new(KERNELS).components().count()
        );
    }

    #[test]
    fn the_builds_take_turns_and_samples_split() {
        assert_eq!(variant_order(3, 1).collect::<Vec<_>>(), vec![1, 2, 0]);
        assert_eq!((0..3).map(|r| split(1000, 3, r)).sum::<u64>(), 1000);
    }
}
