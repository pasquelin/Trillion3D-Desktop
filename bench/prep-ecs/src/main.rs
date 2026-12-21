//! The command of the preparatory bench `prep-ecs`: the storage of the components written in
//! safe Rust (witnesses T0, T1, T1-B) against `bevy_ecs` and `hecs`, the size of a chunk, the
//! marking of changes, positions in double precision, the cost of a derivation of reflection to
//! compile, the parallel traversal, and a sum of floats that does not depend on the chunks
//! (README.md of the bench; the demand: `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs -- [--trial] [--output <file>]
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
// The key of the allocations a case expects, one file for both.
#[path = "../loops/src/expected.rs"]
mod expected;
mod stats;
// The names both sides write, one file for both.
#[path = "../loops/src/fields.rs"]
mod fields;

use bench_runner::{
    Bench, CheckedBuild, Context, CpuLevel, SplitMix64, Stop, TimedProgram, VariantOutput,
    bounded_real_setting, bounded_reals_setting, machine_cpu, names_given_in,
    pinned_release_stripped, recorded_versions, setting_text, sorted_wholes_setting, whole_setting,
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

const LOOPS: &str = LOOPS_PROGRAM.folder;
/// The program the bench runs and measures, as `ps` names it.
const LOOPS_NAME: &str = LOOPS_PROGRAM.program;

/// The setting of the CPU level of the builds.
const CPU_SETTING: &str = "T3DD_PREP_ECS_CPU";

/// The parts and loads the bench knows.
const ALL_PARTS: &[&str] = &[
    fields::A1,
    fields::A2,
    fields::A3,
    fields::A4,
    fields::A5,
    fields::A6,
    fields::A7,
    fields::A8,
    fields::B1,
    fields::B2,
    fields::C,
    "D",
    fields::E,
    fields::F,
];
/// The parts run by default: those of the second round (DEC-128), whose result is the default
/// output. A8, D and F are not measured again (the demand, « Ce qui ne se remesure pas »).
/// C is measured again: DEC-130 reopens Q-ECS7 (the demand, « Ce qui se remesure »).
const SECOND_ROUND_PARTS: &[&str] = &[
    fields::A1,
    fields::A2,
    fields::A3,
    fields::A4,
    fields::A5,
    fields::A6,
    fields::A7,
    fields::B1,
    fields::B2,
    fields::C,
    fields::E,
];
/// The result file: the one of the second round (DEC-128; the first result stays as it is) with
/// its parts, a name of its own with others.
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1", "-tour2"));

/// What the result file of a measure of `parts` adds to its name: nothing for those of the second
/// round, else each part measured.
fn variant_parts(parts: &[&str]) -> Vec<String> {
    if parts == SECOND_ROUND_PARTS {
        return Vec::new();
    }
    parts.iter().map(|&part| part.to_owned()).collect()
}

/// The loads run by the main build, in this order.
const MAIN_PARTS: [&str; 11] = [
    fields::A1,
    fields::A2,
    fields::A3,
    fields::A4,
    fields::A5,
    fields::A6,
    fields::B1,
    fields::B2,
    fields::C,
    fields::E,
    fields::F,
];
/// The candidates of A8.
const MEMORY_CANDIDATES: [&str; 5] = [
    fields::T0,
    fields::T1,
    fields::T1B,
    fields::BEVY_ECS,
    fields::HECS,
];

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

/// A list setting of numbers, each in `[low, high]`, sorted, each value once.
fn sorted_reals_setting(name: &str, default: &str, low: f64, high: f64) -> Result<Vec<f64>, Stop> {
    let mut list = bounded_reals_setting(name, default, low, high)?;
    list.sort_by(f64::total_cmp);
    list.dedup();
    Ok(list)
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

/// The keys of `sysctl` that give the L1 data cache: of the fastest level of cores, else of the
/// machine.
const L1D_FASTEST_LEVEL_KEY: &str = "hw.perflevel0.l1dcachesize";
const L1D_KEY: &str = "hw.l1dcachesize";

/// The L1 data cache of the fastest level of cores (DEC-105: read, never supposed).
fn read_l1d() -> Option<u64> {
    bench_runner::sysctl_number(L1D_FASTEST_LEVEL_KEY)
        .or_else(|| bench_runner::sysctl_number(L1D_KEY))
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
    bench_runner::page_by_getconf().ok()
}

fn read_fast_cores() -> Option<u64> {
    bench_runner::sysctl_number(bench_runner::PERFORMANCE_CORES_KEY)
        .or_else(bench_runner::pair::units)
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
    parts: Vec<&'static str>,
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
        self.parts.contains(&part)
    }
}

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `a7_threads`.
const A7_THREADS_VAR: &str = "T3DD_PREP_ECS_A7_THREADS";
/// The variable of the setting `c2_point`.
const C2_POINT_VAR: &str = "T3DD_PREP_ECS_C2_POINT";
/// The variable of the setting `chunk_ceiling_bytes`.
const CHUNK_CEILING_BYTES_VAR: &str = "T3DD_PREP_ECS_CHUNK_CEILING_BYTES";
/// The variable of the setting `max_rows`.
const MAX_ROWS_VAR: &str = "T3DD_PREP_ECS_MAX_ROWS";
/// The variable of the setting `min_rows`.
const MIN_ROWS_VAR: &str = "T3DD_PREP_ECS_MIN_ROWS";
/// The variable of the setting `page_bytes`.
const PAGE_BYTES_VAR: &str = "T3DD_PREP_ECS_PAGE_BYTES";
/// The variable of the setting `q_ecs1_hot_margin`.
const Q_ECS1_HOT_MARGIN_VAR: &str = "T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN";
/// The variable of the setting `q_ecs1_structure_margin`.
const Q_ECS1_STRUCTURE_MARGIN_VAR: &str = "T3DD_PREP_ECS_Q_ECS1_STRUCTURE_MARGIN";
/// The variable of the setting `runs`.
const RUNS_VAR: &str = "T3DD_PREP_ECS_RUNS";
/// The variable of the setting `samples`.
const SAMPLES_VAR: &str = "T3DD_PREP_ECS_SAMPLES";
/// The variable of the setting `segment_blocks`.
const SEGMENT_BLOCKS_VAR: &str = "T3DD_PREP_ECS_SEGMENT_BLOCKS";

/// Whether chunks of `min_rows` to `max_rows` rows, `segment_blocks` to a segment, can be built,
/// or why not. A chunk holds a power of two of rows: the least is raised to one, the most lowered
/// to one.
fn rows_admitted(min_rows: u64, max_rows: u64, segment_blocks: u64) -> Result<(), String> {
    if min_rows
        .checked_next_power_of_two()
        .is_none_or(|least| least > max_rows)
    {
        return Err(format!(
            "{MIN_ROWS_VAR}, raised to a power of two, must not exceed {MAX_ROWS_VAR}"
        ));
    }
    // The rows of a segment are counted by the row of an entity, a whole of 32 bits; a chunk of
    // 2^32 rows would be taken for a column without chunks.
    if max_rows.ilog2() + segment_blocks.ilog2() >= u32::BITS {
        return Err(format!(
            "{MAX_ROWS_VAR} ({max_rows}), lowered to a power of two, times {SEGMENT_BLOCKS_VAR} \
             ({segment_blocks}) must stay below 2^{}: a row is counted on {} bits",
            u32::BITS,
            u32::BITS
        ));
    }
    Ok(())
}

fn read_params(trial: bool) -> Result<Params, Stop> {
    let parts = names_given_in(
        &setting_text,
        "T3DD_PREP_ECS_PARTS",
        SECOND_ROUND_PARTS,
        ALL_PARTS,
    )?;
    let least = bench_runner::least_samples(trial);
    let samples = whole_setting(SAMPLES_VAR, 21, least)?;
    let runs = whole_setting(RUNS_VAR, 3, 1)?;
    if runs > samples {
        return Err(Stop::Usage(format!(
            "{RUNS_VAR} ({runs}) must not exceed {SAMPLES_VAR} ({samples})"
        )));
    }
    let a8_samples = whole_setting("T3DD_PREP_ECS_A8_SAMPLES", 10, least)?;
    let cpu = setting_text(CPU_SETTING)?
        .unwrap_or_else(|| bench_runner::PREPARATORY_CPU_LEVEL.to_owned());
    if cpu.is_empty()
        || !cpu
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(Stop::Usage(format!(
            "{CPU_SETTING}: '{cpu}' is not a CPU name"
        )));
    }
    let l1d = machine_fact("T3DD_PREP_ECS_L1D_BYTES", read_l1d)?;
    let page = machine_fact(PAGE_BYTES_VAR, read_page)?;
    let fast_cores = machine_fact("T3DD_PREP_ECS_FAST_CORES", read_fast_cores)?;
    let fast = fast_cores.0;
    // The least target of a chunk: a power of two, as every target is (the rows of F are its
    // bytes over 4).
    if !page.0.is_power_of_two() {
        return Err(Stop::Usage(format!(
            "{PAGE_BYTES_VAR}: the page ({}, {}) must be a power of two",
            page.0, page.1
        )));
    }

    let chunk_fraction = bounded_real_setting("T3DD_PREP_ECS_CHUNK_FRACTION", 0.5, 0.001, 64.0)?;
    let chunk_ceiling = whole_setting(CHUNK_CEILING_BYTES_VAR, 1 << 20, 1)?;
    if !chunk_ceiling.is_power_of_two() {
        return Err(Stop::Usage(format!(
            "{CHUNK_CEILING_BYTES_VAR} must be a power of two"
        )));
    }
    if chunk_ceiling < page.0 {
        return Err(Stop::Usage(format!(
            "{CHUNK_CEILING_BYTES_VAR} ({chunk_ceiling}) must not be below the page ({})",
            page.0
        )));
    }
    let segment_blocks = whole_setting(SEGMENT_BLOCKS_VAR, 16, 1)?;
    if !segment_blocks.is_power_of_two() || segment_blocks > SEGMENT_BLOCKS_MOST {
        return Err(Stop::Usage(format!(
            "{SEGMENT_BLOCKS_VAR} ({segment_blocks}) must be a power of two, at most {SEGMENT_BLOCKS_MOST}"
        )));
    }
    let min_rows = whole_setting(MIN_ROWS_VAR, 64, 1)?;
    let max_rows = whole_setting(MAX_ROWS_VAR, 16384, 1)?;
    rows_admitted(min_rows, max_rows, segment_blocks).map_err(Stop::Usage)?;
    let fractions = sorted_reals_setting(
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
                .map(|&f| json!({ fields::LABEL: label(f), fields::FRACTION: f, fields::TARGET_BYTES: target(f) }))
                .collect::<Vec<_>>()
        )
    };
    let ends = format!("{},{}", fractions[0], fractions[fractions.len() - 1]);
    // E also at the default size, for the rule of Q-ECS10 (« at the retained chunk size »).
    let e_default = format!("{ends},{chunk_fraction}");
    let e_fractions = sorted_reals_setting("T3DD_PREP_ECS_E_FRACTIONS", &e_default, 0.001, 64.0)?;
    let f_fractions = sorted_reals_setting("T3DD_PREP_ECS_F_FRACTIONS", &ends, 0.001, 64.0)?;
    let default_threads: Vec<String> = A7_THREADS
        .iter()
        .copied()
        .filter(|&k| k <= fast)
        .chain((!A7_THREADS.contains(&fast)).then_some(fast))
        .map(|k| k.to_string())
        .collect();
    let a7_threads = sorted_wholes_setting(
        A7_THREADS_VAR,
        &default_threads.join(bench_runner::LIST_SEPARATOR),
        1,
    )?;
    // The speedup of A7 is read over one thread.
    if !a7_threads.contains(&1) {
        return Err(Stop::Usage(format!(
            "{A7_THREADS_VAR}: 1 is required (the speedup is read over one thread)"
        )));
    }
    let c2_point = bounded_reals_setting(C2_POINT_VAR, "100,-200,300", -1e9, 1e9)?;
    if c2_point.len() != 3 {
        return Err(Stop::Usage(format!(
            "{C2_POINT_VAR}: three coordinates are required"
        )));
    }
    let loads = json!({
        fields::SIZES: sorted_wholes_setting("T3DD_PREP_ECS_SIZES", "10000,100000,1000000,4000000", 16)?,
        fields::SAMPLE_MS: whole_setting("T3DD_PREP_ECS_SAMPLE_MS", 20, 1)?,
        fields::WARMUP_MS: whole_setting("T3DD_PREP_ECS_WARMUP_MS", 300, 1)?,
        fields::SEED: whole_setting("T3DD_PREP_ECS_SEED", 20_261_117, 0)?,
        fields::CHUNK: {
            fields::FRACTION: chunk_fraction,
            "ceiling_bytes": chunk_ceiling,
            fields::TARGET_BYTES: target(chunk_fraction),
            fields::MIN_ROWS: min_rows,
            fields::MAX_ROWS: max_rows,
            fields::SPARE_PER_COLUMN: whole_setting("T3DD_PREP_ECS_SPARE_PER_COLUMN", 1, 0)?,
            fields::SEGMENT_BLOCKS: segment_blocks,
        },
        fields::B1_CHUNKS: b1.iter().map(|(l, f, t)| json!({ fields::LABEL: l, fields::FRACTION: f, fields::TARGET_BYTES: t })).collect::<Vec<_>>(),
        fields::B_N: whole_setting("T3DD_PREP_ECS_B_ENTITIES", 1_000_000, 16)?,
        fields::A4_FRACTION: bounded_real_setting("T3DD_PREP_ECS_A4_FRACTION", 0.1, 0.0, 1.0)?,
        fields::A5_CHURN: whole_setting("T3DD_PREP_ECS_A5_CHURN", 100_000, 1)?,
        fields::A6_N: whole_setting("T3DD_PREP_ECS_A6_ENTITIES", 1_000_000, 16)?,
        fields::A6_FRACTIONS: sorted_reals_setting("T3DD_PREP_ECS_A6_FRACTIONS", "0.01,0", 0.0, 1.0)?,
        fields::A7_SIZES: sorted_wholes_setting("T3DD_PREP_ECS_A7_SIZES", "1000000,4000000", 16)?,
        "a7_threads": a7_threads,
        "a8_n": whole_setting("T3DD_PREP_ECS_A8_ENTITIES", 1_000_000, 1)?,
        fields::B2_FRACTIONS: sorted_reals_setting("T3DD_PREP_ECS_B2_FRACTIONS", "0.01,0.1,1", 0.0, 1.0)?,
        fields::C_SIZES: sorted_wholes_setting("T3DD_PREP_ECS_C_SIZES", "65536,1048576", 16)?,
        fields::C2_POINT: c2_point,
        fields::C2_RADIUS: bounded_real_setting("T3DD_PREP_ECS_C2_RADIUS", 800.0, 0.001, 1e9)?,
        fields::E_THREADS: whole_setting("T3DD_PREP_ECS_E_THREADS", fast, 1)?,
        fields::E_CHUNKS: chunk_list(&e_fractions),
        fields::E_BATCHES: sorted_wholes_setting("T3DD_PREP_ECS_E_BATCHES", "1,2,4,8,16", 1)?,
        fields::F_SIZES: sorted_wholes_setting("T3DD_PREP_ECS_F_SIZES", "1000000,4000000", 16)?,
        fields::F_THREADS: whole_setting("T3DD_PREP_ECS_F_THREADS", fast, 1)?,
        fields::F_CHUNKS: chunk_list(&f_fractions),
        fields::F_EXPONENT: bounded_real_setting("T3DD_PREP_ECS_F_EXPONENT", 6.0, 0.0, F_EXPONENT_MOST)?,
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
                hot: bounded_real_setting(Q_ECS1_HOT_MARGIN_VAR, 0.0, 0.0, Q_ECS1_MARGIN_MOST)?,
                structure: bounded_real_setting(
                    Q_ECS1_STRUCTURE_MARGIN_VAR,
                    0.0,
                    0.0,
                    Q_ECS1_MARGIN_MOST,
                )?,
            },
            trial,
        )?,
        recorded: bench_runner::rust_build_environment_or_stop()?,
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
        "{Q_ECS1_HOT_MARGIN_VAR} ({}) and {Q_ECS1_STRUCTURE_MARGIN_VAR} ({}): a margin other than 0 is admitted in a trial only (--trial); in a measure, a gain beyond the noise would no longer be counted, against DEC-130: on a hot row, a gain of hecs, in the case of the rule; on a structural row, a gain of hecs or bevy_ecs, as a gain to combine",
        margins.hot, margins.structure
    )))
}

