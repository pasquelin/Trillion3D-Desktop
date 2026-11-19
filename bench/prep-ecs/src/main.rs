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
//! the one asked for; prepares part D (`derive/`, copied under `target/`, outside the
//! workspace, its dependencies fetched); then runs every launch of every run, the launches of a
//! run in an order drawn from the seed (the launches of A8 in rounds of every candidate), with
//! the conditions of the machine read after each; counts the allocations of A4 and A5 once;
//! times part D; reads the step of the clock (`bench_runner::clock_step_ns`); puts the samples
//! of every launch together and computes, for each question, the figures its rule reads, each
//! verdict by the common noise rule of `bench_runner`. When anything fails, what passed is put
//! together and written in the raw folder (`partial-summary.json`) before the run stops on the
//! error.
//!
//! Settings, besides those of `bench-runner` (each an environment variable; a list is written
//! with commas, and a list of numbers is read sorted, each value once; a setting of one number
//! refuses a list):
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_ECS_PARTS` | `A1,A2,A3,A4,A5,A6,A7,B1,B2,C,E` (the second round, DEC-128) | the parts and loads to run, among `A1,A2,A3,A4,A5,A6,A7,A8,B1,B2,C,D,E,F` |
//! | `T3DD_PREP_ECS_SIZES` | `10000,100000,1000000,4000000` | entities of A1 to A5 |
//! | `T3DD_PREP_ECS_SAMPLES` | 21 | samples per case over all runs; at least 10 for a measure |
//! | `T3DD_PREP_ECS_RUNS` | 3 | runs; at most the samples |
//! | `T3DD_PREP_ECS_SAMPLE_MS` | 20 | least duration of a sample, ms |
//! | `T3DD_PREP_ECS_WARMUP_MS` | 300 | warm-up of each case in each launch, ms |
//! | `T3DD_PREP_ECS_SEED` | 20261117 | seed of the inputs and of the order of the samples |
//! | `T3DD_PREP_ECS_CPU` | `apple-m2` | the CPU level of the builds |
//! | `T3DD_PREP_ECS_L1D_BYTES` | read on the machine | L1 data cache of the fastest level of cores |
//! | `T3DD_PREP_ECS_PAGE_BYTES` | read on the machine | the memory page, a power of two |
//! | `T3DD_PREP_ECS_FAST_CORES` | read on the machine | cores of the fastest level |
//! | `T3DD_PREP_ECS_CHUNK_FRACTION` | 0.5 | fraction of the L1 cache a chunk targets, outside B1 |
//! | `T3DD_PREP_ECS_CHUNK_CEILING_BYTES` | 1048576 | the most a chunk targets, a power of two, not below the page (the least) |
//! | `T3DD_PREP_ECS_MIN_ROWS` | 64 | least rows of a chunk, rounded up to a power of two (the rows really held are in each case's `chunk_layout`) |
//! | `T3DD_PREP_ECS_MAX_ROWS` | 16384 | most rows of a chunk, rounded down to a power of two |
//! | `T3DD_PREP_ECS_SPARE_PER_COLUMN` | 1 | empty chunks a column keeps (outside the corrected forms of A4 and A5, which keep them all) |
//! | `T3DD_PREP_ECS_SEGMENT_BLOCKS` | 16 | chunks side by side in a segment of the forms arranged by segments, a power of two, at most 1024 |
//! | `T3DD_PREP_ECS_B1_FRACTIONS` | `0.125,0.25,0.5,1,2` | fractions of B1 (the column without chunks is added) |
//! | `T3DD_PREP_ECS_B_ENTITIES` | 1000000 | entities of B1, B2 and E |
//! | `T3DD_PREP_ECS_A4_FRACTION` | 0.1 | entities given `Mass` then deprived of it in A4 |
//! | `T3DD_PREP_ECS_A5_CHURN` | 100000 | entities created and destroyed per pass in A5 |
//! | `T3DD_PREP_ECS_A6_ENTITIES` | 1000000 | entities of A6 |
//! | `T3DD_PREP_ECS_A6_FRACTIONS` | `0.01,0` | rows written before each reader of A6 |
//! | `T3DD_PREP_ECS_A7_SIZES` | `1000000,4000000` | entities of A7 |
//! | `T3DD_PREP_ECS_A7_THREADS` | 1, 2, 4, 6, 8 up to the fastest cores, and their number | threads of A7; 1 among them |
//! | `T3DD_PREP_ECS_A8_ENTITIES` | 1000000 | entities of A8 |
//! | `T3DD_PREP_ECS_A8_SAMPLES` | 10 | launches per candidate in A8 over all runs; at least 10 for a measure |
//! | `T3DD_PREP_ECS_B2_FRACTIONS` | `0.01,0.1,1` | rows really changed in B2 |
//! | `T3DD_PREP_ECS_C_SIZES` | `65536,1048576` | positions of C |
//! | `T3DD_PREP_ECS_C2_POINT` | `100,-200,300` | the point of C2 (three coordinates, in order) |
//! | `T3DD_PREP_ECS_C2_RADIUS` | 800 | the distance under which C2 counts a position |
//! | `T3DD_PREP_ECS_E_THREADS` | the fastest cores | threads of E |
//! | `T3DD_PREP_ECS_E_FRACTIONS` | the smallest and largest of B1, and `T3DD_PREP_ECS_CHUNK_FRACTION` | chunk sizes of E |
//! | `T3DD_PREP_ECS_E_BATCHES` | `1,2,4,8,16` | least chunks per batch of E |
//! | `T3DD_PREP_ECS_F_SIZES` | `1000000,4000000` | rows of F |
//! | `T3DD_PREP_ECS_F_THREADS` | the fastest cores | threads of F (besides one) |
//! | `T3DD_PREP_ECS_F_FRACTIONS` | the smallest and largest of B1 | chunk sizes of F |
//! | `T3DD_PREP_ECS_F_EXPONENT` | 6 | decimal exponents of the values of F, in `[-x, x)`; at most 11 |
//! | `T3DD_PREP_ECS_ALLOCATION_WARMUP` | 3 | passes before the allocations of A4 and A5 are counted |
//! | `T3DD_PREP_ECS_ALLOCATION_PASSES` | 3 | passes over which they are counted |
//! | `T3DD_PREP_ECS_D_STRUCTS` | 150 | structures of part D |
//! | `T3DD_PREP_ECS_D_ENUMS` | 50 | enumerations of part D |
//! | `T3DD_PREP_ECS_D_REPEATS` | 5 | cold and incremental builds per option in part D |
//! | `T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN` | 0 | share T1 may lose by on a hot operation before Q-ECS1 counts it (DEC-130: none), from 0 to 10; other than 0 in a trial only |
//! | `T3DD_PREP_ECS_Q_ECS1_STRUCTURE_MARGIN` | 0 | the same on a structural change (DEC-130: none), from 0 to 10; other than 0 in a trial only |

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

/// The changes of the clock `bench_runner::clock_step_ns` watches to find its step: enough to
/// see both readings of a step that is not a whole number of nanoseconds. Not a setting: it
/// describes the clock.
const CLOCK_STEP_CHANGES: u64 = 1000;

/// The parts and loads the bench knows.
const ALL_PARTS: &str = "A1,A2,A3,A4,A5,A6,A7,A8,B1,B2,C,D,E,F";
/// The parts run by default: those of the second round (DEC-128), whose result is the default
/// output. A8, D and F are not measured again (the demand, « Ce qui ne se remesure pas »).
/// C is measured again: DEC-130 reopens Q-ECS7 (the demand, « Ce qui se remesure »).
const SECOND_ROUND_PARTS: &str = "A1,A2,A3,A4,A5,A6,A7,B1,B2,C,E";
/// The loads run by the main build, in this order.
const MAIN_PARTS: [&str; 11] = [
    "A1", "A2", "A3", "A4", "A5", "A6", "B1", "B2", "C", "E", "F",
];
/// The candidates of A8.
const MEMORY_CANDIDATES: [&str; 5] = ["t0", "t1", "t1b", "bevy_ecs", "hecs"];

const LEAST_SAMPLES: u64 = 10;
const LEAST_TRIAL_SAMPLES: u64 = 1;
/// The most decimal exponent of the values of F whose exact sum the 128 bits of its
/// accumulator hold at 4 000 000 rows and more (the spread of magnitudes, the 24 bits of a
/// mantissa and the count of values: 12 would need 126 bits).
const F_EXPONENT_MOST: f64 = 11.0;
/// Thread counts of A7 when the fastest level has enough cores (the demand's list).
const A7_THREADS: [u64; 5] = [1, 2, 4, 6, 8];
/// The most chunks a segment holds. With the default settings (at most 16 384 rows a chunk,
/// `T3DD_PREP_ECS_MAX_ROWS`), 1024 chunks of a `Position` (12 bytes) are up to 192 MiB for one
/// allocation, whatever the column holds; the bound counts chunks, not bytes: a larger
/// `T3DD_PREP_ECS_MAX_ROWS` makes such a segment larger still.
const SEGMENT_BLOCKS_MOST: u64 = 1024;
/// The most margin of Q-ECS1 a setting may give (`T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN`,
/// `…_STRUCTURE_MARGIN`), as a share: T1 allowed eleven times the time of `hecs`, far past
/// the 10 % and 25 % of the first round; a bound on the setting, not a rule.
const Q_ECS1_MARGIN_MOST: f64 = 10.0;

/// The release profile of `loops/Cargo.toml`, given again by `--config` (see prep-maths).
const PINNED_PROFILE: [&str; 8] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
    "profile.release.strip=\"symbols\"",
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

/// A list setting, its values separated by commas.
fn list_setting<T: std::str::FromStr>(name: &str, default: &str) -> Result<Vec<T>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    text.split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| Stop::Usage(format!("{name}: cannot read '{text}'")))
}

/// A list setting of whole numbers, sorted, each value once (a value given twice would make
/// two cases of the same name).
fn wholes_setting(name: &str, default: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let mut list: Vec<u64> = list_setting(name, default)?;
    if list.iter().any(|&x| x < least) {
        return Err(Stop::Usage(format!(
            "{name}: every value must be at least {least}"
        )));
    }
    list.sort_unstable();
    list.dedup();
    Ok(list)
}

/// A list setting of numbers in their order, each in `[low, high]`.
fn reals_in_order(name: &str, default: &str, low: f64, high: f64) -> Result<Vec<f64>, Stop> {
    let list: Vec<f64> = list_setting(name, default)?;
    if list.iter().any(|x| !(low..=high).contains(x)) {
        return Err(Stop::Usage(format!(
            "{name}: every value must be in [{low}, {high}]"
        )));
    }
    Ok(list)
}

/// A list setting of numbers, each in `[low, high]`, sorted, each value once.
fn reals_setting(name: &str, default: &str, low: f64, high: f64) -> Result<Vec<f64>, Stop> {
    let mut list = reals_in_order(name, default, low, high)?;
    list.sort_by(f64::total_cmp);
    list.dedup();
    Ok(list)
}

/// A setting of one number in `[low, high]`; a list is refused.
fn real_setting(name: &str, default: f64, low: f64, high: f64) -> Result<f64, Stop> {
    match reals_in_order(name, &default.to_string(), low, high)?[..] {
        [x] => Ok(x),
        _ => Err(Stop::Usage(format!("{name}: one value is required"))),
    }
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
/// it, bounded by the page and `ceiling` (as the design's rule writes them).
fn target_bytes(fraction: f64, l1d: u64, page: u64, ceiling: u64) -> u64 {
    // Truncated on purpose: the bytes that fit.
    let wanted = (fraction * l1d as f64) as u64;
    let power = if wanted == 0 {
        1
    } else {
        1u64 << (63 - wanted.leading_zeros())
    };
    power.clamp(page.min(ceiling), ceiling)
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
    /// The margins of Q-ECS1 (DEC-130: 0 by default).
    q1_margins: stats::Q1Margins,
    recorded: Map<String, Value>,
}

impl Params {
    fn wants(&self, part: &str) -> bool {
        self.parts.iter().any(|p| p == part)
    }
}

fn read_params(trial: bool) -> Result<Params, Stop> {
    let parts_text =
        setting_text("T3DD_PREP_ECS_PARTS")?.unwrap_or_else(|| SECOND_ROUND_PARTS.to_owned());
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
    // The least target of a chunk: a power of two, as every target is (the rows of F are its
    // bytes over 4).
    if !page.0.is_power_of_two() {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_ECS_PAGE_BYTES: the page ({}, {}) must be a power of two",
            page.0, page.1
        )));
    }

    let chunk_fraction = real_setting("T3DD_PREP_ECS_CHUNK_FRACTION", 0.5, 0.001, 64.0)?;
    let chunk_ceiling = whole_setting("T3DD_PREP_ECS_CHUNK_CEILING_BYTES", 1 << 20, 1)?;
    if !chunk_ceiling.is_power_of_two() {
        return Err(Stop::Usage(
            "T3DD_PREP_ECS_CHUNK_CEILING_BYTES must be a power of two".into(),
        ));
    }
    if chunk_ceiling < page.0 {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_ECS_CHUNK_CEILING_BYTES ({chunk_ceiling}) must not be below the page ({})",
            page.0
        )));
    }
    let segment_blocks = whole_setting("T3DD_PREP_ECS_SEGMENT_BLOCKS", 16, 1)?;
    if !segment_blocks.is_power_of_two() || segment_blocks > SEGMENT_BLOCKS_MOST {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_ECS_SEGMENT_BLOCKS ({segment_blocks}) must be a power of two, at most {SEGMENT_BLOCKS_MOST}"
        )));
    }
    let min_rows = whole_setting("T3DD_PREP_ECS_MIN_ROWS", 64, 1)?;
    let max_rows = whole_setting("T3DD_PREP_ECS_MAX_ROWS", 16384, 1)?;
    // A chunk holds a power of two of rows: the least is raised to one.
    if min_rows.next_power_of_two() > max_rows {
        return Err(Stop::Usage(
            "T3DD_PREP_ECS_MIN_ROWS, raised to a power of two, must not exceed T3DD_PREP_ECS_MAX_ROWS".into(),
        ));
    }
    let fractions = reals_setting(
        "T3DD_PREP_ECS_B1_FRACTIONS",
        "0.125,0.25,0.5,1,2",
        0.001,
        64.0,
    )?;
    let target = |f: f64| target_bytes(f, l1d.0, page.0, chunk_ceiling);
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
    // E also at the default size, for the rule of Q-ECS10 (« at the retained chunk size »).
    let e_default = format!("{ends},{chunk_fraction}");
    let e_fractions = reals_setting("T3DD_PREP_ECS_E_FRACTIONS", &e_default, 0.001, 64.0)?;
    let f_fractions = reals_setting("T3DD_PREP_ECS_F_FRACTIONS", &ends, 0.001, 64.0)?;
    let default_threads: Vec<String> = A7_THREADS
        .iter()
        .copied()
        .filter(|&k| k <= fast)
        .chain((!A7_THREADS.contains(&fast)).then_some(fast))
        .map(|k| k.to_string())
        .collect();
    let a7_threads = wholes_setting("T3DD_PREP_ECS_A7_THREADS", &default_threads.join(","), 1)?;
    // The speedup of A7 is read over one thread.
    if !a7_threads.contains(&1) {
        return Err(Stop::Usage(
            "T3DD_PREP_ECS_A7_THREADS: 1 is required (the speedup is read over one thread)".into(),
        ));
    }
    let c2_point = reals_in_order("T3DD_PREP_ECS_C2_POINT", "100,-200,300", -1e9, 1e9)?;
    if c2_point.len() != 3 {
        return Err(Stop::Usage(
            "T3DD_PREP_ECS_C2_POINT: three coordinates are required".into(),
        ));
    }
    let loads = json!({
        "sizes": wholes_setting("T3DD_PREP_ECS_SIZES", "10000,100000,1000000,4000000", 16)?,
        "sample_ms": whole_setting("T3DD_PREP_ECS_SAMPLE_MS", 20, 1)?,
        "warmup_ms": whole_setting("T3DD_PREP_ECS_WARMUP_MS", 300, 1)?,
        "seed": whole_setting("T3DD_PREP_ECS_SEED", 20_261_117, 0)?,
        "chunk": {
            "fraction": chunk_fraction,
            "ceiling_bytes": chunk_ceiling,
            "target_bytes": target(chunk_fraction),
            "min_rows": min_rows,
            "max_rows": max_rows,
            "spare_per_column": whole_setting("T3DD_PREP_ECS_SPARE_PER_COLUMN", 1, 0)?,
            "segment_blocks": segment_blocks,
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
        "c2_point": c2_point,
        "c2_radius": real_setting("T3DD_PREP_ECS_C2_RADIUS", 800.0, 0.001, 1e9)?,
        "e_threads": whole_setting("T3DD_PREP_ECS_E_THREADS", fast, 1)?,
        "e_chunks": chunk_list(&e_fractions),
        "e_batches": wholes_setting("T3DD_PREP_ECS_E_BATCHES", "1,2,4,8,16", 1)?,
        "f_sizes": wholes_setting("T3DD_PREP_ECS_F_SIZES", "1000000,4000000", 16)?,
        "f_threads": whole_setting("T3DD_PREP_ECS_F_THREADS", fast, 1)?,
        "f_chunks": chunk_list(&f_fractions),
        "f_exponent": real_setting("T3DD_PREP_ECS_F_EXPONENT", 6.0, 0.0, F_EXPONENT_MOST)?,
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
        q1_margins: margins_admitted(
            stats::Q1Margins {
                hot: real_setting(
                    "T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN",
                    0.0,
                    0.0,
                    Q_ECS1_MARGIN_MOST,
                )?,
                structure: real_setting(
                    "T3DD_PREP_ECS_Q_ECS1_STRUCTURE_MARGIN",
                    0.0,
                    0.0,
                    Q_ECS1_MARGIN_MOST,
                )?,
            },
            trial,
        )?,
        recorded: build_environment()?,
    })
}

/// The margins of Q-ECS1, admitted other than 0 in a trial only: with a margin, a gain beyond
/// the noise would no longer be counted, against DEC-130 (every gain read beyond the noise
/// counts): on a hot row, a gain of `hecs`, in the case of the rule; on a structural row, a
/// gain of `hecs` or `bevy_ecs`, as a gain to combine.
fn margins_admitted(margins: stats::Q1Margins, trial: bool) -> Result<stats::Q1Margins, Stop> {
    if trial || (margins.hot == 0.0 && margins.structure == 0.0) {
        return Ok(margins);
    }
    Err(Stop::Usage(format!(
        "T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN ({}) and T3DD_PREP_ECS_Q_ECS1_STRUCTURE_MARGIN ({}): a margin other than 0 is admitted in a trial only (--trial); in a measure, a gain beyond the noise would no longer be counted, against DEC-130: on a hot row, a gain of hecs, in the case of the rule; on a structural row, a gain of hecs or bevy_ecs, as a gain to combine",
        margins.hot, margins.structure
    )))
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

/// `list` in an order drawn from `seed` (Fisher-Yates on SplitMix64, as the loads draw).
fn shuffled<T>(mut list: Vec<T>, seed: u64) -> Vec<T> {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    for k in (1..list.len()).rev() {
        // The rank below `k + 1` by multiplication: no division.
        let j = ((u128::from(next()) * (k as u128 + 1)) >> 64) as usize;
        list.swap(k, j);
    }
    list
}

/// The launches of run `run`: each timed launch, and each round of A8 (one launch of every
/// candidate, in an order drawn too), in an order drawn from `seed` and the run.
fn launches_of_run(timed: &[Launch], memory_rounds: u64, seed: u64, run: u64) -> Vec<Launch> {
    let mut slots: Vec<Vec<Launch>> = timed.iter().map(|l| vec![l.clone()]).collect();
    for round in 0..memory_rounds {
        let candidates = MEMORY_CANDIDATES
            .iter()
            .map(|&candidate| Launch::Memory { candidate, round })
            .collect();
        slots.push(shuffled(
            candidates,
            seed ^ run.rotate_left(32) ^ (round + 1),
        ));
    }
    shuffled(slots, seed ^ run.rotate_left(32))
        .into_iter()
        .flatten()
        .collect()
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
    /// A8 for this candidate, in this round of the run.
    Memory { candidate: &'static str, round: u64 },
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

    /// Runs one launch of `variant` with `params`; its output read back, also when a case
    /// failed its check (exit status 1: the output says which, `check_failed`).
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
        // 1: a case failed its check, the output written; any other failure wrote nothing.
        if !status.success() && status.code() != Some(1) {
            return Err(Stop::Failed(format!(
                "the launch {name} failed ({status}) and wrote no output; what it said is on the error output above (prep-ecs-loops: …)"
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
        // The second round (DEC-128): the first result stays as it is.
        "bench/resultats/P1/prep-ecs-tour2.json"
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
            "q_ecs1_margins": p.q1_margins.json(),
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let loops = root.join(LOOPS);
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
        let derive_folder = root.join(derive::PROJECT);
        let mut folders = vec![&loops];
        if self.params()?.wants("D") {
            folders.push(&derive_folder);
        }
        for folder in folders {
            let meta = text_in(
                folder,
                "cargo",
                &["metadata", "--format-version", "1", "--locked"],
            )
            .map_err(Stop::Failed)?;
            let meta: Value =
                serde_json::from_str(&meta).map_err(|e| Stop::Failed(e.to_string()))?;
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
        let mut gathered = Gathered::default();
        let outcome = self.gather(context, &mut gathered);
        // The step of the clock the loads read (`Instant`, on this machine), read once the
        // launches are over: the noise rule reads it in the unit of each metric.
        let clock_step_ns = bench_runner::clock_step_ns(CLOCK_STEP_CHANGES);
        stats::summarise(&mut gathered.merged, clock_step_ns);
        if let Err(stop) = outcome {
            // What passed, put together, kept beside the raw outputs; nothing is published as
            // a result.
            let path = context.raw.join("partial-summary.json");
            let message: &str = match &stop {
                Stop::Usage(m) | Stop::Refused(m) | Stop::Load(m) | Stop::Failed(m) => m,
            };
            let partial = json!({
                "error": message,
                "runs": gathered.log,
                "memory": gathered.memory,
                "allocations": gathered.allocations,
                "part_d": gathered.part_d,
                // What the `clock_tick_ns` of each case is read from, and the rule that reads
                // them, as in a result.
                "noise_rule": stats::noise_rule(),
                "clock_step_ns": clock_step_ns,
                "cases": gathered.merged,
            });
            // Personal paths hidden, as in `failed.json` beside it.
            let kept = serde_json::to_string_pretty(&partial)
                .map_err(|e| e.to_string())
                .and_then(|t| {
                    std::fs::write(&path, bench_runner::hide_personal(&t) + "\n")
                        .map_err(|e| e.to_string())
                });
            let fate = match kept {
                Ok(()) => format!("what passed is in {}", path.display()),
                Err(e) => format!("what passed could not be kept ({e})"),
            };
            return Err(match stop {
                Stop::Failed(m) => Stop::Failed(format!("{m}; {fate}")),
                other => other,
            });
        }
        let p = self.params()?;
        let fractions: Vec<(String, Option<f64>)> =
            p.b1.iter().map(|(l, f, _)| (l.clone(), *f)).collect();
        let questions = stats::questions(
            &gathered.merged,
            &fractions,
            &gathered.memory,
            &gathered.part_d,
            p.q1_margins,
        );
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
            "protocol_of_the_inputs": gathered.protocol,
            "thread_classes": stats::thread_classes(&gathered.merged, &gathered.log),
            "absent": gathered.absent,
            "noise_rule": stats::noise_rule(),
            "clock_step_ns": clock_step_ns,
            "runs": gathered.log,
            "questions": questions,
            "allocations": gathered.allocations,
            "allocations_expected": stats::allocations_expected(&gathered.allocations),
            "memory": gathered.memory,
            "part_d": gathered.part_d,
            "cases": gathered.merged,
        }))
    }
}

/// What the launches gave so far.
#[derive(Default)]
struct Gathered {
    merged: Vec<Value>,
    absent: Value,
    protocol: Value,
    memory: Vec<Value>,
    log: Vec<Value>,
    allocations: Value,
    part_d: Value,
}

impl PrepEcs {
    /// Runs every launch of every run, the count of the allocations and part D, into
    /// `gathered`; stops at the first failure, what passed kept there.
    fn gather(&self, context: &Context, gathered: &mut Gathered) -> Result<(), Stop> {
        let p = self.params()?;
        let mut timed: Vec<Launch> = Vec::new();
        let main_parts: Vec<&str> = MAIN_PARTS.iter().copied().filter(|m| p.wants(m)).collect();
        if !main_parts.is_empty() {
            timed.push(Launch::Main);
        }
        if p.wants("A7") {
            for k in p.loads["a7_threads"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
            {
                timed.push(Launch::Parallel(k));
            }
        }
        let base = |samples: u64, order_seed: u64| {
            let mut v = p.loads.clone();
            v["samples"] = json!(samples);
            v["order_seed"] = json!(order_seed);
            v
        };
        let seed = p.loads["seed"].as_u64().unwrap_or(0);
        for run in 0..p.runs {
            let samples = samples_of_run(p.samples, p.runs, run);
            let memory_rounds = if p.wants("A8") {
                samples_of_run(p.a8_samples, p.runs, run)
            } else {
                0
            };
            let order_seed = seed.wrapping_add(run);
            for launch in launches_of_run(&timed, memory_rounds, order_seed, run) {
                let (variant, name, params) = match &launch {
                    Launch::Main => {
                        let mut v = base(samples, order_seed);
                        v["mode"] = json!("timed");
                        v["parts"] = json!(main_parts);
                        (&MAIN, format!("main-run{run}"), v)
                    }
                    Launch::Parallel(k) => {
                        let mut v = base(samples, order_seed);
                        v["mode"] = json!("timed");
                        v["parts"] = json!(["A7"]);
                        v["threads"] = json!(k);
                        (&MULTI_THREADED, format!("a7-{k}-threads-run{run}"), v)
                    }
                    Launch::Memory { candidate, round } => {
                        let mut v = base(1, order_seed);
                        v["mode"] = json!("memory");
                        v["memory"] = json!({ "candidate": candidate, "n": p.loads["a8_n"] });
                        (&MAIN, format!("a8-{candidate}-run{run}-{round}"), v)
                    }
                };
                let out = self.launch(context, variant, &name, &params)?;
                gathered.log.push(json!({ "run": run, "launch": name, "conditions_after": context.machine.conditions(), "calling_thread_class": out["calling_thread_class"] }));
                match &launch {
                    Launch::Memory { .. } => gathered.memory.push(out["memory"].clone()),
                    _ => {
                        if gathered.absent.is_null() {
                            gathered.absent = out["absent"].clone();
                            gathered.protocol = out["protocol"].clone();
                        }
                        stats::merge(&mut gathered.merged, &out)
                            .map_err(|e| Stop::Failed(format!("launch {name}: {e}")))?;
                    }
                }
            }
        }

        if p.wants("A4") || p.wants("A5") {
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
            gathered.log.push(json!({ "launch": "allocations", "conditions_after": context.machine.conditions() }));
            gathered.allocations = out["cases"].clone();
            let failed: Vec<String> = out["cases"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(stats::check_failure)
                .collect();
            if !failed.is_empty() {
                return Err(Stop::Failed(format!(
                    "the count of the allocations: {}",
                    failed.join("; ")
                )));
            }
        }

        if p.wants("D") {
            let before = context.machine.conditions();
            gathered.part_d = derive::run(&context.root, &context.raw, &p.derive)?;
            gathered.log.push(json!({ "launch": "part D", "conditions_before": before, "conditions_after": context.machine.conditions() }));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chunk_target_is_a_power_of_two_between_the_page_and_one_mebibyte() {
        let mib = 1 << 20;
        assert_eq!(target_bytes(0.5, 128 * 1024, 16 * 1024, mib), 64 * 1024);
        assert_eq!(target_bytes(0.125, 128 * 1024, 16 * 1024, mib), 16 * 1024);
        assert_eq!(target_bytes(0.125, 32 * 1024, 16 * 1024, mib), 16 * 1024);
        assert_eq!(target_bytes(0.5, 48 * 1024, 4 * 1024, mib), 16 * 1024);
        assert_eq!(target_bytes(64.0, 128 * 1024, 16 * 1024, mib), mib);
        assert_eq!(target_bytes(64.0, 128 * 1024, 16 * 1024, 1 << 18), 1 << 18);
    }

    #[test]
    fn launches_are_drawn_and_a8_goes_by_rounds() {
        let mut drawn = shuffled((0..10).collect::<Vec<u32>>(), 7);
        assert_eq!(drawn, shuffled((0..10).collect::<Vec<u32>>(), 7));
        assert_ne!(drawn, shuffled((0..10).collect::<Vec<u32>>(), 8));
        drawn.sort_unstable();
        assert_eq!(drawn, (0..10).collect::<Vec<u32>>());
        assert!(shuffled(Vec::<u8>::new(), 1).is_empty());
        let timed = [Launch::Main, Launch::Parallel(1), Launch::Parallel(2)];
        let run = launches_of_run(&timed, 2, 5, 0);
        assert_eq!(run.len(), 3 + 2 * MEMORY_CANDIDATES.len());
        assert_ne!(run, launches_of_run(&timed, 2, 5, 1));
        // The launches of A8 come in rounds: every candidate once before any twice.
        let memory: Vec<&Launch> = run
            .iter()
            .filter(|l| matches!(l, Launch::Memory { .. }))
            .collect();
        for round in memory.chunks(MEMORY_CANDIDATES.len()) {
            let mut seen: Vec<(&str, u64)> = round
                .iter()
                .filter_map(|l| match l {
                    Launch::Memory { candidate, round } => Some((*candidate, *round)),
                    _ => None,
                })
                .collect();
            assert!(seen.windows(2).all(|w| w[0].1 == w[1].1), "{seen:?}");
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), MEMORY_CANDIDATES.len());
        }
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
    fn a_margin_of_q_ecs1_is_for_a_trial_only() {
        let none = stats::Q1Margins {
            hot: 0.0,
            structure: 0.0,
        };
        let hot = stats::Q1Margins { hot: 0.1, ..none };
        let structure = stats::Q1Margins {
            structure: 0.25,
            ..none
        };
        assert_eq!(margins_admitted(none, false).ok(), Some(none));
        assert_eq!(margins_admitted(none, true).ok(), Some(none));
        for margins in [hot, structure] {
            assert_eq!(margins_admitted(margins, true).ok(), Some(margins));
            assert!(matches!(
                margins_admitted(margins, false),
                Err(Stop::Usage(m)) if m.contains("admitted in a trial only")
            ));
        }
    }

    #[test]
    fn the_default_parts_are_those_of_the_second_round() {
        // Every known part but A8, D and F, in the order of the known parts.
        let expected: Vec<&str> = ALL_PARTS
            .split(',')
            .filter(|p| !["A8", "D", "F"].contains(p))
            .collect();
        assert_eq!(SECOND_ROUND_PARTS.split(',').collect::<Vec<_>>(), expected);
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
