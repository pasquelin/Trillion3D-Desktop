//! The command of the preparatory bench `prep-ecs`: the storage of the components written in
//! safe Rust (witnesses T0, T1, T1-B) against `bevy_ecs` and `hecs`, the size of a chunk, the
//! marking of changes, positions in double precision, the cost of a derivation of reflection to
//! compile, the parallel traversal, and a sum of floats that does not depend on the chunks
//! (README.md of the bench; the demand: `docs/plan/P1-bancs-preparatoires/ecs.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads and checks every setting before
//! anything is built; reads the facts of the machine the rules need (the L1 data cache of the
//! fastest level of cores, the page, the number of the fastest cores); builds the loads
//! (`loops/`) once per variant, each in a build folder of its own, the CPU level given by
//! `--config` and the release profile restated by `--config`, and checks that each build is
//! the one asked for; prepares part D (`derive/`, copied outside the tree, its dependencies
//! fetched); then runs every launch of every run, the launches of a run in an order rotated at
//! each run, with the conditions of the machine read after each; counts the allocations of A4
//! and A5 once; times part D; puts the samples of every launch together and computes, for each
//! question, the figures its rule reads.
//!
//! Settings, besides those of `bench-runner` (each an environment variable; a list is written
//! with commas):
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_ECS_PARTS` | `A1,A2,A3,A4,A5,A6,A7,A8,B1,B2,C,D,E,F` | the parts and loads to run |
//! | `T3DD_PREP_ECS_SIZES` | `10000,100000,1000000,4000000` | entities of A1 to A5 |
//! | `T3DD_PREP_ECS_SAMPLES` | 21 | samples per case over all runs; at least 10 for a measure |
//! | `T3DD_PREP_ECS_RUNS` | 3 | runs; at most the samples |
//! | `T3DD_PREP_ECS_SAMPLE_MS` | 20 | least duration of a sample, ms |
//! | `T3DD_PREP_ECS_WARMUP_MS` | 300 | warm-up of each case in each launch, ms |
//! | `T3DD_PREP_ECS_SEED` | 20261117 | seed of the inputs and of the order of the samples |
//! | `T3DD_PREP_ECS_CPU` | `apple-m2` | the CPU level of the builds |
//! | `T3DD_PREP_ECS_L1D_BYTES` | read on the machine | L1 data cache of the fastest level of cores |
//! | `T3DD_PREP_ECS_PAGE_BYTES` | read on the machine | the memory page |
//! | `T3DD_PREP_ECS_FAST_CORES` | read on the machine | cores of the fastest level |
//! | `T3DD_PREP_ECS_CHUNK_FRACTION` | 0.5 | fraction of the L1 cache a chunk targets, outside B1 |
//! | `T3DD_PREP_ECS_MIN_ROWS` | 64 | least rows of a chunk |
//! | `T3DD_PREP_ECS_MAX_ROWS` | 16384 | most rows of a chunk |
//! | `T3DD_PREP_ECS_SPARE_PER_COLUMN` | 1 | empty chunks a column keeps |
//! | `T3DD_PREP_ECS_B1_FRACTIONS` | `0.125,0.25,0.5,1,2` | fractions of B1 (the column without chunks is added) |
//! | `T3DD_PREP_ECS_B_ENTITIES` | 1000000 | entities of B1, B2 and E |
//! | `T3DD_PREP_ECS_A4_FRACTION` | 0.1 | entities given `Mass` then deprived of it in A4 |
//! | `T3DD_PREP_ECS_A5_CHURN` | 100000 | entities created and destroyed per pass in A5 |
//! | `T3DD_PREP_ECS_A6_ENTITIES` | 1000000 | entities of A6 |
//! | `T3DD_PREP_ECS_A6_FRACTIONS` | `0.01,0` | rows written before each reader of A6 |
//! | `T3DD_PREP_ECS_A7_SIZES` | `1000000,4000000` | entities of A7 |
//! | `T3DD_PREP_ECS_A7_THREADS` | 1, 2, 4, 6, 8 up to the fastest cores, and their number | threads of A7 |
//! | `T3DD_PREP_ECS_A8_ENTITIES` | 1000000 | entities of A8 |
//! | `T3DD_PREP_ECS_A8_SAMPLES` | 10 | launches per candidate in A8 over all runs; at least 10 for a measure |
//! | `T3DD_PREP_ECS_B2_FRACTIONS` | `0.01,0.1,1` | rows really changed in B2 |
//! | `T3DD_PREP_ECS_C_SIZES` | `65536,1048576` | positions of C |
//! | `T3DD_PREP_ECS_E_THREADS` | the fastest cores | threads of E |
//! | `T3DD_PREP_ECS_E_FRACTIONS` | the smallest and largest of B1 | chunk sizes of E |
//! | `T3DD_PREP_ECS_E_BATCHES` | `1,2,4,8,16` | least chunks per batch of E |
//! | `T3DD_PREP_ECS_F_SIZES` | `1000000,4000000` | rows of F |
//! | `T3DD_PREP_ECS_F_THREADS` | the fastest cores | threads of F (besides one) |
//! | `T3DD_PREP_ECS_F_FRACTIONS` | the smallest and largest of B1 | chunk sizes of F |
//! | `T3DD_PREP_ECS_F_EXPONENT` | 6 | decimal exponents of the values of F, in `[-x, x)` |
//! | `T3DD_PREP_ECS_ALLOCATION_WARMUP` | 3 | passes before the allocations of A4 and A5 are counted |
//! | `T3DD_PREP_ECS_ALLOCATION_PASSES` | 3 | passes over which they are counted |
//! | `T3DD_PREP_ECS_D_STRUCTS` | 150 | structures of part D |
//! | `T3DD_PREP_ECS_D_ENUMS` | 50 | enumerations of part D |
//! | `T3DD_PREP_ECS_D_REPEATS` | 5 | cold and incremental builds per option in part D |

mod derive;
mod stats;

use bench_runner::{
    Bench, Context, Stop, command_line, output_of, setting_text, text, text_in, whole_setting,
};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// One build of the loads.
struct Variant {
    name: &'static str,
    features: &'static str,
}

const MAIN: Variant = Variant {
    name: "main",
    features: "",
};
const MULTI_THREADED: Variant = Variant {
    name: "bevy-multi-threaded",
    features: "bevy-multi-threaded",
};
const COUNTING: Variant = Variant {
    name: "count-allocations",
    features: "count-allocations",
};

const LOOPS: &str = "bench/prep-ecs/loops";
const LOOPS_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-ecs-loops";
const MEASURED_PROGRAMS: &[&str] = &["prep-ecs-loops"];

const ALL_PARTS: &str = "A1,A2,A3,A4,A5,A6,A7,A8,B1,B2,C,D,E,F";
/// The loads run by the main build, in this order.
const MAIN_PARTS: [&str; 11] = [
    "A1", "A2", "A3", "A4", "A5", "A6", "B1", "B2", "C", "E", "F",
];
/// The candidates of A8.
const MEMORY_CANDIDATES: [&str; 5] = ["t0", "t1", "t1b", "bevy_ecs", "hecs"];

const LEAST_SAMPLES: u64 = 10;
const LEAST_TRIAL_SAMPLES: u64 = 1;
/// The most a chunk targets, and its least (the page), as the design's rule writes them.
const CHUNK_CEILING_BYTES: u64 = 1 << 20;
/// Thread counts of A7 when the fastest level has enough cores (the demand's list).
const A7_THREADS: [u64; 5] = [1, 2, 4, 6, 8];

/// The release profile of `loops/Cargo.toml`, given again by `--config` (see prep-maths).
const PINNED_PROFILE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];

// The three lists below come from `xtask/src/provenance.rs`, as in prep-maths: a test reads
// that file and fails when they part.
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
const RECORDED_VARIABLES: [&str; 6] = [
    "CARGO_HOME",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "SDKROOT",
    "RUSTUP_TOOLCHAIN",
    "CI",
];

/// A list setting of whole numbers.
fn wholes_setting(name: &str, default: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    let list: Vec<u64> = text
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| Stop::Usage(format!("{name}: cannot read '{text}'")))?;
    if list.is_empty() || list.iter().any(|&x| x < least) {
        return Err(Stop::Usage(format!(
            "{name}: every value must be at least {least}"
        )));
    }
    Ok(list)
}

/// A list setting of numbers, each in `[low, high]`.
fn reals_setting(name: &str, default: &str, low: f64, high: f64) -> Result<Vec<f64>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    let list: Vec<f64> = text
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| Stop::Usage(format!("{name}: cannot read '{text}'")))?;
    if list.is_empty() || list.iter().any(|x| !(low..=high).contains(x)) {
        return Err(Stop::Usage(format!(
            "{name}: every value must be in [{low}, {high}]"
        )));
    }
    Ok(list)
}

fn real_setting(name: &str, default: f64, low: f64, high: f64) -> Result<f64, Stop> {
    Ok(reals_setting(name, &default.to_string(), low, high)?[0])
}

/// A fact of the machine: the setting when given, otherwise read; how it was found.
fn machine_fact(
    name: &str,
    read: impl FnOnce() -> Option<u64>,
) -> Result<(u64, &'static str), Stop> {
    if setting_text(name)?.is_some() {
        return Ok((whole_setting(name, 0, 1)?, "setting"));
    }
    read()
        .map(|v| (v, "read on the machine"))
        .ok_or_else(|| Stop::Usage(format!("{name}: cannot read it on this machine; set it")))
}

fn sysctl(key: &str) -> Option<u64> {
    text("sysctl", &["-n", key]).ok()?.trim().parse().ok()
}

/// The L1 data cache of the fastest level of cores (DEC-105: read, never supposed).
fn read_l1d() -> Option<u64> {
    sysctl("hw.perflevel0.l1dcachesize")
        .or_else(|| sysctl("hw.l1dcachesize"))
        .or_else(|| {
            let size =
                std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cache/index0/size").ok()?;
            let size = size.trim();
            let (digits, scale) = match size.strip_suffix('K') {
                Some(d) => (d, 1024),
                None => (size, 1),
            };
            digits.parse::<u64>().ok().map(|d| d * scale)
        })
}

fn read_page() -> Option<u64> {
    sysctl("hw.pagesize").or_else(|| text("getconf", &["PAGESIZE"]).ok()?.trim().parse().ok())
}

fn read_fast_cores() -> Option<u64> {
    sysctl("hw.perflevel0.physicalcpu").or_else(|| {
        std::thread::available_parallelism()
            .ok()
            .map(|n| n.get() as u64)
    })
}

/// The target size of a chunk for `fraction` of the cache: the largest power of two not above
/// it, bounded by the page and 1 MiB.
fn target_bytes(fraction: f64, l1d: u64, page: u64) -> u64 {
    // Truncated on purpose: the bytes that fit.
    let wanted = (fraction * l1d as f64) as u64;
    let power = if wanted == 0 {
        1
    } else {
        1u64 << (63 - wanted.leading_zeros())
    };
    power.clamp(page.min(CHUNK_CEILING_BYTES), CHUNK_CEILING_BYTES)
}

/// The settings of the bench, as read.
struct Params {
    parts: Vec<String>,
    samples: u64,
    runs: u64,
    cpu: String,
    a8_samples: u64,
    l1d: (u64, &'static str),
    page: (u64, &'static str),
    fast_cores: (u64, &'static str),
    /// Fractions of B1, with the column without chunks (`None`).
    b1: Vec<(String, Option<f64>, Option<u64>)>,
    /// The parameters given to every launch of the loads.
    loads: Value,
    derive: derive::Settings,
    allocation: (u64, u64),
    recorded: Map<String, Value>,
}

impl Params {
    fn wants(&self, part: &str) -> bool {
        self.parts.iter().any(|p| p == part)
    }
}

fn read_params(trial: bool) -> Result<Params, Stop> {
    let parts_text = setting_text("T3DD_PREP_ECS_PARTS")?.unwrap_or_else(|| ALL_PARTS.to_owned());
    let mut parts: Vec<String> = Vec::new();
    for p in parts_text.split(',').map(str::trim) {
        if !ALL_PARTS.split(',').any(|k| k == p) {
            return Err(Stop::Usage(format!(
                "T3DD_PREP_ECS_PARTS: unknown part '{p}'; known: {ALL_PARTS}"
            )));
        }
        if !parts.iter().any(|q| q == p) {
            parts.push(p.to_owned());
        }
    }
    let least = if trial {
        LEAST_TRIAL_SAMPLES
    } else {
        LEAST_SAMPLES
    };
    let samples = whole_setting("T3DD_PREP_ECS_SAMPLES", 21, least)?;
    let runs = whole_setting("T3DD_PREP_ECS_RUNS", 3, 1)?;
    if runs > samples {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_ECS_RUNS ({runs}) must not exceed T3DD_PREP_ECS_SAMPLES ({samples})"
        )));
    }
    let a8_samples = whole_setting("T3DD_PREP_ECS_A8_SAMPLES", 10, least)?;
    let cpu = setting_text("T3DD_PREP_ECS_CPU")?.unwrap_or_else(|| "apple-m2".to_owned());
    if cpu.is_empty()
        || !cpu
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_ECS_CPU: '{cpu}' is not a CPU name"
        )));
    }
    let l1d = machine_fact("T3DD_PREP_ECS_L1D_BYTES", read_l1d)?;
    let page = machine_fact("T3DD_PREP_ECS_PAGE_BYTES", read_page)?;
    let fast_cores = machine_fact("T3DD_PREP_ECS_FAST_CORES", read_fast_cores)?;
    let fast = fast_cores.0;

    let chunk_fraction = real_setting("T3DD_PREP_ECS_CHUNK_FRACTION", 0.5, 0.001, 64.0)?;
    let min_rows = whole_setting("T3DD_PREP_ECS_MIN_ROWS", 64, 1)?;
    let max_rows = whole_setting("T3DD_PREP_ECS_MAX_ROWS", 16384, 1)?;
    if min_rows > max_rows {
        return Err(Stop::Usage(
            "T3DD_PREP_ECS_MIN_ROWS must not exceed T3DD_PREP_ECS_MAX_ROWS".into(),
        ));
    }
    let mut fractions = reals_setting(
        "T3DD_PREP_ECS_B1_FRACTIONS",
        "0.125,0.25,0.5,1,2",
        0.001,
        64.0,
    )?;
    fractions.sort_by(f64::total_cmp);
    fractions.dedup();
    let target = |f: f64| target_bytes(f, l1d.0, page.0);
    let label = |f: f64| format!("{f}xL1={}B", target(f));
    let mut b1: Vec<(String, Option<f64>, Option<u64>)> = fractions
        .iter()
        .map(|&f| (label(f), Some(f), Some(target(f))))
        .collect();
    b1.push(("no-chunks".to_owned(), None, None));
    let chunk_list = |list: &[f64]| -> Value {
        json!(
            list.iter()
                .map(|&f| json!({ "label": label(f), "fraction": f, "target_bytes": target(f) }))
                .collect::<Vec<_>>()
        )
    };
    let ends = format!("{},{}", fractions[0], fractions[fractions.len() - 1]);
    let e_fractions = reals_setting("T3DD_PREP_ECS_E_FRACTIONS", &ends, 0.001, 64.0)?;
    let f_fractions = reals_setting("T3DD_PREP_ECS_F_FRACTIONS", &ends, 0.001, 64.0)?;
    let default_threads: Vec<String> = A7_THREADS
        .iter()
        .copied()
        .filter(|&k| k <= fast)
        .chain((!A7_THREADS.contains(&fast)).then_some(fast))
        .map(|k| k.to_string())
        .collect();
    let a7_threads = wholes_setting("T3DD_PREP_ECS_A7_THREADS", &default_threads.join(","), 1)?;
    let loads = json!({
        "sizes": wholes_setting("T3DD_PREP_ECS_SIZES", "10000,100000,1000000,4000000", 16)?,
        "sample_ms": whole_setting("T3DD_PREP_ECS_SAMPLE_MS", 20, 1)?,
        "warmup_ms": whole_setting("T3DD_PREP_ECS_WARMUP_MS", 300, 1)?,
        "seed": whole_setting("T3DD_PREP_ECS_SEED", 20_261_117, 0)?,
        "chunk": {
            "fraction": chunk_fraction,
            "target_bytes": target(chunk_fraction),
            "min_rows": min_rows,
            "max_rows": max_rows,
            "spare_per_column": whole_setting("T3DD_PREP_ECS_SPARE_PER_COLUMN", 1, 0)?,
        },
        "b1_chunks": b1.iter().map(|(l, f, t)| json!({ "label": l, "fraction": f, "target_bytes": t })).collect::<Vec<_>>(),
        "b_n": whole_setting("T3DD_PREP_ECS_B_ENTITIES", 1_000_000, 16)?,
        "a4_fraction": real_setting("T3DD_PREP_ECS_A4_FRACTION", 0.1, 0.0, 1.0)?,
        "a5_churn": whole_setting("T3DD_PREP_ECS_A5_CHURN", 100_000, 1)?,
        "a6_n": whole_setting("T3DD_PREP_ECS_A6_ENTITIES", 1_000_000, 16)?,
        "a6_fractions": reals_setting("T3DD_PREP_ECS_A6_FRACTIONS", "0.01,0", 0.0, 1.0)?,
        "a7_sizes": wholes_setting("T3DD_PREP_ECS_A7_SIZES", "1000000,4000000", 16)?,
        "a7_threads": a7_threads,
        "a8_n": whole_setting("T3DD_PREP_ECS_A8_ENTITIES", 1_000_000, 1)?,
        "b2_fractions": reals_setting("T3DD_PREP_ECS_B2_FRACTIONS", "0.01,0.1,1", 0.0, 1.0)?,
        "c_sizes": wholes_setting("T3DD_PREP_ECS_C_SIZES", "65536,1048576", 16)?,
        "e_threads": whole_setting("T3DD_PREP_ECS_E_THREADS", fast, 1)?,
        "e_chunks": chunk_list(&e_fractions),
        "e_batches": wholes_setting("T3DD_PREP_ECS_E_BATCHES", "1,2,4,8,16", 1)?,
        "f_sizes": wholes_setting("T3DD_PREP_ECS_F_SIZES", "1000000,4000000", 16)?,
        "f_threads": whole_setting("T3DD_PREP_ECS_F_THREADS", fast, 1)?,
        "f_chunks": chunk_list(&f_fractions),
        "f_exponent": real_setting("T3DD_PREP_ECS_F_EXPONENT", 6.0, 0.0, 30.0)?,
    });
    Ok(Params {
        parts,
        samples,
        runs,
        cpu,
        a8_samples,
        l1d,
        page,
        fast_cores,
        b1,
        loads,
        derive: derive::Settings {
            structs: whole_setting("T3DD_PREP_ECS_D_STRUCTS", 150, 1)? as usize,
            enums: whole_setting("T3DD_PREP_ECS_D_ENUMS", 50, 0)? as usize,
            repeats: whole_setting("T3DD_PREP_ECS_D_REPEATS", 5, 1)? as usize,
        },
        allocation: (
            whole_setting("T3DD_PREP_ECS_ALLOCATION_WARMUP", 3, 1)?,
            whole_setting("T3DD_PREP_ECS_ALLOCATION_PASSES", 3, 1)?,
        ),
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
            "these variables would change the builds behind the bench's level and profile; unset them: {}",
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

/// The arguments of the build of `variant` at `cpu`, run in the folder of the loads.
fn build_args(variant: &Variant, cpu: &str) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{LOOPS_TO_ROOT}/{BUILD_FOLDER}/{}", variant.name),
        "--config".to_owned(),
        format!("target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={cpu}\"]"),
    ];
    for setting in PINNED_PROFILE {
        args.extend(["--config".to_owned(), setting.to_owned()]);
    }
    if !variant.features.is_empty() {
        args.extend(["--features".to_owned(), variant.features.to_owned()]);
    }
    args
}

fn replay_build(variant: &Variant, cpu: &str) -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(build_args(variant, cpu));
    format!("(cd {LOOPS} && {})", command_line(&words))
}

fn program(root: &Path, variant: &Variant) -> PathBuf {
    root.join(BUILD_FOLDER)
        .join(variant.name)
        .join("release/prep-ecs-loops")
}

/// Whether a build is the one asked for, from what it says it was compiled for.
fn built_as_asked(variant: &Variant, cpu: &str, compiled: &Value) -> bool {
    let m2 = cpu == "apple-m2";
    let level = !m2
        || (compiled["target_features"]["bf16"] == true
            && compiled["target_features"]["i8mm"] == true);
    level
        && compiled["bevy_multi_threaded"] == json!(variant.features == MULTI_THREADED.features)
        && compiled["count_allocations"] == json!(variant.features == COUNTING.features)
        && compiled["debug_assertions"] == json!(false)
}

/// The order of the launches in run `run`: rotated by one at each run.
fn rotated<T: Clone>(list: &[T], run: usize) -> Vec<T> {
    let n = list.len();
    (0..n).map(|k| list[(k + run) % n.max(1)].clone()).collect()
}

/// The samples of run `run` of `total` split over `runs`.
fn samples_of_run(total: u64, runs: u64, run: u64) -> u64 {
    total / runs + u64::from(run < total % runs)
}

/// One launch of the loads.
#[derive(Clone, Debug, PartialEq)]
enum Launch {
    /// The main build: the loads of `MAIN_PARTS` asked.
    Main,
    /// A7 at this number of threads.
    Parallel(u64),
    /// A8 for this candidate.
    Memory(&'static str),
}

#[derive(Default)]
struct PrepEcs {
    params: Option<Params>,
    versions: Value,
    toolchain: Value,
    builds: Vec<Value>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepEcs::default())
}

impl PrepEcs {
    fn params(&self) -> Result<&Params, Stop> {
        self.params
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }

    fn variants(&self) -> Result<Vec<&'static Variant>, Stop> {
        let p = self.params()?;
        let mut v: Vec<&'static Variant> = Vec::new();
        if MAIN_PARTS.iter().any(|m| p.wants(m)) || p.wants("A8") {
            v.push(&MAIN);
        }
        if p.wants("A7") {
            v.push(&MULTI_THREADED);
        }
        if p.wants("A4") || p.wants("A5") {
            v.push(&COUNTING);
        }
        Ok(v)
    }

    /// Runs one launch of `variant` with `params`; its output read back.
    fn launch(
        &self,
        context: &Context,
        variant: &Variant,
        name: &str,
        params: &Value,
    ) -> Result<Value, Stop> {
        let params_file = context.raw.join(format!("{name}.params.json"));
        let output = context.raw.join(format!("{name}.json"));
        let text = serde_json::to_string_pretty(params).map_err(|e| Stop::Failed(e.to_string()))?;
        std::fs::write(&params_file, text)
            .map_err(|e| Stop::Failed(format!("{}: {e}", params_file.display())))?;
        eprintln!("prep-ecs: launch {name}");
        let status = Command::new(program(&context.root, variant))
            .arg("--params")
            .arg(&params_file)
            .arg("--output")
            .arg(&output)
            .status()
            .map_err(|e| Stop::Failed(format!("prep-ecs-loops: {e}")))?;
        if !status.success() {
            return Err(Stop::Failed(format!(
                "the launch {name} failed ({status}); its output: {}",
                output.display()
            )));
        }
        let read = std::fs::read_to_string(&output)
            .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
        serde_json::from_str(&read).map_err(|e| Stop::Failed(e.to_string()))
    }
}

impl Bench for PrepEcs {
    fn name(&self) -> &'static str {
        "prep-ecs"
    }

    fn default_output(&self) -> &'static str {
        "bench/resultats/P1/prep-ecs.json"
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(trial)?;
        let written = json!({
            "parts": p.parts,
            "samples": p.samples,
            "runs": p.runs,
            "cpu": p.cpu,
            "a8_samples": p.a8_samples,
            "l1d_bytes": { "value": p.l1d.0, "found": p.l1d.1 },
            "page_bytes": { "value": p.page.0, "found": p.page.1 },
            "fast_cores": { "value": p.fast_cores.0, "found": p.fast_cores.1 },
            "loads": p.loads,
            "part_d": { "structs": p.derive.structs, "enums": p.derive.enums, "repeats": p.derive.repeats },
            "allocation_warmup_passes": p.allocation.0,
            "allocation_passes": p.allocation.1,
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let loops = root.join(LOOPS);
        let metadata = text_in(
            &loops,
            "cargo",
            &["metadata", "--format-version", "1", "--locked"],
        )
        .map_err(Stop::Failed)?;
        let metadata: Value =
            serde_json::from_str(&metadata).map_err(|e| Stop::Failed(e.to_string()))?;
        let wanted = [
            "bevy_ecs",
            "bevy_tasks",
            "hecs",
            "atomic_refcell",
            "glam",
            "memory-stats",
            "stats_alloc",
            "serde_json",
            "serde",
            "bevy_reflect",
            "facet",
        ];
        let mut versions: Vec<Value> = Vec::new();
        for folder in [loops.clone(), root.join(derive::PROJECT)] {
            let meta = if folder == loops {
                metadata.clone()
            } else {
                let t = text_in(
                    &folder,
                    "cargo",
                    &["metadata", "--format-version", "1", "--locked"],
                )
                .map_err(Stop::Failed)?;
                serde_json::from_str(&t).map_err(|e| Stop::Failed(e.to_string()))?
            };
            versions.extend(
                meta["packages"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|p| p["name"].as_str().is_some_and(|n| wanted.contains(&n)))
                    .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] })),
            );
        }
        versions.sort_by_key(|v| v.to_string());
        versions.dedup();
        self.versions = json!(versions);
        self.toolchain = json!({
            "rustc": text_in(&loops, "rustc", &["-vV"]).map_err(Stop::Failed)?,
            "cargo": text_in(&loops, "cargo", &["-V"]).map_err(Stop::Failed)?,
        });
        let cpu = self.params()?.cpu.clone();
        for variant in self.variants()? {
            eprintln!("prep-ecs: building {}", variant.name);
            let output = Command::new("cargo")
                .args(build_args(variant, &cpu))
                .current_dir(&loops)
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
                "prep-ecs-loops",
                Command::new(program(root, variant)).arg("--describe"),
            )
            .map_err(Stop::Failed)?;
            let compiled: Value =
                serde_json::from_str(&described).map_err(|e| Stop::Failed(e.to_string()))?;
            if !built_as_asked(variant, &cpu, &compiled) {
                return Err(Stop::Failed(format!(
                    "the build of {} is not the one asked for: it was compiled for {compiled}",
                    variant.name
                )));
            }
            self.builds.push(json!({ "variant": variant.name, "features": variant.features, "build": replay_build(variant, &cpu), "compiled": compiled }));
        }
        if self.params()?.wants("D") {
            eprintln!("prep-ecs: preparing part D");
            derive::prepare(root, &self.params()?.derive)?;
        }
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let mut launches: Vec<Launch> = Vec::new();
        let main_parts: Vec<&str> = MAIN_PARTS.iter().copied().filter(|m| p.wants(m)).collect();
        if !main_parts.is_empty() {
            launches.push(Launch::Main);
        }
        if p.wants("A7") {
            for k in p.loads["a7_threads"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
            {
                launches.push(Launch::Parallel(k));
            }
        }
        if p.wants("A8") {
            launches.extend(MEMORY_CANDIDATES.iter().map(|c| Launch::Memory(c)));
        }
        let mut merged: Vec<Value> = Vec::new();
        let (mut absent, mut protocol) = (Value::Null, Value::Null);
        let mut memory: Vec<Value> = Vec::new();
        let mut log = Vec::new();
        let base = |samples: u64, order_seed: u64| {
            let mut v = p.loads.clone();
            v["samples"] = json!(samples);
            v["order_seed"] = json!(order_seed);
            v
        };
        let seed = p.loads["seed"].as_u64().unwrap_or(0);
        for run in 0..p.runs {
            let samples = samples_of_run(p.samples, p.runs, run);
            let memory_launches = samples_of_run(p.a8_samples, p.runs, run);
            for launch in rotated(&launches, run as usize) {
                let order_seed = seed.wrapping_add(run);
                let (variant, name, params, repeats) = match &launch {
                    Launch::Main => {
                        let mut v = base(samples, order_seed);
                        v["mode"] = json!("timed");
                        v["parts"] = json!(main_parts);
                        (&MAIN, format!("main-run{run}"), v, 1)
                    }
                    Launch::Parallel(k) => {
                        let mut v = base(samples, order_seed);
                        v["mode"] = json!("timed");
                        v["parts"] = json!(["A7"]);
                        v["threads"] = json!(k);
                        (&MULTI_THREADED, format!("a7-{k}-threads-run{run}"), v, 1)
                    }
                    Launch::Memory(candidate) => {
                        let mut v = base(1, order_seed);
                        v["mode"] = json!("memory");
                        v["memory"] = json!({ "candidate": candidate, "n": p.loads["a8_n"] });
                        (
                            &MAIN,
                            format!("a8-{candidate}-run{run}"),
                            v,
                            memory_launches,
                        )
                    }
                };
                for repeat in 0..repeats {
                    let name = if repeats > 1 {
                        format!("{name}-{repeat}")
                    } else {
                        name.clone()
                    };
                    let out = self.launch(context, variant, &name, &params)?;
                    match &launch {
                        Launch::Memory(_) => memory.push(out["memory"].clone()),
                        _ => {
                            stats::merge(&mut merged, &out).map_err(Stop::Failed)?;
                            if absent.is_null() {
                                absent = out["absent"].clone();
                                protocol = out["protocol"].clone();
                            }
                        }
                    }
                    log.push(json!({ "run": run, "launch": name, "conditions_after": context.machine.conditions() }));
                }
            }
        }
        stats::summarise(&mut merged);

        let allocations = if p.wants("A4") || p.wants("A5") {
            let mut v = base(1, seed);
            v["mode"] = json!("allocations");
            v["parts"] = json!(
                ["A4", "A5"]
                    .iter()
                    .filter(|x| p.wants(x))
                    .collect::<Vec<_>>()
            );
            v["allocation_warmup_passes"] = json!(p.allocation.0);
            v["allocation_passes"] = json!(p.allocation.1);
            let out = self.launch(context, &COUNTING, "allocations", &v)?;
            log.push(json!({ "launch": "allocations", "conditions_after": context.machine.conditions() }));
            out["cases"].clone()
        } else {
            Value::Null
        };

        let part_d = if p.wants("D") {
            let before = context.machine.conditions();
            let d = derive::run(&context.root, &context.raw, &p.derive)?;
            log.push(json!({ "launch": "part D", "conditions_before": before, "conditions_after": context.machine.conditions() }));
            d
        } else {
            Value::Null
        };

        let fractions: Vec<(String, Option<f64>)> =
            p.b1.iter().map(|(l, f, _)| (l.clone(), *f)).collect();
        let questions = stats::questions(&merged, &fractions, &memory, &part_d);
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": self.builds,
            "machine_facts_for_the_rules": {
                "l1d_bytes": { "value": p.l1d.0, "found": p.l1d.1, "key": "hw.perflevel0.l1dcachesize (fastest level), else hw.l1dcachesize, else Linux sysfs" },
                "page_bytes": { "value": p.page.0, "found": p.page.1 },
                "fast_cores": { "value": p.fast_cores.0, "found": p.fast_cores.1, "key": "hw.perflevel0.physicalcpu, else the available parallelism" },
                "chunk_sizes": p.b1.iter().map(|(l, f, t)| json!({ "label": l, "fraction_of_l1d": f, "target_bytes": t })).collect::<Vec<_>>(),
            },
            "protocol_of_the_inputs": protocol,
            "absent": absent,
            "noise_rule": "a gap between two medians is read only past twice the larger interquartile range of the two; otherwise: in the noise",
            "runs": log,
            "questions": questions,
            "allocations": allocations,
            "memory": memory,
            "part_d": part_d,
            "cases": merged,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chunk_target_is_a_power_of_two_between_the_page_and_one_mebibyte() {
        assert_eq!(target_bytes(0.5, 128 * 1024, 16 * 1024), 64 * 1024);
        assert_eq!(target_bytes(0.125, 128 * 1024, 16 * 1024), 16 * 1024);
        assert_eq!(target_bytes(0.125, 32 * 1024, 16 * 1024), 16 * 1024);
        assert_eq!(target_bytes(0.5, 48 * 1024, 4 * 1024), 16 * 1024);
        assert_eq!(target_bytes(64.0, 128 * 1024, 16 * 1024), 1 << 20);
    }

    #[test]
    fn launches_take_turns() {
        assert_eq!(rotated(&[1, 2, 3], 0), vec![1, 2, 3]);
        assert_eq!(rotated(&[1, 2, 3], 1), vec![2, 3, 1]);
        assert_eq!(rotated::<u8>(&[], 1), Vec::<u8>::new());
        assert_eq!((0..3).map(|r| samples_of_run(21, 3, r)).sum::<u64>(), 21);
        assert_eq!(
            (0..3).map(|r| samples_of_run(10, 3, r)).collect::<Vec<_>>(),
            vec![4, 3, 3]
        );
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let compiled = |m2: bool, mt: bool, count: bool| json!({ "target_features": { "bf16": m2, "i8mm": m2 }, "bevy_multi_threaded": mt, "count_allocations": count, "debug_assertions": false });
        assert!(built_as_asked(
            &MAIN,
            "apple-m2",
            &compiled(true, false, false)
        ));
        assert!(!built_as_asked(
            &MAIN,
            "apple-m2",
            &compiled(false, false, false)
        ));
        assert!(built_as_asked(
            &MULTI_THREADED,
            "apple-m2",
            &compiled(true, true, false)
        ));
        assert!(!built_as_asked(
            &MULTI_THREADED,
            "apple-m2",
            &compiled(true, false, false)
        ));
        assert!(built_as_asked(
            &COUNTING,
            "apple-m1",
            &compiled(false, false, true)
        ));
        assert!(!built_as_asked(&MAIN, "apple-m2", &json!({})));
    }

    #[test]
    fn the_pinned_profile_is_the_one_of_the_loops() {
        let manifest = include_str!("../loops/Cargo.toml");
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

    /// What `xtask/src/provenance.rs` records and this bench neither refuses nor records (the
    /// same as in prep-maths: the loads have no C to build and run no build tool beside Cargo).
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
        let source = std::fs::read_to_string(&path);
        assert!(source.is_ok(), "{}", path.display());
        let source = source.unwrap_or_default();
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
                "{name}"
            );
        }
    }

    #[test]
    fn the_environment_is_refused_or_recorded() {
        let vars = |l: &[(&str, &str)]| {
            l.iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect::<Vec<_>>()
        };
        assert!(
            sort_environment(vars(&[("SDKROOT", "/s"), ("PATH", "/b")]))
                .is_ok_and(|m| m.len() == 1)
        );
        assert_eq!(
            sort_environment(vars(&[("RUSTFLAGS", ""), ("CARGO_PROFILE_X", "")])),
            Err(vec!["CARGO_PROFILE_X".to_owned(), "RUSTFLAGS".to_owned()])
        );
    }

    #[test]
    fn a_level_is_given_by_config_and_replays() {
        let line = replay_build(&MULTI_THREADED, "apple-m2");
        assert!(line.starts_with("(cd bench/prep-ecs/loops && cargo build"));
        assert!(line.contains("--features bevy-multi-threaded"));
        assert_eq!(
            LOOPS_TO_ROOT.split('/').count(),
            Path::new(LOOPS).components().count()
        );
    }
}