/// The measured program, each variant built into a folder of its own. Its versions are read with
/// the variants, not by `TimedBuild::build_at_machine_level`.
const LOOPS_PROGRAM: TimedProgram<'static> = bench_runner::timed_program!("loops", &[]);

/// The arguments of the build of `variant` at `cpu`, for the host read, run in the folder of the
/// loads.
fn build_args(variant: &Variant, cpu: &CpuLevel) -> Vec<String> {
    // Every key `loops/Cargo.toml` writes, `strip` among them.
    LOOPS_PROGRAM.variant_build_args(
        cpu,
        variant.name,
        &pinned_release_stripped(),
        variant.features,
    )
}

fn program(root: &Path, variant: &Variant) -> PathBuf {
    LOOPS_PROGRAM.variant_path(root, variant.name)
}

/// Whether a build is the one asked for, or why not, from what it says it was compiled for: at
/// the level `cpu`, whatever it is, its extensions on exactly as the compiler sets them there,
/// no debug assertions (`CpuLevel::check_release_with`, DEC-148); its options as asked.
fn built_as_asked(variant: &Variant, cpu: &CpuLevel, compiled: &Value) -> Result<(), String> {
    cpu.check_release_with(
        compiled,
        &json!({
            fields::BEVY_MULTI_THREADED: variant.features == MULTI_THREADED.features,
            fields::COUNT_ALLOCATIONS: variant.features == COUNTING.features,
        }),
    )
}

/// `list` in an order drawn from `seed` (Fisher-Yates on the generator every bench shares, as
/// the loads draw).
fn shuffled<T>(mut list: Vec<T>, seed: u64) -> Vec<T> {
    let mut rng = SplitMix64::new(seed);
    // The rank below `n` by multiplication: no division.
    bench_runner::shuffle_by(&mut list, |n| {
        ((u128::from(rng.next_u64()) * n as u128) >> 64) as usize
    });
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
    /// The level of the builds, read with the settings, before the lock and any build.
    level: Option<CpuLevel>,
    versions: Value,
    toolchain: Value,
    builds: Vec<Value>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepEcs::default())
}

/// Why the output of the launch `name` is not read, from its exit status (`code`, and `status` as
/// the system says it); `None` when it is read: 0, or 1, a case that failed its check, the output
/// written. After any other failure the output is missing or cut (a full disk).
fn launch_failure(name: &str, code: Option<i32>, status: &str) -> Option<String> {
    (!matches!(code, Some(0 | 1))).then(|| {
        format!(
            "the launch {name} failed ({status}); its output, if any, is not read; what it said is on the error output above (prep-ecs-loops: …)"
        )
    })
}

impl PrepEcs {
    fn params(&self) -> Result<&Params, Stop> {
        bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)
    }

    fn variants(&self) -> Result<Vec<&'static Variant>, Stop> {
        let p = self.params()?;
        let mut v: Vec<&'static Variant> = Vec::new();
        if MAIN_PARTS.iter().any(|m| p.wants(m)) || p.wants(fields::A8) {
            v.push(&MAIN);
        }
        if p.wants(fields::A7) {
            v.push(&MULTI_THREADED);
        }
        if p.wants(fields::A4) || p.wants(fields::A5) {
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
        bench_runner::write_json(&params_file, params).map_err(Stop::Failed)?;
        bench_runner::say!("launch {name}");
        let status = Command::new(program(&context.root, variant))
            .arg(bench_runner::PARAMS)
            .arg(&params_file)
            .arg(bench_runner::OUTPUT_OPTION)
            .arg(&output)
            .status()
            .map_err(bench_runner::not_run(LOOPS_NAME))?;
        if let Some(why) = launch_failure(name, status.code(), &status.to_string()) {
            return Err(Stop::Failed(why));
        }
        bench_runner::read_json(&output).map_err(Stop::Failed)
    }
}

impl Bench for PrepEcs {
    bench_runner::bench_identity! {
        variant_output: OUTPUT,
        programs: &[LOOPS_NAME],
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(trial)?;
        OUTPUT.name(&variant_parts(&p.parts));
        // The level of the builds, read by the compiler on this machine, never assumed (its
        // `rustc -vV` is the toolchain's): a level refused stops the run before the lock.
        let level = machine_cpu(&root.join(LOOPS))
            .map_err(Stop::Failed)?
            .named_by_setting(CPU_SETTING, &p.cpu)?;
        let written = json!({
            fields::PARTS: p.parts,
            fields::SAMPLES: p.samples,
            "runs": p.runs,
            "cpu": p.cpu,
            "a8_samples": p.a8_samples,
            "l1d_bytes": { "value": p.l1d.0, "found": p.l1d.1 },
            "page_bytes": { "value": p.page.0, "found": p.page.1 },
            "fast_cores": { "value": p.fast_cores.0, "found": p.fast_cores.1 },
            "loads": p.loads,
            "part_d": { "structs": p.derive.structs, "enums": p.derive.enums, "repeats": p.derive.repeats },
            fields::ALLOCATION_WARMUP_PASSES: p.allocation.0,
            fields::ALLOCATION_PASSES: p.allocation.1,
            "q_ecs1_margins": p.q1_margins.json(),
            "build_environment": p.recorded,
        });
        self.params = Some(p);
        self.level = Some(level);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let loops = root.join(LOOPS);
        let wanted = [
            fields::BEVY_ECS,
            "bevy_tasks",
            fields::HECS,
            "atomic_refcell",
            fields::GLAM,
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
            versions.extend(recorded_versions(folder, &wanted)?);
        }
        versions.sort_by_key(|v| v.to_string());
        versions.dedup();
        self.versions = json!(versions);
        let level = bench_runner::read_before(&self.level, bench_runner::THE_CPU_LEVEL)?;
        self.toolchain = level.toolchain()?;
        for variant in self.variants()? {
            bench_runner::say!("building {}", variant.name);
            let built = CheckedBuild {
                folder: &loops,
                from_root: Some(LOOPS),
                args: &build_args(variant, level),
                log: &context.raw.join(format!("build-{}.log", variant.name)),
                what: &level.build_named(&format!("the build of {}", variant.name)),
                program: &program(root, variant),
                describe: &[bench_runner::DESCRIBE_OPTION],
            }
            .run(&|compiled| built_as_asked(variant, level, compiled))?;
            self.builds.push(json!({ "variant": variant.name, "features": variant.features, "build": built.replay, fields::COMPILED: built.compiled }));
        }
        if self.params()?.wants("D") {
            bench_runner::say!("preparing part D");
            derive::prepare(root, &self.params()?.derive)?;
        }
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let mut gathered = Gathered::default();
        let outcome = self.gather(context, &mut gathered);
        // The step of the clock the loads read (`Instant`, on this machine), read once the
        // launches are over: the noise rule reads it in the unit of each metric.
        let clock_step_ns = bench_runner::clock_step_ns(context.settings.clock_step_changes());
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
                fields::MEMORY: gathered.memory,
                fields::ALLOCATIONS: gathered.allocations,
                "part_d": gathered.part_d,
                // What the `clock_tick_ns` of each case is read from, and the rule that reads
                // them, as in a result.
                "noise_rule": stats::noise_rule(),
                "clock_step_ns": clock_step_ns,
                fields::CASES: gathered.merged,
            });
            // Personal paths hidden, as in `failed.json` beside it.
            let kept = bench_runner::write_hidden_json(&path, &partial);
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
                "l1d_bytes": { "value": p.l1d.0, "found": p.l1d.1, "key": format!("{L1D_FASTEST_LEVEL_KEY} (fastest level), else {L1D_KEY}, else Linux sysfs") },
                "page_bytes": { "value": p.page.0, "found": p.page.1 },
                "fast_cores": { "value": p.fast_cores.0, "found": p.fast_cores.1, "key": format!("{}, else the available parallelism", bench_runner::PERFORMANCE_CORES_KEY) },
                "chunk_sizes": p.b1.iter().map(|(l, f, t)| json!({ fields::LABEL: l, "fraction_of_l1d": f, fields::TARGET_BYTES: t })).collect::<Vec<_>>(),
            },
            "protocol_of_the_inputs": gathered.protocol,
            fields::THREAD_CLASSES: stats::thread_classes(&gathered.merged, &gathered.log),
            fields::ABSENT: gathered.absent,
            "noise_rule": stats::noise_rule(),
            "clock_step_ns": clock_step_ns,
            "runs": gathered.log,
            "questions": questions,
            fields::ALLOCATIONS: gathered.allocations,
            "allocations_expected": stats::allocations_expected(&gathered.allocations),
            fields::MEMORY: gathered.memory,
            "part_d": gathered.part_d,
            fields::CASES: gathered.merged,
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
        if p.wants(fields::A7) {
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
            v[fields::SAMPLES] = json!(samples);
            v[fields::ORDER_SEED] = json!(order_seed);
            v
        };
        let seed = p.loads[fields::SEED].as_u64().unwrap_or(0);
        for run in 0..p.runs {
            let samples = bench_runner::share_of_run(p.samples, p.runs, run);
            let memory_rounds = if p.wants(fields::A8) {
                bench_runner::share_of_run(p.a8_samples, p.runs, run)
            } else {
                0
            };
            let order_seed = seed.wrapping_add(run);
            for launch in launches_of_run(&timed, memory_rounds, order_seed, run) {
                let (variant, name, params) = match &launch {
                    Launch::Main => {
                        let mut v = base(samples, order_seed);
                        v[fields::MODE] = json!(fields::TIMED);
                        v[fields::PARTS] = json!(main_parts);
                        (&MAIN, format!("main-run{run}"), v)
                    }
                    Launch::Parallel(k) => {
                        let mut v = base(samples, order_seed);
                        v[fields::MODE] = json!(fields::TIMED);
                        v[fields::PARTS] = json!([fields::A7]);
                        v[fields::THREADS] = json!(k);
                        (&MULTI_THREADED, format!("a7-{k}-threads-run{run}"), v)
                    }
                    Launch::Memory { candidate, round } => {
                        let mut v = base(1, order_seed);
                        v[fields::MODE] = json!(fields::MEMORY);
                        v[fields::MEMORY] =
                            json!({ fields::CANDIDATE: candidate, fields::N: p.loads["a8_n"] });
                        (&MAIN, format!("a8-{candidate}-run{run}-{round}"), v)
                    }
                };
                let out = self.launch(context, variant, &name, &params)?;
                gathered.log.push(json!({ "run": run, "launch": name, "conditions_after": context.machine.conditions(), fields::CALLING_THREAD_CLASS: out[fields::CALLING_THREAD_CLASS] }));
                match &launch {
                    Launch::Memory { .. } => gathered.memory.push(out[fields::MEMORY].clone()),
                    _ => {
                        if gathered.absent.is_null() {
                            gathered.absent = out[fields::ABSENT].clone();
                            gathered.protocol = out[fields::PROTOCOL].clone();
                        }
                        stats::merge(&mut gathered.merged, &out)
                            .map_err(|e| Stop::Failed(format!("launch {name}: {e}")))?;
                    }
                }
            }
        }

        if p.wants(fields::A4) || p.wants(fields::A5) {
            let mut v = base(1, seed);
            v[fields::MODE] = json!(fields::ALLOCATIONS);
            v[fields::PARTS] = json!(
                [fields::A4, fields::A5]
                    .iter()
                    .filter(|x| p.wants(x))
                    .collect::<Vec<_>>()
            );
            v[fields::ALLOCATION_WARMUP_PASSES] = json!(p.allocation.0);
            v[fields::ALLOCATION_PASSES] = json!(p.allocation.1);
            let out = self.launch(context, &COUNTING, fields::ALLOCATIONS, &v)?;
            gathered.log.push(json!({ "launch": fields::ALLOCATIONS, "conditions_after": context.machine.conditions() }));
            gathered.allocations = out[fields::CASES].clone();
            let failed: Vec<String> = out[fields::CASES]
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

    /// The output of a launch whose cases failed their check is read; after any other failure, the
    /// message says it is not, without saying there is none.
    #[test]
    fn a_launch_that_failed_says_its_output_is_not_read() {
        assert_eq!(launch_failure("a1", Some(0), "exit status: 0"), None);
        assert_eq!(launch_failure("a1", Some(1), "exit status: 1"), None);
        for (code, status) in [(Some(2), "exit status: 2"), (None, "signal: 9")] {
            let why = launch_failure("a1", code, status).unwrap_or_default();
            assert!(why.contains(status), "{why}");
            assert!(why.contains("its output, if any, is not read"), "{why}");
        }
    }
    use bench_runner::test_support::{self, pinned_profile_mismatch};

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
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let at_m2 = test_support::M2_FEATURES;
        let apple_m2 = &test_support::aarch64_level("apple-m2", &at_m2);
        let apple_m1 = &test_support::aarch64_level("apple-m1", &["neon"]);
        let compiled = |m2: bool, mt: bool, count: bool| {
            let on: &[&str] = if m2 { &at_m2 } else { &["neon"] };
            let mut described = test_support::described("aarch64", &at_m2, on, false);
            described["bevy_multi_threaded"] = json!(mt);
            described["count_allocations"] = json!(count);
            described
        };
        assert!(built_as_asked(&MAIN, apple_m2, &compiled(true, false, false)).is_ok());
        assert!(built_as_asked(&MAIN, apple_m2, &compiled(false, false, false)).is_err());
        assert!(built_as_asked(&MULTI_THREADED, apple_m2, &compiled(true, true, false)).is_ok());
        assert!(built_as_asked(&MULTI_THREADED, apple_m2, &compiled(true, false, false)).is_err());
        assert!(built_as_asked(&COUNTING, apple_m1, &compiled(false, false, true)).is_ok());
        assert!(built_as_asked(&MAIN, apple_m2, &json!({})).is_err());
    }

    #[test]
    fn the_pinned_profile_is_the_one_of_the_loops() {
        let manifest = include_str!("../loops/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &pinned_release_stripped()),
            None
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
            .iter()
            .copied()
            .filter(|p| !["A8", "D", "F"].contains(p))
            .collect();
        assert_eq!(SECOND_ROUND_PARTS, expected);
    }

    #[test]
    fn rows_that_no_chunk_holds_are_refused() {
        assert!(rows_admitted(64, 16384, 16).is_ok());
        assert!(rows_admitted(65, 128, 16).is_ok());
        assert!(rows_admitted(65, 127, 16).is_err());
        // Raised to a power of two, it would pass the largest whole.
        assert!(rows_admitted(u64::MAX, u64::MAX, 1).is_err());
        assert!(rows_admitted(64, (1 << 32) - 1, 1).is_ok());
        assert!(rows_admitted(64, 1 << 32, 1).is_err());
        assert!(rows_admitted(64, 1 << 27, 16).is_ok());
        assert!(rows_admitted(64, 1 << 28, 16).is_err());
    }

    #[test]
    fn other_parts_never_take_the_name_of_the_second_round() {
        assert!(variant_parts(SECOND_ROUND_PARTS).is_empty());
        assert_eq!(variant_parts(&["A7", "F"]), ["A7", "F"]);
        assert!(!variant_parts(ALL_PARTS).is_empty());
    }

    #[test]
    fn a_level_is_given_by_config_and_replays() {
        // A level of that host: whether the host takes it is `CpuLevel::named`'s, refused there and
        // tested in `bench/shared/src/cpu.rs`.
        let linux = test_support::x86_64_level("x86-64-v3", &[]);
        let line = bench_runner::replay_in(LOOPS, build_args(&MULTI_THREADED, &linux));
        assert!(line.starts_with("(cd bench/prep-ecs/loops && cargo build"));
        // Built for the host read, at the level named, never for a host written here.
        assert!(line.contains("target.\"x86_64-unknown-linux-gnu\".rustflags"));
        assert!(line.contains("target-cpu=x86-64-v3") && !line.contains("aarch64"));
        assert!(line.contains("--features bevy-multi-threaded"));
    }
}
